use std::path::Path;
use std::time::Duration;

use software_core::follow::Trouble;
use software_core::languages::Language;
use software_core::releases;
use solanum_common::events::Kind;
use solanum_common::words::t;

use crate::person::Person;
use crate::work::{Work, say};

const LIMIT: Duration = Duration::from_secs(30 * 60);
const SLOWEST: [&str; 3] = [
    "env",
    "GIT_HTTP_LOW_SPEED_LIMIT=1024",
    "GIT_HTTP_LOW_SPEED_TIME=60",
];
const CONFIG: &str = ".config/nvim";

fn did(work: &Work, person: &Person, failed: &str, words: &[&str]) -> Result<(), Trouble> {
    let Some((program, args)) = words.split_first() else {
        return Ok(());
    };
    let mut command = person.command(program);
    command.args(args);
    work.run(&mut command, LIMIT, failed)
}

fn there(person: &Person, path: &Path) -> bool {
    person.quiet(20, "test", &["-e", &path.to_string_lossy()])
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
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

pub fn lazyvim(work: &Work, person: &Person) -> Result<(), Trouble> {
    let config = person.path(CONFIG);
    if there(person, &config) {
        say(Kind::Note, &t("Your own Neovim config stays as it is", &[]));
        return Ok(());
    }
    let source = releases::pinned("lazyvim-starter").ok_or_else(|| {
        let none = t("There's no pinned download named %s", &[&"lazyvim-starter"]);
        Trouble::Failed(none)
    })?;
    say(Kind::Busy, &t("Setting LazyVim up", &[]));
    let failed = t("LazyVim isn't set up", &[]);
    let (config, part) = (text(&config), format!("{}.part", text(&config)));
    let git = format!("{part}/.git");
    let commit = source.commit.as_str();
    let fetch = [
        "git",
        "-C",
        &part,
        "fetch",
        "-q",
        "--depth",
        "1",
        &source.url,
        commit,
    ];
    let fetch = [&SLOWEST[..], &fetch].concat();
    let steps: [&[&str]; 7] = [
        &["mkdir", "-p", "--", &text(&person.path(".config"))],
        &["rm", "-rf", "--", &part],
        &["git", "init", "-q", "--", &part],
        &fetch,
        &["git", "-C", &part, "checkout", "-q", commit],
        &["rm", "-rf", "--", &git],
        &["mv", "-T", "--", &part, &config],
    ];
    for words in steps {
        did(work, person, &failed, words)?;
    }
    say(Kind::Busy, &t("Installing LazyVim's plugins", &[]));
    let sync = ["nvim", "--headless", "+Lazy! sync", "+qa"];
    let failed = t("LazyVim's plugins aren't installed yet", &[]);
    match did(work, person, &failed, &[&SLOWEST[..], &sync].concat()) {
        Err(Trouble::Failed(why)) => {
            let later = "%s. Neovim installs them when it starts";
            say(Kind::Warn, &t(later, &[&why]));
            Ok(())
        }
        done => done,
    }
}
