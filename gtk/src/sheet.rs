use software_core::keys::{Own, sheet};
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::row::caption;

const OWN: Own = Own {
    enter: "Do what the row's first button says, or run what you marked",
    across: "Show an app's screenshots, or in a narrow window everything about it",
    tab: "Go between the rows, the buttons and the pages",
};

pub fn caps(keys: &str) -> gtk::Box {
    let caps = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for key in keys.split_whitespace() {
        caps.append(&caption(&key.replace('_', " "), "key"));
    }
    caps
}

fn table() -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .column_spacing(24)
        .row_spacing(8)
        .build();
    for (at, (keys, does)) in sheet(&OWN).iter().enumerate() {
        let caps = caps(keys);
        caps.set_valign(gtk::Align::Center);
        grid.attach(&caps, 0, at as i32, 1, 1);
        grid.attach(&caption(does, "does"), 1, at as i32, 1, 1);
    }
    grid
}

pub fn open(parent: &gtk::ApplicationWindow) {
    let window: gtk::Window = glib::Object::builder()
        .property("accessible-role", gtk::AccessibleRole::Dialog)
        .property("transient-for", parent)
        .property("destroy-with-parent", true)
        .property("modal", true)
        .property("resizable", false)
        .property("title", t("Keys", &[]))
        .build();
    window.add_css_class("dialog");
    let back = gtk::Button::with_label(&t("Close", &[]));
    back.set_halign(gtk::Align::End);
    let closes = window.downgrade();
    back.connect_clicked(move |_| {
        if let Some(window) = closes.upgrade() {
            window.close();
        }
    });
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.append(&caption(&t("Keys", &[]), "title"));
    column.append(&table());
    column.append(&back);
    window.set_child(Some(&column));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let closes = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        let leaving = matches!(key, gdk::Key::Escape | gdk::Key::question);
        let window = closes.upgrade().filter(|_| leaving);
        if let Some(window) = &window {
            window.close();
        }
        glib::Propagation::from(window.is_some())
    });
    window.add_controller(keys);
    window.present();
    back.grab_focus();
}
