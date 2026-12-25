use solanum_common::run;
use solanum_common::status::Status;
use solanum_common::words::t;

use super::{Desk, Shows};
use crate::actions::{Action, Does};
use crate::change::{Act, Change};
use crate::items::Entry;
use crate::job::Named;
use crate::model::Ask;
use crate::pages::Page;
use crate::preview::{Preview, go, sum, whole};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    Do(Does),
    Run(Vec<Named>, Option<String>),
    Leave,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    pub lines: Vec<String>,
    pub go: String,
    pub risky: bool,
    pub then: Then,
}

fn tokens(changes: &[Named]) -> Vec<Change> {
    changes.iter().map(|named| named.change.clone()).collect()
}

impl Desk {
    pub fn look(&self, on: Option<&Entry>) {
        if let Some(Entry::Item(item)) = on {
            self.model.ask(Ask::Details(item.key.clone()));
        }
    }

    pub fn marked(&self, entry: &Entry) -> Option<Act> {
        match entry {
            Entry::Item(item) => self.marks.of(&item.key),
            _ => None,
        }
    }

    pub fn actions(&self, on: Option<&Entry>) -> Vec<Action> {
        let mut actions = on.map(Entry::actions).unwrap_or_default();
        if self.job.as_ref().is_some_and(|job| job.stopping) {
            actions.retain(|action| action.does != Does::Stop);
        }
        actions
    }

