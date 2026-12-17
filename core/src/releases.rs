use solanum_common::log;

use crate::catalogue::lines;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub name: String,
    pub version: String,
    pub url: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pinned {
    pub name: String,
    pub url: String,
    pub commit: String,
}

fn web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn version(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_alphanumeric())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".+~-".contains(&byte))
}

pub fn release(name: &str) -> Option<Release> {
    let found = lines("releases")
        .into_iter()
        .find(|fields| fields.first().is_some_and(|first| first == name))?;
    match found.as_slice() {
        [name, at, url, sha256] if version(at) && web(url) && hex(sha256, 64) => Some(Release {
            name: name.clone(),
            version: at.clone(),
            url: url.clone(),
            sha256: sha256.clone(),
        }),
        _ => {
            log::warn(format_args!(
                "The release of {name} is left out: its line is odd"
            ));
            None
        }
    }
}

pub fn pinned(name: &str) -> Option<Pinned> {
    let found = lines("sources")
        .into_iter()
        .find(|fields| fields.first().is_some_and(|first| first == name))?;
    match found.as_slice() {
        [name, url, commit] if web(url) && hex(commit, 40) => Some(Pinned {
            name: name.clone(),
            url: url.clone(),
            commit: commit.clone(),
        }),
        _ => {
            log::warn(format_args!(
                "The source of {name} is left out: its line is odd"
            ));
            None
        }
    }
}
