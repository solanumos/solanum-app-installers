use std::collections::HashSet;

use solanum_common::words::t;

use crate::engine::{self, Ports};
use crate::items::{Button, Entry, Item, Press};
use crate::kits::{EXTRAS, Kit, TOOLS};
use crate::pages::Page;
use crate::store::Store;
use crate::{databases, flatpak, web};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub only_installed: bool,
    pub largest_first: bool,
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

fn button(press: Press, label: &str, detail: &str, value: &str) -> Entry {
    Entry::Button(Button {
        press,
        label: t(label, &[]),
        detail: t(detail, &[]),
        value: t(value, &[]),
    })
}

fn switch(press: Press, on: bool, label: &str, detail: &str) -> Entry {
    button(press, label, detail, if on { "On" } else { "Off" })
}

fn containers() -> Vec<Entry> {
    let mut entries = Vec::new();
    if let Some(using) = engine::in_use() {
        let detail = "Docker or Podman, when both are installed";
        entries.push(button(
            Press::Engine,
            "The docker command uses",
            detail,
            using.title(),
        ));
    }
    if engine::Engine::Docker.there() {
        let value = match engine::ports() {
            Ok(Ports::Localhost) => "Only this computer",
            Ok(Ports::All) => "Every network",
            Err(_) => "Unknown",
        };
        let detail = "Who can reach a port a container publishes. ufw doesn't guard Docker's ports";
        entries.push(button(Press::Ports, "Docker's ports reach", detail, value));
    }
    entries
}

impl Store {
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
            let waiting = "Debian's list of apps isn't here yet. It comes with the next update of the packages";
            return vec![Entry::note(&t(waiting, &[]))];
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
                "Adds Flathub and fetches its list of apps. Its apps come from their makers rather than from Debian",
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
        let mut entries = vec![switch(
            Press::LargestFirst,
            view.largest_first,
            "Largest first",
            "Sorts them by the space they take, or by name",
        )];
        if items.is_empty() {
            entries.push(Entry::note(&t("No app is installed", &[])));
        }
        entries.extend(items.into_iter().map(Entry::Item));
        entries
    }

    fn packages(&self, view: &View) -> Vec<Entry> {
        let mut entries = vec![switch(
            Press::OnlyInstalled,
            view.only_installed,
            "Only installed packages",
            "Shows the packages you have, or all of them as you search",
        )];
        if let Some(problem) = &self.problem {
            entries.push(Entry::note(problem));
            return entries;
        }
        if !view.only_installed {
            let count = self.packages.all.len();
            entries.push(Entry::note(&t("Type to search %d packages", &[&count])));
            return entries;
        }
        let mine = self.packages.all.iter().filter(|found| found.installed);
        entries.extend(mine.map(|found| Entry::Item(self.package_item(found))));
        entries
    }

    pub fn page(&self, page: Page, view: &View) -> Vec<Entry> {
        match page {
            Page::Apps => grouped(self.apps.iter().map(|app| self.app_item(app))),
            Page::Installed => self.owned(view),
            Page::Debian => self.debian(),
            Page::Flathub => self.flathub(),
            Page::Packages => self.packages(view),
            Page::Tools => self.tools(),
            Page::Extras => self.kits(&EXTRAS),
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
