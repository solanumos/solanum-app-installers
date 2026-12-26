use std::collections::VecDeque;

use solanum_common::events::{Ending, Event, Kind};
use solanum_common::privilege::{DISMISSED, NOT_ALLOWED};
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::change::Change;
use crate::stop;

const KEPT: usize = 2000;
const WHOLE: u64 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub change: Change,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub status: Status,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub change: Change,
    pub name: String,
    pub status: Status,
    pub steps: Vec<Step>,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Job {
    pub before: Vec<Step>,
    pub pieces: Vec<Piece>,
    pub at: Option<usize>,
    pub done: u64,
    pub total: u64,
    pub saying: String,
    pub log: VecDeque<String>,
    pub question: Option<Event>,
    pub started: bool,
    pub stopping: bool,
    pub failed: bool,
    pub ending: Option<Ending>,
    quiet: bool,
}

fn settle(steps: &mut [Step], status: Status) {
    let running = steps
        .iter_mut()
        .rev()
        .find(|step| step.status == Status::Running);
    if let Some(step) = running {
        step.status = status;
    }
}

fn refused(ending: &Ending, started: bool) -> bool {
    let asked = matches!(ending.code, Some(DISMISSED | NOT_ALLOWED));
    asked || (!started && ending.signal.is_some())
}

fn outcome(word: Option<&String>) -> Status {
    match word.map(String::as_str) {
        Some("PASS") => Status::Pass,
        Some("FAIL") => Status::Fail,
        _ => Status::NotRun,
    }
}

impl Named {
    pub fn label(&self) -> String {
        self.change.act.label(&self.name)
    }
}

impl Piece {
    pub fn label(&self) -> String {
        self.change.act.label(&self.name)
    }

    pub fn why(&self) -> Option<&str> {
        let mut steps = self.steps.iter().rev();
        let failed = steps.find(|step| step.status == Status::Fail);
        failed.map(|step| step.text.as_str())
    }

    pub fn again(&self) -> Option<String> {
        (self.status == Status::Fail).then(|| self.change.command())
    }
}

impl Job {
    pub fn new(changes: &[Named]) -> Job {
        let pieces = changes.iter().map(|named| Piece {
            change: named.change.clone(),
            name: named.name.clone(),
            status: Status::NotRun,
            steps: Vec::new(),
            notes: Vec::new(),
        });
        Job {
            pieces: pieces.collect(),
            total: changes.len() as u64 * WHOLE,
            ..Job::default()
        }
    }

    pub fn current(&self) -> Option<&Piece> {
        self.pieces.get(self.at?)
    }

    pub fn token(&self) -> Option<String> {
        self.current().map(|piece| piece.change.to_string())
    }

    pub fn command(&self) -> Option<String> {
        match self.pieces.as_slice() {
            [] => None,
            [only] => Some(only.change.command()),
            all => {
                let changes = all.iter().map(|piece| piece.change.to_string());
                let changes: Vec<String> = changes.collect();
                Some(format!("solanum-software queue {}", changes.join(" ")))
            }
        }
    }

    pub fn whole(&self) -> u64 {
        self.done.min(self.total) * WHOLE / self.total.max(1)
    }

    pub fn percent(&self) -> u64 {
        let before = self.at.unwrap_or(0) as u64 * WHOLE;
        self.done.saturating_sub(before).min(WHOLE)
    }

    pub fn over(&self) -> bool {
        self.ending.is_some()
    }

    pub fn ok(&self) -> bool {
        self.ending.as_ref().is_some_and(Ending::ok)
    }

    pub fn problem(&self) -> Option<String> {
        let ending = self.ending.as_ref().filter(|ending| !ending.ok())?;
        if refused(ending, self.started) {
            let none = "No password was given, so nothing changed";
            return Some(t(none, &[]));
        }
        if self.failed || ending.stopped || ending.code == Some(stop::CODE) {
            return None;
        }
        let said = ending.errors.lines().last();
        let said = said.filter(|_| ending.signal.is_none());
        Some(said.map_or_else(|| ending.to_string(), str::to_string))
    }

    pub fn why(&self) -> Option<&str> {
        let failed = |piece: &&Piece| piece.status == Status::Fail;
        let piece = self.pieces.iter().find(failed)?;
        piece.why().filter(|_| self.failed && self.over())
    }

    pub fn title(&self) -> String {
        match self.current() {
            Some(piece) => piece.change.act.doing(&piece.name),
            None => t("Getting ready", &[]),
        }
    }

    pub fn turn(&self) -> String {
        let at = self.at.unwrap_or(0) + 1;
        t("%d of %d", &[&at, &self.pieces.len()])
    }

    pub fn doing(&self) -> String {
        let steps = match self.current() {
            Some(piece) => &piece.steps,
            None => &self.before,
        };
        let mut steps = steps.iter().rev();
        let step = steps.find(|step| step.status == Status::Running);
        match step {
            _ if !self.saying.is_empty() => self.saying.clone(),
            Some(step) => step.text.clone(),
            None if self.started => t("Starting", &[]),
            None => t("Waiting for an administrator's password", &[]),
        }
    }

