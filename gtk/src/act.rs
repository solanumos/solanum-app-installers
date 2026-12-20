use std::rc::Rc;

use software_core::actions::{Action, Does};
use software_core::items::Entry;
use software_core::lists::View;
use software_core::model::Ask;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::ask::{self, Question};
use crate::form::Wanted;
use crate::window::Window;

impl Window {
    pub fn looked(self: &Rc<Self>) {
        let entry = self.list.current().filter(Entry::chosen);
        if let Some(Entry::Item(item)) = &entry {
            self.model.ask(Ask::Details(item.key.clone()));
        }
        self.pane.show(entry.as_ref());
        let mut actions = entry.as_ref().map(Entry::actions).unwrap_or_default();
        actions.retain(|action| !matches!(action.does, Does::Change(_) | Does::Stop));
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
        match does {
            Does::Set(setting) => self.model.ask(Ask::Set(setting)),
            Does::OnlyInstalled(only_installed) => self.look_by(View {
                only_installed,
                ..self.view.get()
            }),
            Does::LargestFirst(largest_first) => self.look_by(View {
                largest_first,
                ..self.view.get()
            }),
            Does::AddSite => self.open_form(),
            Does::OpenSite(slug) => self.model.ask(Ask::OpenSite(slug)),
            Does::RemoveSite(name) => self.model.ask(Ask::RemoveSite(name)),
            Does::Database(care, name) => self.model.ask(Ask::Database(care, name)),
            Does::Copy(text) => {
                self.window.clipboard().set_text(&text);
                self.notice
                    .say(Status::Pass, &t("The address is copied", &[]));
            }
            Does::Change(_) | Does::Stop => {}
        }
    }

    fn look_by(self: &Rc<Self>, view: View) {
        self.view.set(view);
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
        self.model.ask(Ask::AddSite(name, address, icon));
    }
}
