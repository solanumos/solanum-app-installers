use std::collections::HashSet;

use solanum_common::words::t;

use crate::engine::{self, Engine, Ports};
use crate::items::{Button, Entry, Item, Press};
use crate::kits::{EXTRAS, Kit, TOOLS};
use crate::pages::Page;
use crate::store::Store;
use crate::{databases, flatpak, web};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub only_installed: bool,
    pub largest_first: bool,
    pub switches: bool,
}

fn grouped(items: impl IntoIterator<Item = Item>) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut group = String::new();
    for item in items {
        if item.group != group {
            group = item.group.clone();
            entries.push(Entry::heading(&group));
        }
        entries.push(Entry::Item(item));
    }
    entries
}

fn pressed(press: Press, label: &str, detail: &str) -> Button {
    Button {
        press,
        label: t(label, &[]),
        detail: t(detail, &[]),
        value: String::new(),
    }
}

pub(crate) fn button(press: Press, label: &str, detail: &str, value: &str) -> Entry {
    Entry::Button(Button {
        value: t(value, &[]),
        ..pressed(press, label, detail)
    })
}

fn switch(press: Press, on: bool, label: &str, detail: &str) -> Entry {
    let word = t(if on { "On" } else { "Off" }, &[]);
    Entry::Button(Button {
        value: format!("{} {word}", if on { "■" } else { "□" }),
        ..pressed(press, label, detail)
    })
}

fn containers() -> Vec<Entry> {
    let mut entries = Vec::new();
    let using = engine::in_use().filter(|using| using.other().there());
    if let Some(using) = using {
        entries.push(button(
            Press::Engine(using.other()),
            "The docker command uses",
            "Docker and Podman are both installed, and the docker command runs one of them",
            using.title(),
        ));
    }
    if Engine::Docker.there() {
        let (to, value) = match engine::ports() {
            Ok(Ports::Localhost) => (Ports::All, "This computer"),
            Ok(Ports::All) => (Ports::Localhost, "Every network"),
            Err(_) => (Ports::Localhost, "Unknown"),
        };
        let detail =
            "Who can reach a port a container publishes. The firewall doesn't cover Docker's ports";
        entries.push(button(
            Press::Ports(to),
            "Docker's ports reach",
            detail,
            value,
        ));
    }
    entries
}

impl Store {
    fn trouble(&self) -> Option<Entry> {
        self.problem.as_deref().map(Entry::note)
    }

    fn told(&self, entries: Vec<Entry>) -> Vec<Entry> {
        self.trouble().into_iter().chain(entries).collect()
    }

    fn kits(&self, kits: &[Kit]) -> Vec<Entry> {
        grouped(kits.iter().map(|kit| self.kit_item(kit)))
    }

    fn tools(&self) -> Vec<Entry> {
        let mut entries = self.kits(&TOOLS);
        let containers = containers();
        if !containers.is_empty() {
            entries.push(Entry::heading(&t("The container engine", &[])));
            entries.extend(containers);
        }
        entries.push(Entry::heading(&t("Databases in containers", &[])));
        entries.extend(databases::list().into_iter().map(Entry::Database));
        entries
    }

    fn debian(&self) -> Vec<Entry> {
        if self.debian.is_empty() {
            let waiting = "Debian's list of apps isn't on this computer yet";
            return vec![button(Press::FetchDebian, "Fetch the list", waiting, "")];
        }
        let mut seen = HashSet::new();
        let mut found: Vec<_> = self
            .debian
            .iter()
            .filter(|described| seen.insert(&described.package))
            .collect();
        found.sort_by_key(|found| (found.group_place(), found.name.to_lowercase()));
        grouped(found.into_iter().map(|found| self.debian_item(found)))
    }

