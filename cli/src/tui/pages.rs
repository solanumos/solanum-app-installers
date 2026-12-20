use std::time::{Duration, Instant};

use software_core::change::Key;
use software_core::desk::{Desk, Shows};
use software_core::items::{Details, Entry};
use software_core::model::Told;
use software_core::pages::Page;
use solanum_common::status::Status;

use super::details::Text;
use super::dialog::Dialog;
use super::list::List;

const SHOWN: Duration = Duration::from_secs(12);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Rows,
    Search,
    Pages,
}

pub enum Over {
    Row(Dialog, Entry),
}

pub struct Notice {
    pub status: Status,
    pub text: String,
    until: Option<Instant>,
}

pub struct Pages {
    pub desk: Desk,
    pub list: List,
    pub zone: Zone,
    pub typed: String,
    pub known: Option<(Key, Details)>,
    pub notice: Option<Notice>,
    pub over: Vec<Over>,
    pub ended: bool,
}

impl Pages {
    pub fn new(desk: Desk) -> Pages {
        let mut pages = Pages {
            desk,
            list: List::default(),
            zone: Zone::Rows,
            typed: String::new(),
            known: None,
            notice: None,
            over: Vec::new(),
            ended: false,
        };
        pages.load();
        pages
    }

    pub fn told(&mut self, told: Told) {
        let shows = self.desk.told(told, self.list.current());
        self.shows(shows);
    }

    pub fn act(&mut self, act: impl FnOnce(&mut Desk, Option<&Entry>) -> Vec<Shows>) {
        let shows = act(&mut self.desk, self.list.current());
        self.shows(shows);
    }

    fn shows(&mut self, shows: Vec<Shows>) {
        shows.into_iter().for_each(|shows| self.show(shows));
    }

    fn show(&mut self, shows: Shows) {
        match shows {
            Shows::Rows(entries) => self.fill(entries),
            Shows::Load => self.load(),
            Shows::Marks | Shows::Job | Shows::Read | Shows::Shot(..) => {}
            Shows::Form | Shows::Added | Shows::Copy(_) | Shows::Hide => {}
            Shows::Ask(_) | Shows::Choose(_) | Shows::Page(_) => {}
            Shows::Notice(status, text) => self.say(status, text),
            Shows::Quiet => self.notice = None,
            Shows::Details(key, details) => self.known = Some((key, details)),
            Shows::End => self.ended = true,
        }
    }

    fn fill(&mut self, entries: Vec<Entry>) {
        let aim = self.desk.aim(self.list.current().cloned());
        self.list.fill(entries, &aim);
        if let Some(now) = self.list.current() {
            for over in &mut self.over {
                match over {
                    Over::Row(_, entry) if entry.same(now) => *entry = now.clone(),
                    _ => {}
                }
            }
        }
        self.desk.look(self.list.current());
    }

    fn load(&mut self) {
        if let Some(entries) = self.desk.load() {
            self.fill(entries);
        }
    }

    pub fn turn(&mut self, page: Page) {
        self.desk.turn(page, self.list.current().cloned());
        self.typed.clear();
        self.load();
    }

    pub fn find(&mut self, text: String) {
        self.desk.query = text.trim().to_lowercase();
        self.typed = text;
        self.load();
    }

    pub fn step(&mut self, by: isize) {
        self.list.step(by);
        self.desk.look(self.list.current());
    }

    fn say(&mut self, status: Status, text: String) {
        let until = (status != Status::Running).then(|| Instant::now() + SHOWN);
        self.notice = Some(Notice {
            status,
            text,
            until,
        });
    }

    pub fn known(&self, entry: &Entry) -> Details {
        let known = self.known.as_ref().filter(|(key, _)| entry.of(key));
        known
            .map(|(_, details)| details.clone())
            .unwrap_or_default()
    }

    pub fn open_row(&mut self) {
        let Some(entry) = self.list.current().filter(|entry| entry.chosen()) else {
            return;
        };
        let dialog = Dialog::new("", Text::default());
        self.over.push(Over::Row(dialog, entry.clone()));
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        let late = |notice: &Notice| notice.until.is_some_and(|until| until <= now);
        if self.notice.as_ref().is_some_and(late) {
            self.notice = None;
        }
    }

    pub fn patience(&self) -> Option<Duration> {
        let until = self.notice.as_ref().and_then(|notice| notice.until);
        let left = until.map(|until| until.saturating_duration_since(Instant::now()));
        left.map(|left| left + Duration::from_millis(1))
    }
}
