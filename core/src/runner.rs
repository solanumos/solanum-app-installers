use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use serde_json::json;
use solanum_common::events::{Ending, Event, Kind, clean};
use solanum_common::privilege::{self, PKEXEC};

use crate::releases::root;

pub const HELPER: &str = "software";
pub const CHANGES: &str = "changes";
const ERRORS: u64 = 64 * 1024;

#[derive(Clone, Debug)]
pub enum Heard {
    Event(Event),
    Ended(Ending),
}

#[derive(Clone)]
pub struct Runner {
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    stopped: Arc<AtomicBool>,
}

pub fn command(args: &[String]) -> Command {
    let path = privilege::root(HELPER).path();
    let mut command = match root() {
        true => Command::new(path),
        false => {
            let mut command = Command::new(PKEXEC);
            command.arg(path);
            command
        }
    };
    command.args(args);
    command
}

fn relay(child: &mut Child, heard: &mut impl FnMut(Heard)) {
    let Some(out) = child.stdout.take() else {
        return;
    };
    let mut reader = BufReader::new(out);
    let mut line = Vec::new();
    while reader
        .read_until(b'\n', &mut line)
        .is_ok_and(|read| read > 0)
    {
        let text = String::from_utf8_lossy(&line);
        if !text.trim().is_empty() {
            let plain = || Event::new(Kind::Log, clean(&text).trim());
            heard(Heard::Event(Event::parse(&text).unwrap_or_else(plain)));
        }
        line.clear();
    }
}

fn follow(mut child: Child, stopped: &AtomicBool, mut heard: impl FnMut(Heard)) {
    let errors = child.stderr.take().map(|pipe| {
        thread::spawn(move || {
            let mut said = Vec::new();
            let mut pipe = pipe;
            let _ = pipe.by_ref().take(ERRORS).read_to_end(&mut said);
            let _ = io::copy(&mut pipe, &mut io::sink());
            String::from_utf8_lossy(&said).trim().to_string()
        })
    });
    relay(&mut child, &mut heard);
    let status = child.wait();
    let errors = errors.and_then(|reading| reading.join().ok());
    let ending = match status {
        Ok(status) => Ending {
            code: status.code(),
            signal: status.signal(),
            stopped: stopped.load(Ordering::SeqCst) && !status.success(),
            errors: errors.unwrap_or_default(),
            ..Ending::default()
        },
        Err(error) => Ending {
            errors: error.to_string(),
            ..Ending::default()
        },
    };
    heard(Heard::Ended(ending));
}

impl Runner {
    pub fn start(args: &[String], heard: impl FnMut(Heard) + Send + 'static) -> io::Result<Runner> {
        let mut child = command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let runner = Runner {
            stdin: Arc::new(Mutex::new(child.stdin.take())),
            stopped: Arc::new(AtomicBool::new(false)),
        };
        let (stdin, stopped) = (Arc::clone(&runner.stdin), Arc::clone(&runner.stopped));
        thread::Builder::new()
            .name("software-run".to_string())
            .spawn(move || {
                follow(child, &stopped, heard);
                *stdin.lock().unwrap_or_else(PoisonError::into_inner) = None;
            })?;
        Ok(runner)
    }

    fn write(&self, line: &serde_json::Value) {
        let mut stdin = self.stdin.lock().unwrap_or_else(PoisonError::into_inner);
        let written = stdin
            .as_mut()
            .map(|input| input.write_all(format!("{line}\n").as_bytes()));
        if written.is_some_and(|written| written.is_err()) {
            *stdin = None;
        }
    }

    pub fn answer(&self, text: &str) {
        self.write(&json!({"kind": "answer", "text": text}));
    }

    pub fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.write(&json!({"kind": "stop"}));
    }
}
