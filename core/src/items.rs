use std::thread;

use serde::Serialize;
use solanum_common::words::t;

use crate::appstream::Described;
use crate::change::{Act, Change, Key, Kind};
use crate::databases::Listed;
use crate::engine::{Engine, Ports};
use crate::history::Did;
use crate::job::Named;
use crate::sizes::{listed, size};
use crate::web::Site;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    pub key: Key,
    pub name: String,
    pub detail: String,
    pub from: String,
    pub group: String,
    pub installed: bool,
    pub half: bool,
    pub needed: bool,
    pub size: u64,
    pub newer: String,
    pub icon: String,
    pub stock: String,
    pub opens: String,
}

const MANY: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    AddFlathub,
    FetchFlathub,
    FetchDebian,
    AddSite,
    SearchAll,
    AllPackages,
    OnlyInstalled(bool),
    LargestFirst(bool),
    Engine(Engine),
    Ports(Ports),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub press: Press,
    pub label: String,
    pub detail: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Heading { text: String },
    Note { text: String },
    Item(Item),
    Button(Button),
    Site(Site),
    Database(Listed),
    Did(Did),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Details {
    pub about: String,
    pub license: String,
    pub homepage: String,
    pub shots: Vec<String>,
    pub verified: Option<bool>,
    pub version: String,
    pub download: u64,
    pub packages: Vec<String>,
}

pub fn near(entries: &[Entry], from: usize, forward: bool) -> Option<usize> {
    let chosen = |at: &usize| entries.get(*at).is_some_and(Entry::chosen);
    match forward {
        true => (from..entries.len()).find(chosen),
        false => (0..=from).rev().find(chosen),
    }
}

pub fn beside(entries: &[Entry], gone: usize) -> Option<usize> {
    let at = gone.min(entries.len().checked_sub(1)?);
    near(entries, at, true).or_else(|| near(entries, at, false))
}

pub fn step(entries: &[Entry], now: usize, by: isize) -> Option<usize> {
    let last = entries.len().checked_sub(1)?;
    let aim = now.min(last).saturating_add_signed(by).min(last);
    near(entries, aim, by > 0).or_else(|| near(entries, aim, by <= 0))
}

pub fn retire(entries: Vec<Entry>) {
    if entries.len() > MANY {
        thread::spawn(move || drop(entries));
    }
}

impl Press {
    pub fn alone(self) -> Option<[String; 2]> {
        let words = match self {
            Press::AddFlathub => [
                "Flathub isn't on this computer yet.",
                "Adding it fetches its list of apps, and they show here",
            ],
            Press::FetchFlathub => [
                "Flathub is on this computer, but its list of apps isn't yet.",
                "Fetching it needs the internet, and then they show here",
            ],
            Press::FetchDebian => [
                "Debian's list of apps isn't on this computer yet.",
                "Fetching it needs the internet, and then they show here",
            ],
            Press::AddSite => [
                "You have no web apps yet.",
                "One needs a name and an address, and then it's in the launcher",
            ],
            Press::SearchAll => [
                "No Debian package matches these words.",
                "Apps, dev tools and Flathub can be searched too",
            ],
            Press::AllPackages => [
                "No package you have matches.",
                "The ones you don't have can be shown too",
            ],
            _ => return None,
        };
        Some(words.map(|text| t(text, &[])))
    }

    pub fn more(self) -> Option<String> {
        let more = match self {
            Press::AddFlathub => "Its apps come from their makers rather than from Debian",
            Press::FetchFlathub | Press::FetchDebian => "It needs the internet, and takes a moment",
            Press::AddSite => {
                "It opens in Helium, Chromium, Brave, Chrome or Edge, with the logins you have there"
            }
            _ => return None,
        };
        Some(t(more, &[]))
    }
}

impl Item {
    pub fn app(&self) -> bool {
        let described = !(self.icon.is_empty() && self.stock.is_empty());
        described || self.key.kind != Kind::Package
    }

