use std::ffi::CStr;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use solanum_common::paths;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::change::Change;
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
}

impl Did {
    pub(crate) fn waits(named: &Named) -> Did {
        Did {
            change: named.change.to_string(),
            name: named.name.clone(),
            outcome: Outcome::Waiting,
            why: String::new(),
            notes: Vec::new(),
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
        }
    }

    pub fn label(&self) -> String {
        match Change::parse(&self.change) {
            Some(change) => change.act.label(&self.name),
            None => self.name.clone(),
        }
    }

    pub fn went(&self) -> String {
        let why = std::iter::once(self.why.as_str());
        let lines = why.chain(self.notes.iter().map(String::as_str));
        let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
        lines.join("\n")
    }

    pub fn again(&self) -> Option<String> {
        let change = Change::parse(&self.change).filter(|_| self.outcome == Outcome::Failed);
        change.map(|change| change.command())
    }
}

impl Past {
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
    for past in past {
        part(&past.stamp(), past.did.clone());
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

pub fn add(job: &Job) -> io::Result<()> {
    if job.pieces.is_empty() {
        return Ok(());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let mut all = read();
    all.insert(
        0,
        Past {
            when: now.map_or(0, |since| since.as_secs()),
            did: job
                .pieces
                .iter()
                .map(|piece| Did::of(piece, true))
                .collect(),
        },
    );
    all.truncate(MOST);
    let path = file();
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    solanum_common::fs::write(&path, &serde_json::to_vec(&all)?)
}
