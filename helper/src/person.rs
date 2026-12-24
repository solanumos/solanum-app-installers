use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use solanum_common::privilege::Caller;
use solanum_common::run::{Limit, Output};

const RUNUSER: &str = "runuser";
const PATH: &str = "/usr/local/bin:/usr/bin:/bin:/usr/local/sbin:/usr/sbin:/sbin";
const KEPT: [&str; 4] = ["LANG", "LANGUAGE", "SOLANUM_LANGUAGE", "TERM"];
const FIRST: u32 = 1000;
const NOBODY: u32 = 65534;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    uid: u32,
    home: PathBuf,
}

fn setting(name: &str, value: impl Into<OsString>) -> OsString {
    let mut text = OsString::from(format!("{name}="));
    text.push(value.into());
    text
}

impl Person {
    pub fn of(caller: &Caller) -> Option<Person> {
        let someone = caller.uid >= FIRST && caller.uid != NOBODY && !caller.name.is_empty();
        (someone && caller.home.is_absolute()).then(|| Person {
            name: caller.name.clone(),
            uid: caller.uid,
            home: caller.home.clone(),
        })
    }

    pub fn path(&self, rest: &str) -> PathBuf {
        self.home.join(rest)
    }

    pub fn bus(&self) -> Option<PathBuf> {
        let bus = Path::new("/run/user")
            .join(self.uid.to_string())
            .join("bus");
        bus.exists().then_some(bus)
    }

    fn words(&self, program: &str) -> Vec<OsString> {
        let mut words: Vec<OsString> = ["-u", &self.name, "--", "env", "-i", "-C"]
            .map(OsString::from)
            .to_vec();
        words.push(self.home.clone().into());
        words.push(setting("HOME", &self.home));
        words.push(setting("USER", &self.name));
        words.push(setting("LOGNAME", &self.name));
        words.push(setting("PATH", PATH));
        if let Some(bus) = self.bus() {
            let folder = bus.parent().unwrap_or(Path::new("/"));
            words.push(setting("XDG_RUNTIME_DIR", folder));
            let address = format!("unix:path={}", bus.display());
            words.push(setting("DBUS_SESSION_BUS_ADDRESS", address));
        }
        for name in KEPT {
            words.extend(std::env::var_os(name).map(|value| setting(name, value)));
        }
        words.push(program.into());
        words
    }

    pub fn command(&self, program: &str) -> Command {
        let mut command = Command::new(RUNUSER);
        command.args(self.words(program));
        command
    }

    pub fn capture(&self, limit: Limit, program: &str, args: &[&str]) -> io::Result<Output> {
        let mut words = self.words(program);
        words.extend(args.iter().map(OsString::from));
        limit.capture(RUNUSER, &words)
    }

    pub fn quiet(&self, seconds: u64, program: &str, args: &[&str]) -> bool {
        self.capture(Limit::secs(seconds), program, args)
            .is_ok_and(|output| output.ok())
    }
}
