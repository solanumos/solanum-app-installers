use std::cell::{Cell, RefCell};
use std::rc::Rc;

use software_core::actions::Action;
use software_core::change::Act;
use software_core::items::{Details, Entry, Item};
use software_core::sizes::UNITS;
use solanum_common::log;
use solanum_common::look::Slide;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio, glib};
use solanum_common::words::t;

use crate::icons::{Icons, Picture};
use crate::row::{caption, exact, lead, say, stack, typed};
use crate::shot::Shot;

pub const WIDE: i32 = 344;
pub const ROOM: i32 = 288;
const BIG: i32 = 56;
const GAP: i32 = 16;

pub struct Pane {
    pub root: gtk::Overlay,
    pub shot: Rc<Shot>,
    pub back: gtk::Button,
    room: Cell<i32>,
    top: gtk::Box,
    head: gtk::Box,
    picture: Picture,
    icons: Icons,
    name: gtk::Label,
    detail: gtk::Label,
    facts: gtk::Label,
    maker: gtk::Label,
    buttons: gtk::Box,
    offered: RefCell<Vec<String>>,
    removes: Cell<bool>,
    command: gtk::Label,
    about: gtk::Label,
    holds: gtk::Label,
    home: Home,
    slide: Slide,
    last: RefCell<Option<Entry>>,
}

struct Home {
    button: gtk::Button,
    words: gtk::Label,
    address: Rc<RefCell<String>>,
}

fn wrapped(class: &str) -> gtk::Label {
    let label = caption("", class);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    label
}

fn open(address: &str) {
    let (context, stops) = (gio::AppLaunchContext::NONE, gio::Cancellable::NONE);
    let own = address.to_string();
    gio::AppInfo::launch_default_for_uri_async(address, context, stops, move |opened| {
        if let Err(error) = opened {
            log::warn(format_args!("{own} doesn't open: {error}"));
        }
    });
}

fn bare(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    rest.trim_end_matches('/')
}

fn facts(item: &Item, details: &Details) -> String {
    let facts = item.facts(details).replace(" · ", "\u{a0}· ");
    UNITS.iter().fold(facts, |facts, unit| {
        facts.replace(&format!(" {unit}"), &format!("\u{a0}{unit}"))
    })
}

impl Home {
    fn new() -> Home {
        let words = caption("", "address");
        words.set_wrap(true);
        exact(&words);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        inner.append(&words);
        let button: gtk::Button = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Link)
            .property("child", &inner)
            .build();
        button.add_css_class("link");
        let address: Rc<RefCell<String>> = Rc::default();
        let own = address.clone();
        button.connect_clicked(move |_| open(&own.borrow()));
        Home {
            button,
            words,
            address,
        }
    }

    fn show(&self, address: &str) {
        let shown = bare(address);
        self.address.replace(address.to_string());
        self.words.set_text(shown);
        let long = self.words.create_pango_layout(Some(shown)).pixel_size().0 > ROOM;
        self.words.set_hexpand(long);
        self.words.set_max_width_chars(if long { 1 } else { -1 });
        self.button.set_halign(match long {
            true => gtk::Align::Fill,
            false => gtk::Align::Start,
        });
        self.button
            .update_property(&[gtk::accessible::Property::Label(shown)]);
        self.button.set_tooltip_text(Some(address));
        self.button.set_visible(!shown.is_empty());
    }
}

impl Pane {
    pub fn new(icons: Icons) -> Pane {
        let picture = Picture::new(BIG);
        picture.root.set_valign(gtk::Align::Start);
        let (name, detail) = (wrapped("title"), wrapped("help"));
        exact(&name);
        let names = gtk::Box::new(gtk::Orientation::Vertical, 4);
        names.append(&name);
        names.append(&detail);
        let back = gtk::Button::with_label(&t("Go back", &[]));
        back.add_css_class("flat");
        back.set_halign(gtk::Align::Start);
        back.set_valign(gtk::Align::Start);
        back.set_visible(false);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
        head.append(&picture.root);
        head.append(&names);
        let top = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
        top.append(&head);
        top.append(&back);
        let (facts, maker) = (wrapped("help"), wrapped("help"));
        let said = gtk::Box::new(gtk::Orientation::Vertical, 8);
        said.append(&top);
        said.append(&facts);
        said.append(&maker);
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.set_halign(gtk::Align::Start);
        let (about, holds) = (wrapped("about"), wrapped("help"));
        let command = wrapped("code");
        exact(&command);
        typed(&command);
        command.set_selectable(true);
        let shot = Shot::new(ROOM - 2);
        let home = Home::new();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
        column.add_css_class("pane");
        let parts: [&gtk::Widget; 7] = [
            said.upcast_ref(),
            buttons.upcast_ref(),
            command.upcast_ref(),
            shot.root.upcast_ref(),
            about.upcast_ref(),
            holds.upcast_ref(),
            home.button.upcast_ref(),
        ];
        parts.into_iter().for_each(|part| column.append(part));
        let slide = Slide::new(&column);
        let root = slide.widget().clone();
        root.set_width_request(WIDE);
        root.set_hexpand(false);
        root.add_css_class("beside");
        Pane {
            root,
            shot,
            back,
            room: Cell::new(ROOM),
            top,
            head,
            picture,
            icons,
            name,
            detail,
            facts,
            maker,
            buttons,
            offered: RefCell::default(),
            removes: Cell::new(false),
            command,
            about,
            holds,
            home,
            slide,
            last: RefCell::default(),
        }
    }

