use std::rc::Rc;

use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;

use crate::row::{caption, stack};

const EDGES: i32 = 64;
const LEAST: i32 = 16;
const WIDE: i32 = 56;
const START: &str = "https://";

pub struct Form {
    pub root: gtk::Box,
    name: gtk::Entry,
    address: gtk::Entry,
    icon: gtk::Entry,
    add: gtk::Button,
    back: gtk::Button,
    buttons: gtk::Box,
}

pub struct Wanted {
    pub name: String,
    pub address: String,
    pub icon: String,
}

fn field(root: &gtk::Box, label: &str, hint: &str) -> gtk::Entry {
    let entry = gtk::Entry::builder()
        .placeholder_text(hint)
        .width_chars(LEAST)
        .max_width_chars(WIDE)
        .build();
    entry.update_property(&[gtk::accessible::Property::Label(label)]);
    let part = gtk::Box::new(gtk::Orientation::Vertical, 8);
    part.append(&caption(label, "heading"));
    part.append(&entry);
    root.append(&part);
    entry
}

impl Form {
    pub fn new() -> Rc<Form> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 16);
        root.add_css_class("form");
        root.set_halign(gtk::Align::Start);
        root.set_visible(false);
        let name = field(&root, &t("Name", &[]), &t("Mail", &[]));
        let address = field(&root, &t("Address", &[]), "https://mail.example.org");
        let own = t(
            "A picture or an icon's name; left empty, the site's own",
            &[],
        );
        let icon = field(&root, &t("Icon", &[]), &own);
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let back = gtk::Button::with_label(&t("Go back", &[]));
        let add = gtk::Button::with_label(&t("Add the web app", &[]));
        add.add_css_class("main");
        buttons.append(&back);
        buttons.append(&add);
        root.append(&buttons);
        Rc::new(Form {
            root,
            name,
            address,
            icon,
            add,
            back,
            buttons,
        })
    }

    pub fn fit(&self, room: i32) {
        stack(&self.buttons, 8, Some(room - EDGES));
    }

    fn wanted(&self) -> Wanted {
        let text = |entry: &gtk::Entry| entry.text().trim().to_string();
        Wanted {
            name: text(&self.name),
            address: text(&self.address),
            icon: text(&self.icon),
        }
    }

    pub fn on_end(self: &Rc<Self>, ended: impl Fn(Option<Wanted>) + Clone + 'static) {
        let leaves = ended.clone();
        self.back.connect_clicked(move |_| leaves(None));
        let (form, adds) = (Rc::downgrade(self), ended.clone());
        self.add.connect_clicked(move |_| {
            if let Some(form) = form.upgrade() {
                adds(Some(form.wanted()));
            }
        });
        for entry in [&self.name, &self.address, &self.icon] {
            let (form, adds) = (Rc::downgrade(self), ended.clone());
            entry.connect_activate(move |_| {
                if let Some(form) = form.upgrade() {
                    adds(Some(form.wanted()));
                }
            });
        }
    }

    pub fn open(&self) {
        self.name.set_text("");
        self.address.set_text(START);
        self.icon.set_text("");
        self.root.set_visible(true);
        self.name.grab_focus();
    }

    pub fn close(&self) {
        self.root.set_visible(false);
    }
}
