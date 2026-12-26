mod act;
mod choice;
mod told;

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;

use solanum_common::events::Event;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::change::Key;
use crate::history::{self, Did, Past};
use crate::items::{Details, Entry, beside};
use crate::job::{Job, Named};
use crate::lists::View;
use crate::model::{Ask, Model, Told};
use crate::pages::Page;
use crate::queue::Marks;

pub use act::{Question, Then};
pub use choice::Choice;

pub struct Desk {
    pub marks: Marks,
    pub job: Option<Job>,
    pub page: Page,
    pub query: String,
    pub thing: Option<String>,
    model: Model,
    view: View,
    ready: bool,
    waiting: Vec<Named>,
    past: Vec<Past>,
    places: HashMap<Page, (Spot, View)>,
    shown: Option<(Page, String, View)>,
    sought: Option<(Page, String, View)>,
    asked: Vec<Named>,
    agreed: Vec<String>,
    adding: Option<String>,
    going: bool,
    leaving: bool,
}

pub type Spot = (Entry, usize);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aim {
    Nothing,
    Named(String),
    Same(Box<Entry>, Option<usize>),
}

#[derive(Clone, Debug)]
pub enum Shows {
    Rows(Vec<Entry>),
    Load,
    Page(Page),
    Read,
    Job,
    Marks,
    Notice(Status, String),
    Quiet,
    Ask(Question),
    Choose(Event),
    Form,
    Added,
    Copy(String),
    Details(Key, Details),
    Shot(String, Result<PathBuf, String>),
    Hide,
    End,
}

impl Aim {
    pub fn hits(&self, entry: &Entry) -> bool {
        match self {
            Aim::Nothing => false,
            Aim::Named(word) => entry.named(word),
            Aim::Same(before, _) => entry.same(before),
        }
    }

    pub fn place(&self, entries: &[Entry]) -> Option<usize> {
        let hit = |entry: &Entry| entry.chosen() && self.hits(entry);
        entries.iter().position(hit).or_else(|| match self {
            Aim::Same(_, Some(before)) => beside(entries, *before),
            _ => None,
        })
    }
}

impl Desk {
    pub fn open(told: impl Fn(Told) + Send + Sync + 'static) -> io::Result<Desk> {
        let model = Model::start(told)?;
        model.ask(Ask::Read);
        Ok(Desk {
            marks: Marks::default(),
            job: None,
            page: Page::Apps,
            query: String::new(),
            thing: None,
            model,
            view: View::default(),
            ready: false,
            waiting: Vec::new(),
            past: Vec::new(),
            places: HashMap::new(),
            shown: None,
            sought: None,
            asked: Vec::new(),
            agreed: Vec::new(),
            adding: None,
            going: false,
            leaving: false,
        })
    }

    pub fn with_switches(mut self) -> Desk {
        self.view.switches = true;
        self
    }

    pub fn searching(&self) -> bool {
        !self.query.is_empty()
    }

    pub fn on(&self, page: Page) -> bool {
        self.page == page && !self.searching()
    }

    pub fn turn(&mut self, page: Page, on: Option<Spot>) {
        let shown = self.shown.as_ref();
        let shown = shown.filter(|(_, query, _)| query.is_empty());
        if let (Some((before, _, view)), Some(spot)) = (shown, on) {
            self.places.insert(*before, (spot, *view));
        }
        self.page = page;
        self.query.clear();
        self.leave_form();
    }

    pub fn aim(&mut self, on: Option<Spot>) -> Aim {
        let shown = self.shown.replace(self.now());
        let shown = shown.filter(|(page, query, _)| *page == self.page && *query == self.query);
        let left = self.places.get(&self.page).filter(|_| !self.searching());
        let before = on.zip(shown.map(|(_, _, view)| view));
        let aim = match (&self.thing, before.or_else(|| left.cloned())) {
            (Some(word), _) => Aim::Named(word.clone()),
            (None, Some(((entry, at), view))) => {
                Aim::Same(Box::new(entry), Some(at).filter(|_| view == self.view))
            }
            (None, None) => Aim::Nothing,
        };
        if self.ready {
            self.thing = None;
        }
        aim
    }

    pub fn head(&self) -> (String, String) {
        let (title, help) = match self.page {
            page if !self.searching() => return (page.label(), page.help()),
            Page::Packages => (
                "Search the packages",
                "Debian packages only, at most 200 of them",
            ),
            _ => (
                "Search",
                "Apps first, then Debian packages, at most 200 of each",
            ),
        };
        (t(title, &[]), t(help, &[]))
    }

    fn now(&self) -> (Page, String, View) {
        (self.page, self.query.clone(), self.view)
    }

    pub fn load(&mut self) -> Option<Vec<Entry>> {
        if self.on(Page::Running) {
            return Some(self.went());
        }
        if !self.ready {
            let reading = t("Reading the apps and packages", &[]);
            return Some(vec![Entry::note(&reading)]);
        }
        if self.sought.is_some() {
            return None;
        }
        self.sought = Some(self.now());
        let query = self.query.clone();
        self.model.ask(match (self.searching(), self.page) {
            (true, Page::Packages) => Ask::Packages(query, self.view.only_installed),
            (true, _) => Ask::Search(query),
            (false, page) => Ask::Page(page, self.view),
        });
        None
    }

    fn found(&mut self, entries: Vec<Entry>) -> Vec<Shows> {
        match self.sought.take() == Some(self.now()) {
            true => vec![Shows::Rows(entries)],
            false => vec![Shows::Load],
        }
    }

    fn went(&self) -> Vec<Entry> {
        history::entries(self.job.as_ref(), &self.waiting, &self.past)
    }

    pub fn output(&self, did: &Did) -> Vec<&str> {
        let undated = Did {
            when: 0,
            opens: String::new(),
            half: false,
            ..did.clone()
        };
        let ours = |job: &&Job| {
            let mut pieces = job.pieces.iter();
            pieces.any(|piece| Did::of(piece, job.over()) == undated)
        };
        let job = self.job.as_ref().filter(ours);
        job.map_or_else(Vec::new, |job| job.last(usize::MAX))
    }

    pub fn left(&self) -> Vec<String> {
        let job = self.job.iter().flat_map(Job::left);
        let job = job.map(|piece| piece.label());
        job.chain(self.waiting.iter().map(Named::label)).collect()
    }

    pub fn word(&self) -> String {
        match &self.job {
            Some(job) if job.over() => String::new(),
            Some(job) if job.pieces.len() > 1 => job.turn(),
            Some(_) => t("Working", &[]),
            None => String::new(),
        }
    }

    pub fn fetch_shot(&self, url: String) {
        self.model.ask(Ask::Shot(url));
    }

    pub fn answer(&self, text: &str) {
        self.model.answer(text);
    }

    pub fn end(&self) {
        self.model.end();
    }
}
