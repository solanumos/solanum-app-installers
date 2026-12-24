use std::fmt;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Serialize, Serializer};
use solanum_common::words::t;

pub const MOST: usize = 100;
const ID: &str = "[a-z0-9][a-z0-9-]{0,39}";
const PACKAGE: &str = "[a-z0-9](?:[a-z0-9+.-]{0,98}[a-z0-9+.])?";
const FLATPAK: &str = "[A-Za-z_][A-Za-z0-9_-]{0,63}(?:\\.[A-Za-z_][A-Za-z0-9_-]{0,63}){2,7}";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    App,
    Package,
    Flatpak,
    Tool,
    Extra,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    pub kind: Kind,
    pub id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    Install,
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Change {
    pub act: Act,
    pub key: Key,
}

fn key_pattern() -> String {
    format!("(?:app|tool|extra):{ID}|package:{PACKAGE}|flatpak:{FLATPAK}")
}

pub fn pattern() -> String {
    format!("(?:install|remove):(?:{})", key_pattern())
}

fn keyed(text: &str) -> bool {
    static SHAPE: OnceLock<Option<Regex>> = OnceLock::new();
    SHAPE
        .get_or_init(|| Regex::new(&format!("^(?:{})$", key_pattern())).ok())
        .as_ref()
        .is_some_and(|shape| shape.is_match(text))
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::App,
        Kind::Package,
        Kind::Flatpak,
        Kind::Tool,
        Kind::Extra,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Kind::App => "app",
            Kind::Package => "package",
            Kind::Flatpak => "flatpak",
            Kind::Tool => "tool",
            Kind::Extra => "extra",
        }
    }

    pub fn named(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.word() == word)
    }
}

impl Key {
    pub fn new(kind: Kind, id: &str) -> Key {
        Key {
            kind,
            id: id.to_string(),
        }
    }

    pub fn parse(text: &str) -> Option<Key> {
        if !keyed(text) {
            return None;
        }
        let (kind, id) = text.split_once(':')?;
        Some(Key::new(Kind::named(kind)?, id))
    }
}

impl Act {
    pub fn word(self) -> &'static str {
        match self {
            Act::Install => "install",
            Act::Remove => "remove",
        }
    }

    pub fn label(self, name: &str) -> String {
        match self {
            Act::Install => t("Install %s", &[&name]),
            Act::Remove => t("Remove %s", &[&name]),
        }
    }

    pub fn doing(self, name: &str) -> String {
        match self {
            Act::Install => t("Installing %s", &[&name]),
            Act::Remove => t("Removing %s", &[&name]),
        }
    }

    pub fn done(self, name: &str) -> String {
        match self {
            Act::Install => t("%s is installed", &[&name]),
            Act::Remove => t("%s is removed", &[&name]),
        }
    }

    pub fn named(word: &str) -> Option<Act> {
        [Act::Install, Act::Remove]
            .into_iter()
            .find(|act| act.word() == word)
    }
}

impl Change {
    pub fn new(act: Act, key: Key) -> Change {
        Change { act, key }
    }

    pub fn parse(text: &str) -> Option<Change> {
        let (act, key) = text.split_once(':')?;
        Some(Change::new(Act::named(act)?, Key::parse(key)?))
    }

    pub fn command(&self) -> String {
        format!("solanum-software {} {}", self.act.word(), self.key)
    }
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}:{}", self.kind.word(), self.id)
    }
}

impl fmt::Display for Change {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "{}:{}", self.act.word(), self.key)
    }
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl Serialize for Change {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}
