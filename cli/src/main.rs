mod changes;
mod lists;
mod places;
mod queue;
mod run;
mod terminal;
mod tui;
mod window;
mod yours;

use std::env;
use std::process::ExitCode;

use solanum_common::tui::usable;
use solanum_common::words::{self, t};
use solanum_common::{events, log, print};

const PROGRAM: &str = "solanum-software";
const HELP: &str = "\
solanum-software: apps, developer tools and what else there is to install

Usage: solanum-software [COMMAND]

  (no command)            open Software, in a window or in this terminal
  --tui                   open it in this terminal
  open PAGE [THING]       open it at a page: apps, debian, flathub, packages,
                          tools, extras, installed, web or running

Look
  list [PAGE]             what a page holds; Solanum's picks without one
    --installed           only what's installed
  search WORDS...         look everywhere
  show THING              everything about one
  history                 what was installed and removed

Change
  install THING...        install them; it says what comes along
  remove THING...         remove them; it asks first when more would go
  queue                   what's running, and what waits
  queue CHANGE...         several at once, like install:gimp remove:vlc
    --yes, -y             don't ask

Where apps come from
  sources                 what's there, and what's on
  sources add NAME        add one, like flathub

For developers
  engine [docker | podman]
                          what runs containers, or change it
  ports [localhost | all] who reaches a container's ports, or change it
  databases               yours, each in a container of its own
  databases start NAME    start one; stop and remove work the same way

Web apps
  web                     yours
  web add NAME ADDRESS [ICON]
                          put a website among your apps
  web open NAME           open one
  web remove NAME         remove one

For other programs
  --json                  what's listed or shown, as JSON
  --events                what a change does as it goes, a line of JSON each

A THING is a name like gimp, docker or gaming, a Debian package or a Flathub
app's ID. app:, tool:, extra:, package: or flatpak: before it says which one.";
const OPTIONS: [&str; 6] = [
    "--json",
    "--events",
    "--yes",
    "--installed",
    "--tui",
    "--help",
];
const REFUSED: u8 = 2;

pub type Done = Result<ExitCode, String>;

#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub json: bool,
    pub events: bool,
    pub yes: bool,
    pub installed: bool,
    pub tui: bool,
}

fn split(all: impl Iterator<Item = String>) -> Result<(Vec<String>, Vec<String>), String> {
    let (mut words, mut options, mut ended) = (Vec::new(), Vec::new(), false);
    for arg in all {
        let arg = match arg.as_str() {
            "-h" if !ended => "--help".to_string(),
            "-y" if !ended => "--yes".to_string(),
            _ => arg,
        };
        if ended || !arg.starts_with('-') || arg.len() == 1 {
            words.push(arg);
        } else if arg == "--" {
            ended = true;
        } else if OPTIONS.contains(&arg.as_str()) {
            options.push(arg);
        } else {
            return Err(arg);
        }
    }
    Ok((words, options))
}

fn misused(words: &[&str]) -> ExitCode {
    print::misused(PROGRAM, &t(HELP, &[]), words);
    ExitCode::from(REFUSED)
}

fn fits(words: &[&str], options: &[String]) -> bool {
    let root = matches!(
        words,
        ["install" | "remove" | "queue", _, ..] | ["engine" | "ports", _] | ["sources", "add", _]
    );
    let asks = matches!(
        words,
        ["install" | "remove" | "queue", ..] | ["databases", "remove", _]
    );
    let told = matches!(words, ["list" | "search" | "show", ..] | [_]);
    options.iter().all(|option| match option.as_str() {
        "--json" => told,
        "--events" => root,
        "--yes" => asks,
        "--installed" => words.first() == Some(&"list"),
        "--tui" => matches!(words, [] | ["open", ..]),
        _ => false,
    })
}

fn act(words: &[&str], options: Options) -> Option<Done> {
    Some(match words {
        [] if options.tui || usable() && !window::there() => tui::open(None, None),
        [] if window::there() => window::start(&[]),
        ["open", page @ ..] if matches!(page.len(), 1 | 2) => window::open(page, options),
        ["list"] => lists::page("apps", options),
        ["list", page] => lists::page(page, options),
        ["search", words @ ..] if !words.is_empty() => lists::search(&words.join(" "), options),
        ["show", thing] => lists::show(thing, options),
        [act @ ("install" | "remove"), things @ ..] if !things.is_empty() => {
            changes::ask(act, things, options)
        }
        ["queue"] => queue::now(options),
        ["queue", changes @ ..] => changes::queue(changes, options),
        ["history"] => queue::history(options),
        ["engine"] => places::engine(options),
        ["engine", engine] => places::choose(engine, options),
        ["ports"] => places::ports(options),
        ["ports", ports] => places::open(ports, options),
        ["sources"] => places::sources(options),
        ["sources", "add", name] => places::add(name, options),
        ["databases"] => yours::databases(options),
        ["databases", act, name] => yours::database(act, name, options),
        ["web"] => yours::sites(options),
        ["web", "add", name, address] => yours::add(name, address, None),
        ["web", "add", name, address, icon] => yours::add(name, address, Some(icon)),
        ["web", "remove", name] => yours::remove(name),
        ["web", "open", name] => yours::open(name),
        _ => return None,
    })
}

fn main() -> ExitCode {
    log::start(PROGRAM);
    words::start("software");
    terminal::end_with_pipe(true);
    let (words, options) = match split(env::args().skip(1)) {
        Ok(split) => split,
        Err(option) => return misused(&[&option]),
    };
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let has = |name: &str| options.iter().any(|option| option == name);
    if has("--help") {
        print::help(&t(HELP, &[]));
        return ExitCode::SUCCESS;
    }
    if !fits(&words, &options) {
        return misused(&words);
    }
    let chosen = Options {
        json: has("--json"),
        events: has("--events"),
        yes: has("--yes"),
        installed: has("--installed"),
        tui: has("--tui"),
    };
    match act(&words, chosen) {
        Some(Ok(code)) => code,
        Some(Err(why)) if chosen.events => {
            events::send(&events::Event::new(events::Kind::Fail, &why));
            ExitCode::FAILURE
        }
        Some(Err(why)) => {
            eprintln!("solanum-software: {why}");
            ExitCode::FAILURE
        }
        None => misused(&words),
    }
}
