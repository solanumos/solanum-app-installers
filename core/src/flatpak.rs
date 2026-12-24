use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use solanum_common::log;
use solanum_common::run::Limit;

pub const PROGRAM: &str = "/usr/bin/flatpak";
pub const FLATHUB: &str = "flathub";
pub const FLATHUB_URL: &str = "https://dl.flathub.org/repo/flathub.flatpakrepo";
const CONFIG: &str = "/var/lib/flatpak/repo/config";
const APPS: &str = "/var/lib/flatpak/app";
const COLUMNS: &str = "--columns=application,name,size,origin";
const DOING: [&str; 3] = ["Installing", "Updating", "Uninstalling"];
const ENDS: [char; 2] = ['…', '.'];
const UNITS: [(&str, f64); 10] = [
    ("byte", 1.0),
    ("bytes", 1.0),
    ("B", 1.0),
    ("kB", 1e3),
    ("MB", 1e6),
    ("GB", 1e9),
    ("TB", 1e12),
    ("KiB", 1024.0),
    ("MiB", 1024.0 * 1024.0),
    ("GiB", 1024.0 * 1024.0 * 1024.0),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flatpak {
    pub name: String,
    pub origin: String,
    pub size: u64,
}

pub fn there() -> bool {
    Path::new(PROGRAM).exists()
}

pub fn remotes() -> Vec<String> {
    let config = fs::read_to_string(CONFIG).unwrap_or_default();
    config
        .lines()
        .filter_map(|line| line.trim().strip_prefix("[remote \"")?.strip_suffix("\"]"))
        .map(str::to_string)
        .collect()
}

pub fn flathub_added() -> bool {
    remotes().iter().any(|remote| remote == FLATHUB)
}

pub fn has(id: &str) -> bool {
    Path::new(APPS).join(id).join("current/active").exists()
}

pub fn size(text: &str) -> u64 {
    let words: Vec<&str> = text.split_whitespace().collect();
    let [number, unit] = words.as_slice() else {
        return 0;
    };
    let number = number.replace(',', ".").parse::<f64>().ok();
    let unit = UNITS.iter().find(|(name, _)| name == unit);
    match (number, unit) {
        (Some(number), Some((_, unit))) if number >= 0.0 => (number * unit) as u64,
        _ => 0,
    }
}

fn listed(line: &str) -> Option<(String, Flatpak)> {
    let fields: Vec<&str> = line.split('\t').map(str::trim).collect();
    let [id, name, size, origin, ..] = fields.as_slice() else {
        return None;
    };
    let flatpak = Flatpak {
        name: if name.is_empty() { id } else { name }.to_string(),
        origin: origin.to_string(),
        size: self::size(size),
    };
    (id.contains('.') && !id.contains(' ')).then(|| (id.to_string(), flatpak))
}

pub fn installed() -> BTreeMap<String, Flatpak> {
    if !there() || !Path::new(APPS).is_dir() {
        return BTreeMap::new();
    }
    let args = ["list", "--system", "--app", COLUMNS];
    match Limit::secs(60).english().capture(PROGRAM, &args) {
        Ok(output) if output.ok() => output.text().lines().filter_map(listed).collect(),
        Ok(output) => {
            let errors = output.errors();
            log::warn(format_args!("flatpak lists nothing: {}", errors.trim()));
            BTreeMap::new()
        }
        Err(error) => {
            log::warn(format_args!("flatpak lists nothing: {error}"));
            BTreeMap::new()
        }
    }
}

fn digits(text: &str) -> Option<u64> {
    text.parse().ok()
}

fn counted(word: &str) -> Option<(u64, u64)> {
    let (at, of) = word.trim_end_matches(ENDS).split_once('/')?;
    Some((digits(at)?, digits(of)?))
}

pub fn percent(line: &str) -> Option<u64> {
    let mut words = line.split_whitespace().peekable();
    let doing = words.next()?.trim_end_matches(ENDS);
    if !DOING.contains(&doing) {
        return None;
    }
    let place = words.peek().and_then(|word| counted(word));
    let part = words.find_map(|word| digits(word.strip_suffix('%')?));
    let (at, of) = place.or(part.map(|_| (1, 1)))?;
    let sound = at > 0 && at <= of;
    sound.then(|| ((at - 1) * 100 + part.unwrap_or(0).min(100)) / of)
}
