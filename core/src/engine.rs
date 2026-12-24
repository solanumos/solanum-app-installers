use std::fs;
use std::io;
use std::path::Path;

use serde_json::{Map, Value};
use solanum_common::words::t;

pub const DOCKER: &str = "/usr/bin/docker";
pub const PODMAN: &str = "/usr/bin/podman";
pub const SHIM: &str = "/usr/local/bin/docker";
pub const SHIM_TEXT: &str = "#!/bin/sh\nexec /usr/bin/podman \"$@\"\n";
pub const DAEMON: &str = "/etc/docker/daemon.json";
const HERE: &str = "127.0.0.1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Docker,
    Podman,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ports {
    Localhost,
    All,
}

impl Engine {
    pub fn word(self) -> &'static str {
        match self {
            Engine::Docker => "docker",
            Engine::Podman => "podman",
        }
    }

    pub fn named(word: &str) -> Option<Engine> {
        [Engine::Docker, Engine::Podman]
            .into_iter()
            .find(|engine| engine.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            Engine::Docker => "Docker",
            Engine::Podman => "Podman",
        }
    }

    pub fn other(self) -> Engine {
        match self {
            Engine::Docker => Engine::Podman,
            Engine::Podman => Engine::Docker,
        }
    }

    pub fn there(self) -> bool {
        let program = match self {
            Engine::Docker => DOCKER,
            Engine::Podman => PODMAN,
        };
        Path::new(program).exists()
    }
}

impl Ports {
    pub fn word(self) -> &'static str {
        match self {
            Ports::Localhost => "localhost",
            Ports::All => "all",
        }
    }

    pub fn named(word: &str) -> Option<Ports> {
        [Ports::Localhost, Ports::All]
            .into_iter()
            .find(|ports| ports.word() == word)
    }
}

pub fn shimmed() -> bool {
    fs::read_to_string(SHIM).is_ok_and(|text| text == SHIM_TEXT)
}

pub fn in_use() -> Option<Engine> {
    if shimmed() && Engine::Podman.there() {
        return Some(Engine::Podman);
    }
    Engine::Docker.there().then_some(Engine::Docker)
}

pub fn daemon() -> Result<Map<String, Value>, String> {
    let text = match fs::read_to_string(DAEMON) {
        Ok(text) if text.trim().is_empty() => return Ok(Map::new()),
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(error) => return Err(t("%s can't be read: %s", &[&DAEMON, &error])),
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(settings)) => Ok(settings),
        _ => Err(t("%s isn't JSON, so it stays as it is", &[&DAEMON])),
    }
}

pub fn ports() -> Result<Ports, String> {
    let settings = daemon()?;
    Ok(match settings.get("ip").and_then(Value::as_str) {
        Some(HERE) => Ports::Localhost,
        _ => Ports::All,
    })
}

pub fn with_ports(mut settings: Map<String, Value>, ports: Ports) -> Map<String, Value> {
    match ports {
        Ports::Localhost => settings.insert("ip".to_string(), Value::from(HERE)),
        Ports::All => settings.remove("ip"),
    };
    settings
}
