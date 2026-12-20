use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use sha2::{Digest, Sha256};
use solanum_common::words::t;
use solanum_common::{log, paths};

use crate::catalogue::lines;
use crate::follow::{Trouble, follow};

const APT_HELPER: &str = "/usr/lib/apt/apt-helper";
pub const SHARED: &str = "/var/cache/solanum/software";
const LIMIT: Duration = Duration::from_secs(2 * 60 * 60);
const APT_USER: &str = "_apt:";
const MISMATCH: &str = "Hash Sum mismatch";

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

pub fn root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

fn folder() -> PathBuf {
    match root() {
        true => PathBuf::from(SHARED),
        false => paths::cache().join("software"),
    }
}

fn apt_user() -> Option<u32> {
    let accounts = fs::read_to_string("/etc/passwd").ok()?;
    let line = accounts.lines().find(|line| line.starts_with(APT_USER))?;
    line.split(':').nth(2)?.parse().ok()
}

fn partial(folder: &Path) -> io::Result<PathBuf> {
    let partial = folder.join("partial");
    fs::create_dir_all(folder)?;
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&partial)?;
    if root() {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o755))?;
        chown(&partial, apt_user(), None)?;
    }
    Ok(partial)
}

fn opened(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    match file.metadata()?.is_file() {
        true => Ok(file),
        false => Err(io::Error::other("it isn't a plain file")),
    }
}

fn hashed(mut from: File, mut into: impl Write) -> io::Result<String> {
    let mut sum = Sha256::new();
    let mut chunk = vec![0u8; 1 << 20];
    loop {
        let count = from.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        sum.update(&chunk[..count]);
        into.write_all(&chunk[..count])?;
    }
    into.flush()?;
    Ok(format!("{:x}", sum.finalize()))
}

fn copied(from: &Path, into: &Path) -> io::Result<String> {
    let _ = fs::remove_file(into);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(into)?;
    hashed(opened(from)?, file)
}

fn percent(line: &str) -> Option<u64> {
    let mut fields = line.strip_prefix("dlstatus:")?.split(':');
    let percent: f64 = fields.nth(1)?.parse().ok()?;
    Some(percent.clamp(0.0, 100.0) as u64)
}

pub fn download(
    url: &str,
    target: &Path,
    sha256: Option<&str>,
    limit: Duration,
    stopped: &dyn Fn() -> bool,
    each: &mut dyn FnMut(u64),
) -> Result<(), Trouble> {
    let failed = t("The download failed", &[]);
    if !web(url) {
        let odd = t("%s isn't a web address", &[&url]);
        return Err(Trouble::Failed(format!("{failed}: {odd}")));
    }
    let mut command = Command::new(APT_HELPER);
    command
        .args(["-qq", "-o", "APT::Status-Fd=1", "-o", "Acquire::Retries=3"])
        .args(["download-file", url])
        .arg(target)
        .args(sha256.map(|sum| format!("SHA256:{sum}")))
        .env("LC_ALL", "C.UTF-8")
        .env("LANGUAGE", "");
    let ended = follow(&mut command, limit, stopped, &mut |line| {
        percent(line).into_iter().for_each(&mut *each)
    })
    .map_err(|error| format!("{failed}: {error}"))?;
    let mut left = target.as_os_str().to_os_string();
    left.push(".FAILED");
    let _ = fs::remove_file(left);
    ended.or(&failed)
}

impl Release {
    fn file_name(&self) -> String {
        let last = self.url.rsplit('/').next().unwrap_or_default();
        format!("{}-{}-{last}", self.name, self.version)
    }

    fn wrong(&self) -> Trouble {
        let wrong = "The download of %s isn't the one pinned here, so it wasn't used";
        Trouble::Failed(t(wrong, &[&self.name]))
    }

    pub fn fetch(
        &self,
        stopped: &dyn Fn() -> bool,
        each: &mut dyn FnMut(u64),
    ) -> Result<PathBuf, Trouble> {
        let failed = |error: io::Error| t("%s can't be kept: %s", &[&self.name, &error]);
        let folder = folder();
        let target = folder.join(self.file_name());
        let kept = opened(&target).and_then(|file| hashed(file, io::sink()));
        if kept.is_ok_and(|sum| sum == self.sha256) {
            return Ok(target);
        }
        let part = partial(&folder).map_err(failed)?.join(self.file_name());
        let sum = Some(self.sha256.as_str());
        download(&self.url, &part, sum, LIMIT, stopped, each).map_err(|trouble| {
            let wrong = trouble.to_string().contains(MISMATCH);
            if wrong { self.wrong() } else { trouble }
        })?;
        let sum = copied(&part, &target).map_err(failed)?;
        let _ = fs::remove_file(&part);
        if sum != self.sha256 {
            let _ = fs::remove_file(&target);
            return Err(self.wrong());
        }
        Ok(target)
    }

    pub fn forget(&self) {
        let _ = fs::remove_file(folder().join(self.file_name()));
    }
}
