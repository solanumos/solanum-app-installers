use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use software_core::follow::Trouble;
use software_core::releases::SHARED;
use software_core::sizes::listed;
use software_core::stop;
use solanum_common::apt::Run;
use solanum_common::events::{self, Event, Kind};
use solanum_common::log;
use solanum_common::words::t;

use crate::vendors;
use crate::work::{Work, say};

pub const STATE: &str = "/var/lib/solanum/software";
const REFRESHED: &str = "refreshed";
const FRESH: Duration = Duration::from_secs(60 * 60);
const HALF: u64 = 50;
const PARTLY: &str = "W: Some index files failed to download";

fn percent(event: &Event, downloaded: &mut bool) -> u64 {
    let percent = event.done * 100 / event.total.max(1);
    if event.text == t("Downloading", &[]) {
        *downloaded = true;
        return percent * HALF / 100;
    }
    match *downloaded {
        true => HALF + percent * (100 - HALF) / 100,
        false => percent,
    }
}

fn apt(work: &Work, run: Run, said: &mut Vec<String>) -> Result<(), Trouble> {
    let (mut why, mut downloaded) = (None, false);
    let mut headings = HashSet::new();
    let folder = format!("{SHARED}/");
    let done = run.run(
        |mut event| match event.kind {
            Kind::Progress => work.progress(&event.text, percent(&event, &mut downloaded)),
            Kind::Fail => why = Some(event.text),
            Kind::Ok | Kind::Skip => {}
            Kind::Busy if !headings.insert(event.text.clone()) => {}
            _ => {
                if event.kind == Kind::Log {
                    said.push(event.text.clone());
                }
                event.text = event.text.replace(&folder, "");
                events::send(&event);
            }
        },
        stop::stopped,
    );
    match done {
        Ok(()) => Ok(()),
        Err(ending) if ending.stopped => Err(Trouble::Stopped),
        Err(ending) => Err(Trouble::Failed(why.unwrap_or_else(|| ending.to_string()))),
    }
}

fn stamp() -> PathBuf {
    Path::new(STATE).join(REFRESHED)
}

fn fresh() -> bool {
    let changed = fs::metadata(stamp()).and_then(|info| info.modified());
    changed.is_ok_and(|at| at.elapsed().is_ok_and(|age| age < FRESH))
}

pub fn stale() {
    let _ = fs::remove_file(stamp());
}

pub fn keep(name: &str, text: &str) {
    let path = Path::new(STATE).join(name);
    let folder = path.parent().unwrap_or(Path::new(STATE));
    let kept = fs::create_dir_all(folder)
        .and_then(|()| solanum_common::fs::install(&path, text.as_bytes(), 0o644));
    if let Err(error) = kept {
        log::warn(format_args!("{} isn't written: {error}", path.display()));
    }
}

pub fn refresh(work: &Work) -> Result<(), Trouble> {
    if fresh() {
        return Ok(());
    }
    let mut said = Vec::new();
    let mut done = apt(work, Run::new().update(), &mut said);
    let rejected = vendors::rejected(&said);
    if !rejected.is_empty() {
        for name in &rejected {
            vendors::forget(name);
        }
        let out = "apt rejects these repositories, so they're taken out: %s";
        say(Kind::Warn, &t(out, &[&listed(&rejected)]));
        said.clear();
        done = apt(work, Run::new().update(), &mut said);
    }
    match done {
        Ok(()) if said.iter().any(|line| line.starts_with(PARTLY)) => {
            let partly =
                "Some lists of packages can't be fetched, so this uses the ones from before";
            say(Kind::Warn, &t(partly, &[]));
        }
        Ok(()) => keep(REFRESHED, ""),
        Err(Trouble::Stopped) => return Err(Trouble::Stopped),
        Err(Trouble::Failed(why)) => {
            let old = "The list of packages isn't refreshed, so this uses the one from before: %s";
            say(Kind::Warn, &t(old, &[&why]));
        }
    }
    Ok(())
}
