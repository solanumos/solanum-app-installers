use std::io::Write;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use software_core::change::Key;
use software_core::desk::{Desk, Question, Shows, Then};
use software_core::items::{Details, Entry};
use software_core::keys::{Own, sheet};
use software_core::model::Told;
use software_core::pages::Page;
use software_core::web;
use solanum_common::events::Event;
use solanum_common::status::Status;
use solanum_common::words::t;

use super::details::{Look, Text};
use super::dialog::Dialog;
use super::form::Form;
use super::list::List;
use super::text::{pad, wide};

const SHOWN: Duration = Duration::from_secs(12);
const BEAT: Duration = Duration::from_millis(120);
const CLIPBOARD: &str = "wl-copy";
const OWN: Own = Own {
    enter: "Do the first thing a row offers, or run what you marked",
    across: "Go to the pages, or see everything about a row",
    tab: "Go between the rows, the marks and the pages",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Rows,
    Search,
    Marks,
    Pages,
}

pub enum Over {
    Question(Dialog, Then),
    Answer(Dialog, Vec<String>),
    Row(Dialog, Entry),
    Keys(Dialog),
    Form(Form),
}

pub struct Notice {
    pub status: Status,
    pub text: String,
    until: Option<Instant>,
}

pub struct Pages {
    pub desk: Desk,
    pub list: List,
    pub zone: Zone,
    pub typed: String,
    pub clears: bool,
    pub known: Option<(Key, Details)>,
    pub notice: Option<Notice>,
    pub over: Vec<Over>,
    pub enters: Option<Instant>,
    pub beat: bool,
    beaten: Instant,
    hidden: bool,
    pub ended: bool,
}

fn copied(text: &str) -> bool {
    let mut command = Command::new(CLIPBOARD);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let input = child.stdin.take();
    let written = input.is_some_and(|mut input| input.write_all(text.as_bytes()).is_ok());
    thread::spawn(move || child.wait());
    written
}

impl Pages {
    pub fn new(desk: Desk) -> Pages {
        let mut pages = Pages {
            desk,
            list: List::default(),
            zone: Zone::Rows,
            typed: String::new(),
            clears: false,
            known: None,
            notice: None,
            over: Vec::new(),
            enters: None,
            beat: false,
            beaten: Instant::now(),
            hidden: false,
            ended: false,
        };
        pages.load();
        pages
    }

    pub fn told(&mut self, told: Told) {
        let shows = self.desk.told(told, self.list.current());
        self.shows(shows);
    }

    pub fn act(&mut self, act: impl FnOnce(&mut Desk, Option<&Entry>) -> Vec<Shows>) {
        let shows = act(&mut self.desk, self.list.current());
        self.shows(shows);
    }

    fn shows(&mut self, shows: Vec<Shows>) {
        shows.into_iter().for_each(|shows| self.show(shows));
    }

    fn show(&mut self, shows: Shows) {
        match shows {
            Shows::Rows(entries) => self.fill(entries),
            Shows::Load => self.load(),
            Shows::Page(page) => {
                self.turn(page);
                self.zone = Zone::Rows;
            }
            Shows::Job if !self.works() => {
                self.over.retain(|over| !matches!(over, Over::Answer(..)));
            }
            Shows::Marks if self.zone == Zone::Marks => self.zone = Zone::Rows,
            Shows::Marks | Shows::Job | Shows::Read | Shows::Shot(..) => {}
            Shows::Notice(status, text) => self.say(status, text),
            Shows::Quiet => self.notice = None,
            Shows::Ask(question) => self.ask(question),
            Shows::Choose(event) => self.choose(event),
            Shows::Form => self.over.push(Over::Form(Form::new())),
            Shows::Added => self.close_form(),
            Shows::Copy(text) => self.copy(&text),
            Shows::Details(key, details) => self.known = Some((key, details)),
            Shows::Hide => self.hidden = true,
            Shows::End => self.ended = true,
        }
    }

