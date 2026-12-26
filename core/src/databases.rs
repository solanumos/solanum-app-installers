use std::fs::{self, DirBuilder, File};
use std::io::{self, Read};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Serialize;
use solanum_common::log;
use solanum_common::paths;
use solanum_common::run::{Limit, Output};
use solanum_common::words::t;

use crate::engine::{self, Engine};
use crate::follow::{Trouble, follow, marked};

const PROGRAM: &str = "docker";
const PULLING: Duration = Duration::from_secs(30 * 60);
const LISTING: u64 = 5;
const ASKING: u64 = 60;
const STOPPING: u64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Database {
    pub name: &'static str,
    pub title: &'static str,
    pub port: u16,
    image: &'static str,
    data: &'static str,
    variable: &'static str,
    config: &'static str,
    command: &'static [&'static str],
    address: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Listed {
    pub name: String,
    pub title: String,
    pub port: u16,
    pub running: bool,
    pub kept: bool,
    #[serde(skip)]
    pub address: Option<String>,
}

const REDIS_CONFIG: &str = "/usr/local/etc/redis/redis.conf";

pub const ALL: [Database; 3] = [
    Database {
        name: "postgres",
        title: "Postgres 17",
        port: 5432,
        image: "docker.io/library/postgres:17",
        data: "/var/lib/postgresql/data",
        variable: "POSTGRES_PASSWORD",
        config: "",
        command: &[],
        address: "postgres://postgres:%s@localhost:5432/postgres",
    },
    Database {
        name: "mysql",
        title: "MySQL 8.4",
        port: 3306,
        image: "docker.io/library/mysql:8.4",
        data: "/var/lib/mysql",
        variable: "MYSQL_ROOT_PASSWORD",
        config: "",
        command: &[],
        address: "mysql://root:%s@127.0.0.1:3306",
    },
    Database {
        name: "redis",
        title: "Redis 8",
        port: 6379,
        image: "docker.io/library/redis:8",
        data: "/data",
        variable: "",
        config: "requirepass %s\nappendonly yes\n",
        command: &["redis-server", REDIS_CONFIG],
        address: "redis://:%s@localhost:6379",
    },
];

pub fn find(name: &str) -> Option<Database> {
    ALL.into_iter().find(|database| database.name == name)
}

fn asked(limit: u64, args: &[&str]) -> Result<Output, Trouble> {
    Limit::secs(limit)
        .english()
        .capture(PROGRAM, args)
        .map_err(|error| Trouble::Failed(t("%s didn't start: %s", &[&PROGRAM, &error])))
}

fn done(limit: u64, args: &[&str]) -> Result<(), Trouble> {
    let output = asked(limit, args)?;
    if output.ok() {
        return Ok(());
    }
    let errors = output.errors();
    let last = errors.trim().lines().last();
    let why = errors.lines().find_map(marked).or(last);
    let why = why.unwrap_or_default().trim().to_string();
    Err(Trouble::Failed(match output.timed_out {
        true => t("The container engine took too long to answer", &[]),
        false => why,
    }))
}

fn exists(kind: &str, name: &str) -> bool {
    asked(ASKING, &[kind, "inspect", name]).is_ok_and(|output| output.ok())
}

pub fn answers() -> Result<(), Trouble> {
    if engine::in_use().is_none() {
        let none = "A database runs in a container, and there's no engine for one. Install Docker or Podman first";
        return Err(Trouble::Failed(t(none, &[])));
    }
    if asked(ASKING, &["ps", "--quiet"])?.ok() {
        return Ok(());
    }
    let silent = "The container engine isn't answering. Log out and in again if you were added to the docker group a moment ago";
    Err(Trouble::Failed(t(silent, &[])))
}

fn password() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(format!("{:032x}", u128::from_ne_bytes(bytes)))
}

fn alone() -> bool {
    engine::in_use().is_none_or(|engine| !engine.other().there())
}

fn read(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let password = text.trim().to_string();
    (!password.is_empty()).then_some(password)
}

impl Database {
    fn container(&self) -> String {
        format!("solanum-{}", self.name)
    }

    fn shared(&self, suffix: &str) -> PathBuf {
        let folder = paths::state().join("databases");
        folder.join(format!("{}{suffix}", self.name))
    }

    fn secret(&self, suffix: &str) -> PathBuf {
        let engine = engine::in_use().map_or("", Engine::word);
        let folder = paths::state().join("databases").join(engine);
        folder.join(format!("{}{suffix}", self.name))
    }

    fn saved(&self) -> Option<String> {
        if let Some(own) = read(&self.secret("")) {
            self.share(&own);
            return Some(own);
        }
        let shared = read(&self.shared(""))?;
        if !alone() && !exists("volume", &self.container()) {
            return None;
        }
        if let Err(trouble) = self.keep("", &format!("{shared}\n"), 0o600) {
            log::warn(format_args!("{trouble}"));
        }
        Some(shared)
    }

