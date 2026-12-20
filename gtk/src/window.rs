use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use software_core::history::{self, Past};
use software_core::items::Entry;
use software_core::job::{Job, Named};
use software_core::keys;
use software_core::lists::View;
use software_core::model::{Ask, Model};
use software_core::pages::Page;
use software_core::queue::Marks;
use solanum_common::log;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::form::Form;
use crate::frame::{Frame, Moved};
use crate::icons::Icons;
use crate::list::{List, Pressed};
use crate::notice::Notice;
use crate::pane::Pane;
use crate::running::Running;
use crate::sheet;
use crate::tray::Tray;

const WIDE: i32 = 1180;
const HIGH: i32 = 720;
const ROOMY: i32 = 860;

pub struct Window {
    pub window: gtk::ApplicationWindow,
    pub frame: Rc<Frame>,
    pub list: Rc<List>,
    pub pane: Pane,
    pub icons: Icons,
    pub running: Running,
    pub form: Rc<Form>,
    pub notice: Notice,
    pub tray: Tray,
    pub model: Model,
    pub marks: Rc<RefCell<Marks>>,
    pub page: Cell<Page>,
    pub view: Cell<View>,
    pub ready: Cell<bool>,
    pub aim: RefCell<Option<String>>,
    pub adding: RefCell<Option<String>>,
    places: RefCell<HashMap<Page, Entry>>,
    shown: RefCell<(Option<Page>, String)>,
    pub asked: RefCell<Vec<Named>>,
    pub agreed: RefCell<Vec<String>>,
    pub job: RefCell<Option<Job>>,
    pub waiting: RefCell<Vec<Named>>,
    pub past: RefCell<Vec<Past>>,
    pub going: Cell<bool>,
    entering: Cell<bool>,
    pub leaving: Cell<bool>,
    middle: gtk::Box,
}

impl Window {
    pub fn open(app: &gtk::Application) -> Option<Rc<Window>> {
        let model = Model::start(|told| {
            glib::idle_add_once(move || {
                if let Some(window) = crate::open() {
                    window.told(told);
                }
            });
        });
        let model = model
            .map_err(|error| log::warn(format_args!("the model can't start: {error}")))
            .ok()?;
        let window = gtk::ApplicationWindow::new(app);
        window.set_title(Some(&t("Software", &[])));
        window.set_default_size(WIDE, HIGH);
        let marks = Rc::new(RefCell::new(Marks::default()));
        let icons = Icons::default();
        let window = Rc::new(Window {
            window,
            frame: Frame::new(),
            list: List::new(marks.clone(), icons.clone()),
            pane: Pane::new(icons.clone()),
            icons,
            running: Running::new(),
            form: Form::new(),
            notice: Notice::new(),
            tray: Tray::new(),
            model,
            marks,
            page: Cell::new(Page::Apps),
            view: Cell::default(),
            ready: Cell::new(false),
            aim: RefCell::default(),
            adding: RefCell::default(),
            places: RefCell::default(),
            shown: RefCell::default(),
            asked: RefCell::default(),
            agreed: RefCell::default(),
            job: RefCell::default(),
            waiting: RefCell::default(),
            past: RefCell::default(),
            going: Cell::new(false),
            entering: Cell::new(true),
            leaving: Cell::new(false),
            middle: gtk::Box::new(gtk::Orientation::Horizontal, 0),
        });
        window.lay_out();
        window.listen();
        window.watch();
        window.load();
        window.model.ask(Ask::Read);
        Some(window)
    }

    pub fn come(&self) {
        self.leaving.set(false);
        self.window.present();
    }

    fn lay_out(&self) {
        self.middle.append(&self.list.root);
        self.middle.append(&self.pane.root);
        let body = &self.frame.body;
        body.append(&self.running.root);
        body.append(&self.middle);
        body.append(&self.form.root);
        self.frame.foot.append(&self.notice.root);
        self.frame.foot.append(&self.tray.root);
        self.window.set_child(Some(&self.frame.root));
        self.running.show(None);
        self.tray.show(&[]);
        self.frame.select(Some(Page::Apps));
    }