    fn fill(&mut self, entries: Vec<Entry>) {
        let aim = self.desk.aim(self.list.spot());
        self.list.fill(entries, &aim);
        if let Some(now) = self.list.current() {
            for over in &mut self.over {
                match over {
                    Over::Row(_, entry) if entry.same(now) => *entry = now.clone(),
                    _ => {}
                }
            }
        }
        self.desk.look(self.list.current());
    }

    fn load(&mut self) {
        if let Some(entries) = self.desk.load() {
            self.fill(entries);
        }
    }

    pub fn turn(&mut self, page: Page) {
        self.desk.turn(page, self.list.spot());
        self.typed.clear();
        self.close_form();
        self.load();
    }

    pub fn find(&mut self, text: String) {
        self.desk.query = text.trim().to_lowercase();
        self.typed = text;
        self.load();
    }

    pub fn step(&mut self, by: isize) {
        self.list.step(by);
        self.desk.look(self.list.current());
    }

    fn close_form(&mut self) {
        self.over.retain(|over| !matches!(over, Over::Form(_)));
    }

    fn say(&mut self, status: Status, text: String) {
        let until = (status != Status::Running).then(|| Instant::now() + SHOWN);
        self.notice = Some(Notice {
            status,
            text,
            until,
        });
    }

    fn ask(&mut self, question: Question) {
        let mut text = Text::default();
        for line in &question.lines {
            text.add(Look::Plain, line);
        }
        let first = usize::from(!question.risky);
        let dialog = Dialog::new(&question.text, text, vec![question.go]).starts(first);
        self.over.push(Over::Question(dialog, question.then));
        self.wary();
    }

    fn choose(&mut self, event: Event) {
        let items = event.items.iter().skip(1).cloned().collect();
        let dialog = Dialog::new(&event.text, Text::default(), items);
        self.over.push(Over::Answer(dialog, event.items));
        self.wary();
    }

    pub fn known(&self, entry: &Entry) -> Details {
        let known = self.known.as_ref().filter(|(key, _)| entry.of(key));
        known
            .map(|(_, details)| details.clone())
            .unwrap_or_default()
    }

    pub fn open_row(&mut self) {
        let Some(entry) = self.list.current().filter(|entry| entry.chosen()) else {
            return;
        };
        let dialog = Dialog::new("", Text::default(), Vec::new());
        self.over.push(Over::Row(dialog.follows(), entry.clone()));
    }

    pub fn open_keys(&mut self) {
        let keys = sheet(&OWN).map(|(keys, does)| (keys.replace('_', " "), does));
        let room = keys.iter().map(|(keys, _)| wide(keys)).max().unwrap_or(0);
        let mut text = Text::default();
        for (keys, does) in &keys {
            text.add(Look::Plain, &format!("{}  {does}", pad(keys, room)));
        }
        let dialog = Dialog::new(&t("Keys", &[]), text, Vec::new());
        self.over.push(Over::Keys(dialog));
    }

    fn copy(&mut self, text: &str) {
        let none = "There's no clipboard here. The address is %s";
        match web::desktop() && copied(text) {
            true => self.say(Status::Pass, t("The address is copied", &[])),
            false => self.say(Status::Warn, t(none, &[&text])),
        }
    }

    pub fn left(&self) -> bool {
        self.hidden || self.ended
    }

    fn works(&self) -> bool {
        self.desk.job.as_ref().is_some_and(|job| !job.over())
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        let late = |notice: &Notice| notice.until.is_some_and(|until| until <= now);
        if self.notice.as_ref().is_some_and(late) {
            self.notice = None;
        }
        if now.duration_since(self.beaten) >= BEAT {
            (self.beat, self.beaten) = (!self.beat, now);
        }
    }

    pub fn patience(&self) -> Option<Duration> {
        let until = self.notice.as_ref().and_then(|notice| notice.until);
        let until = until.map(|until| until.saturating_duration_since(Instant::now()));
        let busy = |notice: &Notice| notice.status == Status::Running;
        match self.works() || self.notice.as_ref().is_some_and(busy) {
            true => Some(until.map_or(BEAT, |until| until.min(BEAT))),
            false => until.map(|until| until + Duration::from_millis(1)),
        }
    }
}
