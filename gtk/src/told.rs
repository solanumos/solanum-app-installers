use std::rc::Rc;

use software_core::change::Key;
use software_core::items::{Details, Entry};
use software_core::job::Job;
use software_core::model::Told;
use software_core::pages::Page;
use solanum_common::events::Event;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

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
            Told::Began(job) => self.began(job),
            Told::Heard(event) => self.heard(&event),
            Told::Over(job) => self.over(job),
            Told::Preview(..) | Told::Waiting(_) | Told::NotRun(_) => {}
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
        let word = match &job {
            Some(job) if job.over() => String::new(),
            Some(_) => t("Working", &[]),
            None => String::new(),
        };
        self.frame.word(Page::Running, &word);
        if self.page.get() == Page::Running && self.frame.query().is_empty() {
            self.fill(self.went());
        }
    }

    fn began(self: &Rc<Self>, job: Job) {
        self.job.replace(Some(job));
        self.went_on();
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
        if let Some(job) = self.job.borrow_mut().as_mut() {
            job.heard(event);
        }
        self.saying();
    }

    fn over(self: &Rc<Self>, job: Job) {
        let (status, summary) = job.summary();
        self.notice.say(status, &summary);
        self.job.replace(Some(job));
        self.went_on();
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
