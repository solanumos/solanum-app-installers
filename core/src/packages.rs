use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rust_apt::cache::{Cache, PackageSort};
use rust_apt::package::{Package as Found, Version};
use rust_apt::util::Exception;
use solanum_common::words::t;

const HELD: u8 = 2;
const WHOLE: [u8; 3] = [6, 7, 8];

static READING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    pub summary: String,
    pub origin: String,
    pub version: String,
    pub installed: bool,
    pub half: bool,
    pub held: bool,
    pub needed: bool,
    pub size: u64,
    pub download: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Packages {
    pub all: Vec<Package>,
    at: HashMap<String, usize>,
}

pub(crate) struct Opened {
    pub(crate) cache: Cache,
    _reading: MutexGuard<'static, ()>,
}

pub(crate) fn open() -> Result<Opened, String> {
    let reading = READING.lock().unwrap_or_else(PoisonError::into_inner);
    let cache = Cache::new::<&str>(&[])
        .map_err(|error| t("apt's list of packages can't be read: %s", &[&said(&error)]))?;
    Ok(Opened {
        cache,
        _reading: reading,
    })
}

pub(crate) fn said(error: &Exception) -> String {
    let text = format!(";{}", error.what().replace(['\n', '\t'], " "));
    let first = text.split(";E:").nth(1).unwrap_or(&text);
    first.trim_matches(';').trim().to_string()
}

fn origin(version: &Version) -> String {
    let mut files = version.version_files().into_iter().flatten();
    let origin = files.find_map(|file| {
        let origin = file.pkg_file().origin().ok()?.to_string();
        (!origin.is_empty()).then_some(origin)
    });
    origin.unwrap_or_default()
}

fn place(version: &Version) -> u64 {
    version
        .description_files()
        .and_then(|mut files| files.next())
        .map_or(u64::MAX, |file| file.index())
}

pub(crate) fn kept(package: &Found) -> bool {
    package.name().starts_with("solanum") || package.is_essential()
}

fn only_holders(package: &Found) -> Vec<String> {
    let Some(version) = package.installed() else {
        return Vec::new();
    };
    let mut only = Vec::new();
    for dependency in version.dependencies().into_iter().flatten() {
        let mut holders: Vec<String> = dependency
            .base_deps
            .iter()
            .flat_map(|base| base.all_targets())
            .filter(|target| target.is_installed())
            .map(|target| target.parent_pkg().name().to_string())
            .collect();
        holders.sort();
        holders.dedup();
        if holders.len() == 1 {
            only.append(&mut holders);
        }
    }
    only
}

impl Opened {
    fn packages(&self) -> Result<Vec<Package>, String> {
        let native = self.native();
        let sort = PackageSort::default();
        let found = self
            .cache
            .packages(&sort)
            .map_err(|error| t("apt's packages can't be listed: %s", &[&said(&error)]))?;
        let found: Vec<_> = found.filter(|package| package.arch() == native).collect();
        let needed = self.needed()?;
        let mut listed: Vec<(u64, Package)> = Vec::new();
        let mut versions = Vec::with_capacity(found.len());
        for package in &found {
            if let Some(version) = package.installed().or_else(|| package.candidate()) {
                versions.push((place(&version), package, version));
            }
        }
        versions.sort_by_key(|(place, ..)| *place);
        for (place, package, version) in versions {
            let listing = Package {
                name: package.name().to_string(),
                summary: version.summary().unwrap_or_default(),
                origin: origin(&version),
                version: version.version().to_string(),
                installed: package.is_installed(),
                half: package.is_installed() && !WHOLE.contains(&package.current_state()),
                held: package.is_installed() && package.selected_state() == HELD,
                needed: needed.contains(package.name()),
                size: version.installed_size(),
                download: version.size(),
            };
            listed.push((place, listing));
        }
        let mut all: Vec<Package> = listed.into_iter().map(|(_, package)| package).collect();
        all.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(all)
    }

    pub(crate) fn needed(&self) -> Result<HashSet<String>, String> {
        let mut needed: HashSet<String> = self
            .cache
            .packages(&PackageSort::default().installed())
            .map_err(|error| t("apt's packages can't be listed: %s", &[&said(&error)]))?
            .filter(kept)
            .map(|package| package.name().to_string())
            .collect();
        let mut waiting: Vec<String> = needed.iter().cloned().collect();
        while let Some(name) = waiting.pop() {
            for holder in self.cache.get(&name).iter().flat_map(only_holders) {
                if needed.insert(holder.clone()) {
                    waiting.push(holder);
                }
            }
        }
        Ok(needed)
    }

    pub(crate) fn native(&self) -> String {
        let config = rust_apt::config::Config::new();
        config
            .get_architectures()
            .into_iter()
            .next()
            .unwrap_or_default()
    }
}

pub(crate) fn older(one: &str, other: &str) -> bool {
    rust_apt::util::cmp_versions(one, other) == std::cmp::Ordering::Less
}

pub fn unoffered(names: &[String]) -> Result<Vec<String>, String> {
    let opened = open()?;
    let offered = |name: &String| {
        let found = opened.cache.get(name);
        found.is_some_and(|package| package.candidate().is_some())
    };
    Ok(names
        .iter()
        .filter(|name| !offered(name))
        .cloned()
        .collect())
}

impl Package {
    pub(crate) fn named(name: &str) -> Package {
        Package {
            name: name.to_string(),
            ..Package::default()
        }
    }
}

impl Packages {
    pub fn read() -> Result<Packages, String> {
        let all = open()?.packages()?;
        let at = all
            .iter()
            .enumerate()
            .map(|(at, package)| (package.name.clone(), at))
            .collect();
        Ok(Packages { all, at })
    }

    pub fn get(&self, name: &str) -> Option<&Package> {
        self.at.get(name).and_then(|at| self.all.get(*at))
    }

    pub fn listed(&self) -> bool {
        self.all.iter().any(|package| !package.installed)
    }

    pub fn installed(&self, name: &str) -> bool {
        self.get(name).is_some_and(|package| package.installed)
    }
}
