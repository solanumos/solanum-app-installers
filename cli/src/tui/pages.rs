use software_core::desk::{Desk, Shows};
use software_core::items::Entry;
use software_core::model::Told;
use software_core::pages::Page;

use super::list::List;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Rows,
    Search,
    Pages,
}

pub struct Pages {
    pub desk: Desk,
    pub list: List,
    pub zone: Zone,
    pub typed: String,
    pub ended: bool,
}

impl Pages {
    pub fn new(desk: Desk) -> Pages {
        let mut pages = Pages {
            desk,
            list: List::default(),
            zone: Zone::Rows,
            typed: String::new(),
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
            Shows::Notice(..) | Shows::Quiet | Shows::Details(..) => {}
            Shows::End => self.ended = true,
        }
    }

    fn fill(&mut self, entries: Vec<Entry>) {
        let aim = self.desk.aim(self.list.current().cloned());
        self.list.fill(entries, &aim);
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
}
