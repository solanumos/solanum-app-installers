use std::process::Command;
use std::time::Duration;

use software_core::flatpak::{FLATHUB, FLATHUB_URL, PROGRAM, flathub_added, percent, there};
use software_core::follow::Trouble;
use software_core::sizes::listed;
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::work::{Work, say};

const LIMIT: Duration = Duration::from_secs(2 * 60 * 60);
const LISTING: Duration = Duration::from_secs(10 * 60);

fn flatpak(work: &Work, args: &[&str], limit: Duration, failed: &str) -> Result<(), Trouble> {
    let mut command = Command::new(PROGRAM);
    command.args(args);
    work.watch(
        &mut command,
        limit,
        failed,
        &mut |line| match percent(line) {
            Some(percent) => work.progress(&t("Downloading", &[]), percent),
            None => say(Kind::Log, line),
        },
    )
}

pub fn add(work: &Work) -> Result<bool, Trouble> {
    if !there() {
        return Err(Trouble::Failed(t("%s isn't installed", &[&"flatpak"])));
    }
    if flathub_added() {
        return Ok(false);
    }
    say(Kind::Busy, &t("Adding Flathub", &[]));
    let args = [
        "remote-add",
        "--system",
        "--if-not-exists",
        FLATHUB,
        FLATHUB_URL,
    ];
    flatpak(work, &args, LISTING, &t("Flathub isn't added", &[]))?;
    Ok(true)
}

pub fn fetch(work: &Work) -> Result<(), Trouble> {
    say(Kind::Busy, &t("Fetching Flathub's list of apps", &[]));
    let args = [
        "update",
        "--system",
        "--noninteractive",
        "--appstream",
        FLATHUB,
    ];
    let failed = t("Flathub's list of apps isn't here", &[]);
    flatpak(work, &args, LISTING, &failed)
}

pub fn ready(work: &Work) -> Result<(), Trouble> {
    if !add(work)? {
        return Ok(());
    }
    match fetch(work) {
        Err(Trouble::Failed(why)) => {
            say(Kind::Warn, &why);
            Ok(())
        }
        done => done,
    }
}

pub fn install(work: &Work, ids: &[String]) -> Result<(), Trouble> {
    let names = listed(ids);
    say(Kind::Busy, &t("Installing %s from Flathub", &[&names]));
    let mut args = vec!["install", "--system", "-y", "--app", FLATHUB];
    args.extend(ids.iter().map(String::as_str));
    flatpak(work, &args, LIMIT, &t("%s isn't installed", &[&names]))
}

pub fn remove(work: &Work, ids: &[String]) -> Result<(), Trouble> {
    let names = listed(ids);
    say(Kind::Busy, &t("Removing %s", &[&names]));
    let mut args = vec!["uninstall", "--system", "-y", "--app"];
    args.extend(ids.iter().map(String::as_str));
    flatpak(work, &args, LIMIT, &t("%s isn't removed", &[&names]))
}
