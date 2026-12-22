use std::env;
use std::path::PathBuf;

use solanum_common::paths;

const FLATPAK: &str = "/var/lib/flatpak/exports/share";
const USUAL: &str = "/usr/local/share:/usr/share";

fn folders() -> Vec<PathBuf> {
    let home = paths::home().join(".local/share");
    let system = env::var_os("XDG_DATA_DIRS")
        .filter(|folders| !folders.is_empty())
        .unwrap_or_else(|| USUAL.into());
    let own = [home.join("flatpak/exports/share"), PathBuf::from(FLATPAK)];
    std::iter::once(home)
        .chain(own)
        .chain(env::split_paths(&system))
        .map(|folder| folder.join("applications"))
        .collect()
}

pub fn of(installed: bool, names: &[&str]) -> String {
    if !installed {
        return String::new();
    }
    let folders = folders();
    names
        .iter()
        .map(|name| name.trim_end_matches(".desktop"))
        .filter(|name| !name.is_empty() && !name.contains('/'))
        .flat_map(|name| {
            let file = format!("{name}.desktop");
            folders.iter().map(move |folder| folder.join(&file))
        })
        .find(|file| file.is_file())
        .map(|file| file.to_string_lossy().into_owned())
        .unwrap_or_default()
}