    pub fn acts(&self) -> &'static [Act] {
        match (self.installed, self.half || !self.newer.is_empty()) {
            (false, _) => &[Act::Install],
            (true, true) if self.needed => &[Act::Install],
            (true, true) => &[Act::Install, Act::Remove],
            (true, false) if self.needed => &[],
            (true, false) => &[Act::Remove],
        }
    }

    pub fn change(&self) -> Option<Change> {
        let act = self.acts().first()?;
        Some(Change::new(*act, self.key.clone()))
    }

    pub fn named(&self, act: Act) -> Named {
        Named {
            change: Change::new(act, self.key.clone()),
            name: self.name.clone(),
        }
    }

    pub fn state(&self) -> String {
        match (self.installed, self.size) {
            _ if self.half => t("Half set up", &[]),
            (false, _) => t("Not installed", &[]),
            (true, 0) => t("Installed", &[]),
            (true, bytes) => t("Installed, %s", &[&size(bytes)]),
        }
    }

    pub fn badge(&self, marked: Option<Act>) -> String {
        match marked {
            Some(Act::Install) => t("Will install", &[]),
            Some(Act::Remove) => t("Will remove", &[]),
            _ if self.half => format!("▒ {}", t("Half set up", &[])),
            _ if !self.newer.is_empty() => format!("▒ {}", t("Update ready", &[])),
            _ if self.installed => format!("■ {}", t("Installed", &[])),
            _ => String::new(),
        }
    }

    pub fn room(&self) -> String {
        match (self.installed, self.size) {
            (true, bytes) if bytes > 0 => size(bytes),
            _ => String::new(),
        }
    }

    pub fn facts(&self, details: &Details) -> String {
        let needed = match self.needed && self.installed {
            true => t("Part of SolanumOS, so it stays", &[]),
            false => String::new(),
        };
        let newer = match self.newer.as_str() {
            "" => String::new(),
            newer => t("%s is ready", &[&newer]),
        };
        let parts = [
            self.from.clone(),
            details.version.clone(),
            self.state(),
            newer,
            details.license.clone(),
            needed,
        ];
        let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        parts.join(" · ")
    }

    pub fn holds(&self, details: &Details) -> String {
        let packages = match details.packages.as_slice() {
            [only] if *only == self.key.id => String::new(),
            [] => String::new(),
            names => t("Its packages: %s", &[&listed(names)]),
        };
        let download = match details.download {
            bytes if bytes > 0 && !self.installed => {
                t("%s to download, plus what it needs", &[&size(bytes)])
            }
            _ => String::new(),
        };
        let parts = [packages, download];
        let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        parts.join(". ")
    }

    pub(crate) fn pictured(mut self, described: Option<&Described>) -> Item {
        if let Some(described) = described {
            self.icon = described.icon.clone();
            self.stock = described.stock.clone();
        }
        self
    }
}

impl Details {
    pub fn maker(&self) -> String {
        match self.verified {
            Some(true) => t("Put on Flathub by its makers", &[]),
            Some(false) => t("Put on Flathub by someone other than its makers", &[]),
            None => String::new(),
        }
    }
}

impl Entry {
    pub fn same(&self, other: &Entry) -> bool {
        match (self, other) {
            (Entry::Item(one), Entry::Item(other)) => one.key == other.key,
            (Entry::Button(one), Entry::Button(other)) => one.label == other.label,
            (Entry::Site(one), Entry::Site(other)) => one.slug == other.slug,
            (Entry::Database(one), Entry::Database(other)) => one.name == other.name,
            (Entry::Did(one), Entry::Did(other)) => one.same(other),
            _ => self == other,
        }
    }

    pub fn of(&self, key: &Key) -> bool {
        matches!(self, Entry::Item(item) if item.key == *key)
    }

    pub fn named(&self, word: &str) -> bool {
        match self {
            Entry::Item(item) => item.key.id == word || item.key.to_string() == word,
            Entry::Site(site) => site.slug == word || site.name == word,
            Entry::Database(database) => database.name == word,
            Entry::Did(did) => did.change == word,
            _ => false,
        }
    }

    pub fn heading(text: &str) -> Entry {
        Entry::Heading {
            text: text.to_string(),
        }
    }

    pub fn note(text: &str) -> Entry {
        Entry::Note {
            text: text.to_string(),
        }
    }
}