    pub fn whole(&self, whole: bool) {
        self.back.set_visible(whole);
        self.root.set_hexpand(whole);
        match whole {
            true => self.root.add_css_class("whole"),
            false => self.root.remove_css_class("whole"),
        }
    }

    pub fn fit(&self, room: i32) {
        self.room.set(room);
        let wide = |word: &str| self.name.create_pango_layout(Some(word)).pixel_size().0;
        let name = self.name.text().split(' ').map(wide).max().unwrap_or(0);
        let pictured = self.picture.root.get_visible();
        let picture = if pictured { BIG + GAP } else { 0 };
        let back = self.back.measure(gtk::Orientation::Horizontal, -1).1 + GAP;
        let above = self.back.get_visible() && picture + name + back > room;
        let (way, before) = match above {
            true => (gtk::Orientation::Vertical, None),
            false => (gtk::Orientation::Horizontal, Some(&self.head)),
        };
        self.top.set_orientation(way);
        self.top.reorder_child_after(&self.back, before);
        stack(&self.buttons, 8, Some(room));
        self.shot.fit(room);
    }

    pub fn enter(&self) -> bool {
        let into = gtk::DirectionType::TabForward;
        self.buttons.child_focus(into) || self.root.child_focus(into)
    }

    fn turned_to(&self, entry: Option<&Entry>) {
        let last = self.last.replace(entry.cloned());
        let again = last
            .zip(entry)
            .is_some_and(|(last, entry)| last.same(entry));
        if !again {
            self.shot.offer(&[]);
            self.slide.to(0.0);
        }
    }

    pub fn show(&self, entry: Option<&Entry>, marked: Option<Act>) {
        self.turned_to(entry);
        let item = match entry {
            Some(Entry::Item(item)) => Some(item),
            _ => None,
        };
        match item {
            Some(item) => self.picture.show(item, &self.icons),
            None => self.picture.root.set_visible(false),
        }
        let face = entry.map(|entry| entry.face(marked)).unwrap_or_default();
        self.name.set_text(&face.name);
        let (detail, home) = match entry {
            Some(Entry::Button(button)) => (button.press.more().unwrap_or(face.detail), ""),
            Some(Entry::Site(site)) => (String::new(), site.address.as_str()),
            _ => (face.detail, ""),
        };
        say(&self.detail, &detail);
        let facts = item.map(|item| facts(item, &Details::default()));
        say(&self.facts, &facts.unwrap_or(face.badge));
        for label in [&self.maker, &self.about, &self.holds, &self.command] {
            say(label, "");
        }
        self.home.show(home);
        if let Some(Entry::Database(database)) = entry {
            let address = database.address.as_deref();
            say(&self.command, address.unwrap_or_default());
        }
        if item.is_none() {
            self.shot.offer(&[]);
        }
    }

    pub fn fill(&self, item: &Item, details: &Details) {
        say(&self.facts, &facts(item, details));
        say(&self.maker, &details.maker());
        say(&self.about, &details.about);
        say(&self.holds, &item.holds(details));
        self.home.show(&details.homepage);
        self.shot.offer(&details.shots);
    }

    pub fn lead(&self, leads: bool) {
        if let Some(first) = self.buttons.first_child() {
            lead(&first, leads && !self.removes.get());
        }
    }

    pub fn offer(&self, actions: &[Action], pressed: impl Fn(usize) + Clone + 'static) -> bool {
        let labels: Vec<String> = actions.iter().map(|action| action.label.clone()).collect();
        if *self.offered.borrow() == labels {
            return false;
        }
        let focus = self.buttons.root().and_then(|root| root.focus());
        let held = focus.is_some_and(|focus| focus.is_ancestor(&self.buttons));
        while let Some(button) = self.buttons.first_child() {
            self.buttons.remove(&button);
        }
        for (at, action) in actions.iter().enumerate() {
            let button = gtk::Button::with_label(&action.label);
            let pressed = pressed.clone();
            button.connect_clicked(move |_| pressed(at));
            self.buttons.append(&button);
        }
        stack(&self.buttons, 8, Some(self.room.get()));
        self.buttons.set_visible(!labels.is_empty());
        self.offered.replace(labels);
        let removes = actions.first().is_some_and(|first| first.does.removes());
        self.removes.set(removes);
        let first = self.buttons.first_child().filter(|_| held);
        held && !first.is_some_and(|button| button.grab_focus())
    }
}
