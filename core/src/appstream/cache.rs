use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use solanum_common::{log, paths};

use super::Described;

const VERSION: &str = "1";

#[derive(Deserialize, Serialize)]
struct Kept {
    key: String,
    apps: Vec<Described>,
}

fn fingerprint(sources: &[PathBuf]) -> String {
    let mut key = VERSION.to_string();
    for path in sources {
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        if let Ok(info) = fs::metadata(&real) {
            let (size, at, more) = (info.len(), info.mtime(), info.mtime_nsec());
            key.push_str(&format!("|{}:{size}:{at}.{more}", real.display()));
        }
    }
    key
}

fn read(path: &Path) -> Option<Kept> {
    let data = fs::read(path).ok()?;
    serde_json::from_slice(&data).ok()
}

fn write(path: &Path, kept: &Kept) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    solanum_common::fs::install(path, &serde_json::to_vec(kept)?, 0o600)
}

fn kept(name: &str, sources: &[PathBuf], fresh: impl Fn() -> Vec<Described>) -> Vec<Described> {
    if sources.is_empty() {
        return Vec::new();
    }
    let path = paths::cache().join("software").join(name);
    let key = fingerprint(sources);
    if let Some(kept) = read(&path).filter(|kept| kept.key == key) {
        return kept.apps;
    }
    let kept = Kept { key, apps: fresh() };
    if let Err(error) = write(&path, &kept) {
        log::warn(format_args!("{} isn't kept: {error}", path.display()));
    }
    kept.apps
}

pub fn debian() -> Vec<Described> {
    kept("debian.json", &super::dep11::sources(), super::dep11::read)
}

pub fn flathub() -> Vec<Described> {
    let source: Vec<PathBuf> = super::flathub::file().into_iter().collect();
    kept("flathub.json", &source, super::flathub::read)
}
