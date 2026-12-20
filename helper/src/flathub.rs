use std::process::Command;
use std::time::Duration;

use software_core::flatpak::{FLATHUB, FLATHUB_URL, PROGRAM, flathub_added, percent, there};
use software_core::follow::Trouble;
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::work::{Work, say};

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
