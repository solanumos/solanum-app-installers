use software_core::flatpak;
use software_core::follow::Trouble;
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::changes::Asked;
use crate::work::{Work, say};
use crate::{flathub, packages};

type Step<'a> = Box<dyn Fn() -> Result<(), Trouble> + 'a>;

fn flatpaks(ids: &[String]) -> (Vec<String>, Vec<String>) {
    ids.iter().cloned().partition(|id| flatpak::has(id))
}

fn steps<'a>(work: &'a Work, asked: &'a Asked) -> Vec<Step<'a>> {
    let mut steps: Vec<Step> = Vec::new();
    let names = asked.missing(&packages::installed());
    if !names.is_empty() {
        steps.push(Box::new(move || packages::install(work, &names)));
    }
    let (_, missing) = flatpaks(&asked.parts.flatpaks);
    if !missing.is_empty() {
        steps.push(Box::new(move || flathub::ready(work)));
        steps.push(Box::new(move || flathub::install(work, &missing)));
    }
    steps
}

pub fn install(work: &Work, asked: &Asked) -> Result<(), Trouble> {
    let name = &asked.parts.name;
    let steps = steps(work, asked);
    if steps.is_empty() {
        say(Kind::Ok, &t("%s is installed already", &[name]));
        return Ok(());
    }
    for (at, step) in steps.iter().enumerate() {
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
    let said = match any {
        true => "%s is removed",
        false => "%s isn't installed, so there's nothing to remove",
    };
    say(Kind::Ok, &t(said, &[&asked.parts.name]));
    Ok(())
}
