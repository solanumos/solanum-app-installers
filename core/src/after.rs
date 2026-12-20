use solanum_common::status::Status;
use solanum_common::{log, run};

use crate::change::Act;
use crate::job::Job;
use crate::{history, now};

const THEME: &str = "solanum-theme";

pub fn over(job: &Job) {
    now::clear();
    if let Err(error) = history::add(job) {
        log::warn(format_args!("The job isn't remembered: {error}"));
    }
    let new = job
        .pieces
        .iter()
        .any(|piece| piece.status == Status::Pass && piece.change.act == Act::Install);
    if new {
        let _ = run::detach(THEME, &["follow"]);
    }
}
