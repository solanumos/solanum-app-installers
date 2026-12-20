use std::rc::Rc;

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
            Told::Past(past) => {
                self.past.replace(past);
                self.load();
            }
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
}
