use std::fs;
use std::path::Path;

use software_core::engine::{DAEMON, Engine, Ports, in_use};
use software_core::follow::Trouble;
use software_core::kits::{Kit, STEAM};
use software_core::languages;
use solanum_common::events::Kind;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::apply::Step;
use crate::person::Person;
use crate::work::{Work, quiet, say};
use crate::{engine, flathub, placed, yours};

const FIRST: u64 = 100_000;
const COUNT: u64 = 65_536;
const RANGES: [(&str, &str); 2] = [
    ("--add-subuids", "/etc/subuid"),
    ("--add-subgids", "/etc/subgid"),
];

fn free_range(path: &str, name: &str) -> Option<String> {
    let mut next = FIRST;
    for line in fs::read_to_string(path).unwrap_or_default().lines() {
        let fields: Vec<&str> = line.split(':').collect();
        let [owner, start, count] = fields.as_slice() else {
            continue;
        };
        if *owner == name {
            return None;
        }
        if let (Ok(start), Ok(count)) = (start.parse::<u64>(), count.parse::<u64>()) {
            next = next.max(start.saturating_add(count));
        }
    }
    Some(format!("{next}-{}", next + COUNT - 1))
}

fn ranges(person: &Person) {
    let missing = RANGES
        .iter()
        .filter_map(|(flag, path)| Some([flag.to_string(), free_range(path, &person.name)?]));
    let mut args: Vec<String> = missing.flatten().collect();
    if args.is_empty() {
        return;
    }
    args.push(person.name.clone());
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if !quiet(60, "usermod", &words) {
        let said = "Podman can't run as you yet. sudo usermod %s lets it";
        say(Kind::Warn, &t(said, &[&args.join(" ")]));
    }
}

fn in_group(person: &Person, group: &str) -> bool {
    let groups = Limit::secs(20).capture("id", &["-nG", "--", &person.name]);
    groups.is_ok_and(|output| output.text().split_whitespace().any(|each| each == group))
}

fn join(person: &Person, kit: &Kit) {
    let missing = |group: &&&str| !in_group(person, group);
    let groups: Vec<&str> = kit.circles.iter().filter(missing).copied().collect();
    if groups.is_empty() {
        return;
    }
    let groups = groups.join(",");
    if quiet(60, "usermod", &["-aG", &groups, &person.name]) {
        let again = "Log out and in again, so that %s works for you";
        say(Kind::Note, &t(again, &[&kit.title()]));
        return;
    }
    let said = "You aren't in the group %s yet. sudo usermod -aG %s %s adds you";
    say(Kind::Warn, &t(said, &[&groups, &groups, &person.name]));
}

fn start(kit: &Kit) {
    for unit in kit.units {
        if !quiet(120, "systemctl", &["enable", "--now", unit]) {
            let said = "%s didn't start. journalctl -u %s says why";
            say(Kind::Warn, &t(said, &[unit, unit]));
        }
    }
}

fn docker(work: &Work) -> Result<(), Trouble> {
    if !Path::new(DAEMON).exists() {
        engine::keep_ports(Ports::Localhost)?;
        let here = "Ports that containers publish reach only this computer. solanum-software ports all opens them";
        say(Kind::Note, &t(here, &[]));
    }
    if in_use() == Some(Engine::Podman) {
        let still =
            "The docker command still runs Podman. solanum-software engine docker switches it";
        say(Kind::Note, &t(still, &[]));
        return Ok(());
    }
    engine::choose(work.person.as_ref(), Engine::Docker)
}

fn podman(work: &Work) -> Result<(), Trouble> {
    if let Some(person) = &work.person {
        ranges(person);
    }
    if Engine::Docker.there() {
        let still =
            "The docker command still runs Docker. solanum-software engine podman switches it";
        say(Kind::Note, &t(still, &[]));
        return Ok(());
    }
    engine::choose(work.person.as_ref(), Engine::Podman)
}

fn mangohud(work: &Work) -> Result<(), Trouble> {
    match flathub::overlay(work, STEAM) {
        Err(Trouble::Failed(why)) => {
            say(Kind::Warn, &why);
            Ok(())
        }
        done => done,
    }
}

fn own<'a>(work: &'a Work, kit: &'static Kit) -> Vec<Step<'a>> {
    let Some(person) = &work.person else {
        return Vec::new();
    };
    if let Some(language) = languages::find(kit.id) {
        return vec![Box::new(move || yours::language(work, person, language))];
    }
    match kit.id {
        "rust" => vec![Box::new(move || yours::rust(work, person))],
        "neovim" => vec![Box::new(move || yours::lazyvim(work, person))],
        "zed" => vec![Box::new(move || yours::zed(work, person))],
        "distrobox" => vec![Box::new(move || {
            ranges(person);
            Ok(())
        })],
        _ => Vec::new(),
    }
}

pub fn steps<'a>(work: &'a Work, kit: &'static Kit) -> Vec<Step<'a>> {
    let mut steps: Vec<Step<'a>> = match kit.id {
        "docker" => vec![Box::new(|| docker(work))],
        "podman" => vec![Box::new(|| podman(work))],
        "kubernetes" => vec![Box::new(|| placed::kind(work))],
        "neovim" => vec![Box::new(|| placed::neovim(work))],
        "toolbox" => vec![Box::new(|| placed::toolbox(work))],
        "gaming" => vec![Box::new(|| mangohud(work))],
        _ => Vec::new(),
    };
    steps.extend(own(work, kit));
    if !kit.units.is_empty() || !kit.circles.is_empty() {
        steps.push(Box::new(move || {
            start(kit);
            if let Some(person) = &work.person {
                join(person, kit);
            }
            Ok(())
        }));
    }
    steps
}

pub fn taken(work: &Work, kit: &Kit) -> Option<String> {
    let person = work.person.as_ref().filter(|_| kit.id == "zed");
    placed::taken(kit).or_else(|| person.and_then(yours::own_zed))
}

pub fn stays(kit: &Kit) -> Option<&'static str> {
    Some(match kit.id {
        "docker" => "Docker's images and volumes stay in /var/lib/docker",
        "podman" => "Your containers and images stay in ~/.local/share/containers",
        "mise" => "The languages mise installed stay in ~/.local/share/mise",
        "rust" => "Your toolchains stay in ~/.rustup and ~/.cargo",
        "neovim" => "Your Neovim config stays in ~/.config/nvim",
        "toolbox" => "The IDEs Toolbox installed stay in ~/.local/share/JetBrains",
        _ => return None,
    })
}

pub fn undo(work: &Work, kit: &'static Kit) -> Result<bool, Trouble> {
    let mut any = placed::remove(kit)?;
    if let Some(person) = &work.person {
        if let Some(language) = languages::find(kit.id) {
            yours::drop_language(work, person, language)?;
            any = true;
        }
        if kit.id == "zed" {
            any |= yours::drop_zed(work, person)?;
        }
    }
    if matches!(kit.id, "docker" | "podman") {
        engine::settle(work.person.as_ref())?;
    }
    Ok(any)
}
