use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use solanum_common::events;
use solanum_common::words::t;

const TICK: Duration = Duration::from_millis(50);
const GRACE: Duration = Duration::from_secs(10);
const DRAIN: Duration = Duration::from_secs(2);
const LONGEST: usize = 64 * 1024;
const KEPT: usize = 40;
const MARKS: [&str; 6] = [
    "E: ",
    "error: ",
    "Error: ",
    "mise ERROR ",
    "docker: Error response from daemon: ",
    "Error response from daemon: ",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Stopped,
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ended {
    pub code: Option<i32>,
    pub stopped: bool,
    pub timed_out: bool,
    pub said: VecDeque<String>,
}

impl From<String> for Trouble {
    fn from(why: String) -> Trouble {
        Trouble::Failed(why)
    }
}

impl fmt::Display for Trouble {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Trouble::Stopped => formatter.write_str(&t("It was stopped", &[])),
            Trouble::Failed(why) => formatter.write_str(why),
        }
    }
}

impl std::error::Error for Trouble {}

pub fn marked(line: &str) -> Option<&str> {
    MARKS.iter().find_map(|mark| line.strip_prefix(mark))
}

impl Ended {
    fn heard(&mut self, line: &str) {
        if self.said.len() == KEPT {
            self.said.pop_front();
        }
        self.said.push_back(line.to_string());
    }

    pub fn ok(&self) -> bool {
        self.code == Some(0) && !self.stopped && !self.timed_out
    }

    pub fn why(&self) -> String {
        if self.timed_out {
            return t("It took longer than its time limit", &[]);
        }
        let marked = self.said.iter().find_map(|line| marked(line));
        let last = self.said.back().map(String::as_str);
        match (marked.or(last), self.code) {
            (Some(line), _) => line.trim().to_string(),
            (None, Some(code)) => t("It ended with code %d", &[&code]),
            (None, None) => t("It was ended by a signal", &[]),
        }
    }

    pub fn or(self, failed: &str) -> Result<(), Trouble> {
        match (self.stopped, self.ok()) {
            (true, _) => Err(Trouble::Stopped),
            (false, true) => Ok(()),
            (false, false) => Err(Trouble::Failed(format!("{failed}: {}", self.why()))),
        }
    }
}

fn speak(line: &mut Vec<u8>, sender: &Sender<String>) {
    let text = String::from_utf8_lossy(line);
    let text = events::clean(&text);
    if !text.trim().is_empty() {
        let _ = sender.send(text.trim_end().to_string());
    }
    line.clear();
}

fn listen(mut pipe: impl Read, sender: &Sender<String>) {
    let mut line = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        let count = match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        for byte in &chunk[..count] {
            match byte {
                b'\n' | b'\r' => speak(&mut line, sender),
                _ if line.len() < LONGEST => line.push(*byte),
                _ => {}
            }
        }
    }
    speak(&mut line, sender);
}

fn lines(child: &mut Child) -> io::Result<Receiver<String>> {
    let (sender, receiver) = mpsc::channel();
    let errors = sender.clone();
    if let Some(pipe) = child.stdout.take() {
        thread::Builder::new().spawn(move || listen(pipe, &sender))?;
    }
    if let Some(pipe) = child.stderr.take() {
        thread::Builder::new().spawn(move || listen(pipe, &errors))?;
    }
    Ok(receiver)
}

fn signal(child: &Child, signal: libc::c_int) {
    unsafe { libc::kill(-(child.id() as libc::pid_t), signal) };
}

pub fn follow(
    command: &mut Command,
    limit: Duration,
    stopped: &dyn Fn() -> bool,
    each: &mut dyn FnMut(&str),
) -> io::Result<Ended> {
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let lines = lines(&mut child)?;
    let mut last = Instant::now();
    let mut ended = Ended::default();
    let (mut open, mut gone, mut asked) = (true, None::<Instant>, None::<Instant>);
    loop {
        match lines.recv_timeout(TICK) {
            Ok(line) => {
                ended.heard(&line);
                each(&line);
                last = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => open = false,
        }
        if gone.is_none() {
            gone = child.try_wait()?.map(|status| {
                ended.code = status.code();
                Instant::now()
            });
        }
        match (gone, asked) {
            (Some(at), _) if !open || at.elapsed() > DRAIN => break,
            (Some(_), _) => continue,
            (None, Some(at)) if at.elapsed() > GRACE => signal(&child, libc::SIGKILL),
            (None, None) if stopped() || last.elapsed() > limit => {
                ended.stopped = stopped();
                ended.timed_out = !ended.stopped;
                signal(&child, libc::SIGTERM);
                asked = Some(Instant::now());
            }
            _ => {}
        }
        if !open {
            thread::sleep(TICK);
        }
    }
    Ok(ended)
}
