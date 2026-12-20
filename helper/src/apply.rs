use software_core::follow::Trouble;
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::changes::Asked;
use crate::packages;
use crate::work::{Work, say};

pub fn install(work: &Work, asked: &Asked) -> Result<(), Trouble> {
    let names = asked.missing(&packages::installed());
    if names.is_empty() {
        say(
            Kind::Ok,
            &t("%s is installed already", &[&asked.parts.name]),
        );
        return Ok(());
    }
    packages::install(work, &names)?;
    say(Kind::Ok, &t("%s is installed", &[&asked.parts.name]));
    Ok(())
}

pub fn remove(work: &Work, asked: &Asked) -> Result<(), Trouble> {
    let any = packages::remove(work, &asked.parts.owned())?;
    let said = match any {
        true => "%s is removed",
        false => "%s isn't installed, so there's nothing to remove",
    };
    say(Kind::Ok, &t(said, &[&asked.parts.name]));
    Ok(())
}
