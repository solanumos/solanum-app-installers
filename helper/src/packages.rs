use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use software_core::follow::Trouble;
use software_core::plan::{Plan, Wish};
use software_core::preview::refusal;
use software_core::releases::SHARED;
use software_core::sizes::listed;
use software_core::vendors::on;
use solanum_common::apt::Run;
use solanum_common::events::{self, Ending, Event, Kind};
use solanum_common::log;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::vendors;
use crate::work::{Work, agreed, quiet, say};

pub const STATE: &str = "/var/lib/solanum/software";
const REFRESHED: &str = "refreshed";
const FRESH: Duration = Duration::from_secs(60 * 60);
const FORMAT: &str = "${Package}\t${db:Status-Status}\t${Version}\n";
const STATES: &str =
    "${db:Status-Eflag} ${db:Status-Want} ${db:Status-Status} ${binary:Package}=${Version}\n";
const HALF: u64 = 50;
const PARTLY: &str = "W: Some index files failed to download";
const BROKE: &str = "Sub-process /usr/bin/dpkg returned an error";
const WHOLE: [&str; 3] = ["installed", "config-files", "not-installed"];

pub type Versions = HashMap<String, String>;

fn known() -> String {
    let asked = Limit::secs(60)
        .most(64 << 20)
        .english()
        .capture("dpkg-query", &["-W", "-f", FORMAT]);
    asked.map(|output| output.text()).unwrap_or_default()
}

fn half() -> Vec<String> {
    let known = known();
    let fields = known.lines().filter_map(|line| line.split_once('\t'));
    let states = fields.map(|(name, rest)| (name, rest.split('\t').next().unwrap_or("")));
    let half = states.filter(|(_, state)| !WHOLE.contains(state));
    half.map(|(name, _)| name.to_string()).collect()
}

pub fn damaged() -> Vec<String> {
    let asked = Limit::secs(60)
        .most(64 << 20)
        .english()
        .capture("dpkg-query", &["-W", "-f", STATES]);
    let known = asked.map(|output| output.text()).unwrap_or_default();
    let names = known.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let (flag, wanted, state) = (words.next()?, words.next()?, words.next()?);
        let broken = flag == "reinstreq" || state == "half-installed";
        words
            .next()
            .filter(|_| broken && matches!(wanted, "install" | "hold"))
    });
    names
        .map(|name| name.trim_end_matches('=').to_string())
        .collect()
}

fn broke(ending: &Ending) -> Option<String> {
    let dpkg = ending.errors.lines().any(|line| line.contains(BROKE));
    let half = if dpkg { half() } else { Vec::new() };
    let left = "Setting up %s failed halfway. Try again, or remove what's half set up";
    (!half.is_empty()).then(|| t(left, &[&listed(&half)]))
}

pub fn installed() -> Versions {
    known()
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let (name, state, version) = (fields.next()?, fields.next()?, fields.next()?);
            (state == "installed").then(|| (name.to_string(), version.to_string()))
        })
        .collect()
}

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

fn unfetched(line: &str) -> Option<String> {
    let (_, line) = line.split_once("Failed to fetch ")?;
    let (from, reason) = line.split_once("  ")?;
    let file = from.rsplit('/').next().unwrap_or(from);
    Some(t("%s couldn't be downloaded: %s", &[&file, &reason.trim()]))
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
        || work.stopped(),
    );
    match done {
        Ok(()) => Ok(()),
        Err(ending) if ending.stopped => Err(Trouble::Stopped),
        Err(ending) => {
            let unfetched = ending.errors.lines().find_map(unfetched);
            if unfetched.is_some() {
                stale();
            }
            let why = broke(&ending).or(unfetched).or(why);
            Err(Trouble::Failed(why.unwrap_or_else(|| ending.to_string())))
        }
    }
}

fn stamp() -> PathBuf {
    Path::new(STATE).join(REFRESHED)
}