    fn here<'a>(&self, on: Option<&'a Entry>) -> Option<&'a Entry> {
        let shown = self.shown.as_ref();
        let now = shown.is_some_and(|(page, query, _)| *page == self.page && *query == self.query);
        on.filter(|_| now)
    }

    pub fn enter(&mut self, on: Option<&Entry>) -> Vec<Shows> {
        match self.here(on) {
            Some(Entry::Item(_)) if !self.marks.all().is_empty() => self.run_marked(),
            on => self.press(on, 0),
        }
    }

    pub fn press(&mut self, on: Option<&Entry>, at: usize) -> Vec<Shows> {
        let action = self.actions(self.here(on)).into_iter().nth(at);
        action.map_or_else(Vec::new, |action| self.act(action))
    }

    pub fn remove(&mut self, on: Option<&Entry>) -> Vec<Shows> {
        let mut actions = self.actions(self.here(on)).into_iter();
        let action = actions.find(|action| action.does.removes());
        action.map_or_else(Vec::new, |action| self.act(action))
    }

    fn act(&mut self, action: Action) -> Vec<Shows> {
        let Some(text) = action.question else {
            return self.does(action.does);
        };
        vec![Shows::Ask(Question {
            text,
            lines: Vec::new(),
            go: action.label,
            risky: action.risky,
            then: Then::Do(action.does),
        })]
    }

    pub fn agreed(&mut self, then: Then) -> Vec<Shows> {
        match then {
            Then::Do(does) => self.does(does),
            Then::Run(changes, risk) => self.run(changes, risk),
            Then::Leave => self.leave(),
        }
    }

    fn does(&mut self, does: Does) -> Vec<Shows> {
        let ask = match does {
            Does::Change(named) => return self.preview(vec![named]),
            Does::OnlyInstalled(on) => {
                self.view.only_installed = on;
                return vec![Shows::Load];
            }
            Does::LargestFirst(on) => {
                self.view.largest_first = on;
                return vec![Shows::Load];
            }
            Does::SearchAll => {
                self.page = Page::Apps;
                return vec![Shows::Load];
            }
            Does::AddSite => return vec![Shows::Form],
            Does::Launch(file) => return self.launch(&file),
            Does::Copy(text) => return vec![Shows::Copy(text)],
            Does::Stop => return self.stop(),
            Does::Set(setting) => Ask::Set(setting),
            Does::OpenSite(slug) => Ask::OpenSite(slug),
            Does::RemoveSite(name) => Ask::RemoveSite(name),
            Does::Database(care, name) => Ask::Database(care, name),
        };
        self.model.ask(ask);
        Vec::new()
    }

    fn launch(&self, file: &str) -> Vec<Shows> {
        match run::detach("gio", &["launch", file]) {
            Ok(()) => Vec::new(),
            Err(error) => {
                let why = t("It didn't open: %s", &[&error]);
                vec![Shows::Notice(Status::Fail, why)]
            }
        }
    }

    pub fn mark(&mut self, on: Option<&Entry>) -> Vec<Shows> {
        match self.here(on) {
            Some(Entry::Item(item)) => {
                self.marks.toggle(item);
                vec![Shows::Marks]
            }
            Some(entry) if entry.switch() => self.press(on, 0),
            _ => Vec::new(),
        }
    }

    pub fn unmark(&mut self) -> Vec<Shows> {
        self.marks.clear();
        vec![Shows::Marks]
    }

    pub fn run_marked(&mut self) -> Vec<Shows> {
        self.preview(self.marks.all().to_vec())
    }

    fn preview(&mut self, changes: Vec<Named>) -> Vec<Shows> {
        if changes.is_empty() {
            return Vec::new();
        }
        self.model.ask(Ask::Preview(tokens(&changes)));
        self.asked = changes;
        let looking = t("Looking at what that brings and takes", &[]);
        vec![Shows::Notice(Status::Running, looking)]
    }

    pub(super) fn previewed(
        &mut self,
        of: &[Change],
        preview: Result<Preview, String>,
    ) -> Vec<Shows> {
        if tokens(&self.asked) != of {
            return Vec::new();
        }
        let changes = std::mem::take(&mut self.asked);
        let refused = preview.as_ref().ok().and_then(Preview::refused);
        let preview = match (preview, refused) {
            (Err(why), _) | (Ok(_), Some(why)) => return vec![Shows::Notice(Status::Fail, why)],
            (Ok(preview), None) => preview,
        };
        let risk = preview.question();
        let removes = changes.iter().any(|named| named.change.act == Act::Remove);
        let question = Question {
            text: format!("{}?", whole(&changes)),
            lines: preview.lines(),
            go: go(&changes),
            risky: removes || risk.is_some(),
            then: Then::Run(changes, risk),
        };
        vec![Shows::Quiet, Shows::Ask(question)]
    }

    fn run(&mut self, changes: Vec<Named>, risk: Option<String>) -> Vec<Shows> {
        self.agreed.extend(risk);
        self.marks.forget(&changes);
        self.going = !self.model.working();
        let mut shows = vec![Shows::Marks];
        if !self.going {
            let added = t("Added to the queue: %s", &[&sum(&changes)]);
            shows.push(Shows::Notice(Status::NotRun, added));
        }
        self.model.ask(Ask::Run(changes));
        shows
    }

    pub fn stop(&mut self) -> Vec<Shows> {
        if let Some(job) = self.job.as_mut().filter(|job| !job.over()) {
            job.stopping = true;
        }
        self.model.stop();
        self.went_on()
    }

    pub fn close(&mut self) -> Vec<Shows> {
        if !self.model.busy() {
            return vec![Shows::End];
        }
        if self.leaving {
            return Vec::new();
        }
        let line = "What's being set up finishes first. A download stops, and the rest doesn't run";
        vec![Shows::Ask(Question {
            text: t("Close Software while it works?", &[]),
            lines: vec![t(line, &[])],
            go: t("Stop and close", &[]),
            risky: true,
            then: Then::Leave,
        })]
    }

    fn leave(&mut self) -> Vec<Shows> {
        self.leaving = true;
        self.model.leave(true);
        let mut shows = self.stop();
        shows.push(Shows::Hide);
        shows.extend(self.ended());
        shows
    }

    pub fn stay(&mut self) {
        self.leaving = false;
        self.model.leave(false);
    }

    pub(super) fn ended(&self) -> Option<Shows> {
        (self.leaving && !self.model.busy()).then_some(Shows::End)
    }
}
