use software_core::job::Named;
use software_core::keys;
use software_core::preview::sum;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

use crate::row::{caption, lead, stack};

const LINES: i32 = 3;
const EDGES: i32 = 64;

pub struct Tray {
    pub root: gtk::Box,
    pub run: gtk::Button,
    pub clear: gtk::Button,
    words: gtk::Label,
    buttons: gtk::Box,
}

impl Tray {
    pub fn new() -> Tray {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        root.add_css_class("tray");
        let words = caption("", "marked");
        words.set_hexpand(true);
        words.set_ellipsize(gtk::pango::EllipsizeMode::End);
        words.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        let clear = gtk::Button::with_label(&t("Clear the marks", &[]));
        let run = gtk::Button::with_label("");
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.set_halign(gtk::Align::End);
        buttons.append(&clear);
        buttons.append(&run);
        root.append(&words);
        root.append(&buttons);
        Tray {
            root,
            run,
            clear,
            words,
            buttons,
        }
    }

    pub fn fit(&self, room: Option<i32>) {
        let narrow = room.is_some();
        self.root.set_orientation(match narrow {
            true => gtk::Orientation::Vertical,
            false => gtk::Orientation::Horizontal,
        });
        self.words.set_wrap(narrow);
        self.words.set_lines(if narrow { LINES } else { 1 });
        stack(&self.buttons, 8, room.map(|room| room - EDGES));
    }

    pub fn lead(&self, leads: bool) {
        lead(&self.run, leads);
    }

    pub fn show(&self, marked: &[Named]) {
        self.root.set_visible(!marked.is_empty());
        self.words.set_text(&sum(marked));
        self.run.set_label(&keys::run(marked.len()));
    }
}
