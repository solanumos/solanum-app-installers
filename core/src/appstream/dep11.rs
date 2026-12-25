use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use solanum_common::log;

use super::icons::Icons;
use super::shots::{Shot, best};
use super::{Described, desktop, group, opened, plain, web};

const LISTS: &str = "/var/lib/apt/lists";
const FOLDERS: [&str; 3] = [
    "/var/lib/swcatalog/yaml",
    "/var/lib/app-info/yaml",
    "/usr/share/swcatalog/yaml",
];
const ICONS: [&str; 3] = [
    "/var/lib/swcatalog/icons",
    "/var/lib/app-info/icons",
    "/usr/share/swcatalog/icons",
];
const SIZES: [&str; 4] = ["128x128", "64x64@2", "64x64", "48x48"];
const LONGEST: u64 = 4 << 20;

#[derive(Debug, Default, Deserialize)]
struct Words {
    #[serde(rename = "C", default)]
    plain: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Cached {
    name: String,
    width: u64,
    height: u64,
    scale: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Icon {
    cached: Vec<Cached>,
    stock: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Picture {
    url: String,
    width: u64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
struct Screenshot {
    default: bool,
    thumbnails: Vec<Picture>,
    source_image: Picture,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Links {
    homepage: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Part {
    file: String,
    origin: String,
    media_base_url: String,
    r#type: String,
    #[serde(rename = "ID")]
    id: String,
    package: String,
    name: Words,
    summary: Words,
    description: Words,
    icon: Icon,
    screenshots: Vec<Screenshot>,
    project_license: String,
    url: Links,
    categories: Vec<String>,
}

#[derive(Default)]
struct From {
    origin: String,
    media: String,
}

fn catalogues(folder: &str, marked: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            name.contains(marked) && (name.ends_with(".yml.gz") || name.ends_with(".yml"))
        })
        .collect();
    found.sort();
    found
}

pub(super) fn files() -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut found = catalogues(LISTS, "_dep11_Components-");
    found.extend(FOLDERS.iter().flat_map(|folder| catalogues(folder, "")));
    found.retain(|path| fs::canonicalize(path).is_ok_and(|real| seen.insert(real)));
    found
}

fn within(folder: PathBuf) -> impl Iterator<Item = PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path())
}

pub(super) fn sources() -> Vec<PathBuf> {
    let origins = ICONS.iter().flat_map(|root| within(root.into()));
    let mut icons: Vec<PathBuf> = origins.flat_map(within).collect();
    icons.sort();
    files().into_iter().chain(icons).collect()
}

impl From {
    fn icon(&self, icon: &mut Icon, icons: &mut Icons) -> String {
        if self.origin.is_empty() {
            return String::new();
        }
        let roots: Vec<PathBuf> = ICONS
            .iter()
            .map(|root| Path::new(root).join(&self.origin))
            .collect();
        icon.cached.sort_by_key(|cached| u64::MAX - cached.width);
        for cached in &icon.cached {
            let mut size = format!("{}x{}", cached.width, cached.height);
            if cached.scale > 1 {
                size = format!("{size}@{}", cached.scale);
            }
            let found = icons.find(&roots, &[size], &cached.name);
            if !found.is_empty() {
                return found;
            }
        }
        let sizes = SIZES.map(str::to_string);
        icon.cached
            .iter()
            .map(|cached| icons.find(&roots, &sizes, &cached.name))
            .find(|found| !found.is_empty())
            .unwrap_or_default()
    }

    fn shot(&self, picture: &Picture) -> Shot {
        let url = match picture.url.contains("://") || self.media.is_empty() {
            true => picture.url.clone(),
            false => format!("{}/{}", self.media, picture.url.trim_start_matches('/')),
        };
        Shot {
            url,
            width: picture.width,
        }
    }

    fn shots(&self, screenshots: &mut [Screenshot]) -> Vec<String> {
        screenshots.sort_by_key(|screenshot| !screenshot.default);
        let each: Vec<Vec<Shot>> = screenshots
            .iter()
            .map(|screenshot| match screenshot.thumbnails.as_slice() {
                [] if screenshot.source_image.url.is_empty() => Vec::new(),
                [] => vec![self.shot(&screenshot.source_image)],
                some => some.iter().map(|picture| self.shot(picture)).collect(),
            })
            .collect();
        best(&each)
    }

    fn app(&self, mut part: Part, icons: &mut Icons) -> Option<Described> {
        if !desktop(&part.r#type) || part.id.is_empty() || part.package.is_empty() {
            return None;
        }
        let name = match part.name.plain.is_empty() {
            true => part.package.clone(),
            false => part.name.plain,
        };
        Some(Described {
            id: part.id.trim_end_matches(".desktop").to_string(),
            name,
            summary: part.summary.plain,
            about: plain(&part.description.plain),
            icon: self.icon(&mut part.icon, icons),
            stock: part.icon.stock,
            shots: self.shots(&mut part.screenshots),
            license: part.project_license,
            homepage: web(&part.url.homepage).unwrap_or_default().to_string(),
            group: group(&part.categories),
            package: part.package,
            verified: false,
        })
    }
}

fn wanted(text: &str) -> bool {
    text.lines().any(|line| {
        line.starts_with("File:")
            || line
                .strip_prefix("Type:")
                .is_some_and(|kind| desktop(kind.trim().trim_matches(['\'', '"'])))
    })
}

fn each_part(mut reader: impl BufRead, mut each: impl FnMut(Part)) {
    let mut text = String::new();
    let mut finish = |text: &mut String| {
        if wanted(text) {
            match serde_yaml::from_str(text) {
                Ok(part) => each(part),
                Err(error) => log::warn(format_args!("A DEP-11 part is left out: {error}")),
            }
        }
        text.clear();
    };
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.by_ref().take(LONGEST).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let read = String::from_utf8_lossy(&line);
        let bare = read.trim_end();
        match bare == "---" || bare.starts_with("--- ") || bare == "..." {
            true => finish(&mut text),
            false => text.push_str(&read),
        }
    }
    finish(&mut text);
}

pub(super) fn read() -> Vec<Described> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut icons = Icons::default();
    for path in files() {
        let reader = match opened(&path) {
            Ok(reader) => reader,
            Err(error) => {
                log::warn(format_args!("{} is left out: {error}", path.display()));
                continue;
            }
        };
        let mut from = From::default();
        each_part(reader, |part| {
            if part.file == "DEP-11" {
                from.media = part.media_base_url.trim_end_matches('/').to_string();
                from.origin = part.origin;
                return;
            }
            if let Some(app) = from.app(part, &mut icons) {
                if seen.insert((app.package.clone(), app.id.clone())) {
                    found.push(app);
                }
            }
        });
    }
    found
}