    fn flathub(&self) -> Vec<Entry> {
        let mut entries = Vec::new();
        if !flatpak::flathub_added() {
            entries.push(button(
                Press::AddFlathub,
                "Add Flathub",
                "Adds it, and fetches its list of apps",
                "",
            ));
        } else if self.flathub.is_empty() {
            entries.push(button(
                Press::FetchFlathub,
                "Fetch Flathub's list of apps",
                "Flathub is added, but its list of apps isn't here yet",
                "",
            ));
        }
        let mut ids: Vec<&String> = self.flathub.iter().map(|found| &found.package).collect();
        let others = self.flatpaks.keys();
        ids.extend(others.filter(|id| self.flathub_app(id).is_none()));
        let mut items: Vec<(usize, Item)> = ids
            .into_iter()
            .map(|id| {
                let place = self
                    .flathub_app(id)
                    .map_or(usize::MAX, |app| app.group_place());
                (place, self.flatpak_item(id))
            })
            .collect();
        items.sort_by_cached_key(|(place, item)| (*place, item.name.to_lowercase()));
        entries.extend(grouped(items.into_iter().map(|(_, item)| item)));
        entries
    }

    pub fn installed(&self) -> Vec<Item> {
        let mut taken: HashSet<String> = HashSet::new();
        let mut items = Vec::new();
        for app in self.apps.iter().filter(|app| self.has(app)) {
            taken.extend(app.packages.iter().cloned());
            items.push(self.app_item(app));
        }
        for described in &self.debian {
            let there = self.packages.installed(&described.package);
            if there && taken.insert(described.package.clone()) {
                items.push(self.debian_item(described));
            }
        }
        let picked: HashSet<String> = self.apps.iter().filter_map(|app| app.flatpak()).collect();
        let others = self.flatpaks.keys().filter(|id| !picked.contains(*id));
        items.extend(others.map(|id| self.flatpak_item(id)));
        items
    }

    fn owned(&self, view: &View) -> Vec<Entry> {
        let mut items = self.installed();
        items.sort_by_key(|item| item.name.to_lowercase());
        if view.largest_first {
            items.sort_by_key(|item| u64::MAX - item.size);
        }
        let largest_first = view.switches.then(|| {
            switch(
                Press::LargestFirst(!view.largest_first),
                view.largest_first,
                "Largest first",
                "Sorts them by the space they take, or by name",
            )
        });
        let mut entries: Vec<Entry> = largest_first.into_iter().collect();
        entries.extend(self.trouble());
        if items.is_empty() && self.problem.is_none() {
            entries.push(Entry::note(&t("No app is installed", &[])));
        }
        entries.extend(items.into_iter().map(Entry::Item));
        entries
    }

    fn packages(&self, view: &View) -> Vec<Entry> {
        let only_installed = view.switches.then(|| {
            switch(
                Press::OnlyInstalled(!view.only_installed),
                view.only_installed,
                "Only installed packages",
                "Shows the packages you have, or every package there is",
            )
        });
        let mut entries: Vec<Entry> = only_installed.into_iter().collect();
        entries.extend(self.trouble());
        if self.problem.is_none() && !view.only_installed && !self.packages.listed() {
            let waiting = "Only what's installed shows until then";
            entries.push(button(Press::FetchDebian, "Fetch the list", waiting, ""));
        }
        let all = self.packages.all.iter();
        let shown = all.filter(|found| found.installed || !view.only_installed);
        entries.extend(shown.map(|found| Entry::Item(self.package_item(found))));
        entries
    }

    pub fn page(&self, page: Page, view: &View) -> Vec<Entry> {
        match page {
            Page::Apps => self.told(grouped(self.apps.iter().map(|app| self.app_item(app)))),
            Page::Installed => self.owned(view),
            Page::Debian => self.told(self.debian()),
            Page::Flathub => self.flathub(),
            Page::Packages => self.packages(view),
            Page::Tools => self.told(self.tools()),
            Page::Extras => self.told(self.kits(&EXTRAS)),
            Page::Web => {
                let add = button(
                    Press::AddSite,
                    "Add a web app",
                    "A name, its address, and an icon if you have one",
                    "",
                );
                let sites = web::sites().into_iter().map(Entry::Site);
                std::iter::once(add).chain(sites).collect()
            }
            Page::Running => Vec::new(),
        }
    }
}
