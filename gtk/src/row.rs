use software_core::faces::Face;
use software_core::history::Did;
use software_core::items::Entry;
use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::pango::{EllipsizeMode, WrapMode};
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::icons::{Icons, Picture};

const SIZE: i32 = 32;
const LINES: i32 = 20;
const GAP: i32 = 16;
const EDGES: i32 = 64;

#[derive(Clone, Copy)]
pub struct Shows {
    pub mixed: bool,
    pub owned: bool,
    pub pictured: bool,
    pub room: Option<i32>,
}

pub struct Row {
    pub root: gtk::Box,
    pub check: gtk::CheckButton,
    heading: gtk::Label,
    note: gtk::Label,
    line: gtk::Box,
    mark: Mark,
    picture: Picture,
    text: gtk::Box,
    title: gtk::Box,
    name: gtk::Label,
    from: gtk::Label,
    detail: gtk::Label,
    pub again: gtk::Button,
    room: gtk::Label,
    badge: gtk::Label,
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
    label.set_wrap_mode(WrapMode::WordChar);
    label
}

fn wide(widget: &gtk::Widget) -> i32 {
    widget.measure(gtk::Orientation::Horizontal, -1).1
}

fn parts(of: &gtk::Box) -> impl Iterator<Item = gtk::Widget> {
    std::iter::successors(of.first_child(), |part| part.next_sibling())
}

pub fn stack(row: &gtk::Box, gap: i32, room: Option<i32>) {
    let needs = || parts(row).map(|part| wide(&part) + gap).sum::<i32>() - gap;
    let (way, gap) = match room.is_some_and(|room| needs() > room) {
        true => (gtk::Orientation::Vertical, gap / 2),
        false => (gtk::Orientation::Horizontal, gap),
    };
    row.set_orientation(way);
    row.set_spacing(gap);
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
        let line = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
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
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Center)
            .build();
        again.add_css_class("name");
        let boxed = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        boxed.add_css_class("check");
        boxed.append(&check);
        line.append(&boxed);
        line.append(mark.widget());
        line.append(&picture.root);
        line.append(&text);
        line.append(&again);
        line.append(&room);
        line.append(&badge);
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
            text,
            title,
            name,
            from,
            detail,
            again,
            room,
            badge,
        }
    }

    pub fn head(&self, heading: &str) {
        say(&self.heading, heading);
    }

    fn fit(&self, room: Option<i32>, long: bool) {
        let grows = long || room.is_some();
        for label in [&self.name, &self.detail] {
            label.set_wrap(grows);
            label.set_lines(if grows { LINES } else { 1 });
        }
        let under = self.again.parent().as_ref() == Some(self.text.upcast_ref());
        match (under, room.is_some()) {
            (false, true) => {
                self.line.remove(&self.again);
                self.again.set_margin_top(4);
                self.text.append(&self.again);
            }
            (true, false) => {
                self.text.remove(&self.again);
                self.again.set_margin_top(0);
                self.line.insert_child_after(&self.again, Some(&self.text));
            }
            _ => {}
        }
        let own: &gtk::Widget = self.text.upcast_ref();
        let left = room.map(|room| {
            let others = parts(&self.line).filter(|part| part != own && part.get_visible());
            room - EDGES - others.map(|part| wide(&part) + GAP).sum::<i32>()
        });
        stack(&self.title, 8, left);
    }

    pub fn show(&self, entry: &Entry, face: &Face, shows: Shows, icons: &Icons) {
        let Shows {
            mixed,
            owned,
            pictured,
            room,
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
        say(&self.badge, if dated { "" } else { &face.badge });
        self.again.set_visible(did.is_some_and(Did::failed));
        self.mark.widget().set_visible(face.status.is_some());
        if let Some(status) = face.status {
            self.mark.set(status);
        }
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
        self.fit(room, did.is_some());
    }
}
