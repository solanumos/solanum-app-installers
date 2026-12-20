use software_core::follow::Trouble;
use solanum_common::events::Kind;
use solanum_common::privilege::Call;
use solanum_common::words::t;

use crate::work::{Done, Work, apt_free, attempt, hold, say};
use crate::{flathub, packages, vendors};

const REPOSITORY: &str = "repository:";

fn repository(work: &Work, name: &str) -> Result<(), Trouble> {
    apt_free()?;
    if !vendors::add(name)? {
        say(
            Kind::Ok,
            &t("The repository of %s is there already", &[&name]),
        );
        return Ok(());
    }
    packages::refresh(work)?;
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

pub fn add(call: &Call) -> Done {
    attempt(|| {
        let work = Work::new(1);
        let _held = hold()?;
        if let Some(name) = call.args[0].strip_prefix(REPOSITORY) {
            return repository(&work, name);
        }
        flathub::add(&work)?;
        flathub::fetch(&work)?;
        let here = "Flathub is added, and its list of apps is here";
        say(Kind::Ok, &t(here, &[]));
        Ok(())
    })
}
