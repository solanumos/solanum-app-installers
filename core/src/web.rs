use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Serialize;
use sha2::{Digest, Sha256};
use solanum_common::words::t;
use solanum_common::{log, paths};

use crate::releases::download;

const PREFIX: &str = "webapp-";
const SUFFIX: &str = ".desktop";
const ADDRESS: &str = "X-Solanum-Address=";
const GENERIC: &str = "applications-internet";
const BROWSERS: [&str; 5] = [
    "helium",
    "chromium",
    "brave-browser",
    "google-chrome",
    "microsoft-edge",
];
const DISPLAYS: [&str; 2] = ["WAYLAND_DISPLAY", "DISPLAY"];
const PICTURES: [&[u8]; 8] = [
    b"\x00\x00\x01\x00",
    b"\x89PNG",
    b"GIF8",
    b"\xff\xd8\xff",
    b"RIFF",
    b"BM",
    b"<svg",
    b"<?xml",
];
const BIGGEST: u64 = 1 << 20;
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Site {
    pub slug: String,
    pub name: String,
    pub address: String,
    pub icon: String,
}

fn data() -> PathBuf {
    let asked = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    asked
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| paths::home().join(".local/share"))
}

pub fn slug(name: &str) -> String {
    let dashed: String = name
        .to_lowercase()
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() {
                letter
            } else {
                '-'
            }
        })
        .collect();
    let parts: Vec<&str> = dashed.split('-').filter(|part| !part.is_empty()).collect();
    match parts.is_empty() {
        true => format!("{:x}", Sha256::digest(name.as_bytes()))[..12].to_string(),
        false => parts.join("-"),
    }
}

fn entry(slug: &str) -> PathBuf {
    data()
        .join("applications")
        .join(format!("{PREFIX}{slug}{SUFFIX}"))
}

fn icon_file(slug: &str) -> PathBuf {
    data().join("icons/webapps").join(format!("{slug}.ico"))
}

fn named(name: &str) -> bool {
    let letters = |letter: char| letter.is_alphanumeric();
    name.starts_with(letters)
        && name.chars().count() <= 80
        && name
            .chars()
            .all(|letter| letters(letter) || " ._+-".contains(letter))
}

fn host(address: &str) -> Option<&str> {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let odd = |letter: char| {
        letter.is_whitespace() || letter.is_control() || "\"'`$\\<>%".contains(letter)
    };
    (!host.is_empty() && !address.replace('%', "").contains(odd)).then_some(host)
}

fn check(name: &str, address: &str) -> Result<(), String> {
    if !named(name) {
        return Err(t(
            "A name starts with a letter or a digit, and holds letters, digits, spaces and . _ + -",
            &[],
        ));
    }
    match host(address) {
        Some(_) => Ok(()),
        None => Err(t(
            "%s isn't a web address: it starts with https:// and has no spaces or quotes",
            &[&address],
        )),
    }
}

pub fn desktop() -> bool {
    let set = |name: &&str| std::env::var_os(name).is_some();
    DISPLAYS.iter().any(set)
}

pub fn browser() -> Option<&'static str> {
    let folders = std::env::var_os("PATH").unwrap_or_default();
    BROWSERS
        .into_iter()
        .find(|name| std::env::split_paths(&folders).any(|folder| folder.join(name).is_file()))
}

fn field(text: &str, key: &str) -> String {
    let found = text.lines().find_map(|line| line.strip_prefix(key));
    found.unwrap_or_default().to_string()
}

fn read(slug: &str) -> Option<Site> {
    let text = solanum_common::fs::read_text(&entry(slug), BIGGEST).ok()?;
    let site = Site {
        slug: slug.to_string(),
        name: field(&text, "Name="),
        address: field(&text, ADDRESS),
        icon: field(&text, "Icon="),
    };
    (!site.name.is_empty() && host(&site.address).is_some()).then_some(site)
}

pub fn has(name: &str) -> bool {
    read(&slug(name)).is_some()
}

