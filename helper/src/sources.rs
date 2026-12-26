use software_core::appstream;
use software_core::follow::Trouble;
use software_core::sizes::listed;
use solanum_common::events::Kind;
use solanum_common::privilege::Call;
use solanum_common::words::t;

use crate::work::{Done, Work, apt_free, attempt, hold, say};
use crate::{flathub, packages, vendors};

const REPOSITORY: &str = "repository:";
const DEBIAN: &str = "debian";

pub fn ready(work: &Work, names: &[String]) -> Result<(), Trouble> {
    for name in names {
        match vendors::add(name) {
            Ok(true) => work.add(name),
            Ok(false) => {}
            Err(Trouble::Failed(why)) => say(Kind::Warn, &why),
            Err(stopped) => return Err(stopped),
        }
    }
    if let Err(stopped) = packages::refresh(work) {
        work.added().iter().for_each(|name| vendors::forget(name));
        return Err(stopped);
    }
    let unreached = vendors::unreached(&work.added());
    for name in &unreached {
        vendors::forget(name);
        let out = "The repository of %s can't be reached. Check the network, then try again";
        work.lose(name, out);
    }
    if !unreached.is_empty() {
        let out = "These repositories can't be reached, so they're taken out again: %s";
        say(Kind::Warn, &t(out, &[&listed(&unreached)]));
    }
    Ok(())
}

fn repository(work: &Work, name: &str) -> Result<(), Trouble> {
    apt_free()?;
    if !vendors::add(name)? {
        say(
            Kind::Ok,
            &t("The repository of %s is there already", &[&name]),
        );
        return Ok(());
    }
    work.add(name);
    if let Err(stopped) = packages::refresh(work) {
        vendors::forget(name);
        return Err(stopped);
    }
    let names = [name.to_string()];
    if !vendors::unreached(&names).is_empty() {
        vendors::forget(name);
        let out = "The repository of %s can't be reached, so it's taken out again";
        return Err(Trouble::Failed(t(out, &[&name])));
    }
    if !software_core::vendors::on(name) {
        let out = "apt rejects the repository of %s, so it's taken out again";
        return Err(Trouble::Failed(t(out, &[&name])));
    }
    say(Kind::Ok, &t("The repository of %s is added", &[&name]));
    Ok(())
}

fn debian(work: &Work) -> Result<(), Trouble> {
    apt_free()?;
    packages::stale();
    packages::refresh(work)?;
    let gone = "Debian's lists can't be fetched. Check the network, then try again";
    match packages::fresh() || appstream::listed() {
        true => say(Kind::Ok, &t("Debian's lists are here", &[])),
        false => return Err(Trouble::Failed(t(gone, &[]))),
    }
    Ok(())
}

pub fn add(call: &Call) -> Done {
    attempt(|| {
        let work = Work::new(None, 1);
        let _held = hold()?;
        if let Some(name) = call.args[0].strip_prefix(REPOSITORY) {
            return repository(&work, name);
        }
        if call.args[0] == DEBIAN {
            return debian(&work);
        }
        flathub::add(&work)?;
        flathub::fetch(&work)?;
        let here = "Flathub is added, and its list of apps is here";
        say(Kind::Ok, &t(here, &[]));
        Ok(())
    })
}
