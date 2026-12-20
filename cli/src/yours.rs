use std::process::ExitCode;

use serde_json::json;
use software_core::databases::{self, Listed};
use software_core::stop;
use software_core::web;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::terminal::{self, Shown};
use crate::{Done, Options};

pub fn line(database: &Listed) -> String {
    let (status, state) = match database.running {
        true => (Status::Pass, t("running", &[])),
        false => (Status::NotRun, t("stopped", &[])),
    };
    let address = database.address.clone().unwrap_or_default();
    let (mark, name, title) = (status.square(), &database.name, &database.title);
    let line = format!("{mark} {name:<9} {title:<12} {state}  {address}");
    line.trim_end().to_string()
}

pub fn databases(options: Options) -> Done {
    let all = databases::list();
    match options.json {
        true => println!("{}", json!(all)),
        false => all
            .iter()
            .for_each(|database| println!("{}", line(database))),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn database(act: &str, name: &str, options: Options) -> Done {
    let database = databases::find(name);
    let none = || {
        t(
            "There's no database named %s. They are postgres, mysql and redis",
            &[&name],
        )
    };
    let database = database.ok_or_else(none)?;
    let title = database.title;
    stop::listen();
    let mut shown = Shown::new();
    let done = match act {
        "start" => database
            .start(&stop::signalled, &mut |line| shown.note(line))
            .map(|address| t("%s is running at %s", &[&title, &address])),
        "stop" => database.stop().map(|()| {
            let kept = "%s is stopped. Its data stays for the next start";
            t(kept, &[&title])
        }),
        "remove" => {
            let question = t("This deletes %s's data too. Go ahead?", &[&title]);
            if !options.yes && !terminal::agreed(&question) {
                return Err(terminal::left());
            }
            database
                .remove()
                .map(|()| t("%s and its data are removed", &[&title]))
        }
        _ => return Err(t("A database starts, stops or is removed, not %s", &[&act])),
    };
    println!("{}", done.map_err(|trouble| trouble.to_string())?);
    Ok(ExitCode::SUCCESS)
}

pub fn sites(options: Options) -> Done {
    let sites = web::sites();
    if options.json {
        println!("{}", json!(sites));
        return Ok(ExitCode::SUCCESS);
    }
    for site in sites {
        println!("{}  {}", site.name, site.address);
    }
    Ok(ExitCode::SUCCESS)
}

pub fn add(name: &str, address: &str, icon: Option<&str>) -> Done {
    let site = web::add(name, address, icon)?;
    println!("{}", t("%s is in the launcher", &[&site.name]));
    Ok(ExitCode::SUCCESS)
}

pub fn remove(name: &str) -> Done {
    let site = web::remove(name)?;
    println!("{}", t("%s is removed", &[&site.name]));
    Ok(ExitCode::SUCCESS)
}

pub fn open(name: &str) -> Done {
    web::open(&web::slug(name)).map(|()| ExitCode::SUCCESS)
}
