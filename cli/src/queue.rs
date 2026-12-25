use std::process::ExitCode;

use serde_json::json;
use software_core::history::{self, Did};
use software_core::now;
use solanum_common::words::t;

use crate::terminal::marked;
use crate::{Done, Options};

fn listed(did: &Did) {
    println!("{}", marked(did.outcome.status(), &did.label()));
    if !did.why.is_empty() {
        println!("        {}", did.why);
    }
    for note in &did.notes {
        println!("        {note}");
    }
}

pub fn now(options: Options) -> Done {
    let now = now::read();
    if options.json {
        println!("{}", json!({"running": now.is_some(), "queue": now}));
        return Ok(ExitCode::SUCCESS);
    }
    match now {
        None => println!("{}", t("Nothing is running", &[])),
        Some(now) => now.did.iter().chain(&now.waiting).for_each(listed),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn history(options: Options) -> Done {
    let all = history::read();
    if options.json {
        println!("{}", json!(all));
        return Ok(ExitCode::SUCCESS);
    }
    if all.is_empty() {
        println!("{}", t("Nothing was installed or removed yet", &[]));
    }
    for past in all {
        println!("{}", past.stamp());
        past.all().for_each(|did| listed(&did));
    }
    Ok(ExitCode::SUCCESS)
}
