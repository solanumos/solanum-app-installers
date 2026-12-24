use solanum_common::words::t;

use crate::items::{Entry, Item};
use crate::kits::{EXTRAS, TOOLS};
use crate::store::Store;

pub const MOST: usize = 200;

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

fn score(name: &str, more: &str, words: &[String]) -> Option<usize> {
    let mut total = 0;
    for word in words {
        total += match name.find(word.as_str()) {
            Some(0) if name.len() == word.len() => 0,
            Some(0) => 1,
            Some(_) => 2,
            None if more.contains(word.as_str()) => 3,
            None => return None,
        };
    }
    Some(total)
}

fn best<T>(found: impl Iterator<Item = (Option<usize>, T)>) -> Vec<T> {
    let mut scored: Vec<(usize, T)> = found
        .filter_map(|(score, found)| Some((score?, found)))
        .collect();
    scored.sort_by_key(|(score, _)| *score);
    scored.truncate(MOST);
    scored.into_iter().map(|(_, found)| found).collect()
}

fn section(heading: &str, items: Vec<Item>, none: Option<&str>) -> Vec<Entry> {
    if items.is_empty() && none.is_none() {
        return Vec::new();
    }
    let mut entries = vec![Entry::heading(&t(heading, &[]))];
    match none {
        Some(none) if items.is_empty() => entries.push(Entry::note(&t(none, &[]))),
        _ => entries.extend(items.into_iter().map(Entry::Item)),
    }
    entries
}

impl Store {
    fn found_apps(&self, words: &[String]) -> Vec<Item> {
        best(self.apps.iter().map(|app| {
            let more = format!("{} {}", app.id, app.group_label()).to_lowercase();
            (score(&app.name.to_lowercase(), &more, words), app)
        }))
        .into_iter()
        .map(|app| self.app_item(app))
        .collect()
    }

    fn found_kits(&self, words: &[String]) -> Vec<Item> {
        best(TOOLS.iter().chain(&EXTRAS).map(|kit| {
            let more = format!("{} {} {}", kit.id, kit.help, kit.group).to_lowercase();
            (score(&kit.title().to_lowercase(), &more, words), kit)
        }))
        .into_iter()
        .map(|kit| self.kit_item(kit))
        .collect()
    }

    fn found_flatpaks(&self, words: &[String]) -> Vec<Item> {
        best(self.flathub.iter().map(|app| {
            let more = format!("{} {}", app.package, app.summary).to_lowercase();
            (score(&app.name.to_lowercase(), &more, words), app)
        }))
        .into_iter()
        .map(|app| self.flatpak_item(&app.package))
        .collect()
    }

    pub fn found_packages(&self, text: &str, only_installed: bool) -> Vec<Item> {
        let words = words(text);
        let pool = self.packages.all.iter();
        let pool = pool.filter(|package| package.installed || !only_installed);
        best(pool.map(|package| {
            let name = score(&package.name, "", &words);
            let score =
                name.or_else(|| score(&package.name, &package.summary.to_lowercase(), &words));
            (score, package)
        }))
        .into_iter()
        .map(|package| self.package_item(package))
        .collect()
    }

    pub fn search(&self, text: &str) -> Vec<Entry> {
        let words = words(text);
        if words.is_empty() {
            return Vec::new();
        }
        let packages = self.found_packages(text, false);
        let mut entries = section(
            "Apps",
            self.found_apps(&words),
            Some("None of Solanum's picks matches"),
        );
        entries.extend(section(
            "Dev tools and extras",
            self.found_kits(&words),
            None,
        ));
        entries.extend(section(
            "Flathub",
            self.found_flatpaks(&words),
            Some(match self.flathub.is_empty() {
                true => "Flathub's list of apps isn't here. Its page adds it",
                false => "None of Flathub's apps matches",
            }),
        ));
        entries.extend(section(
            "Debian packages",
            packages,
            Some("No package matches"),
        ));
        entries
    }

    pub fn search_packages(&self, text: &str, only_installed: bool) -> Vec<Entry> {
        let found = self.found_packages(text, only_installed);
        if found.is_empty() {
            let none = match only_installed {
                true => "No package you have matches. Try fewer words",
                false => {
                    "No package matches. Try fewer words, or search from another page for apps and Flathub too"
                }
            };
            return vec![Entry::note(&t(none, &[]))];
        }
        found.into_iter().map(Entry::Item).collect()
    }
}
