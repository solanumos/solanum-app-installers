use std::rc::Rc;

use software_core::change::Key;
use software_core::items::{Details, Entry};
use software_core::job::{Job, Named, Piece};
use software_core::model::Told;
use software_core::pages::Page;
use software_core::sizes::listed;
use solanum_common::events::{Event, Kind};
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::ask;
use crate::window::Window;

impl Window {
    pub fn told(self: &Rc<Self>, told: Told) {
        match told {
            Told::Read(problem) => self.read(problem),
            Told::Page(page, entries) => {
                if page == self.page.get() && self.frame.query().is_empty() {
                    self.fill(entries);
                }
            }
            Told::Found(text, entries) | Told::Packages(text, entries) => {
                if text == self.frame.query() {
                    self.fill(entries);
                }
            }
            Told::Details(key, details) => self.detailed(&key, &details.unwrap_or_default()),
            Told::Preview(changes, preview) => self.previewed(&changes, preview),
            Told::Began(job) => self.began(job),
            Told::Heard(event) => self.heard(&event),
            Told::Over(job) => self.over(job),
            Told::Waiting(waiting) => {
                self.waiting.replace(waiting);
                self.went_on();
            }
            Told::NotRun(left) => self.not_run(&left),
            Told::Past(past) => {
                self.past.replace(past);
                self.went_on();
            }
            Told::Busy(text) => self.notice.say(Status::Running, &text),
            Told::Said(said) => self.said(said),
            Told::Shot(url, shot) => self.pane.shot.came(url, shot),
        }
    }

    fn read(self: &Rc<Self>, problem: Option<String>) {
        self.ready.set(true);
        if let Some(problem) = problem {
            self.notice.say(Status::Fail, &problem);
        }
        let window = Rc::downgrade(self);
        self.icons.read(move || {
            if let Some(window) = window.upgrade() {
                window.list.redraw();
            }
        });
        self.load();
    }

    fn detailed(self: &Rc<Self>, key: &Key, details: &Details) {
        if let Some(Entry::Item(item)) = self.list.current().filter(|entry| entry.of(key)) {
            self.pane.fill(&item, details);
            self.hint();
        }
    }

    fn went_on(self: &Rc<Self>) {
        let job = self.job.borrow().clone();
        self.running.show(job.as_ref());
        let word = match &job {
            Some(job) if job.over() => String::new(),
            Some(job) if job.pieces.len() > 1 => {
                let at = job.at.unwrap_or(0) + 1;
                t("%d of %d", &[&at, &job.pieces.len()])
            }
            Some(_) => t("Working", &[]),
            None => String::new(),
        };
        self.frame.word(Page::Running, &word);
        if self.page.get() == Page::Running && self.frame.query().is_empty() {
            self.fill(self.went());
        } else {
            self.running.root.set_visible(false);
        }
    }

    fn began(self: &Rc<Self>, job: Job) {
        let queued = !job.pieces.is_empty();
        self.job.replace(Some(job));
        self.went_on();
        if self.going.take() && queued {
            self.show(Page::Running);
            self.enter();
        }
        self.saying();
    }

    fn saying(&self) {
        let job = self.job.borrow();
        let job = job
            .as_ref()
            .filter(|job| job.pieces.is_empty() && !job.over());
        if let Some(job) = job.filter(|_| self.page.get() != Page::Running) {
            let steps = job.before.iter().rev();
            let mut steps = steps.filter(|step| step.status == Status::Running);
            let waits = t("Waiting for an administrator's password", &[]);
            let doing = steps.next().map_or(waits, |step| step.text.clone());
            self.notice.say(Status::Running, &doing);
        }
    }

    fn heard(self: &Rc<Self>, event: &Event) {
        if event.kind == Kind::Choose {
            return self.question(event);
        }
        if let Some(job) = self.job.borrow_mut().as_mut() {
            let before = job.token();
            let followed = match (self.list.current(), &before) {
                (Some(entry), Some(token)) => entry.named(token),
                _ => before.is_none(),
            };
            job.heard(event);
            let after = job.token().filter(|_| followed && event.kind == Kind::Rule);
            if after.is_some() && self.page.get() == Page::Running {
                self.aim.replace(after);
            }
        }
        match event.kind {
            Kind::Rule | Kind::Result | Kind::Fail | Kind::Note => self.went_on(),
            _ => self.running.show(self.job.borrow().as_ref()),
        }
        if self.page.get() != Page::Running {
            self.running.root.set_visible(false);
        }
        self.saying();
    }

    fn question(self: &Rc<Self>, event: &Event) {
        let (back, go) = (event.items.first(), event.items.last());
        let agreed = self.agreed.borrow().contains(&event.text);
        let known = match self.leaving.get() {
            true => back,
            false => go.filter(|_| agreed),
        };
        if let Some(answer) = known {
            return self.model.answer(answer);
        }
        let window = self.clone();
        ask::answer(&self.window, event, move |answer| {
            window.model.answer(&answer);
        });
    }

    fn over(self: &Rc<Self>, job: Job) {
        let (status, summary) = job.summary();
        if job.pieces.is_empty() || self.page.get() != Page::Running {
            self.notice.say(status, &summary);
        }
        if self.waiting.borrow().is_empty() {
            self.agreed.borrow_mut().clear();
        }
        let failed = |piece: &&Piece| piece.status == Status::Fail;
        let failed = job.pieces.iter().find(failed);
        if let Some(piece) = failed.filter(|_| self.page.get() == Page::Running) {
            self.aim.replace(Some(piece.change.to_string()));
        }
        self.job.replace(Some(job));
        self.went_on();
        self.close_when_done();
    }

    fn not_run(&self, left: &[Named]) {
        let names: Vec<String> = left.iter().map(Named::label).collect();
        let text = t("Not run: %s", &[&listed(&names)]);
        self.notice.say(Status::Warn, &text);
    }

    fn said(self: &Rc<Self>, said: Result<String, String>) {
        let added = self.adding.take().filter(|_| said.is_ok());
        match said {
            Ok(text) => self.notice.say(Status::Pass, &text),
            Err(why) => self.notice.say(Status::Fail, &why),
        }
        if added.is_some() && self.form.root.is_visible() {
            self.aim.replace(added);
            self.close_form();
        }
        self.load();
    }
}
