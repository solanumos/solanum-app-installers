use std::cell::{Cell, RefCell};
use std::rc::Rc;

use software_core::desk::Desk;
use software_core::items::Entry;
use software_core::keys;
use software_core::pages::Page;
use solanum_common::log;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::look::{self, SIDE};
use solanum_common::words::t;

use crate::choice::Picked;
use crate::form::Form;
use crate::frame::{Frame, Moved};
use crate::icons::Icons;
use crate::list::{List, Pressed};
use crate::lone::Lone;
use crate::notice::Notice;
use crate::pane::{self, Pane};
use crate::running::Running;
use crate::sheet;
use crate::tray::Tray;

const WIDE: i32 = 1180;
const HIGH: i32 = 720;
const COLUMN: i32 = 424;
const EDGES: i32 = 64;
const FEW: usize = 2;

pub struct Window {
    pub window: gtk::ApplicationWindow,
    pub frame: Rc<Frame>,
    pub list: Rc<List>,
    pub lone: Lone,
    pub pane: Pane,
    pub icons: Icons,
    pub running: Running,
    pub form: Rc<Form>,
    pub notice: Notice,
    pub tray: Tray,
    pub desk: Rc<RefCell<Desk>>,
    entering: Cell<bool>,
    least: Cell<i32>,
    roomy: Cell<bool>,
    looking: Cell<bool>,
    waiting: RefCell<Option<Vec<Entry>>>,
}

impl Window {
    pub fn open(app: &gtk::Application) -> Option<Rc<Window>> {
        let desk = Desk::open(|told| {
            glib::idle_add_once(move || {
                if let Some(window) = crate::open() {
                    window.act(|desk, on| desk.told(told, on));
                }
            });
        });
        let desk = desk
            .map_err(|error| log::warn(format_args!("the model can't start: {error}")))
            .ok()?;
        let window = gtk::ApplicationWindow::new(app);
        window.set_title(Some(&t("Software", &[])));
        window.set_default_size(WIDE, HIGH);
        let desk = Rc::new(RefCell::new(desk));
        let icons = Icons::default();
        let window = Rc::new(Window {
            window,
            frame: Frame::new(),
            list: List::new(desk.clone(), icons.clone()),
            lone: Lone::new(),
            pane: Pane::new(icons.clone()),
            icons,
            running: Running::new(),
            form: Form::new(),
            notice: Notice::new(),
            tray: Tray::new(),
            desk,
            entering: Cell::new(true),
            least: Cell::new(SIDE + COLUMN + pane::WIDE),
            roomy: Cell::new(true),
            looking: Cell::new(false),
            waiting: RefCell::default(),
        });
        window.lay_out();
        window.listen();
        window.watch();
        window.load();
        Some(window)
    }

    pub fn come(&self) {
        self.desk.borrow_mut().stay();
        self.window.present();
    }

    fn lay_out(&self) {
        let body = &self.frame.body;
        body.append(&self.running.root);
        body.append(&self.lone.root);
        body.append(&self.list.root);
        body.append(&self.form.root);
        self.frame.across.append(&self.pane.root);
        self.frame.foot.append(&self.notice.root);
        self.frame.foot.append(&self.tray.root);
        self.window.set_child(Some(&self.frame.root));
        self.tray.show(&[]);
        self.frame.select(Some(Page::Apps));
        self.arrange();
    }

    pub fn arrange(&self) {
        let desk = self.desk.borrow();
        let form = self.form.root.is_visible();
        let alone = self.lone.entry().is_some();
        let works = desk.on(Page::Running) && desk.job.is_some();
        let shown = self.list.current().filter(Entry::chosen);
        let told = shown.is_some_and(|entry| !matches!(entry, Entry::Did(_)));
        let (listed, roomy) = (!form && !alone, self.roomy.get());
        let looking = self.looking.get() && listed && told && !roomy;
        self.looking.set(looking);
        self.running.root.set_visible(works && !form);
        self.lone.root.set_visible(alone && !form);
        self.list.root.set_visible(listed);
        self.frame.column.set_visible(!looking);
        self.pane.whole(looking);
        let beside = listed && told && (roomy || looking);
        self.pane.root.set_visible(beside);
        self.settle();
    }

