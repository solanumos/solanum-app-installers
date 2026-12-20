mod details;
mod dialog;
mod list;
mod pages;
mod paint;
mod press;
mod screen;
mod text;

use std::io;
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver, Sender};

use software_core::desk::Desk;
use software_core::model::Told;
use software_core::pages::Page;
use software_core::stop;
use solanum_common::tui::usable;
use solanum_common::words::t;

use crate::Done;
use pages::Pages;
use screen::{Bell, Screen};

struct Loop {
    pages: Pages,
    screen: Screen,
    heard: Receiver<Told>,
}

fn desk(bell: Bell, told: Sender<Told>) -> io::Result<Desk> {
    Desk::open(move |message| {
        if told.send(message).is_ok() {
            bell.ring();
        }
    })
}

impl Loop {
    fn start() -> io::Result<Loop> {
        let bell = Bell::new()?;
        let (told, heard) = mpsc::channel();
        let screen = Screen::start(bell.clone())?;
        Ok(Loop {
            pages: Pages::new(desk(bell, told)?),
            screen,
            heard,
        })
    }

    fn round(&mut self) -> io::Result<bool> {
        self.pages.tick();
        self.screen.draw(|frame| self.pages.paint(frame))?;
        let there = self.screen.wait(self.pages.patience());
        if !there || stop::signalled() {
            return Ok(false);
        }
        while let Ok(told) = self.heard.try_recv() {
            self.pages.told(told);
        }
        while let Some(key) = self.screen.key()? {
            self.pages.press(key);
            if self.pages.ended {
                break;
            }
        }
        Ok(!self.pages.ended)
    }
}

pub fn open(page: Option<Page>, thing: Option<&str>) -> Done {
    if !usable() {
        return Err(t("The pages need a terminal to show in", &[]));
    }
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
    drop(all.screen);
    all.pages.desk.end();
    stop::pass_on();
    ran.map_err(failed)?;
    Ok(ExitCode::SUCCESS)
}
