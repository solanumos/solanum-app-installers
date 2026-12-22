use std::cell::RefCell;
use std::rc::Rc;

use software_core::actions::Action;
use software_core::change::Act;
use software_core::items::{Details, Entry, Item};
use software_core::sizes::UNITS;
use solanum_common::log;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio, glib};
use solanum_common::words::t;

use crate::icons::{Icons, Picture};
use crate::row::{caption, say};
use crate::shot::Shot;

pub const WIDE: i32 = 344;
const ROOM: i32 = 288;
const GAP: i32 = 8;
const BIG: i32 = 56;

pub struct Pane {
    pub root: gtk::ScrolledWindow,
    pub shot: Rc<Shot>,
    pub back: gtk::Button,
    picture: Picture,
    icons: Icons,
    name: gtk::Label,
    detail: gtk::Label,
    facts: gtk::Label,
    maker: gtk::Label,
    buttons: gtk::Box,
    offered: RefCell<Vec<String>>,
    command: gtk::Label,
    about: gtk::Label,
    holds: gtk::Label,
    home: Home,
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
        words.set_wrap_mode(gtk::pango::WrapMode::WordChar);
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
        let (name, detail) = (wrapped("title"), wrapped("help"));
        let names = gtk::Box::new(gtk::Orientation::Vertical, 4);
        names.append(&name);
        names.append(&detail);
        let back = gtk::Button::with_label(&t("Go back", &[]));
        back.add_css_class("name");
        back.set_valign(gtk::Align::Start);
        back.set_visible(false);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        head.append(&picture.root);
        head.append(&names);
        head.append(&back);
        let (facts, maker) = (wrapped("help"), wrapped("help"));
        let said = gtk::Box::new(gtk::Orientation::Vertical, 8);
        said.append(&head);
        said.append(&facts);
        said.append(&maker);
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
        buttons.set_halign(gtk::Align::Start);
        let (about, holds) = (wrapped("about"), wrapped("help"));
        let command = wrapped("code");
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
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .overlay_scrolling(false)
            .width_request(WIDE)
            .hexpand(false)
            .child(&column)
            .build();
        root.add_css_class("beside");
        Pane {
            root,
            shot,
            back,
            picture,
            icons,
            name,
            detail,
            facts,
            maker,
            buttons,
            offered: RefCell::default(),
            command,
            about,
            holds,
            home,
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
            self.root.vadjustment().set_value(0.0);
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
        say(&self.detail, &face.detail);
        let facts = item.map(|item| facts(item, &Details::default()));
        say(&self.facts, &facts.unwrap_or(face.badge));
        for label in [&self.maker, &self.about, &self.holds, &self.command] {
            say(label, "");
        }
        self.home.show("");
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

    fn line_up(&self, buttons: &[gtk::Button]) {
        let wide = |button: &gtk::Button| button.measure(gtk::Orientation::Horizontal, -1).1;
        let gaps = GAP * (buttons.len() as i32 - 1);
        let fits = buttons.iter().map(wide).sum::<i32>() + gaps <= ROOM;
        self.buttons.set_orientation(match fits {
            true => gtk::Orientation::Horizontal,
            false => gtk::Orientation::Vertical,
        });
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
        let mut buttons = Vec::new();
        for (at, action) in actions.iter().enumerate() {
            let button = gtk::Button::with_label(&action.label);
            if at == 0 && !action.does.removes() {
                button.add_css_class("main");
            }
            let pressed = pressed.clone();
            button.connect_clicked(move |_| pressed(at));
            self.buttons.append(&button);
            buttons.push(button);
        }
        self.line_up(&buttons);
        self.buttons.set_visible(!labels.is_empty());
        self.offered.replace(labels);
        let first = self.buttons.first_child().filter(|_| held);
        held && !first.is_some_and(|button| button.grab_focus())
    }
}
