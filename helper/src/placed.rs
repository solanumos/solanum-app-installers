use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use software_core::follow::Trouble;
use software_core::kits::{KIND, Kit, NVIM, NVIM_AT, TOOLBOX};
use software_core::releases::Release;
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::packages::{STATE, keep};
use crate::pinned;
use crate::work::{Work, say};

const APPLICATIONS: &str = "/usr/local/share/applications";
const TOOLBOX_LINK: &str = "/usr/local/bin/jetbrains-toolbox";
const TOOLBOX_PROGRAM: &str = "bin/jetbrains-toolbox";
const TOOLBOX_ENTRY: &str = "[Desktop Entry]
Type=Application
Name=JetBrains Toolbox
Comment=Install and update JetBrains IDEs
Exec=/opt/jetbrains-toolbox/bin/jetbrains-toolbox %u
Icon=/opt/jetbrains-toolbox/bin/toolbox.svg
Categories=Development;
MimeType=x-scheme-handler/jetbrains;
StartupWMClass=jetbrains-toolbox
Terminal=false
";
const UNPACKING: Duration = Duration::from_secs(10 * 60);

fn record(name: &str) -> PathBuf {
    Path::new("placed").join(name)
}

fn placed(name: &str) -> Option<String> {
    let text = fs::read_to_string(Path::new(STATE).join(record(name))).ok()?;
    Some(text.trim().to_string())
}

fn note(release: &Release) {
    let name = record(&release.name);
    keep(&name.to_string_lossy(), &format!("{}\n", release.version));
}

fn begun(release: &Release) {
    keep(&record(&release.name).to_string_lossy(), "\n");
}

fn unwritten(path: &Path) -> impl Fn(io::Error) -> Trouble {
    move |error| Trouble::Failed(t("%s can't be written: %s", &[&path.display(), &error]))
}

