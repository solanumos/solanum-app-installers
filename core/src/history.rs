use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use solanum_common::paths;
use solanum_common::status::Status;

use crate::job::{Job, Piece};

const MOST: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Did {
    pub change: String,
    pub name: String,
    pub outcome: String,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Past {
    pub when: u64,
    pub did: Vec<Did>,
}

fn file() -> PathBuf {
    paths::state().join("software/jobs.json")
}

impl Did {
    fn of(piece: &Piece) -> Did {
        let failed = piece
            .steps
            .iter()
            .rev()
            .find(|step| step.status == Status::Fail);
        let outcome = match piece.status {
            Status::Pass => "done",
            Status::Fail => "failed",
            _ => "not-run",
        };
        Did {
            change: piece.change.to_string(),
            name: piece.name.clone(),
            outcome: outcome.to_string(),
            why: failed.map(|step| step.text.clone()).unwrap_or_default(),
        }
    }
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
            did: job.pieces.iter().map(Did::of).collect(),
        },
    );
    all.truncate(MOST);
    let path = file();
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    solanum_common::fs::write(&path, &serde_json::to_vec(&all)?)
}
