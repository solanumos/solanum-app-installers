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
use solanum_common::{events, log};

const USAGE: &str = "usage: solanum-software [open PAGE [THING]] [--tui]
       solanum-software list [PAGE] [--installed] [--json]
       solanum-software search WORDS... [--json]
       solanum-software show THING [--json]
       solanum-software install THING... [--yes] [--events]
       solanum-software remove THING... [--yes] [--events]
       solanum-software queue [install:THING | remove:THING]... [--yes] [--events] [--json]
       solanum-software history [--json]
       solanum-software engine [docker | podman] [--events] [--json]
       solanum-software ports [localhost | all] [--events] [--json]
       solanum-software sources [add flathub | add NAME] [--events] [--json]
       solanum-software databases [start NAME | stop NAME | remove NAME] [--yes] [--json]
       solanum-software web [add NAME ADDRESS [ICON] | remove NAME | open NAME] [--json]

With no words it opens the window, or the same pages in the terminal when there's no
desktop; --tui opens them there either way, and open goes to a page. A PAGE is apps,
installed, debian, flathub, packages, tools, extras, web or running. A THING
is one of Solanum's picks (gimp), a dev tool or an extra (docker, gaming), a Debian
package or a Flathub app's ID. app:, tool:, extra:, package: or flatpak: before it
says which one you mean. install and remove say what goes along, and ask first when
something you didn't name would go; --yes goes ahead without asking.";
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
            return Err(t("There's no option %s", &[&arg]));
        }
    }
    Ok((words, options))
}

fn usage() -> ExitCode {
    eprintln!("{}", t(USAGE, &[]));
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
    log::start("solanum-software");
    words::start("software");
    terminal::end_with_pipe(true);
    let (words, options) = match split(env::args().skip(1)) {
        Ok(split) => split,
        Err(why) => {
            eprintln!("solanum-software: {why}");
            return usage();
        }
    };
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let has = |name: &str| options.iter().any(|option| option == name);
    if has("--help") {
        println!("{}", t(USAGE, &[]));
        return ExitCode::SUCCESS;
    }
    if !fits(&words, &options) {
        return usage();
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
        None => usage(),
    }
}
