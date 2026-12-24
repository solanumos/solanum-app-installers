use std::process::Command;
use std::time::Duration;

use software_core::flatpak::{FLATHUB, FLATHUB_URL, PROGRAM, flathub_added, percent, there};
use software_core::follow::Trouble;
use software_core::sizes::listed;
use solanum_common::events::Kind;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::work::{Work, say};

const LIMIT: Duration = Duration::from_secs(2 * 60 * 60);
const LISTING: Duration = Duration::from_secs(10 * 60);
const LAYER: &str = "org.freedesktop.Platform.VulkanLayer.MangoHud";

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

fn branch(id: &str) -> Option<String> {
    let args = ["info", "--system", "--show-runtime", id];
    let output = Limit::secs(60).english().capture(PROGRAM, &args).ok()?;
    let text = output.text();
    let branch = text.trim().rsplit('/').next()?;
    (output.ok() && !branch.is_empty()).then(|| branch.to_string())
}

pub fn overlay(work: &Work, id: &str) -> Result<(), Trouble> {
    say(Kind::Busy, &t("Adding MangoHud to Steam", &[]));
    let failed = t("MangoHud isn't in Steam", &[]);
    let Some(branch) = branch(id) else {
        let why = t("flatpak doesn't say which runtime it uses", &[]);
        return Err(Trouble::Failed(format!("{failed}: {why}")));
    };
    let layer = format!("{LAYER}//{branch}");
    let args = ["install", "--system", "-y", "--runtime", FLATHUB, &layer];
    flatpak(work, &args, LIMIT, &failed)
}
