mod cache;
mod dep11;
mod flathub;
mod icons;
mod shots;
mod text;

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

use flate2::read::MultiGzDecoder;
use serde::{Deserialize, Serialize};
use solanum_common::words::t;

pub use cache::{debian, flathub};
pub use text::plain;

const GROUPS: [(&str, &[&str]); 10] = [
    ("Internet", &["Network"]),
    ("Office", &["Office"]),
    ("Graphics and photos", &["Graphics"]),
    ("Audio and video", &["AudioVideo", "Audio", "Video"]),
    ("Games", &["Game"]),
    ("Programming", &["Development"]),
    ("Learning", &["Education"]),
    ("Science", &["Science"]),
    ("Utilities", &["Utility"]),
    ("System tools", &["System", "Settings"]),
];
const OTHER: &str = "Other";
const KINDS: [&str; 3] = ["desktop-application", "desktop", "desktop-app"];

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Described {
    pub id: String,
    pub package: String,
    pub name: String,
    pub summary: String,
    pub about: String,
    pub icon: String,
    pub stock: String,
    pub shots: Vec<String>,
    pub license: String,
    pub homepage: String,
    pub group: String,
    pub verified: bool,
}

pub fn listed() -> bool {
    !dep11::files().is_empty()
}

fn desktop(kind: &str) -> bool {
    KINDS.contains(&kind)
}

fn group(categories: &[String]) -> String {
    let found = GROUPS.iter().find(|(_, names)| {
        categories
            .iter()
            .any(|category| names.contains(&category.as_str()))
    });
    found.map_or(OTHER, |(group, _)| group).to_string()
}

fn web(address: &str) -> Option<&str> {
    let address = address.trim();
    let web = address.starts_with("https://") || address.starts_with("http://");
    web.then_some(address)
}

fn opened(path: &Path) -> io::Result<Box<dyn BufRead>> {
    let file = File::open(path)?;
    Ok(match path.extension().is_some_and(|end| end == "gz") {
        true => Box::new(BufReader::new(MultiGzDecoder::new(file))),
        false => Box::new(BufReader::new(file)),
    })
}

impl Described {
    pub fn group_label(&self) -> String {
        t(&self.group, &[])
    }

    pub fn group_place(&self) -> usize {
        let place = GROUPS.iter().position(|(group, _)| *group == self.group);
        place.unwrap_or(GROUPS.len())
    }
}
