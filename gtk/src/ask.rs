use std::cell::RefCell;
use std::rc::Rc;

use software_core::desk::{Question, Then};
use solanum_common::events::Event;
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::row::caption;

const EDGES: i32 = 128;
const LEAST: i32 = 480;
const LINE: i32 = 40;

type Done = Rc<RefCell<Option<Box<dyn FnOnce(bool)>>>>;

fn answered(done: &Done, window: &gtk::Window, agreed: bool) {
    let done = done.take();
    if let Some(done) = done {
        done(agreed);
    }
    window.close();
}

fn dialog(parent: &gtk::ApplicationWindow, text: &str) -> gtk::Window {
    let window: gtk::Window = glib::Object::builder()
        .property("accessible-role", gtk::AccessibleRole::Dialog)
        .property("transient-for", parent)
        .property("destroy-with-parent", true)
        .property("modal", true)
        .property("resizable", false)
        .property("title", text)
        .build();
    window.add_css_class("dialog");
    window
}

fn words(text: &str, class: &str) -> gtk::Label {
    let label = caption(text, class);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(1);
    label
}

fn tall(widget: &impl IsA<gtk::Widget>, width: i32) -> i32 {
    widget.measure(gtk::Orientation::Vertical, width).1
}

fn room(parent: &gtk::ApplicationWindow) -> i32 {
    let surface = parent.surface();
    let monitor = surface.and_then(|surface| surface.display().monitor_at_surface(&surface));
    monitor.map_or(LEAST, |monitor| monitor.geometry().height())
}

fn fit(view: &gtk::ScrolledWindow, said: &gtk::Box, room: i32) {
    let wide = said.measure(gtk::Orientation::Horizontal, -1).0;
    let high = tall(said, wide);
    if high > room {
        said.add_css_class("long");
    }
    view.set_min_content_height(high.min(room.max(LINE)));
}

fn scrolled(key: gdk::Key, page: f64) -> Option<f64> {
    let line = f64::from(LINE);
    match key {
        gdk::Key::Up | gdk::Key::KP_Up => Some(-line),
        gdk::Key::Down | gdk::Key::KP_Down => Some(line),
        gdk::Key::Page_Up | gdk::Key::KP_Page_Up => Some(line - page),
        gdk::Key::Page_Down | gdk::Key::KP_Page_Down => Some(page - line),
        _ => None,
    }
}

fn button(word: &str, done: &Done, window: &gtk::Window, agreed: bool) -> gtk::Button {
    let button = gtk::Button::with_label(word);
    let (done, window) = (done.clone(), window.downgrade());
    button.connect_clicked(move |_| {
        if let Some(window) = window.upgrade() {
            answered(&done, &window, agreed);
        }
    });
    button
}

pub fn agree(
    parent: &gtk::ApplicationWindow,
    question: Question,
    agreed: impl FnOnce(Then) + 'static,
) {
    let window = dialog(parent, &question.text);
    let then = question.then;
    let done: Done = Rc::new(RefCell::new(Some(Box::new(move |yes| {
        if yes {
            agreed(then);
        }
    }))));
    let said = gtk::Box::new(gtk::Orientation::Vertical, 0);
    said.add_css_class("asks");
    let end = question.text.find("? ").map(|at| at + 1);
    let (asks, rest) = question.text.split_at(end.unwrap_or(question.text.len()));
    said.append(&words(asks, "question"));
    let rest = Some(rest.trim()).filter(|rest| !rest.is_empty());
    let lines = question.lines.iter().map(String::as_str);
    for line in rest.into_iter().chain(lines) {
        said.append(&words(line, "rest"));
    }
    let view = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .overlay_scrolling(false)
        .child(&said)
        .build();
    view.vscrollbar().add_css_class("edge");
    let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    column.append(&view);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    buttons.add_css_class("buttons");
    buttons.set_halign(gtk::Align::End);
    let back = button(&t("Go back", &[]), &done, &window, false);
    buttons.append(&back);
    let go = button(&question.go, &done, &window, true);
    if !question.risky {
        go.add_css_class("main");
    }
    buttons.append(&go);
    column.append(&buttons);
    window.set_child(Some(&column));
    fit(&view, &said, room(parent) - tall(&buttons, -1) - EDGES);
    let along = view.vadjustment();
    let keys = gtk::EventControllerKey::new();
    let (leaves, own) = (done.clone(), window.downgrade());
    keys.connect_key_pressed(move |_, key, _, _| {
        if let Some(by) = scrolled(key, along.page_size()) {
            along.set_value(along.value() + by);
            return glib::Propagation::Stop;
        }
        let window = own.upgrade().filter(|_| key == gdk::Key::Escape);
        if let Some(window) = &window {
            answered(&leaves, window, false);
        }
        glib::Propagation::from(window.is_some())
    });
    window.add_controller(keys);
    window.connect_close_request(move |_| {
        let done = done.take();
        if let Some(done) = done {
            done(false);
        }
        glib::Propagation::Proceed
    });
    window.present();
    let first = if question.risky { back } else { go };
    first.grab_focus();
}

pub fn answer(
    parent: &gtk::ApplicationWindow,
    event: &Event,
    answered: impl FnOnce(String) + 'static,
) {
    let items = event.items.clone();
    let words: Vec<&str> = event.items.iter().skip(1).map(String::as_str).collect();
    look::choose(parent, &event.text, &words, move |at| {
        let chosen = at.map_or(0, |at| at + 1);
        answered(items.get(chosen).cloned().unwrap_or_default());
    });
}
