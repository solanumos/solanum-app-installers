use solanum_common::events::Kind;
use solanum_common::privilege::Call;
use solanum_common::words::t;

use crate::flathub;
use crate::work::{Done, Work, attempt, hold, say};

pub fn add(_: &Call) -> Done {
    attempt(|| {
        let work = Work::new(1);
        let _held = hold()?;
        flathub::add(&work)?;
        flathub::fetch(&work)?;
        let here = "Flathub is added, and its list of apps is here";
        say(Kind::Ok, &t(here, &[]));
        Ok(())
    })
}
