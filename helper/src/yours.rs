use std::path::Path;
use std::time::Duration;

use software_core::follow::Trouble;
use software_core::languages::Language;
use software_core::releases;
use solanum_common::events::Kind;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::person::Person;
use crate::pinned;
use crate::work::{Work, say};

const LIMIT: Duration = Duration::from_secs(30 * 60);
const SLOWEST: [&str; 3] = [
    "env",
    "GIT_HTTP_LOW_SPEED_LIMIT=1024",
    "GIT_HTTP_LOW_SPEED_TIME=60",
];
const CONFIG: &str = ".config/nvim";
const ZED: &str = ".local/zed.app";
const ZED_LINK: &str = ".local/bin/zed";
const ZED_ENTRY: &str = ".local/share/applications/dev.zed.Zed.desktop";
const ZED_MARK: &str = ".solanum-version";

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

fn write(person: &Person, path: &Path, data: &str) -> Result<(), Trouble> {
    let feeding = Limit::secs(20).feed(data);
    let done = person.capture(feeding, "tee", &["--", &text(path)]);
    match done.is_ok_and(|output| output.ok()) {
        true => Ok(()),
        false => Err(Trouble::Failed(t(
            "%s can't be written",
            &[&path.display()],
        ))),
    }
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

pub fn own_zed(person: &Person) -> Option<String> {
    let app = person.path(ZED);
    let own = there(person, &app) && !there(person, &app.join(ZED_MARK));
    let stays = "%s is one of your own, so it stays as it is. Move it away, then try again";
    own.then(|| t(stays, &[&app.display()]))
}

fn zed_entry(work: &Work, person: &Person, app: &str) -> Result<(), Trouble> {
    let from = format!("{app}/share/applications/dev.zed.Zed.desktop");
    let read = person.capture(Limit::secs(20), "cat", &["--", &from]);
    let Some(entry) = read.ok().filter(|output| output.ok()) else {
        return Err(Trouble::Failed(t("%s can't be read", &[&from])));
    };
    let icon = format!("Icon={app}/share/icons/hicolor/512x512/apps/zed.png");
    let entry = entry
        .text()
        .replace("Exec=zed", &format!("Exec={app}/bin/zed"))
        .replace("Icon=zed", &icon);
    let target = person.path(ZED_ENTRY);
    let folder = text(target.parent().unwrap_or(Path::new("/")));
    let failed = t("Zed isn't in the launcher", &[]);
    did(work, person, &failed, &["mkdir", "-p", "--", &folder])?;
    write(person, &target, &entry)
}

pub fn zed(work: &Work, person: &Person) -> Result<(), Trouble> {
    let release = pinned::release("zed")?;
    let file = work.part(0, 2, || pinned::fetched(work, &release))?;
    work.begin();
    say(Kind::Busy, &t("Unpacking %s", &[&"Zed"]));
    let app = text(&person.path(ZED));
    let (part, link) = (format!("{app}.part"), text(&person.path(ZED_LINK)));
    let inside = format!("{part}/zed.app");
    let bin = text(&person.path(".local/bin"));
    let (file, program) = (text(&file), format!("{app}/bin/zed"));
    let failed = t("%s isn't installed", &[&"Zed"]);
    let run = |words: &[&str]| did(work, person, &failed, words);
    run(&["rm", "-rf", "--", &part])?;
    run(&["mkdir", "-p", "--", &part, &bin])?;
    run(&["tar", "-xzf", &file, "-C", &part])?;
    let mark = Path::new(&inside).join(ZED_MARK);
    write(person, &mark, &format!("{}\n", release.version))?;
    run(&["rm", "-rf", "--", &app])?;
    run(&["mv", "-T", "--", &inside, &app])?;
    run(&["rm", "-rf", "--", &part])?;
    run(&["ln", "-sfn", "--", &program, &link])?;
    zed_entry(work, person, &app)?;
    release.forget();
    Ok(())
}

pub fn drop_zed(work: &Work, person: &Person) -> Result<bool, Trouble> {
    let app = person.path(ZED);
    if !there(person, &app.join(ZED_MARK)) {
        return Ok(false);
    }
    let paths = [ZED, ZED_LINK, ZED_ENTRY].map(|path| text(&person.path(path)));
    let mut words = vec!["rm", "-rf", "--"];
    words.extend(paths.iter().map(String::as_str));
    let failed = t("%s isn't removed", &[&"Zed"]);
    did(work, person, &failed, &words)?;
    Ok(true)
}
