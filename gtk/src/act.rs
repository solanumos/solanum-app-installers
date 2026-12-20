use std::rc::Rc;

use software_core::actions::{Action, Does};
use software_core::change::Change;
use software_core::desk::Desk;
use software_core::items::Entry;
use software_core::job::Named;
use software_core::lists::View;
use software_core::model::Ask;
use software_core::preview::{Preview, go, sum};
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::ask::{self, Question};
use crate::form::Wanted;
use crate::window::Window;

fn tokens(changes: &[Named]) -> Vec<Change> {
    changes.iter().map(|named| named.change.clone()).collect()
}

impl Window {
    pub fn ask_model(&self, ask: Ask) {
        self.desk.borrow().model.ask(ask);
    }

    pub fn looked(self: &Rc<Self>) {
        let entry = self.list.current().filter(Entry::chosen);
        let marked = match &entry {
            Some(Entry::Item(item)) => {
                self.ask_model(Ask::Details(item.key.clone()));
                self.marks.borrow().of(&item.key)
            }
            _ => None,
        };
        self.pane.show(entry.as_ref(), marked);
        let mut actions = entry.as_ref().map(Entry::actions).unwrap_or_default();
        let stopping = |desk: &Desk| desk.job.as_ref().is_some_and(|job| job.stopping);
        if stopping(&self.desk.borrow()) {
            actions.retain(|action| action.does != Does::Stop);
        }
        let window = Rc::downgrade(self);
        let lost = self.pane.offer(&actions, move |at| {
            if let Some(window) = window.upgrade() {
                window.act(at);
            }
        });
        if lost {
            self.list.enter();
        }
        self.hint();
    }

    fn actions(&self) -> Vec<Action> {
        let entry = self.list.current();
        entry.map(|entry| entry.actions()).unwrap_or_default()
    }

    pub fn act(self: &Rc<Self>, at: usize) {
        if let Some(action) = self.actions().into_iter().nth(at) {
            self.ask(action);
        }
    }

    pub fn remove(self: &Rc<Self>) {
        let mut actions = self.actions().into_iter();
        if let Some(action) = actions.find(|action| action.does.removes()) {
            self.ask(action);
        }
    }

    fn ask(self: &Rc<Self>, action: Action) {
        let does = action.does;
        let Some(text) = action.question else {
            return self.does(does);
        };
        let window = self.clone();
        let asked = Question {
            text: &text,
            lines: &[],
            go: &action.label,
            risky: action.risky,
        };
        ask::agree(&self.window, asked, move |agreed| {
            if agreed {
                window.does(does);
            }
        });
    }

    fn does(self: &Rc<Self>, does: Does) {
        let view = self.desk.borrow().view;
        match does {
            Does::Change(named) => self.preview(vec![named]),
            Does::Set(setting) => self.ask_model(Ask::Set(setting)),
            Does::OnlyInstalled(only_installed) => self.look_by(View {
                only_installed,
                ..view
            }),
            Does::LargestFirst(largest_first) => self.look_by(View {
                largest_first,
                ..view
            }),
            Does::AddSite => self.open_form(),
            Does::OpenSite(slug) => self.ask_model(Ask::OpenSite(slug)),
            Does::RemoveSite(name) => self.ask_model(Ask::RemoveSite(name)),
            Does::Database(care, name) => self.ask_model(Ask::Database(care, name)),
            Does::Copy(text) => {
                self.window.clipboard().set_text(&text);
                self.notice
                    .say(Status::Pass, &t("The address is copied", &[]));
            }
            Does::Stop => self.stop(),
        }
    }

    fn look_by(self: &Rc<Self>, view: View) {
        self.desk.borrow_mut().view = view;
        self.load();
    }

    pub fn add_site(self: &Rc<Self>, wanted: Option<Wanted>) {
        let Some(Wanted {
            name,
            address,
            icon,
        }) = wanted
        else {
            return self.close_form();
        };
        self.adding.replace(Some(name.clone()));
        self.ask_model(Ask::AddSite(name, address, icon));
    }

