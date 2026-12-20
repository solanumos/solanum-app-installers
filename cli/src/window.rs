use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

use software_core::pages::Page;
use software_core::web;
use solanum_common::tui::usable;
use solanum_common::words::t;

use crate::{Done, Options, lists, queue, tui};

const WINDOW: &str = "/usr/bin/solanum-software-gtk";

pub fn there() -> bool {
    web::desktop() && Path::new(WINDOW).exists()
}

pub fn start(words: &[&str]) -> Done {
    let error = Command::new(WINDOW).args(words).exec();
    Err(t("%s didn't start: %s", &[&WINDOW, &error]))
}

fn pages(words: &[&str]) -> Done {
    let id = words.first().copied().unwrap_or_default();
    let page = Page::named(id).ok_or_else(|| t("There's no page %s", &[&id]))?;
    tui::open(Some(page), words.get(1).copied())
}

pub fn open(words: &[&str], options: Options) -> Done {
    match words {
        _ if options.tui || usable() && !there() => pages(words),
        _ if there() => start(&[&["open"], words].concat()),
        ["running", ..] => queue::now(options),
        [_, thing] => lists::show(thing, options),
        [page, ..] => lists::page(page, options),
        [] => lists::page("apps", options),
    }
}