    fn share(&self, password: &str) {
        let path = self.shared("");
        if !alone() || read(&path).is_some() {
            return;
        }
        let text = format!("{password}\n");
        if let Err(error) = solanum_common::fs::install(&path, text.as_bytes(), 0o600) {
            log::warn(format_args!("{} can't be saved: {error}", path.display()));
        }
    }

    fn keep(&self, suffix: &str, text: &str, mode: u32) -> Result<(), Trouble> {
        let path = self.secret(suffix);
        let saved = match path.parent() {
            Some(folder) => DirBuilder::new().recursive(true).mode(0o700).create(folder),
            None => Ok(()),
        };
        saved
            .and_then(|()| solanum_common::fs::install(&path, text.as_bytes(), mode))
            .map_err(|error| {
                Trouble::Failed(t("%s can't be saved: %s", &[&path.display(), &error]))
            })
    }

    fn secured(&self) -> Result<String, Trouble> {
        if let Some(password) = self.saved() {
            return Ok(password);
        }
        if exists("volume", &self.container()) {
            let lost = "%s has data, but its password is gone. solanum-software databases remove %s deletes the data";
            return Err(Trouble::Failed(t(lost, &[&self.title, &self.name])));
        }
        let fresh = password().map_err(|error| t("No password can be made: %s", &[&error]))?;
        self.keep("", &format!("{fresh}\n"), 0o600)?;
        self.share(&fresh);
        Ok(fresh)
    }

    fn arguments(&self, password: &str) -> Result<Vec<String>, Trouble> {
        let (name, port) = (self.container(), self.port);
        let mut args: Vec<String> = ["run", "--detach", "--name", &name, "--publish"]
            .map(str::to_string)
            .to_vec();
        args.push(format!("127.0.0.1:{port}:{port}"));
        args.push(format!("--volume={name}:{}", self.data));
        if !self.variable.is_empty() {
            let line = format!("{}={password}\n", self.variable);
            self.keep(".env", &line, 0o600)?;
            args.push(format!("--env-file={}", self.secret(".env").display()));
        }
        if !self.config.is_empty() {
            self.keep(".conf", &self.config.replace("%s", password), 0o644)?;
            let config = self.secret(".conf");
            args.push(format!("--volume={}:{REDIS_CONFIG}:ro", config.display()));
        }
        args.push(self.image.to_string());
        args.extend(self.command.iter().map(|word| word.to_string()));
        Ok(args)
    }

    pub fn start(
        &self,
        stopped: &dyn Fn() -> bool,
        each: &mut dyn FnMut(&str),
    ) -> Result<String, Trouble> {
        answers()?;
        let password = self.secured()?;
        let address = self.address.replace("%s", &password);
        if exists("container", &self.container()) {
            done(STOPPING, &["start", &self.container()])?;
            return Ok(address);
        }
        let mut command = Command::new(PROGRAM);
        command.args(self.arguments(&password)?);
        let ended = follow(&mut command, PULLING, stopped, each)
            .map_err(|error| t("%s didn't start: %s", &[&PROGRAM, &error]))?;
        ended.or(&t("%s didn't start", &[&self.title]))?;
        Ok(address)
    }

    pub fn stop(&self) -> Result<(), Trouble> {
        answers()?;
        if !exists("container", &self.container()) {
            return Ok(());
        }
        done(STOPPING, &["stop", "--time", "30", &self.container()])?;
        done(ASKING, &["rm", &self.container()])
    }

    pub fn remove(&self) -> Result<(), Trouble> {
        self.stop()?;
        if exists("volume", &self.container()) {
            done(ASKING, &["volume", "rm", &self.container()])?;
        }
        let alone = alone();
        for suffix in ["", ".env", ".conf"] {
            let _ = fs::remove_file(self.secret(suffix));
            if alone {
                let _ = fs::remove_file(self.shared(suffix));
            }
        }
        Ok(())
    }
}

pub fn list() -> Vec<Listed> {
    let running = match engine::in_use() {
        Some(_) => asked(LISTING, &["ps", "--format", "{{.Names}}"])
            .map(|output| output.text())
            .unwrap_or_default(),
        None => String::new(),
    };
    ALL.into_iter()
        .map(|database| {
            let running = running.lines().any(|name| name == database.container());
            let saved = database.saved();
            Listed {
                name: database.name.to_string(),
                title: database.title.to_string(),
                port: database.port,
                running,
                kept: saved.is_some(),
                address: saved
                    .filter(|_| running)
                    .map(|password| database.address.replace("%s", &password)),
            }
        })
        .collect()
}
