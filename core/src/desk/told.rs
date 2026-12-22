use solanum_common::events::{Event, Kind};
use solanum_common::status::Status;
use solanum_common::words::t;

use super::{Desk, Shows};
use crate::history::{Did, Past};
use crate::items::Entry;
use crate::job::{Job, Named, Piece};
use crate::model::{Ask, Told};
use crate::pages::Page;
use crate::sizes::listed;

fn not_run(left: &[Named]) -> Shows {
    let names: Vec<String> = left.iter().map(Named::label).collect();
    Shows::Notice(Status::Warn, t("Not run: %s", &[&listed(&names)]))
}

fn newest(past: &[Past]) -> Option<Did> {
    let newest = past.first()?;
    let did = newest.did.first()?;
    Some(Did {
        when: newest.when,
        ..did.clone()
    })
}

impl Desk {
    fn on_newest(&self, on: Option<&Entry>) -> bool {
        matches!(on, Some(Entry::Did(did)) if newest(&self.past).as_ref() == Some(did))
    }

    pub fn told(&mut self, told: Told, on: Option<&Entry>) -> Vec<Shows> {
        match told {
            Told::Read(problem) => self.read(problem),
            Told::Rows(entries) => self.found(entries),
            Told::Details(key, details) => vec![Shows::Details(key, details.unwrap_or_default())],
            Told::Preview(changes, preview) => self.previewed(&changes, preview),
            Told::Asking => Vec::new(),
            Told::Began(job) => self.began(job),
            Told::Heard(event) => self.heard(event, on),
            Told::Over(job) => self.over(job),
            Told::Waiting(waiting) => {
                self.waiting = waiting;
                self.went_on()
            }
            Told::NotRun(left) => vec![not_run(&left)],
            Told::Past(past) => {
                let newest = newest(&past).filter(|_| self.on_newest(on));
                let newest = newest.map(|did| did.change);
                self.thing = newest.or(self.thing.take());
                self.past = past;
                self.went_on()
            }
            Told::Busy(text) => vec![Shows::Notice(Status::Running, text)],
            Told::Said(said) => self.said(said),
            Told::Shot(url, shot) => vec![Shows::Shot(url, shot)],
            Told::Idle => self.ended().into_iter().collect(),
        }
    }

    fn read(&mut self, problem: Option<String>) -> Vec<Shows> {
        self.ready = true;
        let problem = problem.map(|problem| Shows::Notice(Status::Fail, problem));
        let then = [Shows::Read, Shows::Load];
        problem.into_iter().chain(then).collect()
    }

    pub(super) fn went_on(&self) -> Vec<Shows> {
        let mut shows = vec![Shows::Job];
        if self.on(Page::Running) {
            shows.push(Shows::Rows(self.went()));
        }
        shows
    }

    fn began(&mut self, job: Job) -> Vec<Shows> {
        let queued = !job.pieces.is_empty();
        self.job = Some(job);
        let mut shows = self.went_on();
        if std::mem::take(&mut self.going) && queued {
            shows.push(Shows::Page(Page::Running));
        }
        shows.extend(self.saying());
        if self.leaving {
            shows.extend(self.stop());
        }
        shows
    }

    fn saying(&self) -> Option<Shows> {
        let job = self.job.as_ref().filter(|job| !job.over());
        let job = job.filter(|job| job.pieces.is_empty() && self.page != Page::Running);
        job.map(|job| Shows::Notice(Status::Running, job.doing()))
    }

    fn heard(&mut self, event: Event, on: Option<&Entry>) -> Vec<Shows> {
        if event.kind == Kind::Choose {
            return self.question(event);
        }
        self.follow(&event, on);
        let mut shows = match event.kind {
            Kind::Rule | Kind::Result | Kind::Fail | Kind::Note => self.went_on(),
            _ => vec![Shows::Job],
        };
        shows.extend(self.saying());
        shows
    }

    fn follow(&mut self, event: &Event, on: Option<&Entry>) {
        let Some(job) = &mut self.job else {
            return;
        };
        let before = job.token();
        let followed = match (on, &before) {
            (Some(entry), Some(token)) => entry.named(token),
            _ => before.is_none(),
        };
        job.heard(event);
        let after = job.token().filter(|_| followed && event.kind == Kind::Rule);
        if after.is_some() && self.page == Page::Running {
            self.thing = after;
        }
    }

    fn question(&self, event: Event) -> Vec<Shows> {
        let agreed = self.agreed.contains(&event.text);
        let known = match self.leaving {
            true => event.items.first(),
            false => event.items.last().filter(|_| agreed),
        };
        match known {
            Some(answer) => {
                self.model.answer(answer);
                Vec::new()
            }
            None => vec![Shows::Choose(event)],
        }
    }

    fn over(&mut self, job: Job) -> Vec<Shows> {
        let (status, summary) = job.summary();
        let running = self.page == Page::Running;
        if self.waiting.is_empty() {
            self.agreed.clear();
        }
        let failed = |piece: &&Piece| piece.status == Status::Fail;
        if let Some(piece) = job.pieces.iter().find(failed).filter(|_| running) {
            self.thing = Some(piece.change.to_string());
        }
        let mut shows = match job.pieces.is_empty() || !running {
            true => vec![Shows::Notice(status, summary)],
            false => Vec::new(),
        };
        self.job = Some(job);
        shows.extend(self.went_on());
        shows.extend(self.ended());
        shows
    }

    pub fn add_site(&mut self, name: String, address: String, icon: String) {
        if self.adding.is_none() {
            self.adding = Some(name.clone());
            self.model.ask(Ask::AddSite(name, address, icon));
        }
    }

    pub fn leave_form(&mut self) {
        self.adding = None;
    }

    fn said(&mut self, said: Result<String, String>) -> Vec<Shows> {
        let added = self.adding.take().filter(|_| said.is_ok());
        let mut shows = vec![match said {
            Ok(text) => Shows::Notice(Status::Pass, text),
            Err(why) => Shows::Notice(Status::Fail, why),
        }];
        if added.is_some() {
            self.thing = added;
            shows.push(Shows::Added);
        }
        shows.push(Shows::Load);
        shows
    }
}
