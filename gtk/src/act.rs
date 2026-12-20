use std::rc::Rc;

use software_core::desk::{Desk, Question, Shows};
use software_core::items::Entry;
use software_core::model::Ask;
use software_core::pages::Page;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::ask;
use crate::form::Wanted;
use crate::window::Window;

impl Window {
    pub fn act(self: &Rc<Self>, act: impl FnOnce(&mut Desk, Option<&Entry>) -> Vec<Shows>) {
        let on = self.list.current();
        let shows = act(&mut self.desk.borrow_mut(), on.as_ref());
        shows.into_iter().for_each(|shows| self.shows(shows));
    }

    pub fn shows(self: &Rc<Self>, shows: Shows) {
        match shows {
            Shows::Rows(entries) => self.fill(entries),
            Shows::Load => self.load(),
            Shows::Job => self.worked(),
            Shows::Marks => self.marked(),
            Shows::Notice(status, text) => self.notice.say(status, &text),
            Shows::Quiet => self.notice.hide(),
            Shows::Ask(question) => self.ask(question),
            Shows::Form => self.open_form(),
            Shows::Copy(text) => {
                self.window.clipboard().set_text(&text);
                let copied = t("The address is copied", &[]);
                self.notice.say(Status::Pass, &copied);
            }
            Shows::Hide => self.window.set_visible(false),
            Shows::End => self.window.destroy(),
        }
    }

    pub fn looked(self: &Rc<Self>) {
        let entry = self.list.current().filter(Entry::chosen);
        let (marked, actions) = {
            let desk = self.desk.borrow();
            desk.look(entry.as_ref());
            let marked = entry.as_ref().and_then(|entry| desk.marked(entry));
            (marked, desk.actions(entry.as_ref()))
        };
        self.pane.show(entry.as_ref(), marked);
        let window = Rc::downgrade(self);
        let lost = self.pane.offer(&actions, move |at| {
            if let Some(window) = window.upgrade() {
                window.act(|desk, on| desk.press(on, at));
            }
        });
        if lost {
            self.list.enter();
        }
        self.hint();
    }

    fn ask(self: &Rc<Self>, question: Question) {
        let window = self.clone();
        ask::agree(&self.window, question, move |then| {
            window.act(|desk, _| desk.agreed(then));
        });
    }

    fn worked(&self) {
        let desk = self.desk.borrow();
        self.running.show(desk.job.as_ref());
        self.frame.word(Page::Running, &desk.word());
        if !desk.on(Page::Running) {
            self.running.root.set_visible(false);
        }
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
        let desk = self.desk.borrow();
        desk.model.ask(Ask::AddSite(name, address, icon));
    }

    pub fn mark(self: &Rc<Self>) {
        self.act(Desk::mark);
        let Some(entry @ Entry::Item(item)) = &self.list.current() else {
            return;
        };
        let said = match self.desk.borrow().marked(entry) {
            Some(act) => item.badge(Some(act)),
            None => t("Not marked", &[]),
        };
        let root = &self.list.root;
        root.announce(&said, gtk::AccessibleAnnouncementPriority::Medium);
    }

    pub fn unmark(self: &Rc<Self>) {
        self.act(|desk, _| desk.unmark());
        self.enter();
    }

    fn marked(&self) {
        self.tray.show(self.desk.borrow().marks.all());
        self.list.redraw();
        self.hint();
    }

    pub fn stays(self: &Rc<Self>) -> bool {
        let shows = self.desk.borrow_mut().close();
        let ends = shows.iter().any(|shows| matches!(shows, Shows::End));
        if !ends {
            shows.into_iter().for_each(|shows| self.shows(shows));
        }
        !ends
    }
}