pub fn sites() -> Vec<Site> {
    let mut sites: Vec<Site> = fs::read_dir(data().join("applications"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter_map(|file| read(file.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?))
        .collect();
    sites.sort_by_key(|site| site.name.to_lowercase());
    sites
}

pub(crate) fn picture(path: &Path, most: u64) -> bool {
    let fits = fs::metadata(path).is_ok_and(|info| info.is_file() && info.len() <= most);
    fits && fs::read(path).is_ok_and(|data| PICTURES.iter().any(|start| data.starts_with(start)))
}

fn favicon(slug: &str, address: &str) -> io::Result<Option<PathBuf>> {
    let Some(host) = host(address) else {
        return Ok(None);
    };
    let file = icon_file(slug);
    let part = file.with_extension("part");
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let scheme = address.split(':').next().unwrap_or("https");
    let url = format!("{scheme}://{host}/favicon.ico");
    let fetched = download(&url, &part, None, PATIENCE, &|| false, &mut |_| {});
    if let Err(why) = fetched {
        log::info(format_args!("{url} has no icon: {why}"));
    } else if picture(&part, BIGGEST) {
        fs::rename(&part, &file)?;
    }
    let _ = fs::remove_file(&part);
    Ok(picture(&file, BIGGEST).then_some(file))
}

fn icon(slug: &str, address: &str, given: Option<&str>) -> Result<String, String> {
    let Some(given) = given.map(str::trim).filter(|given| !given.is_empty()) else {
        let found = favicon(slug, address).unwrap_or_default();
        return Ok(found.map_or(GENERIC.to_string(), |path| path.display().to_string()));
    };
    if given.chars().any(char::is_control) {
        return Err(t("%s isn't a picture or an icon's name", &[&given]));
    }
    let path = match given.strip_prefix("~/") {
        Some(rest) => paths::home().join(rest),
        None => PathBuf::from(given),
    };
    match path.is_file() {
        true => std::path::absolute(&path)
            .map(|path| path.display().to_string())
            .map_err(|error| t("%s can't be used: %s", &[&given, &error])),
        false => Ok(given.to_string()),
    }
}

pub fn add(name: &str, address: &str, given: Option<&str>) -> Result<Site, String> {
    let (name, address) = (name.trim(), address.trim());
    check(name, address)?;
    let slug = slug(name);
    if let Some(other) = read(&slug).filter(|other| other.name != name) {
        return Err(t(
            "That clashes with your web app %s. Pick another name",
            &[&other.name],
        ));
    }
    if browser().is_none() {
        return Err(t(
            "A web app needs a browser built on Chromium. Install Helium or Chromium first",
            &[],
        ));
    }
    let icon = icon(&slug, address, given)?;
    let comment = t("%s in its own window", &[&address]);
    let text = format!(
        "[Desktop Entry]\nType=Application\nName={name}\nComment={comment}\nExec=solanum-software web open {slug}\nIcon={icon}\nCategories=Network;\nStartupNotify=true\nStartupWMClass={PREFIX}{slug}\nTerminal=false\n{ADDRESS}{address}\n"
    );
    let file = entry(&slug);
    let failed = |error: io::Error| t("%s can't be saved: %s", &[&name, &error]);
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    solanum_common::fs::write(&file, text.as_bytes()).map_err(failed)?;
    read(&slug).ok_or_else(|| t("%s can't be read back", &[&file.display()]))
}

pub fn remove(name: &str) -> Result<Site, String> {
    let slug = slug(name);
    let site = read(&slug).filter(|site| site.name == name || site.slug == name);
    let site = site.ok_or_else(|| t("You have no web app named %s", &[&name]))?;
    fs::remove_file(entry(&slug))
        .map_err(|error| t("%s can't be removed: %s", &[&name, &error]))?;
    let _ = fs::remove_file(icon_file(&slug));
    Ok(site)
}

pub fn open(slug: &str) -> Result<(), String> {
    let plain = slug == self::slug(slug);
    let site = plain.then(|| read(slug)).flatten();
    let site = site.ok_or_else(|| t("You have no web app named %s", &[&slug]))?;
    let browser = browser().ok_or_else(|| {
        t(
            "A web app needs a browser built on Chromium. Install Helium or Chromium first",
            &[],
        )
    })?;
    let error = Command::new(browser)
        .arg(format!("--app={}", site.address))
        .arg(format!("--class={PREFIX}{slug}"))
        .exec();
    Err(t("%s didn't start: %s", &[&browser, &error]))
}
