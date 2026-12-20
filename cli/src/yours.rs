use std::process::ExitCode;

use serde_json::json;
use software_core::databases::Listed;
use software_core::web;
use solanum_common::status::Status;
use solanum_common::words::t;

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
