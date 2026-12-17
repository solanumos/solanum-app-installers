use std::path::PathBuf;

use solanum_common::words::t;
use solanum_common::{fs, log, paths};

use crate::change::{Key, Kind};

const MOST: u64 = 1 << 20;
const BACKPORTS: &str = "/backports";

pub const GROUPS: [(&str, &str); 12] = [
    ("browsers", "Browsers"),
    ("chat", "Chat and calls"),
    ("office", "Office and notes"),
    ("editors", "Text editors"),
    ("viewers", "Viewers"),
    ("files", "Files and sharing"),
    ("security", "Passwords and VPN"),
    ("creative", "Creative"),
    ("media", "Audio and video"),
    ("terminals", "Terminals"),
    ("system", "System tools"),
    ("games", "Games"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Debian,
    Vendor(String),
    Release(String),
    Flatpak(String),
    Web(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub name: String,
    pub backports: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub group: String,
    pub source: Source,
    pub packages: Vec<Wanted>,
    pub name: String,
}

pub fn file(name: &str) -> PathBuf {
    paths::package("software").join(name)
}

pub(crate) fn lines(name: &str) -> Vec<Vec<String>> {
    let path = file(name);
    let text = match fs::read_text(&path, MOST) {
        Ok(text) => text,
        Err(error) => {
            log::warn(format_args!("{} is left out: {error}", path.display()));
            return Vec::new();
        }
    };
    text.lines()
        .map(|line| line.split_whitespace().map(str::to_string).collect())
        .filter(|fields: &Vec<String>| !fields.is_empty())
        .collect()
}

impl Source {
    fn parse(text: &str) -> Option<Source> {
        let (kind, name) = text.split_once(':').unwrap_or((text, ""));
        let name = name.to_string();
        match (kind, name.is_empty()) {
            ("debian", true) => Some(Source::Debian),
            ("extrepo", false) => Some(Source::Vendor(name)),
            ("release", false) => Some(Source::Release(name)),
            ("flatpak", false) => Some(Source::Flatpak(name)),
            ("web", false) => Some(Source::Web(name)),
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        let label = match self {
            Source::Debian => "Debian",
            Source::Vendor(_) => "Maker's repository",
            Source::Release(_) => "Maker's release",
            Source::Flatpak(_) => "Flathub",
            Source::Web(_) => "Web app",
        };
        t(label, &[])
    }
}

impl Wanted {
    fn parse(text: &str) -> Wanted {
        let name = text.strip_suffix(BACKPORTS);
        Wanted {
            name: name.unwrap_or(text).to_string(),
            backports: name.is_some(),
        }
    }
}

impl App {
    fn parse(fields: &[String]) -> Option<App> {
        let [id, group, source, packages, name @ ..] = fields else {
            return None;
        };
        let packages = match packages.as_str() {
            "-" => Vec::new(),
            names => names.split(',').map(Wanted::parse).collect(),
        };
        let app = App {
            id: id.clone(),
            group: group.clone(),
            source: Source::parse(source)?,
            packages,
            name: name.join(" "),
        };
        let packaged = !matches!(app.source, Source::Flatpak(_) | Source::Web(_));
        let known = GROUPS.iter().any(|(group, _)| *group == app.group);
        let whole = packaged != app.packages.is_empty() && !app.name.is_empty();
        (known && whole && Key::parse(&app.key().to_string()).is_some()).then_some(app)
    }

    pub fn key(&self) -> Key {
        Key::new(Kind::App, &self.id)
    }

    pub fn group_label(&self) -> String {
        let label = GROUPS.iter().find(|(group, _)| *group == self.group);
        t(label.map_or("", |(_, label)| label), &[])
    }

    pub fn flatpak(&self) -> Option<String> {
        match &self.source {
            Source::Flatpak(id) => Some(id.clone()),
            _ => None,
        }
    }

    pub fn names(&self) -> Vec<String> {
        self.packages
            .iter()
            .map(|wanted| wanted.name.clone())
            .collect()
    }
}

pub fn apps() -> Vec<App> {
    let mut apps: Vec<App> = Vec::new();
    for fields in lines("apps") {
        match App::parse(&fields) {
            Some(app) if !apps.iter().any(|other| other.id == app.id) => apps.push(app),
            _ => log::warn(format_args!(
                "A line of the apps is left out: {}",
                fields.join(" ")
            )),
        }
    }
    apps.sort_by_key(|app| GROUPS.iter().position(|(group, _)| *group == app.group));
    apps
}
