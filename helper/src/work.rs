use std::cell::{Cell, RefCell};
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use software_core::follow::{Trouble, follow};
use software_core::stop;
use solanum_common::apt::Run;
use solanum_common::events::{self, Answer, Ending, Event, Kind};
use solanum_common::lock::{self, Busy, Held};
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::person::Person;

pub type Done = Result<(), Box<dyn Error>>;

const WHOLE: u64 = 100;
const WENT_BACK: &str = "/run/solanum/restore-point";
const WAITING: Duration = Duration::from_secs(10 * 60);
const PAUSE: Duration = Duration::from_secs(2);

pub struct Work {
    pub person: Option<Person>,
    changes: u64,
    at: Cell<u64>,
    share: Cell<(u64, u64)>,
    begun: Cell<bool>,
    changed: Cell<bool>,
    ran: Cell<bool>,
    agreed: RefCell<Vec<String>>,
    added: RefCell<Vec<String>>,
    lost: RefCell<Vec<(String, &'static str)>>,
}

pub fn say(kind: Kind, text: &str) {
    events::send(&Event::new(kind, text));
}

pub fn ending(code: i32) -> Ending {
    Ending {
        code: Some(code),
        stopped: code == stop::CODE,
        ..Ending::default()
    }
}

pub fn attempt(act: impl FnOnce() -> Result<(), Trouble>) -> Done {
    stop::listen();
    match act() {
        Ok(()) => Ok(()),
        Err(Trouble::Stopped) => {
            say(Kind::Skip, &t("Stopped, nothing changed", &[]));
            Err(ending(stop::CODE).into())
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

pub fn agreed(question: &str) -> bool {
    let (back, ahead) = (t("Go back", &[]), t("Go ahead", &[]));
    let event = Event::new(Kind::Choose, question).with(&[&back, &ahead]);
    matches!(events::ask(&event), Answer::Given(answer) if answer == ahead)
}

impl Work {
    pub fn new(person: Option<Person>, changes: usize) -> Work {
        Work {
            person,
            changes: changes.max(1) as u64,
            at: Cell::new(0),
            share: Cell::new((0, WHOLE)),
            begun: Cell::new(false),
            changed: Cell::new(false),
            ran: Cell::new(false),
            agreed: RefCell::default(),
            added: RefCell::default(),
            lost: RefCell::default(),
        }
    }

    pub fn change(&self, at: usize) {
        self.at.set(at as u64);
        self.share.set((0, WHOLE));
        self.changed.set(false);
        self.step();
    }

    pub fn step(&self) {
        self.begun.set(false);
    }

    pub fn begin(&self) {
        self.begun.set(true);
        self.changed.set(true);
    }

    pub fn changed(&self) -> bool {
        self.changed.get()
    }

    pub fn settle(&self) {
        self.ran.set(true);
    }

    pub fn ran(&self) -> bool {
        self.ran.get()
    }

    pub fn stopped(&self) -> bool {
        stop::stopped() && !self.begun.get()
    }

    pub fn agree(&self, names: Vec<String>) {
        let bare = |name: String| name.split(':').next().unwrap_or_default().to_string();
        self.agreed.borrow_mut().extend(names.into_iter().map(bare));
    }

    pub fn unasked(&self, names: Vec<String>) -> Vec<String> {
        let agreed = self.agreed.borrow();
        let new = |name: &String| !agreed.contains(name);
        names.into_iter().filter(new).collect()
    }

    pub fn add(&self, vendor: &str) {
        self.added.borrow_mut().push(vendor.to_string());
    }

    pub fn added(&self) -> Vec<String> {
        self.added.borrow().clone()
    }

    pub fn lose(&self, vendor: &str, why: &'static str) {
        self.lost.borrow_mut().push((vendor.to_string(), why));
    }

    pub fn lost(&self, vendors: &[String]) -> Option<&'static str> {
        let lost = self.lost.borrow();
        let found = lost.iter().find(|(name, _)| vendors.contains(name));
        found.map(|(_, why)| *why)
    }

    pub fn part<T>(&self, at: usize, of: usize, act: impl FnOnce() -> T) -> T {
        let whole = self.share.get();
        let (from, span) = (whole.0, whole.1 - whole.0);
        let (at, of) = (at as u64, of.max(1) as u64);
        self.share
            .set((from + span * at / of, from + span * (at + 1) / of));
        let done = act();
        self.share.set(whole);
        done
    }

    pub fn ahead<T>(&self, act: impl FnOnce() -> T) -> T {
        let whole = self.share.replace((0, 0));
        let done = act();
        self.share.set(whole);
        done
    }

    pub fn progress(&self, text: &str, percent: u64) {
        let (from, to) = self.share.get();
        let done = self.at.get() * WHOLE + from + (to - from) * percent.min(WHOLE) / WHOLE;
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
        let ended = follow(command, limit, &|| self.stopped(), each)
            .map_err(|error| Trouble::Failed(format!("{failed}: {error}")))?;
        ended.or(failed)
    }

    pub fn run(&self, command: &mut Command, limit: Duration, failed: &str) -> Result<(), Trouble> {
        self.watch(command, limit, failed, &mut |line| say(Kind::Log, line))
    }
}