    pub fn told(&self, count: usize) -> Vec<String> {
        let mut lines = self.last(count);
        let doing = self.doing();
        let works = !self.over() && !self.pieces.is_empty();
        let logged = lines.last().is_some_and(|line| line.starts_with(&doing));
        if works && !logged && (self.quiet || lines.is_empty()) {
            lines.push(&doing);
            lines.drain(..lines.len().saturating_sub(count));
        }
        lines.into_iter().map(str::to_string).collect()
    }

    pub fn last(&self, count: usize) -> Vec<&str> {
        let skipped = self.log.len().saturating_sub(count);
        self.log.iter().skip(skipped).map(String::as_str).collect()
    }

    fn said(&self, status: Status) -> String {
        let mut steps = self.before.iter().rev();
        let found = steps.find(|step| step.status == status);
        found.map(|step| step.text.clone()).unwrap_or_default()
    }

    pub fn summary(&self) -> (Status, String) {
        if let Some(problem) = self.problem() {
            return (Status::Fail, problem);
        }
        let mut pieces = self.pieces.iter();
        if let Some(piece) = pieces.find(|piece| piece.status == Status::Fail) {
            let doing = piece.change.act.doing(&piece.name);
            return (Status::Fail, t("%s failed", &[&doing]));
        }
        if self.failed {
            return (Status::Fail, self.said(Status::Fail));
        }
        match (self.pieces.as_slice(), self.left().len()) {
            ([], _) => (Status::Pass, self.said(Status::Pass)),
            ([only], 0) => (Status::Pass, only.change.act.done(&only.name)),
            (all, 0) => {
                let done = t("All %d changes are done", &[&all.len()]);
                (Status::Pass, done)
            }
            (_, 1) => (Status::Warn, t("Stopped. 1 change didn't run", &[])),
            (_, left) => {
                let left = t("Stopped. %d changes didn't run", &[&left]);
                (Status::Warn, left)
            }
        }
    }

    pub fn left(&self) -> Vec<&Piece> {
        let left = |piece: &&Piece| piece.status == Status::NotRun;
        self.pieces.iter().filter(left).collect()
    }

    fn steps(&mut self) -> &mut Vec<Step> {
        match self.at.and_then(|at| self.pieces.get_mut(at)) {
            Some(piece) => &mut piece.steps,
            None => &mut self.before,
        }
    }

    fn step(&mut self, settled: Status, status: Status, text: &str) {
        let steps = self.steps();
        settle(steps, settled);
        if !text.is_empty() {
            steps.push(Step {
                status,
                text: text.to_string(),
            });
        }
    }

    fn place(&self, token: Option<&String>) -> Option<usize> {
        let change = Change::parse(token?)?;
        self.pieces.iter().position(|piece| piece.change == change)
    }

    fn keep(&mut self, text: &str) {
        self.log.extend(text.lines().map(str::to_string));
        let extra = self.log.len().saturating_sub(KEPT);
        self.log.drain(..extra);
        self.quiet = false;
    }

    fn note(&mut self, text: &str) {
        if let Some(piece) = self.at.and_then(|at| self.pieces.get_mut(at)) {
            piece.notes.push(text.to_string());
        }
        self.keep(text);
    }

    pub fn heard(&mut self, event: &Event) {
        let text = event.text.as_str();
        let first = !std::mem::replace(&mut self.started, true);
        if first && event.kind == Kind::Busy {
            return;
        }
        match event.kind {
            Kind::Rule => {
                self.saying.clear();
                if let Some(at) = self.place(event.items.last()) {
                    self.at = Some(at);
                    self.pieces[at].status = Status::Running;
                }
            }
            Kind::Busy => {
                self.saying.clear();
                self.quiet = true;
                self.step(Status::Pass, Status::Running, text);
            }
            Kind::Done => self.step(Status::Pass, Status::Pass, ""),
            Kind::Ok => self.step(Status::Pass, Status::Pass, text),
            Kind::Warn => self.step(Status::Warn, Status::Warn, text),
            Kind::Fail => {
                self.failed = true;
                self.step(Status::Fail, Status::Fail, text);
            }
            Kind::Skip => self.step(Status::NotRun, Status::NotRun, text),
            Kind::Progress => {
                (self.done, self.total) = (event.done, event.total);
                self.saying = text.to_string();
            }
            Kind::Result => {
                if let Some(at) = self.place(event.items.first()) {
                    self.pieces[at].status = outcome(event.items.last());
                }
            }
            Kind::Note => self.note(text),
            Kind::Log | Kind::Text => self.keep(text),
            Kind::Choose | Kind::Input | Kind::Password => self.question = Some(event.clone()),
        }
    }

    pub fn ended(&mut self, ending: Ending) {
        let status = if ending.ok() {
            Status::Pass
        } else {
            Status::Fail
        };
        self.step(status, status, "");
        for piece in &mut self.pieces {
            if piece.status == Status::Running {
                piece.status = status;
            }
        }
        let known = refused(&ending, self.started) || ending.code == Some(stop::CODE);
        if !self.failed && !ending.ok() && !ending.stopped && !known {
            self.keep(&ending.errors);
        }
        self.question = None;
        self.ending = Some(ending);
    }
}
