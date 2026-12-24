use std::fs;

use serde::Serialize;

use crate::catalogue::{self, Source};
use crate::flatpak;
use crate::kits::{EXTRAS, TOOLS};
use crate::vendors::{self, SOURCES};

const STARTS: [&str; 2] = ["solanum-", "extrepo_"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Origin {
    pub name: String,
    pub added: bool,
    pub holds: Vec<String>,
}

fn held() -> Vec<(String, String)> {
    let mut held: Vec<(String, String)> = Vec::new();
    for app in catalogue::apps() {
        match app.source {
            Source::Vendor(vendor) => held.push((vendor, app.name)),
            Source::Flatpak(_) => held.push((flatpak::FLATHUB.to_string(), app.name)),
            _ => {}
        }
    }
    for kit in TOOLS.iter().chain(&EXTRAS) {
        let vendors = kit.vendors.iter();
        held.extend(vendors.map(|vendor| (vendor.to_string(), kit.title())));
        if !kit.flatpaks.is_empty() {
            held.push((flatpak::FLATHUB.to_string(), kit.title()));
        }
    }
    held
}

fn others() -> Vec<String> {
    let files = fs::read_dir(SOURCES).into_iter().flatten().flatten();
    files
        .filter_map(|file| file.file_name().into_string().ok())
        .filter_map(|file| {
            let name = file.strip_suffix(".sources")?;
            let mut starts = STARTS.iter();
            let found = starts.find_map(|start| name.strip_prefix(start));
            found.map(str::to_string)
        })
        .collect()
}

pub fn all() -> Vec<Origin> {
    let held = held();
    let mut names: Vec<String> = held.iter().map(|(name, _)| name.clone()).collect();
    names.extend(others());
    names.sort_by_key(|name| (name != flatpak::FLATHUB, name.clone()));
    names.dedup();
    names
        .into_iter()
        .map(|name| Origin {
            added: match name == flatpak::FLATHUB {
                true => flatpak::flathub_added(),
                false => vendors::on(&name),
            },
            holds: held
                .iter()
                .filter(|(each, _)| *each == name)
                .map(|(_, title)| title.clone())
                .collect(),
            name,
        })
        .collect()
}
