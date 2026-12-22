use std::process::ExitCode;

use software_core::change::{Act, Change};
use software_core::items::Item;
use software_core::job::{Job, Named};
use software_core::model::{self, site};
use software_core::preview::Preview;
use software_core::queue::Queue;
use software_core::stop;
use software_core::store::Store;
use solanum_common::events::{self, Event, Kind};
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::run::{self, Asked};
use crate::terminal::{self, Shown};
use crate::{Done, Options};

fn found(store: &Store, thing: &str) -> Result<Item, String> {
    let none = "There's no app, tool or package named %s. solanum-software search %s looks for one";
    store.find(thing).ok_or_else(|| t(none, &[&thing, &thing]))
}

fn say(text: &str, options: Options) {
    match options.events {
        true => events::send(&Event::new(Kind::Ok, text)),
        false => println!("{text}"),
    }
}

fn left(named: &Named, options: Options) {
    let left = t("Not run: %s", &[&named.name]);
    match options.events {
        true => events::send(&Event::new(Kind::Skip, &left)),
        false => Shown::new().line(Status::NotRun, &left),
    }
}

fn wanted(act: Act, item: &Item, options: Options) -> Option<Named> {
    if item.acts().contains(&act) {
        return Some(Named {
            change: Change::new(act, item.key.clone()),
            name: item.name.clone(),
        });
    }
    let done = match act {
        Act::Remove if item.installed => "SolanumOS needs %s, so it stays",
        Act::Install => "%s is installed already",
        Act::Remove => "%s isn't installed",
    };
    say(&t(done, &[&item.name]), options);
    None
}

fn previewed(changes: &[Named], options: Options) -> Result<Vec<String>, String> {
    let asked: Vec<Change> = changes.iter().map(|named| named.change.clone()).collect();
    let preview = Preview::make(&asked)?;
    if let Some(why) = preview.refused() {
        return Err(why);
    }
    let mut said = preview.lines();
    for line in &said {
        println!("{line}");
    }
    let Some(question) = preview.question() else {
        return Ok(said);
    };
    if options.yes || terminal::agreed(&question) {
        said.push(question);
        return Ok(said);
    }
    Err(terminal::left())
}

fn batches(changes: Vec<Named>, said: &[String], options: Options) -> Done {
    let mut queue = Queue::default();
    queue.add(changes);
    loop {
        let batch = queue.batch();
        if batch.is_empty() {
            return Ok(ExitCode::SUCCESS);
        }
        let job = run::whole(Asked {
            words: model::changes(&batch),
            job: Job::new(&batch),
            waiting: queue.waiting(),
            said,
            options,
        })?;
        let stopped = run::stopped(options) && !queue.waiting().is_empty();
        if !job.ok() || stopped {
            for named in queue.clear() {
                left(&named, options);
            }
            return Ok(match job.ok() {
                true => ExitCode::from(stop::CODE as u8),
                false => run::code(job.ending.as_ref()),
            });
        }
    }
}

fn started(store: &Store, changes: Vec<Named>, options: Options) -> Done {
    let mut others = Vec::new();
    for named in changes {
        let app = store.apps.iter().find(|app| app.key() == named.change.key);
        match app.and_then(|app| site(app, named.change.act)) {
            Some(done) => say(&done?, options),
            None => others.push(named),
        }
    }
    if others.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let said = match options.events {
        true => Vec::new(),
        false => previewed(&others, options)?,
    };
    batches(others, &said, options)
}

pub fn ask(act: &str, things: &[&str], options: Options) -> Done {
    let words: Vec<String> = things
        .iter()
        .map(|thing| format!("{act}:{thing}"))
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    queue(&words, options)
}

pub fn queue(words: &[&str], options: Options) -> Done {
    let store = Store::read();
    let mut changes: Vec<Named> = Vec::new();
    for word in words {
        let (act, thing) = word.split_once(':').unwrap_or((word, ""));
        let act = Act::named(act).filter(|_| !thing.is_empty());
        let act = act.ok_or_else(|| {
            let odd = "%s isn't a change. A change is install: or remove: and a thing, such as install:gimp";
            t(odd, &[word])
        })?;
        if let Some(named) = wanted(act, &found(&store, thing)?, options) {
            changes.push(named);
        }
    }
    if changes.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    started(&store, changes, options)
}