pub fn clear(path: &Path) -> io::Result<()> {
    let done = match fs::symlink_metadata(path) {
        Ok(info) if info.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match done {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn only(folder: &Path) -> io::Result<PathBuf> {
    let mut found = fs::read_dir(folder)?;
    match (found.next(), found.next()) {
        (Some(Ok(entry)), None) if entry.file_type()?.is_dir() => Ok(entry.path()),
        _ => Err(io::Error::other(t("it doesn't hold one folder", &[]))),
    }
}

fn unpacked(work: &Work, release: &Release, target: &Path) -> Result<(), Trouble> {
    let file = work.part(0, 2, || pinned::fetched(work, release))?;
    say(Kind::Busy, &t("Unpacking %s", &[&release.name]));
    work.begin();
    let mut part = target.as_os_str().to_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    clear(&part)
        .and_then(|()| fs::create_dir_all(&part))
        .map_err(unwritten(&part))?;
    let mut tar = Command::new("tar");
    tar.args(["--extract", "--gzip", "--no-same-owner", "--file"])
        .arg(&file)
        .arg("--directory")
        .arg(&part);
    let failed = t("%s can't be unpacked", &[&release.name]);
    let done = work.run(&mut tar, UNPACKING, &failed).and_then(|()| {
        begun(release);
        only(&part)
            .and_then(|folder| clear(target).and_then(|()| fs::rename(folder, target)))
            .map_err(unwritten(target))
    });
    let _ = clear(&part);
    release.forget();
    done
}

fn linked(program: &Path, link: &str) -> Result<(), Trouble> {
    let link = Path::new(link);
    let folder = link.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(folder)
        .and_then(|()| solanum_common::fs::link(program, link))
        .map_err(unwritten(link))
}

fn entry(name: &str) -> PathBuf {
    Path::new(APPLICATIONS).join(format!("{name}.desktop"))
}

fn listed(name: &str, text: &[u8]) -> Result<(), Trouble> {
    let path = entry(name);
    fs::create_dir_all(APPLICATIONS)
        .and_then(|()| solanum_common::fs::install(&path, text, 0o644))
        .map_err(unwritten(&path))
}

fn neovim_folder() -> Option<PathBuf> {
    let target = fs::read_link(NVIM).ok()?;
    let folder = target.to_str()?.strip_suffix("/bin/nvim")?;
    let version = folder.strip_prefix(NVIM_AT)?;
    let ours = !version.is_empty() && !version.contains('/');
    ours.then(|| PathBuf::from(folder))
}

pub fn taken(kit: &Kit) -> Option<String> {
    let path = match kit.id {
        "neovim" if fs::symlink_metadata(NVIM).is_ok() && neovim_folder().is_none() => NVIM,
        "toolbox" if Path::new(TOOLBOX).exists() && placed("toolbox").is_none() => TOOLBOX,
        _ => return None,
    };
    let own = "%s is one of your own, so it stays as it is. Move it away, then try again";
    Some(t(own, &[&path]))
}

pub fn kind(work: &Work) -> Result<(), Trouble> {
    let (path, release) = (Path::new(KIND), pinned::release("kind")?);
    let before = placed("kind");
    if path.exists() && before.is_none() {
        let own = "%s is a file of your own, so it stays as it is";
        say(Kind::Note, &t(own, &[&KIND]));
        return Ok(());
    }
    if path.exists() && before.is_some_and(|version| version == release.version) {
        return Ok(());
    }
    let file = pinned::fetched(work, &release)?;
    work.begin();
    begun(&release);
    fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))
        .and_then(|()| fs::read(&file))
        .and_then(|data| solanum_common::fs::install(path, &data, 0o755))
        .map_err(unwritten(path))?;
    note(&release);
    release.forget();
    Ok(())
}

pub fn neovim(work: &Work) -> Result<(), Trouble> {
    let release = pinned::release("neovim")?;
    let version = release.version.trim_start_matches('v');
    let folder = PathBuf::from(format!("{NVIM_AT}{version}"));
    let before = neovim_folder();
    let program = folder.join("bin/nvim");
    if !program.is_file() {
        unpacked(work, &release, &folder)?;
    }
    linked(&program, NVIM)?;
    if let Ok(text) = fs::read(folder.join("share/applications/nvim.desktop")) {
        listed("nvim", &text)?;
    }
    if let Some(old) = before.filter(|old| *old != folder) {
        clear(&old).map_err(unwritten(&old))?;
    }
    Ok(())
}

pub fn toolbox(work: &Work) -> Result<(), Trouble> {
    let release = pinned::release("toolbox")?;
    let program = Path::new(TOOLBOX).join(TOOLBOX_PROGRAM);
    let current = placed("toolbox").is_some_and(|version| version == release.version);
    if !current || !program.is_file() {
        unpacked(work, &release, Path::new(TOOLBOX))?;
        note(&release);
    }
    linked(&program, TOOLBOX_LINK)?;
    listed("jetbrains-toolbox", TOOLBOX_ENTRY.as_bytes())
}

pub fn remove(kit: &Kit) -> Result<bool, Trouble> {
    let mut gone: Vec<PathBuf> = match kit.id {
        "kubernetes" if placed("kind").is_some() => vec![KIND.into()],
        "neovim" => neovim_folder()
            .map(|folder| vec![NVIM.into(), folder, entry("nvim")])
            .unwrap_or_default(),
        "toolbox" if placed("toolbox").is_some() => {
            let link = PathBuf::from(TOOLBOX_LINK);
            vec![link, TOOLBOX.into(), entry("jetbrains-toolbox")]
        }
        _ => Vec::new(),
    };
    let any = !gone.is_empty();
    let name = if kit.id == "kubernetes" {
        "kind"
    } else {
        kit.id
    };
    gone.push(Path::new(STATE).join(record(name)));
    for path in gone {
        clear(&path).map_err(|error| t("%s can't be removed: %s", &[&path.display(), &error]))?;
    }
    Ok(any)
}
