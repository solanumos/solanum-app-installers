use std::process::ExitCode;

use serde_json::json;
use software_core::engine::{self, Engine, Ports};
use software_core::model::Setting;
use software_core::origins;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::run::setting;
use crate::{Done, Options};

const FLATHUB: &str = "flathub";
const DEBIAN: &str = "debian";

pub fn engine(options: Options) -> Done {
    let using = engine::in_use();
    if options.json {
        let there = |engine: Engine| engine.there();
        let shown = json!({
            "engine": using.map(Engine::word),
            "docker": there(Engine::Docker),
            "podman": there(Engine::Podman),
        });
        println!("{shown}");
        return Ok(ExitCode::SUCCESS);
    }
    let none = "There's no container engine. solanum-software install docker, or podman, adds one";
    match using {
        Some(engine) => println!("{}", engine.word()),
        None => return Err(t(none, &[])),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn choose(word: &str, options: Options) -> Done {
    let engine = Engine::named(word);
    let engine = engine.ok_or_else(|| t("There's no engine named %s", &[&word]))?;
    setting(&Setting::Engine(engine), options)
}

pub fn ports(options: Options) -> Done {
    if !Engine::Docker.there() {
        return Err(t("%s isn't installed", &[&"Docker"]));
    }
    let ports = engine::ports()?;
    match options.json {
        true => println!("{}", json!({"ports": ports.word()})),
        false => println!("{}", ports.word()),
    }
    Ok(ExitCode::SUCCESS)
}

pub fn open(word: &str, options: Options) -> Done {
    let ports = Ports::named(word);
    let ports = ports.ok_or_else(|| t("Docker's ports open to localhost or all", &[]))?;
    setting(&Setting::Ports(ports), options)
}

pub fn sources(options: Options) -> Done {
    let all = origins::all();
    if options.json {
        println!("{}", json!(all));
        return Ok(ExitCode::SUCCESS);
    }
    let wide = all.iter().map(|origin| origin.name.len()).max();
    let wide = wide.unwrap_or(0);
    for origin in &all {
        let mark = match origin.added {
            true => Status::Pass.square(),
            false => Status::NotRun.square(),
        };
        println!("{mark} {:wide$}  {}", origin.name, origin.holds.join(", "));
    }
    Ok(ExitCode::SUCCESS)
}

pub fn add(name: &str, options: Options) -> Done {
    let chosen = match name {
        FLATHUB => Setting::Flathub,
        DEBIAN => Setting::Debian,
        name => Setting::Vendor(name.to_string()),
    };
    setting(&chosen, options)
}
