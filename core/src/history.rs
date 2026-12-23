use std::ffi::CStr;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use solanum_common::paths;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::change::Change;
use crate::days::{clock, day, now};
use crate::items::Entry;
use crate::job::{Job, Named, Piece};

const MOST: usize = 50;
const FORMAT: &CStr = c"%Y-%m-%d %H:%M";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Done,
    Failed,
    Running,
    Waiting,
    NotRun,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Did {
    pub change: String,
    pub name: String,
    pub outcome: Outcome,
    pub why: String,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(skip)]
    pub when: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Past {
    pub when: u64,
    pub did: Vec<Did>,
}

fn file() -> PathBuf {
    paths::state().join("software/jobs.json")
}

impl Outcome {
    pub fn status(self) -> Status {
        match self {
            Outcome::Done => Status::Pass,
            Outcome::Failed => Status::Fail,
            Outcome::Running => Status::Running,
            Outcome::Waiting | Outcome::NotRun => Status::NotRun,
        }
    }

    pub fn told(self) -> String {
        let told = match self {
            Outcome::Done => "Passed",
            Outcome::Failed => "Failed",
            Outcome::Running => "Running",
            Outcome::Waiting => "Waiting",
            Outcome::NotRun => "Not run",
        };
        t(told, &[])
    }
}

impl Did {
    pub(crate) fn waits(named: &Named) -> Did {
        Did {
            change: named.change.to_string(),
            name: named.name.clone(),
            outcome: Outcome::Waiting,
            why: String::new(),
            notes: Vec::new(),
            when: 0,
        }
    }

    pub(crate) fn of(piece: &Piece, over: bool) -> Did {
        Did {
            change: piece.change.to_string(),
            name: piece.name.clone(),
            outcome: match piece.status {
                Status::Pass => Outcome::Done,
                Status::Fail => Outcome::Failed,
                Status::Running => Outcome::Running,
                _ if over => Outcome::NotRun,
                _ => Outcome::Waiting,
            },
            why: piece.why().unwrap_or_default().to_string(),
            notes: piece.notes.clone(),
            when: 0,
        }
    }

    pub(crate) fn same(&self, other: &Did) -> bool {
        let undated = self.when == 0 || other.when == 0;
        self.change == other.change && (undated || self.when == other.when)
    }

    pub fn label(&self) -> String {
        match Change::parse(&self.change) {
            Some(change) => change.act.label(&self.name),
            None => self.name.clone(),
        }
    }

    pub fn failed(&self) -> bool {
        self.outcome == Outcome::Failed
    }

    pub fn clock(&self) -> String {
        match self.when {
            0 => String::new(),
            when => clock(when),
        }
    }

    pub fn went(&self) -> Vec<&str> {
        let why = std::iter::once(self.why.as_str());
        let lines = why.chain(self.notes.iter().map(String::as_str));
        lines.filter(|line| !line.is_empty()).collect()
    }

    pub fn again(&self) -> Option<String> {
        let change = Change::parse(&self.change).filter(|_| self.failed());
        change.map(|change| t("Try again with: %s", &[&change.command()]))
    }
}

impl Past {
    fn told(&self, did: &Did) -> Did {
        let mut told = Did {
            when: self.when,
            ..did.clone()
        };
        if did.outcome == Outcome::NotRun && did.why.is_empty() {
            let why = match self.did.iter().any(Did::failed) {
                true => "A change before it failed, so it didn't run",
                false => "It was stopped before it ran",
            };
            told.why = t(why, &[]);
        }
        told
    }

    pub fn all(&self) -> impl Iterator<Item = Did> {
        self.did.iter().map(|did| self.told(did))
    }

    pub fn stamp(&self) -> String {
        let when = self.when as libc::time_t;
        let mut at: libc::tm = unsafe { std::mem::zeroed() };
        let mut text = [0 as libc::c_char; 32];
        let written = unsafe {
            libc::localtime_r(&when, &mut at);
            libc::strftime(text.as_mut_ptr(), text.len(), FORMAT.as_ptr(), &at)
        };
        match written {
            0 => String::new(),
            _ => unsafe { CStr::from_ptr(text.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
        }
    }
}

pub fn entries(job: Option<&Job>, waiting: &[Named], past: &[Past]) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut part = |heading: &str, did: Vec<Did>| {
        if !did.is_empty() {
            entries.push(Entry::heading(heading));
            entries.extend(did.into_iter().map(Entry::Did));
        }
    };
    if let Some(job) = job.filter(|job| !job.over() && job.pieces.len() > 1) {
        let now = job.pieces.iter().map(|piece| Did::of(piece, false));
        part(&t("Now", &[]), now.collect());
    }
    part(&t("Next", &[]), waiting.iter().map(Did::waits).collect());
    let mut last = String::new();
    for past in past {
        let day = day(past.when);
        if day != last && !past.did.is_empty() {
            entries.push(Entry::heading(&day));
            last = day;
        }
        entries.extend(past.all().map(Entry::Did));
    }
    if entries.is_empty() {
        let none = "Nothing has run yet. What you install and remove shows here, newest first";
        if job.is_none_or(Job::over) {
            entries.push(Entry::note(&t(none, &[])));
        }
    }
    entries
}

pub fn read() -> Vec<Past> {
    let data = fs::read(file()).unwrap_or_default();
    serde_json::from_slice(&data).unwrap_or_default()
}

fn ended(job: &Job) -> Vec<Did> {
    let (status, summary) = job.summary();
    let failed = job.pieces.iter().any(|piece| piece.status == Status::Fail);
    let refused = status == Status::Fail && !failed;
    let mut all: Vec<Did> = job
        .pieces
        .iter()
        .map(|piece| Did::of(piece, true))
        .collect();
    for (at, (did, piece)) in all.iter_mut().zip(&job.pieces).enumerate() {
        let begun = job.at == Some(at) && !piece.steps.is_empty();
        let why = match did.outcome {
            Outcome::Failed => job.problem(),
            Outcome::NotRun if refused => Some(summary.clone()),
            Outcome::NotRun if begun => Some(t("It was stopped before it was done", &[])),
            _ => None,
        };
        if let Some(why) = why.filter(|_| did.why.is_empty()) {
            did.why = why;
        }
    }
    all
}

pub fn add(job: &Job) -> io::Result<()> {
    if job.pieces.is_empty() {
        return Ok(());
    }
    let mut all = read();
    all.insert(
        0,
        Past {
            when: now(),
            did: ended(job),
        },
    );
    all.truncate(MOST);
    let path = file();
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    solanum_common::fs::write(&path, &serde_json::to_vec(&all)?)
}