    fn settle(&self) {
        let across = gtk::Orientation::Horizontal;
        let room = self.frame.root.width() - self.frame.side.width();
        if room <= 0 {
            return;
        }
        let beside = match self.looking.get() {
            true => 0,
            false => self.pane.root.measure(across, -1).0,
        };
        self.frame.fit(room - beside);
        self.pane.fit(match self.looking.get() {
            true => room - EDGES,
            false => pane::ROOM,
        });
        self.form.fit(room);
        let narrow = Some(room).filter(|_| !self.roomy.get());
        self.list.fit(narrow);
        self.tray.fit(narrow);
    }

    fn fit(&self) {
        let across = gtk::Orientation::Horizontal;
        if self.roomy.get() {
            let column = self.frame.column.measure(across, -1).0;
            let beside = self.pane.root.measure(across, -1).0;
            let least = SIDE + column.max(COLUMN) + beside.max(pane::WIDE);
            self.least.set(least);
        }
        let held = self.within(&self.pane.root);
        let roomy = self.frame.root.width() >= self.least.get();
        let turned = self.roomy.replace(roomy) != roomy;
        self.arrange();
        match turned {
            true if held && !roomy => self.enter(),
            true => self.hint(),
            false => {}
        }
    }

    fn look(&self, looking: bool) {
        if !self.roomy.get() {
            look::spent();
            self.looking.set(looking);
            self.arrange();
            self.enter();
        }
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
        self.lone.button.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                let entry = window.lone.entry();
                window.act(|desk, _| desk.press(entry.as_ref(), 0));
            }
        });
        let window = Rc::downgrade(self);
        self.frame.choice.on_pick(move |picked| {
            if let Some(window) = window.upgrade() {
                match picked {
                    Picked::At(at) => window.act(|desk, _| desk.choose(at)),
                    Picked::Down => window.enter(),
                }
            }
        });
        let window = Rc::downgrade(self);
        self.form.on_end(move |wanted| {
            if let Some(window) = window.upgrade() {
                window.add_site(wanted);
            }
        });
        let window = Rc::downgrade(self);
        self.pane.back.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.look(false);
            }
        });
        let window = Rc::downgrade(self);
        self.pane.shot.on_want(move |url| {
            if let Some(window) = window.upgrade() {
                window.desk.borrow().fetch_shot(url);
            }
        });
        let window = Rc::downgrade(self);
        self.running.stop.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.act(|desk, _| desk.stop());
            }
        });
        let window = Rc::downgrade(self);
        self.tray.run.connect_clicked(move |_| {
            if let Some(window) = window.upgrade() {
                window.act(|desk, _| desk.run_marked());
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
        self.frame.room.hadjustment().connect_changed(move |_| {
            let window = window.clone();
            glib::idle_add_local_once(move || {
                if let Some(window) = window.upgrade() {
                    window.fit();
                }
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

    fn zones(&self) -> [gtk::Widget; 8] {
        [
            self.list.root.clone().upcast(),
            self.lone.root.clone().upcast(),
            self.form.root.clone().upcast(),
            self.running.root.clone().upcast(),
            self.pane.root.clone().upcast(),
            self.tray.root.clone().upcast(),
            self.frame.side.clone().upcast(),
            self.frame.choice.root.clone().upcast(),
        ]
    }

    fn focused(&self) -> Option<gtk::Widget> {
        gtk::prelude::RootExt::focus(&self.window)
    }

    fn within(&self, zone: &impl IsA<gtk::Widget>) -> bool {
        self.focused().is_some_and(|focus| focus.is_ancestor(zone))
    }

    fn tab(&self, back: bool) {
        let direction = match back {
            true => gtk::DirectionType::TabBackward,
            false => gtk::DirectionType::TabForward,
        };
        self.window.set_focus_visible(true);
        let zones = self.zones();
        let (list, side) = (&self.list.root, &self.frame.side);
        let now = zones.iter().position(|zone| self.within(zone));
        let whole = now.is_none_or(|now| zones[now] == *list || zones[now] == *side);
        let count = zones.len();
        let now = now.unwrap_or(count - 1);
        if !whole && zones[now].child_focus(direction) {
            return;
        }
        for step in 1..=count {
            let next = (now + if back { count - step } else { step }) % count;
            let moved = match &zones[next] {
                zone if !zone.is_mapped() => false,
                zone if zone == list => self.list.enter(),
                zone if zone == side => self.frame.enter(),
                zone => zone.child_focus(direction),
            };
            if moved {
                self.entering.set(false);
                return;
            }
        }
    }

    fn typing(&self) -> bool {
        self.focused()
            .is_some_and(|focus| focus.is::<gtk::Editable>())
    }

    fn popped(&self) -> bool {
        let popover = gtk::Popover::static_type();
        self.focused()
            .is_some_and(|focus| focus.ancestor(popover).is_some())
    }

    fn key(&self, key: gdk::Key, back: bool) -> bool {
        let typing = self.typing();
        match key {
            _ if self.popped() => return false,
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
        } else if self.looking.get() {
            self.look(false);
        } else if !self.frame.query().is_empty() {
            self.clear();
            self.load();
            self.enter();
        } else {
            self.window.close();
        }
    }

    fn moved(self: &Rc<Self>, moved: Moved) {
        match moved {
            Moved::Page(page) => {
                if self.desk.borrow().page != page {
                    self.entering.set(false);
                }
                self.show(page);
            }
            Moved::Typed => self.entering.set(false),
            Moved::Searched => self.search(),
            Moved::Enter => {
                self.search();
                self.enter();
            }
            Moved::Leave => self.leave(),
        }
    }

    fn search(self: &Rc<Self>) {
        let query = self.frame.query();
        if self.desk.borrow().query != query {
            self.looking.set(false);
            self.desk.borrow_mut().query = query;
            self.load();
        }
    }

    pub fn show(self: &Rc<Self>, page: Page) {
        look::spent();
        self.desk.borrow_mut().turn(page, self.list.spot());
        self.form.close();
        self.looking.set(false);
        self.frame.select(Some(page));
        self.frame.clear();
        self.load();
    }

    fn clear(&self) {
        self.frame.clear();
        self.desk.borrow_mut().query.clear();
    }

    pub fn go(self: &Rc<Self>, page: Page, thing: Option<&str>) {
        self.desk.borrow_mut().thing = thing.map(str::to_string);
        self.show(page);
        self.enter();
    }

    pub fn open_form(&self) {
        look::spent();
        self.form.open();
        self.arrange();
        self.hint();
    }

    pub fn close_form(self: &Rc<Self>) {
        look::spent();
        self.desk.borrow_mut().leave_form();
        self.form.close();
        self.arrange();
        self.enter();
    }

    pub fn enter(&self) {
        let entered = match self.lone.entry() {
            _ if self.looking.get() => self.pane.enter(),
            Some(_) => self.lone.button.grab_focus(),
            None => self.list.enter(),
        };
        self.entering.set(!entered);
        self.hint();
    }

    pub fn load(self: &Rc<Self>) {
        self.waiting.take();
        let desk = self.desk.borrow();
        let page = Some(desk.page).filter(|_| !desk.searching());
        self.frame.select(page);
        let (title, help) = desk.head();
        self.frame.head(&title, &help);
        self.frame.choice.show(desk.choice());
        drop(desk);
        self.arrange();
        let entries = self.desk.borrow_mut().load();
        if let Some(entries) = entries {
            self.fill(entries);
        }
    }

    pub fn found(self: &Rc<Self>, entries: Vec<Entry>) {
        let apps = entries.iter().any(|entry| matches!(entry, Entry::Item(_)));
        match self.icons.known() || !apps {
            true => self.fill(entries),
            false => drop(self.waiting.replace(Some(entries))),
        }
    }

    pub fn pictured(self: &Rc<Self>) {
        match self.waiting.take() {
            Some(entries) => self.fill(entries),
            None => self.list.repicture(),
        }
    }

    fn fill(self: &Rc<Self>, entries: Vec<Entry>) {
        let spot = self.list.spot();
        let (page, searching, aim) = {
            let desk = &mut *self.desk.borrow_mut();
            (desk.page, desk.searching(), desk.aim(spot))
        };
        let entering = self.entering.get();
        if entering && entries.iter().any(Entry::chosen) {
            self.entering.set(false);
        }
        let focus = self.list.held() || self.within(&self.lone.root) || entering;
        let mixed = !searching && page == Page::Installed;
        if self.lone.show(&entries) {
            self.list.set(Vec::new(), false, false, &aim);
            self.arrange();
            if focus {
                self.lone.button.grab_focus();
            }
            return;
        }
        self.arrange();
        self.list.set(entries, mixed, focus, &aim);
        let label = match searching {
            true => t("Search", &[]),
            false => page.label(),
        };
        self.list.name(&label);
        if searching && focus && self.list.first().is_none() {
            self.frame.find();
        }
    }

    pub fn hint(&self) {
        let entry = self.list.current();
        let marked = self.desk.borrow().marks.all().len();
        let searching = self.desk.borrow().searching();
        let focus = self.focused();
        let item = matches!(entry, Some(Entry::Item(_)));
        let several = marked > 0 && item && !self.looking.get();
        self.tray.lead(several);
        self.pane.lead(!several);
        let mut pairs: Vec<keys::Hint> = match () {
            _ if self.form.root.is_visible() => vec![("Enter", t("add it", &[]))],
            _ if self.frame.listing() => {
                vec![("Up Down", t("pages", &[])), ("Enter", t("open", &[]))]
            }
            _ if self.frame.typing() => match self.list.first() {
                Some(_) => vec![("Down", t("results", &[]))],
                None if self.lone.entry().is_some() => {
                    let word = self.lone.button.label().unwrap_or_default();
                    vec![("Down", keys::small(&word))]
                }
                None => Vec::new(),
            },
            _ if self.list.held() => {
                let actions = self.desk.borrow().actions(entry.as_ref());
                keys::hints(entry.as_ref(), &actions, marked)
            }
            _ if self.frame.choice.held() => vec![
                ("Down", t("rows", &[])),
                ("Left Right", t("change", &[])),
                ("Enter", t("choose", &[])),
            ],
            _ if self.within(&self.lone.root) => {
                let word = self.lone.button.label().unwrap_or_default();
                vec![("Enter", keys::small(&word))]
            }
            _ if focus.as_ref().is_some_and(|focus| focus.is::<gtk::Label>()) => {
                vec![("Ctrl C", t("copy", &[]))]
            }
            _ => match focus.and_downcast::<gtk::Button>() {
                Some(button) => {
                    let word = match button.label() {
                        Some(label) => keys::small(&label),
                        None if button.has_css_class("link") => t("open", &[]),
                        None => t("next screenshot", &[]),
                    };
                    vec![("Enter", word)]
                }
                None => Vec::new(),
            },
        };
        let told = entry.is_some_and(|entry| !matches!(entry, Entry::Did(_)));
        match self.list.held() {
            true if self.pane.root.is_visible() && self.pane.shot.any() => {
                pairs.push(("Left Right", t("screenshots", &[])));
            }
            true if told && !self.pane.root.is_visible() => {
                pairs.truncate(FEW);
                let key = match self.list.mirrored() {
                    true => "Left",
                    false => "Right",
                };
                pairs.push((key, t("more", &[])));
            }
            _ => {}
        }
        let leaves = match self.form.root.is_visible() || self.looking.get() {
            true => "go back",
            false if searching => "clear",
            false => "close",
        };
        let mut always = vec![("Tab", t("next", &[]))];
        if !self.typing() {
            always.push(("?", t("keys", &[])));
        }
        always.push(("Esc", t(leaves, &[])));
        self.frame.hint(&pairs, &always);
    }

    pub fn pressed(self: &Rc<Self>, pressed: Pressed) {
        if matches!(pressed, Pressed::Enter | Pressed::Mark | Pressed::Remove) {
            self.notice.hide();
        }
        match pressed {
            Pressed::Moved => self.looked(),
            Pressed::Up => {
                self.frame.choice.enter();
            }
            Pressed::Enter => self.act(Desk::enter),
            Pressed::Mark => self.mark(),
            Pressed::Remove => self.act(Desk::remove),
            Pressed::Turn(step) if self.pane.root.is_visible() => self.pane.shot.turn(step),
            Pressed::Turn(1) => self.look(true),
            Pressed::Turn(_) => {}
            Pressed::Look(at) if !self.roomy.get() => {
                self.list.go(at, true);
                self.look(true);
            }
            Pressed::Look(_) => {}
        }
    }
}
