use software_core::faces::Face;
use software_core::history::Did;
use software_core::items::Entry;
use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::pango::EllipsizeMode;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::icons::{Icons, Picture};

const SIZE: i32 = 32;
const LINES: i32 = 6;

#[derive(Clone, Copy)]
pub struct Shows {
    pub mixed: bool,
    pub owned: bool,
    pub pictured: bool,
}

pub struct Row {
    pub root: gtk::Box,
    pub check: gtk::CheckButton,
    heading: gtk::Label,
    note: gtk::Label,
    line: gtk::Box,
    mark: Mark,
    picture: Picture,
    name: gtk::Label,
    from: gtk::Label,
    detail: gtk::Label,
    pub again: gtk::Button,
    room: gtk::Label,
    end: gtk::Box,
    badge: gtk::Label,
    switch: gtk::Switch,
}

pub fn caption(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

fn one_line(class: &str) -> gtk::Label {
    let label = caption("", class);
    label.set_ellipsize(EllipsizeMode::End);
    label
}

pub fn say(label: &gtk::Label, text: &str) {
    label.set_text(text);
    label.set_visible(!text.is_empty());
}

impl Row {
    pub fn new() -> Row {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let (heading, note) = (caption("", "heading"), caption("", "help"));
        note.set_wrap(true);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        line.add_css_class("line");
        let check = gtk::CheckButton::builder()
            .focusable(false)
            .can_target(false)
            .valign(gtk::Align::Center)
            .build();
        let mark = Mark::new(Status::NotRun);
        mark.widget().set_valign(gtk::Align::Center);
        let picture = Picture::or_letter(SIZE);
        let (name, from) = (one_line("label"), caption("", "word"));
        from.add_css_class("whose");
        let detail = one_line("help");
        let title = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        title.append(&name);
        title.append(&from);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 4);
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        text.append(&title);
        text.append(&detail);
        let (room, badge) = (caption("", "detail"), caption("", "word"));
        let again = gtk::Button::builder()
            .label(t("Try again", &[]))
            .focusable(false)
            .valign(gtk::Align::Center)
            .build();
        again.add_css_class("name");
        let switch = gtk::Switch::builder()
            .focusable(false)
            .can_target(false)
            .valign(gtk::Align::Center)
            .build();
        let end = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        end.append(&badge);
        end.append(&switch);
        let boxed = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        boxed.add_css_class("check");
        boxed.append(&check);
        line.append(&boxed);
        line.append(mark.widget());
        line.append(&picture.root);
        line.append(&text);
        line.append(&again);
        line.append(&room);
        line.append(&end);
        root.append(&heading);
        root.append(&note);
        root.append(&line);
        Row {
            root,
            check,
            heading,
            note,
            line,
            mark,
            picture,
            name,
            from,
            detail,
            again,
            room,
            end,
            badge,
            switch,
        }
    }

    pub fn head(&self, heading: &str) {
        say(&self.heading, heading);
    }

    pub fn show(&self, entry: &Entry, face: &Face, shows: Shows, icons: &Icons) {
        let Shows {
            mixed,
            owned,
            pictured,
        } = shows;
        let note = matches!(entry, Entry::Note { .. });
        say(&self.note, if note { &face.name } else { "" });
        self.line.set_visible(!note);
        if note {
            return;
        }
        let item = match entry {
            Entry::Item(item) => Some(item),
            _ => None,
        };
        self.name.set_text(&face.name);
        say(&self.from, if mixed { &face.from } else { "" });
        say(&self.detail, &face.detail);
        let did = match entry {
            Entry::Did(did) => Some(did),
            _ => None,
        };
        let dated = (owned || did.is_some()) && !face.room.is_empty();
        say(&self.room, if dated { &face.room } else { "" });
        let on = match entry {
            Entry::Button(button) => button.on,
            _ => None,
        };
        let badge = match on {
            Some(_) => face.badge.trim_start_matches(['■', '□', ' ']),
            None => face.badge.as_str(),
        };
        let badge = if dated { "" } else { badge };
        say(&self.badge, badge);
        self.end.set_visible(on.is_some() || !badge.is_empty());
        self.switch.set_visible(on.is_some());
        self.switch.set_active(on == Some(true));
        self.again.set_visible(did.is_some_and(Did::failed));
        self.mark.widget().set_visible(face.status.is_some());
        if let Some(status) = face.status {
            self.mark.set(status);
        }
        self.detail.set_wrap(did.is_some());
        self.detail.set_lines(if did.is_some() { LINES } else { 1 });
        match did {
            Some(_) => self.line.add_css_class("did"),
            None => self.line.remove_css_class("did"),
        }
        self.picture.root.set_visible(item.is_some() && pictured);
        if let Some(parent) = self.check.parent() {
            parent.set_visible(item.is_some());
        }
        if let Some(item) = item.filter(|_| pictured) {
            self.picture.show(item, icons);
        }
    }
}
