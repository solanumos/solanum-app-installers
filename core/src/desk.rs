mod act;

use std::collections::HashMap;
use std::io;

use solanum_common::status::Status;
use solanum_common::words::t;

use crate::history::{self, Past};
use crate::items::Entry;
use crate::job::{Job, Named};
use crate::lists::View;
use crate::model::{Ask, Model, Told};
use crate::pages::Page;
use crate::queue::Marks;

pub use act::{Question, Then};

pub struct Desk {
    pub model: Model,
    pub marks: Marks,
    pub page: Page,
    pub query: String,
    pub thing: Option<String>,
    pub view: View,
    pub ready: bool,
    pub job: Option<Job>,
    pub waiting: Vec<Named>,
    pub past: Vec<Past>,
    pub agreed: Vec<String>,
    pub going: bool,
    pub leaving: bool,
    places: HashMap<Page, Entry>,
    shown: Option<(Page, String)>,
    asked: Vec<Named>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aim {
    Nothing,
    Named(String),
    Same(Entry),
}

#[derive(Clone, Debug)]
pub enum Shows {
    Rows(Vec<Entry>),
    Load,
    Job,
    Marks,
    Notice(Status, String),
    Quiet,
    Ask(Question),
    Form,
    Copy(String),
    Hide,
    End,
}

impl Aim {
    pub fn hits(&self, entry: &Entry) -> bool {
        match self {
            Aim::Nothing => false,
            Aim::Named(word) => entry.named(word),
            Aim::Same(before) => entry.same(before),
        }
    }
}

impl Desk {
    pub fn open(told: impl Fn(Told) + Send + Sync + 'static) -> io::Result<Desk> {
        let model = Model::start(told)?;
        model.ask(Ask::Read);
        Ok(Desk {
            model,
            marks: Marks::default(),
            page: Page::Apps,
            query: String::new(),
            thing: None,
            view: View::default(),
            ready: false,
            job: None,
            waiting: Vec::new(),
            past: Vec::new(),
            agreed: Vec::new(),
            going: false,
            leaving: false,
            places: HashMap::new(),
            shown: None,
            asked: Vec::new(),
        })
    }

    pub fn searching(&self) -> bool {
        !self.query.is_empty()
    }

    pub fn on(&self, page: Page) -> bool {
        self.page == page && !self.searching()
    }

    pub fn turn(&mut self, page: Page, on: Option<Entry>) {
        let shown = self.shown.as_ref().filter(|(_, query)| query.is_empty());
        if let (Some((before, _)), Some(entry)) = (shown, on) {
            self.places.insert(*before, entry);
        }
        self.page = page;
        self.query.clear();
    }

    pub fn aim(&mut self, on: Option<Entry>) -> Aim {
        let now = Some((self.page, self.query.clone()));
        let again = self.shown == now;
        self.shown = now;
        let left = self.places.get(&self.page).filter(|_| !self.searching());
        let before = on.filter(|_| again).or_else(|| left.cloned());
        let aim = match &self.thing {
            Some(word) => Aim::Named(word.clone()),
            None => before.map_or(Aim::Nothing, Aim::Same),
        };
        if self.ready {
            self.thing = None;
        }
        aim
    }

    pub fn head(&self) -> (String, String) {
        let (title, help) = match self.page {
            page if !self.searching() => return (page.label(), page.help()),
            Page::Packages => ("Packages matching %s", "The best matches, at most 200"),
            _ => (
                "Matching %s",
                "Apps first, then Flathub, then Debian packages, at most 200 of each",
            ),
        };
        (t(title, &[&self.query]), t(help, &[]))
    }

    pub fn load(&self) -> Option<Vec<Entry>> {
        if self.on(Page::Running) {
            return Some(self.went());
        }
        if !self.ready {
            let reading = t("Reading the apps and packages", &[]);
            return Some(vec![Entry::note(&reading)]);
        }
        let query = self.query.clone();
        self.model.ask(match (self.searching(), self.page) {
            (true, Page::Packages) => Ask::Packages(query, self.view.only_installed),
            (true, _) => Ask::Search(query),
            (false, page) => Ask::Page(page, self.view),
        });
        None
    }

    pub fn went(&self) -> Vec<Entry> {
        history::entries(self.job.as_ref(), &self.waiting, &self.past)
    }

    pub fn went_on(&self) -> Vec<Shows> {
        let mut shows = vec![Shows::Job];
        if self.on(Page::Running) {
            shows.push(Shows::Rows(self.went()));
        }
        shows
    }

    pub fn word(&self) -> String {
        match &self.job {
            Some(job) if job.over() => String::new(),
            Some(job) if job.pieces.len() > 1 => job.turn(),
            Some(_) => t("Working", &[]),
            None => String::new(),
        }
    }
}
