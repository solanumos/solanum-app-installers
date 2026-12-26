use software_core::faces::Face;
use software_core::history::{Did, Outcome};
use software_core::items::Entry;
use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::pango::{AttrInt, AttrList, EllipsizeMode, WrapMode};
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
    pub ruled: bool,
    pub checked: bool,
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
    parts: gtk::Box,
    boxed: gtk::Box,
    found: Found,
    picture: Picture,
    text: gtk::Box,
    title: gtk::Box,
    name: gtk::Label,
    from: gtk::Label,
    detail: gtk::Label,
    offers: gtk::Box,
    pub offer: gtk::Button,
    pub remove: gtk::Button,
    room: gtk::Label,
    badge: gtk::Label,
}

pub struct Found {
    pub root: gtk::Box,
    mark: Mark,
}

pub fn caption(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label
}

pub fn exact(label: &gtk::Label) {
    let whole = AttrList::new();
    whole.insert(AttrInt::new_insert_hyphens(false));
    label.set_attributes(Some(&whole));
    label.set_wrap_mode(WrapMode::WordChar);
}

fn one_line(class: &str) -> gtk::Label {
    let label = caption("", class);
    label.set_ellipsize(EllipsizeMode::End);
    label.set_wrap_mode(WrapMode::WordChar);
    label
}

fn flat() -> gtk::Button {
    let button = gtk::Button::builder()
        .focusable(false)
        .halign(gtk::Align::Start)
        .build();
    button.add_css_class("flat");
    button
}

fn wide(widget: &gtk::Widget) -> i32 {
    widget.measure(gtk::Orientation::Horizontal, -1).1
}

fn shown(of: &gtk::Box) -> impl Iterator<Item = gtk::Widget> {
    let all = std::iter::successors(of.first_child(), |part| part.next_sibling());
    all.filter(|part| part.get_visible())
}

