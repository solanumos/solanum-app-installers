use std::cell::RefCell;
use std::rc::Rc;

use software_core::actions::Action;
use software_core::change::Act;
use software_core::history::Did;
use software_core::items::{Details, Entry, Item};
use software_core::sizes::{listed, size};
use solanum_common::log;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio};
use solanum_common::words::t;

use crate::icons::{Icon, Icons};
use crate::row::{caption, say};
use crate::shot::Shot;

const WIDE: i32 = 340;
const BIG: i32 = 56;

pub struct Pane {
    pub root: gtk::ScrolledWindow,
    pub shot: Rc<Shot>,
    icon: Icon,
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
    home: gtk::Button,
    address: gtk::Label,
    last: RefCell<Option<Entry>>,
}

fn wrapped(class: &str) -> gtk::Label {
    let label = caption("", class);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    label
}

fn maker(details: &Details) -> String {
    match details.verified {
        Some(true) => t("Put on Flathub by its makers", &[]),
        Some(false) => t("Put on Flathub by someone other than its makers", &[]),
        None => String::new(),
    }
}

fn holds(item: &Item, details: &Details) -> String {
    let download = match details.download {
        bytes if bytes > 0 && !item.installed => {
            t("%s to download, plus what it needs", &[&size(bytes)])
        }
        _ => String::new(),
    };
    let packages = match details.packages.as_slice() {
        [only] if *only == item.key.id => String::new(),
        [] => String::new(),
        names => t("Its packages: %s", &[&listed(names)]),
    };
    let parts = [packages, download];
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(". ")
}

fn went(did: &Did) -> String {
    let lines: Vec<&str> = std::iter::once(did.why.as_str())
        .chain(did.notes.iter().map(String::as_str))
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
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

fn head(icon: &gtk::Image, words: [&gtk::Label; 2]) -> gtk::Box {
    let names = gtk::Box::new(gtk::Orientation::Vertical, 4);
    names.set_valign(gtk::Align::Center);
    words.into_iter().for_each(|label| names.append(label));
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    head.append(icon);
    head.append(&names);
    head
}

fn home(address: &gtk::Label) -> gtk::Button {
    address.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let home = gtk::Button::builder().child(address).build();
    home.add_css_class("name");
    home.set_halign(gtk::Align::Start);
    let own = address.clone();
    home.connect_clicked(move |_| open(&own.text()));
    home
}

impl Pane {
    pub fn new(icons: Icons) -> Pane {
        let icon = Icon::new(BIG);
        let (name, detail) = (wrapped("title"), wrapped("help"));
        let head = head(&icon.image, [&name, &detail]);
        let buttons = gtk::Box::new(gtk::Orientation::Vertical, 8);
        buttons.set_halign(gtk::Align::Start);
        let (facts, maker) = (wrapped("help"), wrapped("help"));
        let (about, holds) = (wrapped("about"), wrapped("help"));
        let command = wrapped("code");
        command.set_selectable(true);
        let shot = Shot::new();
        let address = caption("", "address");
        let home = home(&address);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
        column.add_css_class("pane");
        let parts: [&gtk::Widget; 9] = [
            head.upcast_ref(),
            facts.upcast_ref(),
            maker.upcast_ref(),
            buttons.upcast_ref(),
            command.upcast_ref(),
            shot.root.upcast_ref(),
            about.upcast_ref(),
            holds.upcast_ref(),
            home.upcast_ref(),
        ];
        parts.into_iter().for_each(|part| column.append(part));
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .width_request(WIDE)
            .hexpand(false)
            .child(&column)
            .build();
        Pane {
            root,
            shot,
            icon,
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
            address,
            last: RefCell::default(),
        }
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
        self.icon.image.set_visible(item.is_some());
        if let Some(item) = item {
            self.icon.show(item, &self.icons);
        }
        let face = entry.map(|entry| entry.face(marked)).unwrap_or_default();
        self.name.set_text(&face.name);
        say(&self.detail, &face.detail);
        let facts = item.map(|item| item.facts(&Details::default()));
        say(&self.facts, &facts.unwrap_or(face.badge));
        for label in [&self.maker, &self.about, &self.holds, &self.command] {
            say(label, "");
        }
        self.home.set_visible(false);
        match entry {
            Some(Entry::Did(did)) => {
                say(&self.detail, &went(did));
                say(&self.command, &did.again().unwrap_or_default());
            }
            Some(Entry::Database(database)) => {
                say(
                    &self.command,
                    database.address.as_deref().unwrap_or_default(),
                );
            }
            _ => {}
        }
        if item.is_none() {
            self.shot.offer(&[]);
        }
    }

    pub fn fill(&self, item: &Item, details: &Details) {
        say(&self.facts, &item.facts(details));
        say(&self.maker, &maker(details));
        say(&self.about, &details.about);
        say(&self.holds, &holds(item, details));
        self.address.set_text(&details.homepage);
        self.home.set_visible(!details.homepage.is_empty());
        self.shot.offer(&details.shots);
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
        for (at, label) in labels.iter().enumerate() {
            let button = gtk::Button::with_label(label);
            let pressed = pressed.clone();
            button.connect_clicked(move |_| pressed(at));
            self.buttons.append(&button);
        }
        self.buttons.set_visible(!labels.is_empty());
        self.offered.replace(labels);
        let first = self.buttons.first_child().filter(|_| held);
        held && !first.is_some_and(|button| button.grab_focus())
    }
}
