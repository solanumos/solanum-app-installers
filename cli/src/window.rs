use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

use software_core::web;
use solanum_common::words::t;

use crate::{Done, Options, lists, queue};

const WINDOW: &str = "/usr/bin/solanum-software-gtk";

pub fn there() -> bool {
    web::desktop() && Path::new(WINDOW).exists()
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