pub fn fresh() -> bool {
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
    let mut rejected = vendors::rejected(&said);
    let settled = !rejected.is_empty() && vendors::settle();
    let added = work.added();
    rejected.retain(|name| added.contains(name) && on(name));
    if !rejected.is_empty() {
        for name in &rejected {
            vendors::forget(name);
            let out = "apt rejects the repository of %s, so it's taken out again";
            work.lose(name, out);
        }
        let out = "apt rejects these repositories, so they're taken out: %s";
        say(Kind::Warn, &t(out, &[&listed(&rejected)]));
    }
    if settled || !rejected.is_empty() {
        said.clear();
        done = apt(work, Run::new().update(), &mut said);
    }
    match done {
        Ok(()) if said.iter().any(|line| line.starts_with(PARTLY)) => {}
        Ok(()) => keep(REFRESHED, ""),
        Err(Trouble::Stopped) => return Err(Trouble::Stopped),
        Err(Trouble::Failed(why)) => {
            let old = "The list of packages isn't refreshed, so this uses the one from before: %s";
            say(Kind::Warn, &t(old, &[&why]));
        }
    }
    Ok(())
}

fn checked(work: &Work, run: &Run) -> Result<(), Trouble> {
    let plan = run.simulate().map_err(|error| error.to_string())?;
    if !plan.refused.is_empty() {
        return Err(Trouble::Failed(refusal(&plan.refused)));
    }
    let more = work.unasked(plan.remove);
    if more.is_empty() {
        return Ok(());
    }
    if !agreed(&t("Go ahead? This also removes %s", &[&listed(&more)])) {
        return Err(Trouble::Stopped);
    }
    work.agree(more);
    Ok(())
}

fn changed(work: &Work, run: Run, there: impl Fn(&Versions) -> bool) -> Result<(), Trouble> {
    checked(work, &run)?;
    match apt(work, run, &mut Vec::new()) {
        Err(Trouble::Failed(why)) if there(&installed()) => {
            let half = half();
            let other = "This change is done, but something else isn't: %s";
            let still = "This change is done, but %s is still half set up";
            let warning = match half.is_empty() {
                true => t(other, &[&why]),
                false => t(still, &[&listed(&half)]),
            };
            say(Kind::Warn, &warning);
        }
        done => done?,
    }
    work.begin();
    Ok(())
}

pub fn install(work: &Work, names: &[String]) -> Result<(), Trouble> {
    let asked: Vec<&str> = names.iter().map(String::as_str).collect();
    let there = |has: &Versions| names.iter().all(|name| has.contains_key(name));
    changed(work, Run::new().install(&asked), there)
}

pub fn install_file(work: &Work, file: &Path, package: &str) -> Result<(), Trouble> {
    let before = installed().get(package).cloned();
    let there = |has: &Versions| {
        has.get(package)
            .is_some_and(|now| before.as_ref() != Some(now))
    };
    changed(
        work,
        Run::new().install(&[&file.display().to_string()]),
        there,
    )
}

pub fn remove(work: &Work, names: &[String]) -> Result<bool, Trouble> {
    let mut plan = Plan::make(&Wish {
        remove: vec![names.to_vec()],
        ..Wish::default()
    })?;
    if !plan.kept.is_empty() {
        return Err(Trouble::Failed(refusal(&plan.kept)));
    }
    if plan.removes.is_empty() {
        return Ok(false);
    }
    work.agree(plan.removes.clone());
    let unasked = work.unasked(plan.freed.clone());
    plan.freed.retain(|name| !unasked.contains(name));
    let gone = plan.gone();
    let gone = gone.iter().map(String::as_str);
    let gone: Vec<&str> = gone.filter(|name| !name.contains(':')).collect();
    let there = |has: &Versions| !plan.removes.iter().any(|name| has.contains_key(name));
    changed(work, Run::new().remove(&gone), there)?;
    if !plan.stays.is_empty() {
        let stays = "%s stays, since something else needs it";
        say(Kind::Note, &t(stays, &[&listed(&plan.stays)]));
        let mut args = vec!["auto", "--"];
        args.extend(plan.stays.iter().map(String::as_str));
        quiet(60, "apt-mark", &args);
    }
    Ok(true)
}
