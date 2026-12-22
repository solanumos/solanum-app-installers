mod details;
mod dialog;
mod form;
mod list;
mod pages;
mod paint;
mod press;
mod running;
mod screen;
mod text;

use std::io;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use software_core::desk::{Desk, Then};
use software_core::model::Told;
use software_core::pages::Page;
use software_core::sizes::listed;
use software_core::stop;
use solanum_common::status::Status;
use solanum_common::tui::usable;
use solanum_common::words::t;

use crate::Done;
use crate::terminal::{self, Shown};
use pages::Pages;
use screen::{Bell, Screen};

const FRAME: Duration = Duration::from_millis(33);

struct Loop {
    pages: Pages,
    screen: Screen,
    heard: Receiver<Told>,
    lent: Sender<()>,
    drawn: Option<Instant>,
}

fn desk(bell: Bell, told: Sender<Told>, lent: Receiver<()>) -> io::Result<Desk> {
    let lent = Mutex::new(lent);
    let desk = Desk::open(move |message| {
        let asking = matches!(message, Told::Asking);
        if told.send(message).is_err() {
            return;
        }
        bell.ring();
        if asking {
            let lent = lent.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = lent.recv();
        }
    });
    desk.map(Desk::with_switches)
}

impl Loop {
    fn start() -> io::Result<Loop> {
        let bell = Bell::new()?;
        let (told, heard) = mpsc::channel();
        let (lent, lends) = mpsc::channel();
        let screen = Screen::start(bell.clone())?;
        Ok(Loop {
            pages: Pages::new(desk(bell, told, lends)?),
            screen,
            heard,
            lent,
            drawn: None,
        })
    }

    fn password(&mut self) -> io::Result<()> {
        self.screen.lend()?;
        let _ = self.lent.send(());
        let mut began = false;
        for told in self.heard.iter() {
            let over = match &told {
                Told::Began(_) => {
                    began = true;
                    self.screen.asking();
                    false
                }
                Told::Heard(_) | Told::Over(_) => true,
                Told::Said(said) => !began && said.is_err(),
                _ => false,
            };
            self.pages.told(told);
            if over {
                break;
            }
        }
        self.drawn = None;
        self.screen.take_back()
    }

    fn draw(&mut self) -> io::Result<Option<Duration>> {
        let since = self.drawn.map(|drawn| drawn.elapsed());
        if let Some(early) = since.and_then(|since| FRAME.checked_sub(since)) {
            return Ok(Some(early));
        }
        self.pages.tick();
        self.screen.draw(|frame| self.pages.paint(frame))?;
        self.drawn = Some(Instant::now());
        Ok(self.pages.patience())
    }

    fn round(&mut self) -> io::Result<bool> {
        let patience = self.draw()?;
        let there = self.screen.wait(patience);
        if !there || stop::signalled() {
            return Ok(false);
        }
        while let Ok(told) = self.heard.try_recv() {
            match told {
                Told::Asking => self.password()?,
                told => self.pages.told(told),
            }
        }
        while let Some(key) = self.screen.key()? {
            self.drawn = None;
            self.pages.press(key);
            if self.pages.left() {
                break;
            }
        }
        Ok(!self.pages.left())
    }
}

fn said(desk: &Desk) {
    let mut shown = Shown::new();
    if let Some(job) = &desk.job {
        let (status, summary) = job.summary();
        shown.line(status, &summary);
    }
    let left = desk.left();
    if !left.is_empty() {
        shown.line(Status::NotRun, &t("Not run: %s", &[&listed(&left)]));
    }
}

fn finish(mut pages: Pages, heard: &Receiver<Told>, speaks: bool) {
    if !pages.left() {
        pages.act(|desk, _| desk.agreed(Then::Leave));
    }
    let speaks = speaks && !pages.ended;
    if let Some(job) = pages.desk.job.as_ref().filter(|job| speaks && !job.over()) {
        Shown::new().line(Status::Running, &job.title());
    }
    while !pages.ended {
        match heard.recv() {
            Ok(told) => pages.told(told),
            Err(_) => break,
        }
    }
    if speaks {
        said(&pages.desk);
    }
    pages.desk.end();
}

pub fn open(page: Option<Page>, thing: Option<&str>) -> Done {
    if !usable() {
        return Err(t("The pages need a terminal to show in", &[]));
    }
    terminal::end_with_pipe(false);
    let failed = |error: io::Error| t("The screen didn't work: %s", &[&error]);
    let mut all = Loop::start().map_err(failed)?;
    if let Some(page) = page {
        all.pages.desk.thing = thing.map(str::to_string);
        all.pages.turn(page);
    }
    let ran = loop {
        match all.round() {
            Ok(true) => {}
            ended => break ended,
        }
    };
    drop((all.screen, all.lent));
    finish(all.pages, &all.heard, ran.is_ok() && !stop::signalled());
    stop::pass_on();
    ran.map_err(failed)?;
    Ok(ExitCode::SUCCESS)
}
