use std::path::PathBuf;

use software_core::follow::Trouble;
use software_core::parts::Deb;
use software_core::releases::{self, Release};
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::packages::{self, Versions};
use crate::work::{Work, quiet, say};

pub fn release(name: &str) -> Result<Release, Trouble> {
    releases::release(name)
        .ok_or_else(|| Trouble::Failed(t("There's no pinned download named %s", &[&name])))
}

pub fn fetched(work: &Work, release: &Release) -> Result<PathBuf, Trouble> {
    let busy = t("Downloading %s %s", &[&release.name, &release.version]);
    say(Kind::Busy, &busy);
    let downloading = t("Downloading", &[]);
    release.fetch(&|| work.stopped(), &mut |percent| {
        work.progress(&downloading, percent)
    })
}

pub fn behind(deb: &Deb, has: &Versions) -> bool {
    let Some(version) = has.get(&deb.package) else {
        return true;
    };
    releases::release(&deb.release).is_some_and(|release| {
        let older = ["--compare-versions", version, "lt", &release.version];
        quiet(20, "dpkg", &older)
    })
}

pub fn install(work: &Work, deb: &Deb) -> Result<(), Trouble> {
    let release = release(&deb.release)?;
    let file = work.part(0, 2, || fetched(work, &release))?;
    let names = [file.display().to_string()];
    work.part(1, 2, || packages::install(work, &names))?;
    release.forget();
    Ok(())
}