    fn listen(self: &Rc<Self>) {
        let window = Rc::downgrade(self);
        self.frame.on_move(move |moved| {
            if let Some(window) = window.upgrade() {
                window.moved(moved);
            }
        });
        let window = Rc::downgrade(self);
        self.list.on_press(move |pressed| {
            if let Some(window) = window.upgrade() {
                window.pressed(pressed);
            }
        });
        let window = Rc::downgrade(self);
        self.form.on_end(move |wanted| {
            if let Some(window) = window.upgrade() {
                window.add_site(wanted);
            }
        });
        let window = Rc::downgrade(self);
        self.pane.shot.on_want(move |url| {
            if let Some(window) = window.upgrade() {
                window.model.ask(Ask::Shot(url));
            }
        });
        let window = Rc::downgrade(self);
        self.running.stop.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.stop();
            }
        });
        let window = Rc::downgrade(self);
        self.tray.run.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.run_marked();
            }
        });
        let window = Rc::downgrade(self);
        self.tray.clear.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.unmark();
            }
        });
    }

    fn watch(self: &Rc<Self>) {
        let window = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            glib::Propagation::from(window.upgrade().is_some_and(|window| window.stays()))
        });
        let window = Rc::downgrade(self);
        self.window.connect_focus_widget_notify(move |_| {
            if let Some(window) = window.upgrade() {
                window.hint();
            }
        });
        let window = Rc::downgrade(self);
        self.window.connect_realize(move |own| {
            let window = window.clone();
            let Some(surface) = own.surface() else {
                return;
            };
            surface.connect_layout(move |_, wide, _| {
                let window = window.clone();
                glib::idle_add_local_once(move || {
                    if let Some(window) = window.upgrade() {
                        window.pane.root.set_visible(wide >= ROOMY);
                    }
                });
            });
        });
        let keys = gtk::EventControllerKey::new();
        let window = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let window = window.upgrade().filter(|_| key == gdk::Key::Escape);
            window.iter().for_each(|window| window.leave());
            glib::Propagation::from(window.is_some())
        });
        self.window.add_controller(keys);
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, held| {
            let back = held.contains(gdk::ModifierType::SHIFT_MASK);
            let window = window.upgrade();
            glib::Propagation::from(window.is_some_and(|window| window.key(key, back)))
        });
        self.window.add_controller(keys);
    }

    fn zones(&self) -> [gtk::Widget; 6] {
        [
            self.list.root.clone().upcast(),
            self.form.root.clone().upcast(),
            self.running.root.clone().upcast(),
            self.pane.root.clone().upcast(),
            self.tray.root.clone().upcast(),
            self.frame.side.clone().upcast(),
        ]
    }

    fn tab(&self, back: bool) {
        let direction = match back {
            true => gtk::DirectionType::TabBackward,
            false => gtk::DirectionType::TabForward,
        };
        self.window.set_focus_visible(true);
        let zones = self.zones();
        let (first, last) = (0, zones.len() - 1);
        let focus = gtk::prelude::RootExt::focus(&self.window);
        let holds =
            |zone: &gtk::Widget| focus.as_ref().is_some_and(|focus| focus.is_ancestor(zone));
        let now = zones.iter().position(holds).unwrap_or(last);
        if now != first && now != last && zones[now].child_focus(direction) {
            return;
        }
        let count = zones.len();
        for step in 1..=count {
            let next = (now + if back { count - step } else { step }) % count;
            let moved = match next {
                _ if !zones[next].is_mapped() => false,
                next if next == first => self.list.enter(),
                next if next == last => self.frame.enter(),
                next => zones[next].child_focus(direction),
            };
            if moved {
                return;
            }
        }
    }

    fn typing(&self) -> bool {
        let focus = gtk::prelude::RootExt::focus(&self.window);
        focus.is_some_and(|focus| focus.is::<gtk::Editable>())
    }

    fn key(&self, key: gdk::Key, back: bool) -> bool {
        let typing = self.typing();
        match key {
            gdk::Key::Tab => self.tab(back),
            gdk::Key::ISO_Left_Tab => self.tab(true),
            gdk::Key::question if !typing => sheet::open(&self.window),
            gdk::Key::slash if !typing => self.frame.find(),
            _ => return false,
        }
        true
    }

    fn leave(self: &Rc<Self>) {
        if self.form.root.is_visible() {
            self.add_site(None);
        } else if !self.frame.query().is_empty() {
            self.frame.clear();
            self.load();
            self.enter();
        } else {
            self.window.close();
        }
    }

    fn moved(self: &Rc<Self>, moved: Moved) {
        match moved {
            Moved::Page(page) => self.show(page),
            Moved::Searched => {
                if !self.frame.query().is_empty() {
                    self.frame.find();
                }
                self.load();
            }
            Moved::Enter => self.enter(),
            Moved::Leave => self.leave(),
        }
    }

    pub fn show(self: &Rc<Self>, page: Page) {
        self.remember();
        self.page.set(page);
        self.form.close();
        self.middle.set_visible(true);
        self.frame.select(Some(page));
        self.frame.clear();
        self.load();
    }

    fn remember(&self) {
        let shown = self.shown.borrow();
        let page = shown.0.filter(|_| shown.1.is_empty());
        if let (Some(page), Some(entry)) = (page, self.list.current()) {
            self.places.borrow_mut().insert(page, entry);
        }
    }

    pub fn go(self: &Rc<Self>, page: Page, thing: Option<&str>) {
        self.aim.replace(thing.map(str::to_string));
        self.show(page);
        self.enter();
    }

    pub fn open_form(&self) {
        self.middle.set_visible(false);
        self.form.open();
        self.hint();
    }

    pub fn close_form(self: &Rc<Self>) {
        self.form.close();
        self.middle.set_visible(true);
        self.enter();
    }

    pub fn enter(&self) {
        self.entering.set(!self.list.enter());
        self.hint();
    }

    pub fn load(self: &Rc<Self>) {
        let (page, query) = (self.page.get(), self.frame.query());
        let searching = !query.is_empty();
        self.running
            .root
            .set_visible(page == Page::Running && !searching && self.job.borrow().is_some());
        self.frame.select(Some(page).filter(|_| !searching));
        match searching {
            true => self.head_search(&query),
            false => self.frame.head(&page.label(), &page.help()),
        }
        if !self.ready.get() && (page != Page::Running || searching) {
            let reading = t("Reading the apps and packages", &[]);
            return self.fill(vec![Entry::note(&reading)]);
        }
        match (searching, page) {
            (true, Page::Packages) => {
                let only = self.view.get().only_installed;
                self.model.ask(Ask::Packages(query, only));
            }
            (true, _) => self.model.ask(Ask::Search(query)),
            (false, Page::Running) => self.fill(self.went()),
            (false, _) => self.model.ask(Ask::Page(page, self.view.get())),
        }
    }

    fn head_search(&self, query: &str) {
        let (title, help) = match self.page.get() {
            Page::Packages => ("Packages matching %s", "The best matches, at most 200"),
            _ => (
                "Matching %s",
                "Apps first, then Flathub, then Debian packages, at most 200 of each",
            ),
        };
        self.frame.head(&t(title, &[&query]), &t(help, &[]));
    }

    pub fn went(&self) -> Vec<Entry> {
        let job = self.job.borrow();
        history::entries(job.as_ref(), &self.waiting.borrow(), &self.past.borrow())
    }

    pub fn fill(self: &Rc<Self>, entries: Vec<Entry>) {
        let (page, query) = (self.page.get(), self.frame.query());
        let searching = !query.is_empty();
        let now = (Some(page), query);
        let again = self.shown.replace(now.clone()) == now;
        let place = || self.places.borrow().get(&page).cloned();
        let place = match self.list.current().filter(|_| again) {
            None if !searching => place(),
            current => current,
        };
        let aim = self.aim.borrow().clone();
        let entering = self.entering.get() && !searching;
        if entering && entries.iter().any(Entry::chosen) {
            self.entering.set(false);
        }
        let focus = self.list.held() || entering;
        let mixed = !searching && page == Page::Installed;
        self.list.set(entries, mixed, focus, |entry| match &aim {
            Some(word) => entry.named(word),
            None => place.as_ref().is_some_and(|place| entry.same(place)),
        });
        let label = match searching {
            true => t("Search", &[]),
            false => page.label(),
        };
        self.list.name(&label);
        if self.ready.get() {
            self.aim.take();
        }
    }

    pub fn hint(&self) {
        let entry = self.list.current();
        let marked = self.marks.borrow().all().len();
        let searching = !self.frame.query().is_empty();
        let mut pairs: Vec<keys::Hint> = match () {
            _ if self.form.root.is_visible() => vec![("Enter", t("add it", &[]))],
            _ if self.frame.listing() => {
                vec![("Up Down", t("pages", &[])), ("Enter", t("open", &[]))]
            }
            _ if self.frame.typing() => vec![("Down", t("results", &[]))],
            _ if self.list.held() => keys::hints(entry.as_ref(), marked),
            _ => vec![("Enter", t("press", &[]))],
        };
        if self.list.held() && self.pane.root.is_visible() && self.pane.shot.any() {
            pairs.push(("Left Right", t("screenshots", &[])));
        }
        pairs.push(("Tab", t("next", &[])));
        if self.list.held() {
            pairs.push(("", t("type to search", &[])));
        }
        let leaves = match self.form.root.is_visible() {
            true => "go back",
            false if searching => "clear",
            false => "close",
        };
        pairs.push(("Esc", t(leaves, &[])));
        if !self.typing() {
            pairs.push(("?", t("keys", &[])));
        }
        self.frame.hint(&pairs);
    }

    pub fn pressed(self: &Rc<Self>, pressed: Pressed) {
        match pressed {
            Pressed::Moved => self.looked(),
            Pressed::Enter if !self.marks.borrow().all().is_empty() && self.on_item() => {
                self.run_marked();
            }
            Pressed::Enter => self.act(0),
            Pressed::Mark => self.mark(),
            Pressed::Remove => self.remove(),
            Pressed::Turn(step) if self.pane.root.is_visible() => self.pane.shot.turn(step),
            Pressed::Turn(_) => {}
        }
    }

    fn on_item(&self) -> bool {
        matches!(self.list.current(), Some(Entry::Item(_)))
    }
}
