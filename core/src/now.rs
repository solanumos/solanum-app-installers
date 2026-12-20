use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use solanum_common::paths;

use crate::history::Did;
use crate::job::{Job, Named};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Now {
    pub pid: u32,
    pub did: Vec<Did>,
    pub waiting: Vec<Did>,
}

fn file() -> PathBuf {
    paths::runtime().join("software/queue.json")
}

pub fn read() -> Option<Now> {
    let data = fs::read(file()).ok()?;
    let now: Now = serde_json::from_slice(&data).ok()?;
    let alive = Path::new("/proc").join(now.pid.to_string()).exists();
    alive.then_some(now)
}

pub fn keep(job: &Job, waiting: &[Named]) -> io::Result<()> {
    let now = Now {
        pid: std::process::id(),
        did: job
            .pieces
            .iter()
            .map(|piece| Did::of(piece, false))
            .collect(),
        waiting: waiting.iter().map(Did::waits).collect(),
    };
    let path = file();
    if let Some(folder) = path.parent() {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    solanum_common::fs::install(&path, &serde_json::to_vec(&now)?, 0o600)
}

pub fn clear() {
    if read().is_some_and(|now| now.pid == std::process::id()) {
        let _ = fs::remove_file(file());
    }
}
