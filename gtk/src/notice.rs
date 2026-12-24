use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::glib;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;

use crate::row::caption;

const SHOWN: Duration = Duration::from_secs(12);

pub struct Notice {
    pub root: gtk::Box,
    mark: Mark,
    words: gtk::Label,
    hides: Rc<RefCell<Option<glib::SourceId>>>,
}

impl Notice {
    pub fn new() -> Notice {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        root.add_css_class("notice");
        root.set_visible(false);
        let mark = Mark::new(Status::Pass);
        mark.widget().set_valign(gtk::Align::Center);
        let words = caption("", "said");
        words.set_wrap(true);
        words.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        words.set_hexpand(true);
        root.append(mark.widget());
        root.append(&words);
        Notice {
            root,
            mark,
            words,
            hides: Rc::default(),
        }
    }

    pub fn say(&self, status: Status, text: &str) {
        self.hide();
        if text.is_empty() {
            return;
        }
        match status {
            Status::Fail => self.root.add_css_class("inverted"),
            _ => self.root.remove_css_class("inverted"),
        }
        self.mark.set(status);
        self.words.set_text(text);
        self.root.set_visible(true);
        if status == Status::Running {
            return;
        }
        self.root
            .announce(text, gtk::AccessibleAnnouncementPriority::High);
        if status == Status::Fail {
            return;
        }
        let (root, hides) = (self.root.clone(), self.hides.clone());
        let id = glib::timeout_add_local_once(SHOWN, move || {
            hides.take();
            root.set_visible(false);
        });
        self.hides.replace(Some(id));
    }

    pub fn hide(&self) {
        if let Some(waiting) = self.hides.take() {
            waiting.remove();
        }
        self.root.set_visible(false);
    }
}
