use serde::Serialize;
use solanum_common::words::t;

use crate::appstream::Described;
use crate::change::{Act, Change, Key};
use crate::databases::Listed;
use crate::job::Named;
use crate::sizes::size;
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Press {
    AddFlathub,
    FetchFlathub,
    AddSite,
    OnlyInstalled,
    LargestFirst,
    Engine,
    Ports,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Button {
    pub press: Press,
    pub label: String,
    pub detail: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Entry {
    Heading { text: String },
    Note { text: String },
    Item(Item),
    Button(Button),
    Site(Site),
    Database(Listed),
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

impl Item {
    pub fn acts(&self) -> &'static [Act] {
        match (self.installed, self.half || !self.newer.is_empty()) {
            (false, _) => &[Act::Install],
            (true, true) => &[Act::Install, Act::Remove],
            (true, false) => &[Act::Remove],
        }
    }

    pub fn change(&self) -> Change {
        Change::new(self.acts()[0], self.key.clone())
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
        match (marked, self.size) {
            (Some(Act::Install), _) => t("Will install", &[]),
            (Some(Act::Remove), _) => t("Will remove", &[]),
            _ if self.half => t("Half set up", &[]),
            _ if !self.newer.is_empty() => t("%s is ready", &[&self.newer]),
            _ if !self.installed => String::new(),
            (None, 0) => t("Installed", &[]),
            (None, bytes) => size(bytes),
        }
    }

    pub fn facts(&self, details: &Details) -> String {
        let needed = match self.needed {
            true => t("Part of SolanumOS", &[]),
            false => String::new(),
        };
        let parts = [
            self.from.clone(),
            details.version.clone(),
            self.state(),
            details.license.clone(),
            needed,
        ];
        let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        parts.join(" · ")
    }

    pub(crate) fn pictured(mut self, described: Option<&Described>) -> Item {
        if let Some(described) = described {
            self.icon = described.icon.clone();
            self.stock = described.stock.clone();
        }
        self
    }
}

impl Entry {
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
