use std::cell::RefCell;

use software_core::items::Entry;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

use crate::row::caption;

pub struct Lone {
    pub root: gtk::Box,
    pub button: gtk::Button,
    words: gtk::Label,
    entry: RefCell<Option<Entry>>,
}

impl Lone {
    pub fn new() -> Lone {
        let words = caption("", "about");
        words.set_wrap(true);
        let button = gtk::Button::with_label("");
        button.add_css_class("main");
        button.set_halign(gtk::Align::Start);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 16);
        root.add_css_class("lone");
        root.append(&words);
        root.append(&button);
        root.set_visible(false);
        Lone {
            root,
            button,
            words,
            entry: RefCell::default(),
        }
    }

    pub fn show(&self, entries: &[Entry]) -> bool {
        let words = match entries {
            [Entry::Button(button)] => button.press.alone(),
            _ => None,
        };
        let only = entries.first().filter(|_| words.is_some());
        self.entry.replace(only.cloned());
        let (Some(words), Some(entry)) = (words, only) else {
            return false;
        };
        self.words.set_text(&words.join("\n"));
        if let Some(action) = entry.actions().first() {
            self.button.set_label(&action.label);
        }
        self.button
            .update_property(&[gtk::accessible::Property::Description(&words.join(" "))]);
        true
    }

    pub fn entry(&self) -> Option<Entry> {
        self.entry.borrow().clone()
    }
}
