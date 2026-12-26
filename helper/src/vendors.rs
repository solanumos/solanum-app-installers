use std::fs;
use std::path::Path;

use software_core::catalogue::{self, Source};
use software_core::follow::Trouble;
use software_core::kits::{EXTRAS, TOOLS};
use software_core::vendors::{Vendor, key_file, on, source_file};
use solanum_common::events::Kind;
use solanum_common::log;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::packages::{Versions, stale};
use crate::work::say;

const SOURCES: &str = "/etc/apt/sources.list.d";

fn printed() -> (bool, String) {
    let asked = Limit::secs(60)
        .most(16 << 20)
        .english()
        .capture("apt-get", &["update", "--print-uris"]);
    match asked {
        Ok(output) => (
            output.ok(),
            format!("{}\n{}", output.text(), output.errors()),
        ),
        Err(_) => (false, String::new()),
    }
}

fn mentions(line: &str, address: &str) -> bool {
    line.split_whitespace().any(|word| {
        let word = word.trim_matches(['\'', '"']).trim_end_matches('/');
        word.strip_prefix(address)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

fn ours() -> Vec<(String, String)> {
    let entries = fs::read_dir(SOURCES).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let name = file.strip_prefix("solanum-")?.strip_suffix(".sources")?;
            let text = fs::read_to_string(entry.path()).ok()?;
            let address = text.lines().find_map(|line| line.strip_prefix("URIs:"))?;
            let address = address.split_whitespace().next()?.trim_end_matches('/');
            Some((name.to_string(), address.to_string()))
        })
        .collect()
}

pub fn rejected(lines: &[String]) -> Vec<String> {
    let failed = |line: &&String| line.starts_with("E:") || line.starts_with("Error:");
    let lines: Vec<&String> = lines.iter().filter(failed).collect();
    ours()
        .into_iter()
        .filter(|(_, address)| lines.iter().any(|line| mentions(line, address)))
        .map(|(name, _)| name)
        .collect()
}

pub fn unreached(names: &[String]) -> Vec<String> {
    let args = [
        "indextargets",
        "--format",
        "$(REPO_URI)",
        "Created-By: Packages",
    ];
    let asked = Limit::secs(60).most(16 << 20).english();
    let Ok(output) = asked.capture("apt-get", &args) else {
        return Vec::new();
    };
    let text = output.text();
    let read = |address: &str| {
        text.lines()
            .any(|line| line.trim_end_matches('/') == address)
    };
    ours()
        .into_iter()
        .filter(|(name, address)| names.contains(name) && output.ok() && !read(address))
        .map(|(name, _)| name)
        .collect()
}

pub fn forget(name: &str) {
    for path in [source_file(name), key_file(name)] {
        if let Err(error) = fs::remove_file(&path) {
            log::info(format_args!("{} is gone already: {error}", path.display()));
        }
    }
    stale();
}

pub fn add(name: &str) -> Result<bool, Trouble> {
    if on(name) {
        return Ok(false);
    }
    let vendor = Vendor::find(name)?;
    let (_, uris) = printed();
    if uris.lines().any(|line| mentions(line, &vendor.address)) {
        let own =
            "The repository of %s is in an apt source of your own already, so that one is used";
        say(Kind::Note, &t(own, &[&name]));
        return Ok(false);
    }
    say(Kind::Busy, &t("Adding the repository of %s", &[&name]));
    let write = |path: &Path, data: &[u8]| {
        let folder = path.parent().unwrap_or(Path::new("/"));
        fs::create_dir_all(folder)
            .and_then(|()| solanum_common::fs::install(path, data, 0o644))
            .map_err(|error| t("%s can't be written: %s", &[&path.display(), &error]))
    };
    write(&key_file(name), &vendor.key)?;
    if let Err(why) = write(&source_file(name), vendor.source.as_bytes()) {
        forget(name);
        return Err(Trouble::Failed(why));
    }
    stale();
    Ok(true)
}

pub fn settle() -> bool {
    let (fine, said) = printed();
    if fine {
        return false;
    }
    let lines: Vec<String> = said.lines().map(str::to_string).collect();
    let twice = rejected(&lines);
    for name in &twice {
        forget(name);
        let brought = "%s brought its repository along, so the one added here is taken out";
        say(Kind::Note, &t(brought, &[name]));
    }
    !twice.is_empty()
}

fn used(name: &str, has: &Versions) -> bool {
    let apps = catalogue::apps().into_iter();
    let apps = apps.filter(|app| app.source == Source::Vendor(name.to_string()));
    let kits = TOOLS.iter().chain(&EXTRAS);
    let kits = kits.filter(|kit| kit.vendors.contains(&name));
    let packages = kits.flat_map(|kit| kit.packages.iter().chain(kit.support));
    apps.flat_map(|app| app.packages)
        .chain(packages.map(|package| package.to_string()))
        .any(|package| has.contains_key(&package))
}

pub fn tidy(names: &[String], has: &Versions) {
    for name in names {
        if source_file(name).exists() && !used(name, has) {
            forget(name);
            let gone = "Nothing from the repository of %s is installed, so it's taken out";
            say(Kind::Note, &t(gone, &[name]));
        }
    }
}