pub fn stack(row: &gtk::Box, gap: i32, room: Option<i32>) {
    let needs = || shown(row).map(|part| wide(&part) + gap).sum::<i32>() - gap;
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

pub fn typed(label: &gtk::Label) {
    label.set_direction(gtk::TextDirection::Ltr);
}

pub fn lead(button: &impl IsA<gtk::Widget>, leads: bool) {
    match leads {
        true => button.add_css_class("main"),
        false => button.remove_css_class("main"),
    }
}

impl Found {
    pub fn new() -> Found {
        let mark = Mark::new(Status::NotRun);
        mark.widget().set_halign(gtk::Align::Start);
        mark.widget().add_css_class("chip");
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("found");
        root.append(mark.widget());
        Found { root, mark }
    }

    pub fn show(&self, status: Status) {
        self.mark.set(status);
    }

    fn went(&self, outcome: Outcome) {
        self.show(outcome.status());
        if outcome == Outcome::NotRun {
            let (mark, told) = (self.mark.widget(), outcome.told());
            if let Some(word) = mark.last_child().and_downcast::<gtk::Label>() {
                word.set_text(&told);
            }
            mark.update_property(&[gtk::accessible::Property::Label(&told)]);
        }
    }
}

impl Row {
    pub fn new() -> Row {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let (heading, note) = (caption("", "heading"), caption("", "help"));
        note.set_wrap(true);
        let check = gtk::CheckButton::builder()
            .focusable(false)
            .can_target(false)
            .valign(gtk::Align::Center)
            .build();
        let boxed = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        boxed.add_css_class("check");
        boxed.append(&check);
        let found = Found::new();
        let picture = Picture::or_letter(SIZE);
        let (name, from) = (one_line("label"), caption("", "word"));
        exact(&name);
        from.add_css_class("whose");
        let title = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        title.append(&name);
        title.append(&from);
        let detail = one_line("help");
        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text.add_css_class("text");
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        text.append(&title);
        text.append(&detail);
        let (room, badge) = (caption("", "detail"), caption("", "word"));
        let (offer, remove) = (flat(), flat());
        let offers = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        offers.set_halign(gtk::Align::Start);
        offers.set_valign(gtk::Align::Center);
        offers.append(&offer);
        offers.append(&remove);
        let parts = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
        parts.append(&boxed);
        parts.append(&found.root);
        parts.append(&picture.root);
        parts.append(&text);
        parts.append(&offers);
        parts.append(&room);
        parts.append(&badge);
        let line = gtk::Box::new(gtk::Orientation::Vertical, 0);
        line.add_css_class("line");
        line.append(&parts);
        root.append(&heading);
        root.append(&note);
        root.append(&line);
        Row {
            root,
            check,
            heading,
            note,
            line,
            parts,
            boxed,
            found,
            picture,
            text,
            title,
            name,
            from,
            detail,
            offers,
            offer,
            remove,
            room,
            badge,
        }
    }

    pub fn head(&self, heading: &str, first: bool) {
        say(&self.heading, heading);
        match first {
            true => self.heading.add_css_class("first"),
            false => self.heading.remove_css_class("first"),
        }
    }

    fn fit(&self, room: Option<i32>, long: bool) {
        let grows = long || room.is_some();
        for label in [&self.name, &self.detail] {
            label.set_wrap(grows);
            label.set_lines(if grows { LINES } else { 1 });
        }
        let under = self.offers.parent().as_ref() == Some(self.text.upcast_ref());
        match (under, room.is_some()) {
            (false, true) => {
                self.parts.remove(&self.offers);
                self.offers.set_margin_top(4);
                self.text.append(&self.offers);
            }
            (true, false) => {
                self.text.remove(&self.offers);
                self.offers.set_margin_top(0);
                self.parts
                    .insert_child_after(&self.offers, Some(&self.text));
            }
            _ => {}
        }
        let own: &gtk::Widget = self.text.upcast_ref();
        let left = room.map(|room| {
            let others = shown(&self.parts).filter(|part| part != own);
            room - EDGES - others.map(|part| wide(&part) + GAP).sum::<i32>()
        });
        stack(&self.title, 8, left);
        stack(&self.offers, 8, left);
    }

    fn mark(&self, did: Option<&Did>) {
        self.found.root.set_visible(did.is_some());
        if let Some(did) = did {
            self.found.went(did.outcome);
        }
    }

    pub fn show(&self, entry: &Entry, face: &Face, shows: Shows, icons: &Icons) {
        let note = matches!(entry, Entry::Note { .. });
        say(&self.note, if note { &face.name } else { "" });
        self.line.set_visible(!note);
        if note {
            return;
        }
        let (item, did) = match entry {
            Entry::Item(item) => (Some(item), None),
            Entry::Did(did) => (None, Some(did)),
            _ => (None, None),
        };
        self.mark(did);
        self.name.set_text(&face.name);
        say(&self.from, if shows.mixed { &face.from } else { "" });
        say(&self.detail, &face.detail);
        let dated = (shows.owned || did.is_some()) && !face.room.is_empty();
        say(&self.room, if dated { &face.room } else { "" });
        let badge = match entry {
            Entry::Database(database) if database.running => {
                format!("■ {}", t("Running", &[]))
            }
            _ => face.badge.clone(),
        };
        say(&self.badge, if dated { "" } else { &badge });
        let ended = did.filter(|did| did.outcome != Outcome::Running);
        let offers = ended.map(|_| entry.actions()).unwrap_or_default();
        self.offers.set_visible(!offers.is_empty());
        for (at, button) in [&self.offer, &self.remove].into_iter().enumerate() {
            let offered = offers.get(at);
            button.set_visible(offered.is_some());
            button.set_label(offered.map_or("", |offered| offered.label.as_str()));
        }
        match shows.ruled {
            true => self.line.add_css_class("ruled"),
            false => self.line.remove_css_class("ruled"),
        }
        let pictured = item.filter(|_| shows.pictured);
        self.picture.root.set_visible(pictured.is_some());
        if let Some(item) = pictured {
            self.picture.show(item, icons);
        }
        self.boxed.set_visible(shows.checked);
        let changes = item.is_some_and(|item| !item.acts().is_empty());
        self.check.set_visible(changes);
        self.found.root.set_valign(match face.detail.is_empty() {
            true => gtk::Align::Center,
            false => gtk::Align::Start,
        });
        self.fit(shows.room, did.is_some());
    }
}
