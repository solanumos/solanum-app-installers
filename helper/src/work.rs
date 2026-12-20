use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use software_core::follow::{Trouble, follow};
use software_core::stop;
use solanum_common::apt::Run;
use solanum_common::events::{self, Ending, Event, Kind};
use solanum_common::lock::{self, Busy, Held};
use solanum_common::run::Limit;
use solanum_common::words::t;

pub type Done = Result<(), Box<dyn Error>>;

pub const STOPPED: i32 = 130;
const WHOLE: u64 = 100;
const WENT_BACK: &str = "/run/solanum/restore-point";
const WAITING: Duration = Duration::from_secs(10 * 60);
const PAUSE: Duration = Duration::from_secs(2);

pub struct Work {
    changes: u64,
}

pub fn say(kind: Kind, text: &str) {
    events::send(&Event::new(kind, text));
}

pub fn ending(code: i32) -> Ending {
    Ending {
        code: Some(code),
        stopped: code == STOPPED,
        ..Ending::default()
    }
}

pub fn attempt(act: impl FnOnce() -> Result<(), Trouble>) -> Done {
    stop::listen();
    match act() {
        Ok(()) => Ok(()),
        Err(Trouble::Stopped) => {
            say(Kind::Skip, &t("Stopped, nothing changed", &[]));
            Err(ending(STOPPED).into())
        }
        Err(trouble) => Err(trouble.into()),
    }
}

fn once_free<T>(
    mut attempt: impl FnMut() -> Result<Result<T, String>, Trouble>,
) -> Result<T, Trouble> {
    let started = Instant::now();
    let mut said = false;
    loop {
        let holder = match attempt()? {
            Ok(free) if said => {
                say(Kind::Done, "");
                return Ok(free);
            }
            Ok(free) => return Ok(free),
            Err(holder) => holder,
        };
        if !said {
            said = true;
            say(Kind::Busy, &t("Waiting for %s to finish", &[&holder]));
        }
        if started.elapsed() >= WAITING {
            let long = "%s went on for 10 minutes, so nothing changed: try again once it ends";
            return Err(Trouble::Failed(t(long, &[&holder])));
        }
        if stop::stopped() {
            return Err(Trouble::Stopped);
        }
        thread::sleep(PAUSE);
    }
}

fn went_back() -> bool {
    let mounts = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let old = |line: &str| {
        let fields: Vec<&str> = line.split_whitespace().collect();
        matches!(fields.as_slice(), [_, _, _, root, "/", ..] if root.starts_with("/@-"))
    };
    Path::new(WENT_BACK).exists() || mounts.lines().any(old)
}

pub fn hold() -> Result<Held, Trouble> {
    if went_back() {
        let first = "You went back to a restore point, so nothing changed. Restart first";
        return Err(Trouble::Failed(t(first, &[])));
    }
    once_free(|| match lock::changing("solanum-software") {
        Ok(held) => Ok(Ok(held)),
        Err(Busy::Held(holder)) => Ok(Err(holder.to_string())),
        Err(busy) => Err(Trouble::Failed(busy.to_string())),
    })
}

pub fn apt_free() -> Result<(), Trouble> {
    once_free(|| {
        let holder = Run::new().holder();
        Ok(holder.map_or(Ok(()), |holder| Err(holder.to_string())))
    })
}

pub fn quiet(seconds: u64, program: &str, args: &[&str]) -> bool {
    let output = Limit::secs(seconds).english().capture(program, args);
    output.is_ok_and(|output| output.ok())
}

impl Work {
    pub fn new(changes: usize) -> Work {
        Work {
            changes: changes.max(1) as u64,
        }
    }

    pub fn progress(&self, text: &str, percent: u64) {
        let done = percent.min(WHOLE);
        events::send(&Event::progress(text, done, self.changes * WHOLE));
    }

    pub fn watch(
        &self,
        command: &mut Command,
        limit: Duration,
        failed: &str,
        each: &mut dyn FnMut(&str),
    ) -> Result<(), Trouble> {
        command.env("LC_ALL", "C.UTF-8").env("LANGUAGE", "");
        let ended = follow(command, limit, &stop::stopped, each)
            .map_err(|error| Trouble::Failed(format!("{failed}: {error}")))?;
        ended.or(failed)
    }
}
