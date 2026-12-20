use std::rc::Rc;

use software_core::change::Key;
use software_core::desk::Shows;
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
                if self.desk.borrow().on(page) {
                    self.fill(entries);
                }
            }
            Told::Found(text, entries) | Told::Packages(text, entries) => {
                if text == self.desk.borrow().query {
                    self.fill(entries);
                }
            }
            Told::Details(key, details) => self.detailed(&key, &details.unwrap_or_default()),
            Told::Preview(changes, preview) => {
                self.act(|desk, _| desk.previewed(&changes, preview));
            }
            Told::Began(job) => self.began(job),
            Told::Heard(event) => self.heard(&event),
            Told::Over(job) => self.over(job),
            Told::Waiting(waiting) => {
                self.desk.borrow_mut().waiting = waiting;
                self.went_on();
            }
            Told::NotRun(left) => self.not_run(&left),
            Told::Past(past) => {
                self.desk.borrow_mut().past = past;
                self.went_on();
            }
            Told::Busy(text) => self.notice.say(Status::Running, &text),
            Told::Said(said) => self.said(said),
            Told::Shot(url, shot) => self.pane.shot.came(url, shot),
        }
    }

    fn read(self: &Rc<Self>, problem: Option<String>) {
        self.desk.borrow_mut().ready = true;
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
        self.act(|desk, _| desk.went_on());
    }

    fn began(self: &Rc<Self>, job: Job) {
        let queued = !job.pieces.is_empty();
        self.desk.borrow_mut().job = Some(job);
        self.went_on();
        let going = std::mem::take(&mut self.desk.borrow_mut().going);
        if going && queued {
            self.show(Page::Running);
            self.enter();
        }
        self.saying();
    }

    fn saying(&self) {
        let desk = self.desk.borrow();
        let job = desk.job.as_ref();
        let job = job.filter(|job| job.pieces.is_empty() && !job.over());
        if let Some(job) = job.filter(|_| desk.page != Page::Running) {
            self.notice.say(Status::Running, &job.doing());
        }
    }

    fn follow(&self, event: &Event) {
        let on = self.list.current();
        let desk = &mut *self.desk.borrow_mut();
        let Some(job) = desk.job.as_mut() else {
            return;
        };
        let before = job.token();
        let followed = match (on, &before) {
            (Some(entry), Some(token)) => entry.named(token),
            _ => before.is_none(),
        };
        job.heard(event);
        let after = job.token().filter(|_| followed && event.kind == Kind::Rule);
        if after.is_some() && desk.page == Page::Running {
            desk.thing = after;
        }
    }

    fn heard(self: &Rc<Self>, event: &Event) {
        if event.kind == Kind::Choose {
            return self.question(event);
        }
        self.follow(event);
        match event.kind {
            Kind::Rule | Kind::Result | Kind::Fail | Kind::Note => self.went_on(),
            _ => self.shows(Shows::Job),
        }
        self.saying();
    }

    fn question(self: &Rc<Self>, event: &Event) {
        let (back, go) = (event.items.first(), event.items.last());
        let desk = self.desk.borrow();
        let agreed = desk.agreed.contains(&event.text);
        let known = match desk.leaving {
            true => back,
            false => go.filter(|_| agreed),
        };
        if let Some(answer) = known {
            return desk.model.answer(answer);
        }
        drop(desk);
        let window = self.clone();
        ask::answer(&self.window, event, move |answer| {
            window.desk.borrow().model.answer(&answer);
        });
    }

    fn over(self: &Rc<Self>, job: Job) {
        let (status, summary) = job.summary();
        let page = self.desk.borrow().page;
        if job.pieces.is_empty() || page != Page::Running {
            self.notice.say(status, &summary);
        }
        if self.desk.borrow().waiting.is_empty() {
            self.desk.borrow_mut().agreed.clear();
        }
        let failed = |piece: &&Piece| piece.status == Status::Fail;
        let failed = job.pieces.iter().find(failed);
        if let Some(piece) = failed.filter(|_| page == Page::Running) {
            self.desk.borrow_mut().thing = Some(piece.change.to_string());
        }
        self.desk.borrow_mut().job = Some(job);
        self.went_on();
        let ended = self.desk.borrow().ended();
        ended.into_iter().for_each(|shows| self.shows(shows));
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
            self.desk.borrow_mut().thing = added;
            self.close_form();
        }
        self.load();
    }
}
