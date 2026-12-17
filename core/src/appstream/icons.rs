use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Icons {
    folders: HashMap<PathBuf, HashSet<String>>,
}

fn names(folder: &Path) -> HashSet<String> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

impl Icons {
    pub(super) fn find(&mut self, roots: &[PathBuf], sizes: &[String], name: &str) -> String {
        let Some(name) = Path::new(name.trim()).file_name().and_then(|n| n.to_str()) else {
            return String::new();
        };
        for size in sizes {
            for root in roots {
                let folder = root.join(size);
                let there = self
                    .folders
                    .entry(folder.clone())
                    .or_insert_with(|| names(&folder));
                if there.contains(name) {
                    return folder.join(name).to_string_lossy().into_owned();
                }
            }
        }
        String::new()
    }
}
