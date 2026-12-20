use software_core::job::Named;
use software_core::keys;
use software_core::preview::sum;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

use crate::row::caption;

pub struct Tray {
    pub root: gtk::Box,
    pub run: gtk::Button,
    pub clear: gtk::Button,
    words: gtk::Label,
}

impl Tray {
    pub fn new() -> Tray {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        root.add_css_class("tray");
        let words = caption("", "marked");
        words.set_hexpand(true);
        words.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let clear = gtk::Button::with_label(&t("Clear the marks", &[]));
        let run = gtk::Button::with_label("");
        root.append(&words);
        root.append(&clear);
        root.append(&run);
        Tray {
            root,
            run,
            clear,
            words,
        }
    }

    pub fn show(&self, marked: &[Named]) {
        self.root.set_visible(!marked.is_empty());
        self.words.set_text(&sum(marked));
        self.run.set_label(&keys::run(marked.len()));
    }
}