    pub fn mark(self: &Rc<Self>) {
        let Some(entry) = self.list.current() else {
            return;
        };
        let Entry::Item(item) = &entry else {
            if entry.switch() {
                self.act(0);
            }
            return;
        };
        self.marks.borrow_mut().toggle(item);
        let marked = self.marks.borrow().of(&item.key);
        let said = match marked {
            Some(act) => item.badge(Some(act)),
            None => t("Not marked", &[]),
        };
        let root = &self.list.root;
        root.announce(&said, gtk::AccessibleAnnouncementPriority::Medium);
        self.marked();
    }

    pub fn unmark(self: &Rc<Self>) {
        self.marks.borrow_mut().clear();
        self.marked();
        self.enter();
    }

    fn marked(self: &Rc<Self>) {
        self.tray.show(self.marks.borrow().all());
        self.list.redraw();
        self.hint();
    }

    pub fn run_marked(self: &Rc<Self>) {
        let marked = self.marks.borrow().all().to_vec();
        self.preview(marked);
    }

    fn preview(self: &Rc<Self>, changes: Vec<Named>) {
        if changes.is_empty() {
            return;
        }
        let tokens = tokens(&changes);
        self.asked.replace(changes);
        self.ask_model(Ask::Preview(tokens));
        let looking = t("Looking at what that brings and takes", &[]);
        self.notice.say(Status::Running, &looking);
    }

    pub fn previewed(self: &Rc<Self>, of: &[Change], preview: Result<Preview, String>) {
        if tokens(&self.asked.borrow()) != of {
            return;
        }
        self.notice.hide();
        let changes = self.asked.take();
        let refused = preview.as_ref().ok().and_then(Preview::refused);
        let preview = match (preview, refused) {
            (Err(why), _) | (Ok(_), Some(why)) => return self.notice.say(Status::Fail, &why),
            (Ok(preview), None) => preview,
        };
        let (lines, risk) = (preview.lines(), preview.question());
        let question = Question {
            text: &format!("{}?", sum(&changes)),
            lines: &lines,
            go: &go(&changes),
            risky: risk.is_some(),
        };
        let window = self.clone();
        ask::agree(&self.window, question, move |agreed| {
            if agreed {
                window.run(changes, risk);
            }
        });
    }

    fn run(self: &Rc<Self>, changes: Vec<Named>, risk: Option<String>) {
        self.agreed.borrow_mut().extend(risk);
        self.marks.borrow_mut().forget(&changes);
        self.marked();
        self.going.set(!self.desk.borrow().model.working());
        if !self.going.get() {
            let added = t("Added to the queue: %s", &[&sum(&changes)]);
            self.notice.say(Status::NotRun, &added);
        }
        self.ask_model(Ask::Run(changes));
    }

    pub fn stop(self: &Rc<Self>) {
        {
            let desk = &mut *self.desk.borrow_mut();
            if let Some(job) = desk.job.as_mut().filter(|job| !job.over()) {
                job.stopping = true;
                desk.model.stop();
            }
        }
        self.running.show(self.desk.borrow().job.as_ref());
        self.looked();
    }

    pub fn stays(self: &Rc<Self>) -> bool {
        if !self.desk.borrow().model.working() {
            return false;
        }
        if self.leaving.get() {
            return true;
        }
        let text = t("Close Software while it works?", &[]);
        let line = "The change that's running finishes first. The ones after it don't run";
        let question = Question {
            text: &text,
            lines: &[t(line, &[])],
            go: &t("Stop and close", &[]),
            risky: true,
        };
        let window = self.clone();
        ask::agree(&self.window, question, move |agreed| {
            if agreed {
                window.leaving.set(true);
                window.stop();
                window.window.set_visible(false);
                window.close_when_done();
            }
        });
        true
    }

    pub fn close_when_done(&self) {
        if self.leaving.get() && !self.desk.borrow().model.working() {
            self.window.destroy();
        }
    }
}
