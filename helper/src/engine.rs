use std::fs;
use std::io;
use std::path::Path;

use software_core::engine::{
    self, DAEMON, DOCKER, Engine, Ports, SHIM, SHIM_TEXT, daemon, shimmed, with_ports,
};
use software_core::follow::Trouble;
use solanum_common::events::Kind;
use solanum_common::privilege::Call;
use solanum_common::words::t;

use crate::person::Person;
use crate::work::{Done, attempt, hold, quiet, say};

const EVERYONES: &str = "/etc/systemd/user/sockets.target.wants/podman.socket";
const SOCKET: &str = "podman.socket";
const SYSTEMCTL: &str = "systemctl";

fn units(action: &str, names: &[&str]) -> bool {
    quiet(120, SYSTEMCTL, &[&[action, "--now"], names].concat())
}

fn own_file() -> bool {
    let linked = fs::read_link(SHIM).is_ok_and(|target| target == Path::new(DOCKER));
    fs::symlink_metadata(SHIM).is_ok() && !shimmed() && !linked
}

fn own_socket(person: Option<&Person>, action: &str) {
    if action == "disable" && Path::new(EVERYONES).is_symlink() {
        quiet(60, SYSTEMCTL, &["--global", "disable", SOCKET]);
    }
    match person.filter(|person| person.bus().is_some()) {
        Some(person) => {
            person.quiet(60, SYSTEMCTL, &["--user", action, "--now", SOCKET]);
        }
        None if action == "enable" => {
            quiet(60, SYSTEMCTL, &["--global", "enable", SOCKET]);
        }
        None => {}
    }
}

fn unshim() -> Result<(), Trouble> {
    match fs::remove_file(SHIM) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(Trouble::Failed(t(
            "%s can't be removed: %s",
            &[&SHIM, &error],
        ))),
        _ => Ok(()),
    }
}

fn docker(person: Option<&Person>) -> Result<(), Trouble> {
    if !units("enable", &["docker.socket", "docker.service"]) {
        let failed = "Docker didn't start, so the docker command stays as it was. journalctl -u docker says why";
        return Err(Trouble::Failed(t(failed, &[])));
    }
    match own_file() {
        true => say(
            Kind::Warn,
            &t("%s is a file of your own, so it stays as it is", &[&SHIM]),
        ),
        false => unshim()?,
    }
    own_socket(person, "disable");
    units("disable", &[SOCKET]);
    Ok(())
}

fn podman(person: Option<&Person>) -> Result<(), Trouble> {
    if own_file() {
        let own = "%s is a file of your own, so it stays as it is, and docker isn't Podman";
        return Err(Trouble::Failed(t(own, &[&SHIM])));
    }
    if !units("enable", &[SOCKET]) {
        let failed = "Podman's socket didn't start, so the docker command stays as it was. journalctl -u podman.socket says why";
        return Err(Trouble::Failed(t(failed, &[])));
    }
    solanum_common::fs::install(Path::new(SHIM), SHIM_TEXT.as_bytes(), 0o755)
        .map_err(|error| t("%s can't be written: %s", &[&SHIM, &error]))?;
    if Engine::Docker.there() {
        units("disable", &["docker.service", "docker.socket"]);
    }
    own_socket(person, "enable");
    Ok(())
}

pub fn choose(person: Option<&Person>, engine: Engine) -> Result<(), Trouble> {
    if !engine.there() {
        let none = t("%s isn't installed", &[&engine.title()]);
        return Err(Trouble::Failed(none));
    }
    let busy = t("Letting %s answer to docker", &[&engine.title()]);
    say(Kind::Busy, &busy);
    match engine {
        Engine::Docker => docker(person)?,
        Engine::Podman => podman(person)?,
    }
    let now = t("The docker command runs %s now", &[&engine.title()]);
    say(Kind::Ok, &now);
    Ok(())
}

pub fn settle(person: Option<&Person>) -> Result<(), Trouble> {
    let shimmed = shimmed();
    match (Engine::Docker.there(), Engine::Podman.there()) {
        (there, false) if shimmed => {
            unshim()?;
            match there {
                true => choose(person, Engine::Docker),
                false => Ok(()),
            }
        }
        (false, true) if !shimmed && !own_file() => choose(person, Engine::Podman),
        _ => Ok(()),
    }
}

pub fn switch(call: &Call) -> Done {
    let engine = Engine::named(&call.args[0])
        .ok_or_else(|| t("There's no engine named %s", &[&call.args[0]]))?;
    attempt(|| {
        let _held = hold()?;
        choose(Person::of(&call.caller).as_ref(), engine)
    })
}

fn written(data: &[u8]) -> Result<(), Trouble> {
    fs::create_dir_all("/etc/docker")
        .and_then(|()| solanum_common::fs::install(Path::new(DAEMON), data, 0o644))
        .map_err(|error| Trouble::Failed(t("%s can't be written: %s", &[&DAEMON, &error])))
}

pub fn keep_ports(ports: Ports) -> Result<(), Trouble> {
    if engine::ports()? == ports {
        return Ok(());
    }
    let before = fs::read(DAEMON).ok();
    let settings = with_ports(daemon()?, ports);
    let text = serde_json::to_string_pretty(&settings).unwrap_or_default();
    written(format!("{text}\n").as_bytes())?;
    let running = quiet(20, SYSTEMCTL, &["is-active", "--quiet", "docker.service"]);
    if !running || quiet(120, SYSTEMCTL, &["restart", "docker.service"]) {
        return Ok(());
    }
    put_back(before)
}

fn put_back(before: Option<Vec<u8>>) -> Result<(), Trouble> {
    let restored = match before {
        Some(before) => written(&before),
        None => fs::remove_file(DAEMON)
            .map_err(|error| Trouble::Failed(t("%s can't be removed: %s", &[&DAEMON, &error]))),
    };
    if let Err(why) = restored {
        let lost =
            "Docker didn't start with that, and its settings from before can't be put back: %s";
        return Err(Trouble::Failed(t(lost, &[&why])));
    }
    if !quiet(120, SYSTEMCTL, &["restart", "docker.service"]) {
        let down = "Docker didn't start with that, nor again with its settings from before. journalctl -u docker says why";
        return Err(Trouble::Failed(t(down, &[])));
    }
    let back = "Docker didn't start with that, so its settings are as they were. journalctl -u docker says why";
    Err(Trouble::Failed(t(back, &[])))
}

fn open_ports(ports: Ports) -> Result<(), Trouble> {
    if !Engine::Docker.there() {
        return Err(Trouble::Failed(t("%s isn't installed", &[&"Docker"])));
    }
    let _held = hold()?;
    keep_ports(ports)?;
    let now = match ports {
        Ports::Localhost => "Ports that containers publish reach only this computer",
        Ports::All => "Ports that containers publish reach every network this computer is on",
    };
    say(Kind::Ok, &t(now, &[]));
    Ok(())
}

pub fn ports(call: &Call) -> Done {
    let ports = Ports::named(&call.args[0])
        .ok_or_else(|| t("Docker's ports open to localhost or all", &[]))?;
    attempt(|| open_ports(ports))
}
