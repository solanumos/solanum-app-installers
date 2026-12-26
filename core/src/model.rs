use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use solanum_common::events::{Event, Kind as Said};
use solanum_common::words::t;
use solanum_common::{log, run};

use crate::catalogue::{App, Source};
use crate::change::{Act, Change, Key, Kind};
use crate::engine::{Engine, Ports};
use crate::history::{self, Outcome, Past};
use crate::items::{Details, Entry};
use crate::job::{Job, Named};
use crate::lists::View;
use crate::pages::Page;
use crate::preview::Preview;
use crate::queue::Queue;
use crate::releases::root;
use crate::runner::{CHANGES, Heard, Runner};
use crate::store::Store;
use crate::{after, databases, now, shots, web};

const PROGRAM: &str = "solanum-software";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Engine(Engine),
    Ports(Ports),
    Flathub,
    Debian,
    Vendor(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Care {
    Start,
    Stop,
    Remove,
}

#[derive(Clone, Debug)]
pub enum Ask {
    Read,
    Page(Page, View),
    Search(String),
    Packages(String, bool),
    Details(Key),
    Preview(Vec<Change>),
    Run(Vec<Named>),
    Set(Setting),
    AddSite(String, String, String),
    OpenSite(String),
    RemoveSite(String),
    Database(Care, String),
    Shot(String),
}

#[derive(Clone, Debug)]
pub enum Told {
    Read(Option<String>),
    Rows(Vec<Entry>),
    Details(Key, Option<Details>),
    Preview(Vec<Change>, Result<Preview, String>),
    Asking,
    Began(Job),
    Heard(Event),
    Over(Job),
    Waiting(Vec<Named>),
    NotRun(Vec<Named>),
    Past(Vec<Past>),
    Busy(String),
    Said(Result<String, String>),
    Shot(String, Result<PathBuf, String>),
    Idle,
}

enum Work {
    Ask(Ask),
    Heard(Heard),
    End,
}

struct Caring(Arc<AtomicUsize>);

type Tell = Arc<dyn Fn(Told) + Send + Sync>;
type Running = Arc<Mutex<Option<Runner>>>;

pub struct Model {
    work: Sender<Work>,
    starting: Arc<AtomicUsize>,
    caring: Arc<AtomicUsize>,
    leaving: Arc<AtomicBool>,
    running: Running,
    thread: Mutex<Option<JoinHandle<()>>>,
}

struct Worker {
    work: Sender<Work>,
    starting: Arc<AtomicUsize>,
    caring: Arc<AtomicUsize>,
    leaving: Arc<AtomicBool>,
    running: Running,
    tell: Tell,
    store: Store,
    queue: Queue,
    job: Option<Job>,
}

impl Drop for Caring {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn locked(running: &Running) -> MutexGuard<'_, Option<Runner>> {
    running.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Ask {
    fn starts(&self) -> bool {
        matches!(self, Ask::Run(_) | Ask::Set(_))
    }
}

impl Setting {
    pub fn words(&self) -> Vec<String> {
        let words: [&str; 2] = match self {
            Setting::Engine(engine) => ["engine", engine.word()],
            Setting::Ports(ports) => ["docker-ports", ports.word()],
            Setting::Flathub => ["sources", "flathub"],
            Setting::Debian => ["sources", "debian"],
            Setting::Vendor(name) => {
                return vec!["sources".to_string(), format!("repository:{name}")];
            }
        };
        words.map(str::to_string).to_vec()
    }
}

pub fn changes(changes: &[Named]) -> Vec<String> {
    let changes = changes.iter().map(|named| named.change.to_string());
    std::iter::once(CHANGES.to_string())
        .chain(changes)
        .collect()
}

pub fn site(app: &App, act: Act) -> Option<Result<String, String>> {
    let Source::Web(address) = &app.source else {
        return None;
    };
    Some(match act {
        Act::Install => {
            web::add(&app.name, address, None).map(|site| t("%s is in the launcher", &[&site.name]))
        }
        Act::Remove => web::remove(&app.name).map(|site| t("%s is removed", &[&site.name])),
    })
}

fn cared(care: Care, name: &str, leaving: &AtomicBool, tell: &Tell) -> Result<String, String> {
    let database =
        databases::find(name).ok_or_else(|| t("There's no database named %s", &[&name]))?;
    let title = database.title;
    let busy = match care {
        Care::Start => "Starting %s",
        Care::Stop => "Stopping %s",
        Care::Remove => "Removing %s",
    };
    tell(Told::Busy(t(busy, &[&title])));
    let done = match care {
        Care::Start => database
            .start(&|| leaving.load(Ordering::SeqCst), &mut |line| {
                tell(Told::Busy(line.to_string()))
            })
            .map(|address| t("%s is running at %s", &[&title, &address])),
        Care::Stop => database.stop().map(|()| {
            t(
                "%s is stopped. Its data stays for the next start",
                &[&title],
            )
        }),
        Care::Remove => database
            .remove()
            .map(|()| t("%s and its data are removed", &[&title])),
    };
    done.map_err(|trouble| trouble.to_string())
}

impl Model {
    pub fn start(told: impl Fn(Told) + Send + Sync + 'static) -> io::Result<Model> {
        let (work, waiting) = mpsc::channel();
        let (starting, running): (Arc<AtomicUsize>, Running) = Default::default();
        let (caring, leaving): (Arc<AtomicUsize>, Arc<AtomicBool>) = Default::default();
        let worker = Worker {
            work: work.clone(),
            starting: Arc::clone(&starting),
            caring: Arc::clone(&caring),
            leaving: Arc::clone(&leaving),
            running: Arc::clone(&running),
            tell: Arc::new(told),
            store: Store::default(),
            queue: Queue::default(),
            job: None,
        };
        let thread = thread::Builder::new()
            .name("software-model".to_string())
            .spawn(move || worker.serve(waiting))?;
        Ok(Model {
            work,
            starting,
            caring,
            leaving,
            running,
            thread: Mutex::new(Some(thread)),
        })
    }

    pub fn end(&self) {
        let _ = self.work.send(Work::End);
        let mut thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(thread) = thread.take() {
            let _ = thread.join();
        }
    }

    pub fn ask(&self, ask: Ask) {
        if ask.starts() {
            self.starting.fetch_add(1, Ordering::SeqCst);
        }
        if matches!(ask, Ask::Database(..)) {
            self.caring.fetch_add(1, Ordering::SeqCst);
        }
        let _ = self.work.send(Work::Ask(ask));
    }

    pub fn stop(&self) {
        if let Some(runner) = locked(&self.running).as_ref() {
            runner.stop();
        }
    }

    pub fn answer(&self, text: &str) {
        if let Some(runner) = locked(&self.running).as_ref() {
            runner.answer(text);
        }
    }

    pub fn working(&self) -> bool {
        self.starting.load(Ordering::SeqCst) > 0 || locked(&self.running).is_some()
    }

    pub fn busy(&self) -> bool {
        self.working() || self.caring.load(Ordering::SeqCst) > 0
    }

    pub fn leave(&self, leaving: bool) {
        self.leaving.store(leaving, Ordering::SeqCst);
    }
}

impl Worker {
    fn serve(mut self, waiting: Receiver<Work>) {
        for work in waiting {
            match work {
                Work::End => return,
                Work::Ask(ask) => {
                    let starts = ask.starts();
                    self.asked(ask);
                    if starts {
                        self.starting.fetch_sub(1, Ordering::SeqCst);
                        self.idle();
                    }
                }
                Work::Heard(Heard::Event(event)) => self.heard(event),
                Work::Heard(Heard::Ended(ending)) => {
                    let mut job = self.job.take().unwrap_or_default();
                    job.ended(ending);
                    self.over(job);
                }
            }
        }
    }

    fn heard(&mut self, event: Event) {
        let Some(job) = &mut self.job else {
            return;
        };
        job.heard(&event);
        if matches!(event.kind, Said::Rule | Said::Result) {
            self.noted();
        }
        (self.tell)(Told::Heard(event));
    }

    fn noted(&self) {
        let job = self.job.as_ref().filter(|job| !job.pieces.is_empty());
        let noted = job.map(|job| now::keep(job, self.queue.waiting()));
        if let Some(Err(error)) = noted {
            log::warn(format_args!("The queue isn't noted: {error}"));
        }
    }

    fn asked(&mut self, ask: Ask) {
        let store = &self.store;
        let told = match ask {
            Ask::Read => {
                (self.tell)(Told::Past(self.past()));
                self.store = Store::read();
                (self.tell)(Told::Past(self.past()));
                Told::Read(self.store.problem.clone())
            }
            Ask::Page(page, view) => Told::Rows(store.page(page, &view)),
            Ask::Search(text) => Told::Rows(store.search(&text)),
            Ask::Packages(text, only) => Told::Rows(store.search_packages(&text, only)),
            Ask::Details(key) => Told::Details(key.clone(), store.details(&key)),
            Ask::Preview(changes) => {
                let preview = Preview::make(&changes);
                Told::Preview(changes, preview)
            }
            Ask::Run(changes) => return self.run(changes),
            Ask::Set(setting) => return self.set(&setting),
            Ask::AddSite(name, address, icon) => {
                return self.apart(move |tell| {
                    tell(Told::Busy(t("Adding %s", &[&name])));
                    let icon = Some(icon.as_str()).filter(|icon| !icon.is_empty());
                    let site = web::add(&name, &address, icon);
                    Told::Said(site.map(|site| t("%s is in the launcher", &[&site.name])))
                });
            }
            Ask::OpenSite(_) if !web::desktop() => {
                let none =
                    "A web app opens in a browser, which needs the desktop. Log in to it first";
                Told::Said(Err(t(none, &[])))
            }
            Ask::OpenSite(slug) => match run::detach(PROGRAM, &["web", "open", &slug]) {
                Ok(()) => return,
                Err(error) => Told::Said(Err(t("%s didn't start: %s", &[&PROGRAM, &error]))),
            },
            Ask::RemoveSite(name) => {
                Told::Said(web::remove(&name).map(|site| t("%s is removed", &[&site.name])))
            }
            Ask::Database(care, name) => {
                let caring = Caring(Arc::clone(&self.caring));
                let leaving = Arc::clone(&self.leaving);
                return self.apart(move |tell| {
                    let said = cared(care, &name, &leaving, tell);
                    drop(caring);
                    Told::Said(said)
                });
            }
            Ask::Shot(url) => {
                return self.apart(move |_| {
                    let shot = shots::fetch(&url);
                    Told::Shot(url, shot)
                });
            }
        };
        (self.tell)(told);
    }

    fn past(&self) -> Vec<Past> {
        let mut all = history::read();
        for did in all.iter_mut().flat_map(|past| &mut past.did) {
            let change = did.installs();
            let Some(item) = change.and_then(|change| self.store.item(&change.key)) else {
                continue;
            };
            match did.outcome {
                Outcome::Done if !item.half => did.opens = item.opens,
                Outcome::Failed => did.half = item.half && item.acts().contains(&Act::Remove),
                _ => {}
            }
        }
        all
    }

    fn apart(&self, work: impl FnOnce(&Tell) -> Told + Send + 'static) {
        let tell = Arc::clone(&self.tell);
        let spawned = thread::Builder::new().spawn(move || {
            let told = work(&tell);
            tell(told);
        });
        if let Err(error) = spawned {
            (self.tell)(Told::Said(Err(error.to_string())));
        }
    }

    fn run(&mut self, changes: Vec<Named>) {
        let mut others = Vec::new();
        for named in changes {
            let key = &named.change.key;
            let app = self.store.apps.iter().find(|app| app.id == key.id);
            let app = app.filter(|_| key.kind == Kind::App);
            match app.filter(|app| matches!(app.source, Source::Web(_))) {
                Some(app) => {
                    let (app, act) = (app.clone(), named.change.act);
                    self.apart(move |tell| {
                        tell(Told::Busy(act.doing(&app.name)));
                        let said = site(&app, act);
                        Told::Said(said.unwrap_or_else(|| Ok(String::new())))
                    });
                }
                None => others.push(named),
            }
        }
        self.queue.add(others);
        (self.tell)(Told::Waiting(self.queue.waiting().to_vec()));
        self.noted();
        self.next();
    }

    fn next(&mut self) {
        if self.job.is_some() {
            return;
        }
        let batch = self.queue.batch();
        if batch.is_empty() {
            return;
        }
        (self.tell)(Told::Waiting(self.queue.waiting().to_vec()));
        self.begin(&changes(&batch), Job::new(&batch));
    }

    fn set(&mut self, setting: &Setting) {
        if self.job.is_some() {
            let busy = t("Wait until the queue is done", &[]);
            (self.tell)(Told::Said(Err(busy)));
            return;
        }
        self.begin(&setting.words(), Job::default());
    }

    fn begin(&mut self, words: &[String], job: Job) {
        if !root() {
            (self.tell)(Told::Asking);
        }
        let work = self.work.clone();
        let started = Runner::start(words, move |heard| {
            let _ = work.send(Work::Heard(heard));
        });
        match started {
            Ok(runner) => {
                *locked(&self.running) = Some(runner);
                (self.tell)(Told::Began(job.clone()));
                self.job = Some(job);
                self.noted();
            }
            Err(error) => {
                let failed = t(
                    "Asking for an administrator's password failed: %s",
                    &[&error],
                );
                (self.tell)(Told::Said(Err(failed)));
            }
        }
    }

    fn over(&mut self, job: Job) {
        let stopped = self.stopped();
        after::over(&job);
        let left = match job.ok() && !stopped {
            true => Vec::new(),
            false => self.queue.clear(),
        };
        let more = !self.queue.waiting().is_empty();
        if !more {
            locked(&self.running).take();
        }
        (self.tell)(Told::Past(self.past()));
        (self.tell)(Told::Over(job));
        self.not_run(left);
        self.store = Store::read();
        (self.tell)(Told::Past(self.past()));
        (self.tell)(Told::Read(self.store.problem.clone()));
        if more {
            self.go_on();
        }
    }

    fn go_on(&mut self) {
        let left = match self.stopped() {
            true => self.queue.clear(),
            false => Vec::new(),
        };
        self.next();
        self.idle();
        self.not_run(left);
    }

    fn stopped(&self) -> bool {
        locked(&self.running).as_ref().is_some_and(Runner::stopped)
    }

    fn not_run(&self, left: Vec<Named>) {
        if !left.is_empty() {
            (self.tell)(Told::NotRun(left));
            (self.tell)(Told::Waiting(Vec::new()));
        }
    }

    fn idle(&self) {
        if self.job.is_none() {
            locked(&self.running).take();
            (self.tell)(Told::Idle);
        }
    }
}
