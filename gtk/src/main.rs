mod act;
mod ask;
mod choice;
mod form;
mod frame;
mod front;
mod icons;
mod lines;
mod list;
mod lone;
mod notice;
mod pane;
mod row;
mod running;
mod sheet;
mod shot;
mod slide;
mod tray;
mod window;

use std::cell::RefCell;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::rc::Rc;

use software_core::pages::Page;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio, glib};
use solanum_common::words::t;
use solanum_common::{log, look, words};

use window::Window;

const ID: &str = "org.solanumos.Software";
const USAGE: &str = "usage: solanum-software-gtk [open PAGE [THING]]";
const FAILED: i32 = 1;
const REFUSED: i32 = 2;
const READERS: &str = "GTK_A11Y";
const BUS_WAIT: i32 = 3000;

thread_local! {
    static OPEN: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Place {
    page: Option<Page>,
    thing: Option<String>,
}

fn open() -> Option<Rc<Window>> {
    OPEN.with(|open| open.borrow().clone())
}

fn readers_bus() -> bool {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE);
    let name = "org.a11y.Bus";
    bus.is_ok_and(|bus| {
        bus.call_sync(
            Some(name),
            "/org/a11y/bus",
            name,
            "GetAddress",
            None,
            None,
            gio::DBusCallFlags::NONE,
            BUS_WAIT,
            gio::Cancellable::NONE,
        )
        .is_ok()
    })
}

fn without_readers() {
    if std::env::var_os(READERS).is_some() || readers_bus() {
        return;
    }
    let again = std::env::current_exe().map(|program| {
        Command::new(program)
            .args(std::env::args_os().skip(1))
            .env(READERS, "none")
            .exec()
    });
    log::warn(format_args!(
        "there's no accessibility bus, and Software couldn't start without one: {}",
        again.unwrap_or_else(|error| error)
    ));
}

fn place(args: Vec<OsString>) -> Result<Place, String> {
    let words: Vec<String> = args
        .iter()
        .skip(1)
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words.as_slice() {
        [] => Ok(Place::default()),
        ["open", page, thing @ ..] if thing.len() <= 1 => match Page::named(page) {
            Some(page) => Ok(Place {
                page: Some(page),
                thing: thing.first().map(|thing| thing.to_string()),
            }),
            None => Err(t("There's no page %s", &[page])),
        },
        _ => Err(USAGE.to_string()),
    }
}

fn show(app: &gtk::Application, place: &Place) -> i32 {
    let before = open();
    let Some(window) = before.clone().or_else(|| Window::open(app)) else {
        return FAILED;
    };
    OPEN.with(|open| open.replace(Some(window.clone())));
    if let Some(page) = place.page {
        window.go(page, place.thing.as_deref());
    }
    window.come();
    if before.is_some() {
        front::come();
    }
    0
}

fn main() -> glib::ExitCode {
    log::start("solanum-software-gtk");
    words::start("software");
    if let Err(why) = place(std::env::args_os().collect()) {
        eprintln!("solanum-software-gtk: {why}");
        return glib::ExitCode::from(REFUSED);
    }
    without_readers();
    glib::set_prgname(Some(ID));
    let app = gtk::Application::builder()
        .application_id(ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    look::start(&app, "software");
    app.connect_command_line(|app, line| show(app, &place(line.arguments()).unwrap_or_default()));
    app.connect_shutdown(|_| {
        if let Some(window) = OPEN.with(|open| open.take()) {
            window.desk.borrow().end();
        }
    });
    app.run()
}
