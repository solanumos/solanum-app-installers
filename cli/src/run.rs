use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use software_core::job::{Job, Named};
use software_core::model::Setting;
use software_core::runner::{Heard, Runner};
use software_core::{after, now, stop};
use solanum_common::events::{self, Answer, Ending, Event, Kind};
use solanum_common::log;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::terminal::{self, Echo, Shown};
use crate::{Done, Options};

const TICK: Duration = Duration::from_millis(100);

pub struct Asked<'a> {
    pub words: Vec<String>,
    pub job: Job,
    pub waiting: &'a [Named],
    pub said: &'a [String],
    pub options: Options,
}

pub fn code(ending: Option<&Ending>) -> ExitCode {
    match ending.and_then(|ending| ending.code) {
        Some(code @ 0..=255) => ExitCode::from(code as u8),
        _ => ExitCode::FAILURE,
    }
}

fn answer(asked: &Asked, shown: &mut Shown, event: &Event) -> Option<String> {
    shown.clear();
    let known = asked.options.yes || asked.said.contains(&event.text);
    if asked.options.events && !known {
        return match events::ask(event) {
            Answer::Given(answer) => Some(answer),
            Answer::Stopped => None,
        };
    }
    let item = match known || terminal::agreed(&event.text) {
        true => event.items.last(),
        false => event.items.first(),
    };
    Some(item.cloned().unwrap_or_default())
}

fn tell(asked: &Asked, shown: &mut Shown, event: &Event) {
    if asked.options.events {
        return events::send(event);
    }
    let job = &asked.job;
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

fn heard(asked: &mut Asked, shown: &mut Shown, runner: &Runner, event: &Event) {
    let first = !asked.job.started && event.kind == Kind::Busy;
    asked.job.heard(event);
    if event.kind.asks() {
        match answer(asked, shown, event) {
            Some(answer) => runner.answer(&answer),
            None => runner.stop(),
        }
    } else if asked.options.events || !first && !asked.said.contains(&event.text) {
        tell(asked, shown, event);
    }
    if matches!(event.kind, Kind::Rule | Kind::Result) {
        noted(asked);
    }
}

pub fn stopped(options: Options) -> bool {
    stop::signalled() || options.events && events::stopped()
}

fn followed(asked: &mut Asked, shown: &mut Shown) -> Result<(), String> {
    let (sender, told) = mpsc::channel();
    let runner = Runner::start(&asked.words, move |heard| {
        let _ = sender.send(heard);
    });
    let runner = runner.map_err(|error| t("software-helper can't start: %s", &[&error]))?;
    noted(asked);
    let mut stopping = false;
    loop {
        if stopped(asked.options) && !stopping {
            stopping = true;
            runner.stop();
            let before = Event::new(Kind::Note, &t("Stopping before the next change", &[]));
            tell(asked, shown, &before);
        }
        match told.recv_timeout(TICK) {
            Ok(Heard::Event(event)) => heard(asked, shown, &runner, &event),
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
    after::over(&asked.job);
    followed?;
    if let Some(problem) = asked.job.problem() {
        tell(&asked, &mut shown, &Event::new(Kind::Fail, &problem));
    }
    let failed = asked.job.pieces.iter().filter_map(|piece| piece.again());
    for again in failed {
        let again = t("Try again with: %s", &[&again]);
        tell(&asked, &mut shown, &Event::new(Kind::Note, &again));
    }
    Ok(asked.job)
}

pub fn setting(setting: &Setting, options: Options) -> Done {
    let job = whole(Asked {
        words: setting.words(),
        job: Job::default(),
        waiting: &[],
        said: &[],
        options,
    })?;
    Ok(code(job.ending.as_ref()))
}
