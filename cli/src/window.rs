use std::env;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

use solanum_common::words::t;

use crate::{Done, Options, lists, queue};

const WINDOW: &str = "/usr/bin/solanum-software-gtk";
const DISPLAYS: [&str; 2] = ["WAYLAND_DISPLAY", "DISPLAY"];

pub fn there() -> bool {
    let display = DISPLAYS.iter().any(|name| env::var_os(name).is_some());
    display && Path::new(WINDOW).exists()
}

pub fn start(words: &[&str]) -> Done {
    let error = Command::new(WINDOW).args(words).exec();
    Err(t("%s didn't start: %s", &[&WINDOW, &error]))
}

pub fn open(words: &[&str], options: Options) -> Done {
    match words {
        _ if there() => start(&[&["open"], words].concat()),
        ["running", ..] => queue::now(options),
        [_, thing] => lists::show(thing, options),
        [page, ..] => lists::page(page, options),
        [] => lists::page("apps", options),
    }
}
