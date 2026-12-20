use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use software_core::job::{Job, Named};
use software_core::model::Setting;
use software_core::runner::{HELPER, Heard, Runner};
use software_core::{after, now, stop};
use solanum_common::events::{self, Ending, Event, Kind};
use solanum_common::status::Status;
use solanum_common::words::t;
use solanum_common::{log, privilege};

use crate::terminal::{self, Echo, Shown};
use crate::{Done, Options};

const TICK: Duration = Duration::from_millis(100);
const LONGEST: Duration = Duration::from_secs(25 * 60 * 60);

pub struct Asked<'a> {
    pub words: Vec<String>,
    pub job: Job,
    pub waiting: &'a [Named],
    pub said: &'a [String],
    pub yes: bool,
}

pub fn code(ending: Option<&Ending>) -> ExitCode {
    match ending.and_then(|ending| ending.code) {
        Some(code @ 0..=255) => ExitCode::from(code as u8),
        _ => ExitCode::FAILURE,
    }
}

pub fn relayed(words: &[String]) -> Done {
    terminal::end_with_pipe(false);
    let Some((verb, args)) = words.split_first() else {
        return Ok(ExitCode::FAILURE);
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let root = privilege::root(HELPER).verb(verb, &args).within(LONGEST);
    let started = root
        .run()
        .map_err(|error| t("software-helper can't start: %s", &[&error]))?;
    Ok(match events::relay(started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(ending) => code(Some(&ending)),
    })
}

fn answer(asked: &Asked, shown: &mut Shown, event: &Event) -> String {
    shown.clear();
    let ahead = asked.yes || asked.said.contains(&event.text);
    let item = match ahead || terminal::agreed(&event.text) {
        true => event.items.last(),
        false => event.items.first(),
    };
    item.cloned().unwrap_or_default()
}

fn tell(job: &Job, shown: &mut Shown, event: &Event) {
    let several = job.current().filter(|_| job.pieces.len() > 1);
    if let (Kind::Rule, Some(piece)) = (event.kind, several) {
        return shown.heading(&piece.label());
    }
    let status = match event.kind {
        Kind::Busy => Status::Running,
        Kind::Ok => Status::Pass,
        Kind::Warn => Status::Warn,
        Kind::Fail => Status::Fail,
        Kind::Skip => Status::NotRun,
        Kind::Note | Kind::Text => return shown.note(&event.text),
        Kind::Progress => {
            let percent = event.done * 100 / event.total.max(1);
            return shown.moved(&event.text, percent);
        }
        _ => return,
    };
    shown.line(status, &event.text);
}

fn noted(asked: &Asked) {
    if asked.job.pieces.is_empty() {
        return;
    }
    if let Err(error) = now::keep(&asked.job, asked.waiting) {
        log::warn(format_args!("The queue isn't noted: {error}"));
    }
}

fn followed(asked: &mut Asked, shown: &mut Shown) -> Result<(), String> {
    let (sender, heard) = mpsc::channel();
    let runner = Runner::start(&asked.words, move |heard| {
        let _ = sender.send(heard);
    });
    let runner = runner.map_err(|error| t("software-helper can't start: %s", &[&error]))?;
    noted(asked);
    let mut stopping = false;
    loop {
        if stop::signalled() && !stopping {
            stopping = true;
            runner.stop();
            shown.note(&t("Stopping before the next change", &[]));
        }
        match heard.recv_timeout(TICK) {
            Ok(Heard::Event(event)) => {
                let first = !asked.job.started && event.kind == Kind::Busy;
                asked.job.heard(&event);
                if event.kind.asks() {
                    runner.answer(&answer(asked, shown, &event));
                } else if !first && !asked.said.contains(&event.text) {
                    tell(&asked.job, shown, &event);
                }
                if matches!(event.kind, Kind::Rule | Kind::Result) {
                    noted(asked);
                }
            }
            Ok(Heard::Ended(ending)) => {
                asked.job.ended(ending);
                return Ok(());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

pub fn whole(mut asked: Asked) -> Result<Job, String> {
    stop::listen();
    terminal::end_with_pipe(false);
    let _echo = Echo::keep();
    let mut shown = Shown::new();
    let followed = followed(&mut asked, &mut shown);
    shown.clear();
    let job = asked.job;
    after::over(&job);
    followed?;
    if let Some(problem) = job.problem() {
        shown.line(Status::Fail, &problem);
    }
    for again in job.pieces.iter().filter_map(|piece| piece.again()) {
        shown.note(&t("Try again with: %s", &[&again]));
    }
    Ok(job)
}

pub fn setting(setting: &Setting, options: Options) -> Done {
    if options.events {
        return relayed(&setting.words());
    }
    let job = whole(Asked {
        words: setting.words(),
        job: Job::default(),
        waiting: &[],
        said: &[],
        yes: options.yes,
    })?;
    Ok(code(job.ending.as_ref()))
}
