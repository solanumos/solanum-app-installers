use software_core::flatpak;
use software_core::follow::Trouble;
use software_core::kits::{self, Kit};
use software_core::packages::unoffered;
use software_core::parts::Parts;
use software_core::sizes::listed;
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::changes::Asked;
use crate::work::{Work, say};
use crate::{flathub, packages, pinned, setup, vendors};

pub type Step<'a> = Box<dyn Fn() -> Result<(), Trouble> + 'a>;

fn flatpaks(ids: &[String]) -> (Vec<String>, Vec<String>) {
    ids.iter().cloned().partition(|id| flatpak::has(id))
}

fn from_apt(work: &Work, parts: &Parts, names: &[String]) -> Result<(), Trouble> {
    let missing = match parts.vendors.is_empty() {
        true => Vec::new(),
        false => unoffered(names)?,
    };
    if missing.is_empty() {
        packages::install(work, names)?;
        if !parts.vendors.is_empty() {
            vendors::settle();
        }
        return Ok(());
    }
    let (names, from) = (listed(&missing), listed(&parts.vendors));
    let Some(deb) = &parts.fallback else {
        if let Some(why) = work.lost(&parts.vendors) {
            return Err(Trouble::Failed(t(why, &[&parts.name])));
        }
        let none = "apt finds no %s in the repository of %s";
        return Err(Trouble::Failed(t(none, &[&names, &from])));
    };
    let instead = "apt finds no %s in the repository of %s, so the pinned download is used";
    say(Kind::Note, &t(instead, &[&names, &from]));
    pinned::install(work, deb)
}

fn steps<'a>(work: &'a Work, asked: &'a Asked, kit: Option<&'static Kit>) -> Vec<Step<'a>> {
    let mut steps: Vec<Step> = Vec::new();
    let has = packages::installed();
    let names = asked.missing(&has);
    if !names.is_empty() {
        steps.push(Box::new(move || from_apt(work, &asked.parts, &names)));
    }
    let debs = asked.parts.debs.iter();
    for deb in debs.filter(|deb| pinned::behind(deb, &has)) {
        steps.push(Box::new(move || pinned::install(work, deb)));
    }
    let (_, missing) = flatpaks(&asked.parts.flatpaks);
    if !missing.is_empty() {
        steps.push(Box::new(move || flathub::ready(work)));
        steps.push(Box::new(move || flathub::install(work, &missing)));
    }
    if let Some(kit) = kit {
        steps.extend(setup::steps(work, kit));
    }
    steps
}

pub fn install(work: &Work, asked: &Asked) -> Result<(), Trouble> {
    let (name, kit) = (&asked.parts.name, kits::find(&asked.change.key));
    if let Some(why) = kit.and_then(|kit| setup::taken(work, kit)) {
        return Err(Trouble::Failed(why));
    }
    let steps = steps(work, asked, kit);
    if steps.is_empty() {
        say(Kind::Ok, &t("%s is installed already", &[name]));
        return Ok(());
    }
    for (at, step) in steps.iter().enumerate() {
        work.step();
        work.part(at, steps.len(), step)?;
    }
    say(Kind::Ok, &t("%s is installed", &[name]));
    Ok(())
}

pub fn remove(work: &Work, asked: &Asked) -> Result<(), Trouble> {
    let owned = asked.parts.owned();
    let mut any = !owned.is_empty() && packages::remove(work, &owned)?;
    let (there, _) = flatpaks(&asked.parts.flatpaks);
    if !there.is_empty() {
        flathub::remove(work, &there)?;
        any = true;
    }
    let kit = kits::find(&asked.change.key);
    if let Some(kit) = kit {
        any |= setup::undo(work, kit)?;
    }
    if let Some(stays) = kit.and_then(setup::stays).filter(|_| any) {
        say(Kind::Note, &t(stays, &[]));
    }
    vendors::tidy(&asked.parts.vendors, &packages::installed());
    let said = match any {
        true => "%s is removed",
        false => "%s isn't installed, so there's nothing to remove",
    };
    say(Kind::Ok, &t(said, &[&asked.parts.name]));
    Ok(())
}
