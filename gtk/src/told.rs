use std::rc::Rc;

use software_core::change::Key;
use software_core::items::{Details, Entry};
use software_core::model::Told;

use crate::window::Window;

impl Window {
    pub fn told(self: &Rc<Self>, told: Told) {
        match told {
            Told::Read(_) => self.read(),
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
            Told::Past(past) => {
                self.past.replace(past);
                self.load();
            }
            Told::Shot(url, shot) => self.pane.shot.came(url, shot),
            _ => {}
        }
    }

    fn read(self: &Rc<Self>) {
        self.ready.set(true);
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
}
