use std::time::Duration;

use software_core::follow::Trouble;
use software_core::languages::Language;
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::person::Person;
use crate::work::{Work, say};

const LIMIT: Duration = Duration::from_secs(30 * 60);

fn did(work: &Work, person: &Person, failed: &str, words: &[&str]) -> Result<(), Trouble> {
    let Some((program, args)) = words.split_first() else {
        return Ok(());
    };
    let mut command = person.command(program);
    command.args(args);
    work.run(&mut command, LIMIT, failed)
}

pub fn language(work: &Work, person: &Person, language: Language) -> Result<(), Trouble> {
    let spec = language.spec();
    say(Kind::Busy, &t("Installing %s with mise", &[&spec]));
    let failed = t("%s isn't installed", &[&spec]);
    did(work, person, &failed, &["mise", "use", "--global", &spec])
}

pub fn drop_language(work: &Work, person: &Person, language: Language) -> Result<(), Trouble> {
    say(Kind::Busy, &t("Removing %s", &[&language.tool]));
    let failed = t("%s isn't removed", &[&language.tool]);
    let words = ["mise", "unuse", "--global", language.tool];
    did(work, person, &failed, &words)
}

pub fn rust(work: &Work, person: &Person) -> Result<(), Trouble> {
    say(Kind::Busy, &t("Installing the stable toolchain", &[]));
    let failed = t("Rust's stable toolchain isn't installed", &[]);
    did(work, person, &failed, &["rustup", "default", "stable"])
}
