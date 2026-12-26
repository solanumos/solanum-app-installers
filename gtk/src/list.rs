use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use software_core::change::{Act, Kind};
use software_core::desk::{Aim, Desk, Spot};
use software_core::items::{Entry, near, retire, step};
use software_core::pages::Page;
use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};
use solanum_common::words::t;

use crate::icons::Icons;
use crate::lines::Lines;
use crate::row::{Row, Shows};
use crate::slide::{Sight, Slide, Span};

const FAR: isize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Moved,
    Up,
    Enter,
    Mark,
    Remove,
    Turn(i32),
    Look(usize),
}

type Heard = Rc<dyn Fn(Pressed)>;

pub struct List {
    pub root: gtk::ScrolledWindow,
    view: gtk::ListView,
    slide: Rc<Slide>,
    lines: Lines,
    picks: gtk::SingleSelection,
    entries: RefCell<Vec<Entry>>,
    headings: RefCell<HashMap<usize, String>>,
    rows: RefCell<HashMap<gtk::ListItem, Rc<Row>>>,
    desk: Rc<RefCell<Desk>>,
    mixed: Cell<bool>,
    checked: Cell<bool>,
    pictured: Cell<bool>,
    room: Cell<Option<i32>>,
    icons: Icons,
    quiet: Cell<bool>,
    heard: RefCell<Option<Heard>>,
}

fn folded(entries: Vec<Entry>) -> (Vec<Entry>, HashMap<usize, String>) {
    let heading = |entry: &Entry| matches!(entry, Entry::Heading { .. });
    if !entries.iter().any(heading) {
        return (entries, HashMap::new());
    }
    let mut rows = Vec::with_capacity(entries.len());
    let mut headings = HashMap::new();
    for entry in entries {
        match entry {
            Entry::Heading { text } => {
                headings.insert(rows.len(), text);
            }
            entry => rows.push(entry),
        }
    }
    (rows, headings)
}

fn described(heading: &str, entry: &Entry, marked: Option<Act>) -> String {
    let face = entry.face(marked);
    let state = match entry {
        Entry::Item(item) if marked.is_none() => item.state(),
        Entry::Did(_) => face.room,
        _ => face.badge,
    };
    let (told, again) = match entry {
        Entry::Did(did) => (did.outcome.told(), did.again().unwrap_or_default()),
        _ => Default::default(),
    };
    let heading = heading.to_string();
    let said = [heading, told, face.detail, again, face.from, state];
    let said: Vec<String> = said.into_iter().filter(|part| !part.is_empty()).collect();
    said.join(". ")
}

fn sight(view: &gtk::ListView) -> Sight {
    let span = |row: &gtk::Widget| -> Option<Span> {
        let bounds = row.compute_bounds(view)?;
        let top = f64::from(bounds.y());
        Some((top, top + f64::from(bounds.height())))
    };
    let rows = std::iter::successors(view.first_child(), |row| row.next_sibling());
    let rows = rows.filter(WidgetExt::is_child_visible);
    Sight {
        rows: rows.filter_map(|row| span(&row)).collect(),
        held: view.focus_child().as_ref().and_then(span),
    }
}

impl List {
    pub fn new(desk: Rc<RefCell<Desk>>, icons: Icons) -> Rc<List> {
        let lines = Lines::default();
        let picks = gtk::SingleSelection::new(Some(lines.clone()));
        picks.set_autoselect(false);
        picks.set_can_unselect(true);
        let view = gtk::ListView::new(Some(picks.clone()), None::<gtk::ListItemFactory>);
        view.add_css_class("rows");
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .overlay_scrolling(false)
            .hexpand(true)
            .vexpand(true)
            .child(&view)
            .build();
        root.add_css_class("list");
        let own = view.downgrade();
        let slide = Slide::new(&root, move || {
            let view = own.upgrade();
            view.map_or_else(Sight::default, |view| sight(&view))
        });
        let list = Rc::new(List {
            root,
            view,
            slide,
            lines,
            picks,
            entries: RefCell::default(),
            headings: RefCell::default(),
            rows: RefCell::default(),
            desk,
            mixed: Cell::new(false),
            checked: Cell::new(false),
            pictured: Cell::new(false),
            room: Cell::new(None),
            icons,
            quiet: Cell::new(false),
            heard: RefCell::default(),
        });
        list.make();
        list.listen();
        list
    }

    fn make(self: &Rc<Self>) {
        let factory = gtk::SignalListItemFactory::new();
        let list = Rc::downgrade(self);
        factory.connect_setup(move |_, item| {
            if let (Some(list), Some(item)) = (list.upgrade(), item.downcast_ref()) {
                list.set_up(item);
            }
        });
        let list = Rc::downgrade(self);
        factory.connect_bind(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>();
            if let (Some(list), Some(item)) = (list.upgrade(), item) {
                let row = list.rows.borrow().get(item).cloned();
                row.iter().for_each(|row| list.draw(item, row));
            }
        });
        let list = Rc::downgrade(self);
        factory.connect_teardown(move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>();
            if let (Some(list), Some(item)) = (list.upgrade(), item) {
                list.rows.borrow_mut().remove(item);
            }
        });
        self.view.set_factory(Some(&factory));
    }

    fn set_up(self: &Rc<Self>, item: &gtk::ListItem) {
        let row = Rc::new(Row::new());
        item.set_child(Some(&row.root));
        let click = gtk::GestureClick::new();
        let (list, own) = (Rc::downgrade(self), item.downgrade());
        click.connect_pressed(move |click, _, _, _| {
            if let (Some(list), Some(item)) = (list.upgrade(), own.upgrade()) {
                click.set_state(gtk::EventSequenceState::Claimed);
                let whole = list.whole(&item);
                list.go(item.position() as usize, true);
                list.hear(Pressed::Mark);
                if !whole {
                    look::spent();
                }
            }
        });
        if let Some(around) = row.check.parent() {
            around.add_controller(click);
        }
        let look = gtk::GestureClick::new();
        let (list, own) = (Rc::downgrade(self), item.downgrade());
        look.connect_released(move |_, _, _, _| {
            let item = own.upgrade().filter(gtk::ListItem::is_selectable);
            if let (Some(list), Some(item)) = (list.upgrade(), item) {
                list.hear(Pressed::Look(item.position() as usize));
            }
        });
        row.root.add_controller(look);
        for (button, pressed) in [(&row.offer, Pressed::Enter), (&row.remove, Pressed::Remove)] {
            let (list, own) = (Rc::downgrade(self), item.downgrade());
            button.connect_clicked(move |_| {
                if let (Some(list), Some(item)) = (list.upgrade(), own.upgrade()) {
                    list.go(item.position() as usize, true);
                    list.hear(pressed);
                }
            });
        }
        self.rows.borrow_mut().insert(item.clone(), row);
    }

    fn whole(&self, item: &gtk::ListItem) -> bool {
        let row = item.child().and_then(|row| row.parent());
        let bounds = row.and_then(|row| row.compute_bounds(&self.root));
        bounds.is_none_or(|bounds| {
            let end = bounds.y() + bounds.height();
            bounds.y() > -1.0 && end < self.root.height() as f32 + 1.0
        })
    }

    fn draw(&self, item: &gtk::ListItem, row: &Row) {
        let at = item.position() as usize;
        let entries = self.entries.borrow();
        let Some(entry) = entries.get(at) else {
            return;
        };
        let headings = self.headings.borrow();
        let heading = headings.get(&at).map_or("", String::as_str);
        let marked = self.desk.borrow().marked(entry);
        let face = entry.face(marked);
        row.check.set_active(marked.is_some());
        row.head(heading, at == 0);
        let before = at.checked_sub(1).and_then(|before| entries.get(before));
        let pick = matches!(entry, Entry::Item(found) if found.key.kind == Kind::App);
        let owned = self.mixed.get();
        let shows = Shows {
            ruled: heading.is_empty() && before.is_some_and(Entry::chosen),
            checked: self.checked.get(),
            mixed: pick || owned,
            owned: owned && marked.is_none(),
            pictured: self.pictured.get(),
            room: self.room.get(),
        };
        row.show(entry, &face, shows, &self.icons);
        let chosen = entry.chosen();
        item.set_selectable(chosen);
        item.set_activatable(chosen);
        item.set_focusable(chosen);
        item.set_accessible_label(&face.name);
        item.set_accessible_description(&described(heading, entry, marked));
    }

    fn picture(&self, entries: &[Entry]) {
        let desk = self.desk.borrow();
        let bare = match desk.page {
            Page::Packages => true,
            Page::Tools | Page::Extras => !desk.searching(),
            _ => false,
        };
        self.pictured.set(!bare && self.icons.enough(entries));
    }

    pub fn repicture(&self) {
        self.picture(&self.entries.borrow());
        self.redraw();
    }

    pub fn fit(&self, room: Option<i32>) {
        if self.room.replace(room) != room {
            self.redraw();
            self.slide.settle(false);
        }
    }

    pub fn redraw(&self) {
        let rows = self.rows.borrow().clone();
        for (item, row) in rows.iter().filter(|(item, _)| item.item().is_some()) {
            self.draw(item, row);
        }
    }

    fn listen(self: &Rc<Self>) {
        let list = Rc::downgrade(self);
        self.picks.connect_selected_notify(move |_| {
            if let Some(list) = list.upgrade().filter(|list| !list.quiet.get()) {
                list.hear(Pressed::Moved);
            }
        });
        let list = Rc::downgrade(self);
        self.view.connect_activate(move |_, _| {
            if let Some(list) = list.upgrade() {
                list.hear(Pressed::Enter);
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let list = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            glib::Propagation::from(list.upgrade().is_some_and(|list| list.key(key)))
        });
        self.view.add_controller(keys);
    }

    pub fn on_press(&self, heard: impl Fn(Pressed) + 'static) {
        self.heard.replace(Some(Rc::new(heard)));
    }

    fn hear(&self, pressed: Pressed) {
        let heard = self.heard.borrow().clone();
        if let Some(heard) = heard {
            heard(pressed);
        }
    }

    fn key(&self, key: gdk::Key) -> bool {
        match key {
            gdk::Key::Up | gdk::Key::KP_Up => self.step(-1),
            gdk::Key::Down | gdk::Key::KP_Down => self.step(1),
            gdk::Key::Page_Up | gdk::Key::KP_Page_Up => self.step(-FAR),
            gdk::Key::Page_Down | gdk::Key::KP_Page_Down => self.step(FAR),
            gdk::Key::Home | gdk::Key::KP_Home => self.step(isize::MIN),
            gdk::Key::End | gdk::Key::KP_End => self.step(isize::MAX),
            gdk::Key::space => self.hear(Pressed::Mark),
            gdk::Key::Delete | gdk::Key::KP_Delete => self.hear(Pressed::Remove),
            gdk::Key::Left | gdk::Key::KP_Left => self.turn(-1),
            gdk::Key::Right | gdk::Key::KP_Right => self.turn(1),
            _ => return false,
        }
        true
    }

    pub fn mirrored(&self) -> bool {
        self.view.direction() == gtk::TextDirection::Rtl
    }

    fn turn(&self, step: i32) {
        let step = if self.mirrored() { -step } else { step };
        self.hear(Pressed::Turn(step));
    }

    pub fn first(&self) -> Option<usize> {
        near(&self.entries.borrow(), 0, true)
    }

    fn step(&self, by: isize) {
        let now = match self.picks.selected() {
            gtk::INVALID_LIST_POSITION => 0,
            at => at as usize,
        };
        let to = step(&self.entries.borrow(), now, by);
        match to {
            Some(at) if at == now && by == -1 => self.hear(Pressed::Up),
            Some(at) => self.go(at, true),
            None => {}
        }
    }

    pub fn go(&self, at: usize, focus: bool) {
        self.reach(at, focus);
        self.slide.settle(false);
    }

    fn reach(&self, at: usize, focus: bool) {
        let flags = gtk::ListScrollFlags::SELECT | gtk::ListScrollFlags::FOCUS;
        self.view.scroll_to(at as u32, flags, None);
        if focus {
            self.view.grab_focus();
        }
    }

    pub fn current(&self) -> Option<Entry> {
        let at = self.picks.selected() as usize;
        self.entries.borrow().get(at).cloned()
    }

    pub fn spot(&self) -> Option<Spot> {
        Some((self.current()?, self.picks.selected() as usize))
    }

    pub fn held(&self) -> bool {
        let focus = self.view.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus == self.view || focus.is_ancestor(&self.view))
    }

    pub fn enter(&self) -> bool {
        let at = self.picks.selected() as usize;
        let there = self.entries.borrow().get(at).is_some_and(Entry::chosen);
        let at = Some(at).filter(|_| there).or_else(|| self.first());
        if let Some(at) = at {
            self.go(at, true);
        }
        at.is_some()
    }

    pub fn set(&self, entries: Vec<Entry>, mixed: bool, focus: bool, aim: &Aim) {
        let (entries, headings) = folded(entries);
        self.headings.replace(headings);
        let alike = {
            let old = self.entries.borrow();
            let mut pairs = old.iter().zip(&entries);
            old.len() == entries.len() && pairs.all(|(old, new)| old.same(new))
        };
        self.mixed.set(mixed);
        let item = |entry: &Entry| matches!(entry, Entry::Item(_));
        self.checked.set(entries.iter().any(item));
        self.picture(&entries);
        let (count, held) = (entries.len(), self.held());
        let at = aim.place(&entries);
        retire(self.entries.replace(entries));
        self.quiet.set(true);
        if alike {
            self.redraw();
        } else {
            self.picks.set_selected(gtk::INVALID_LIST_POSITION);
            self.lines.reset(count);
        }
        let now = self.picks.selected() as usize;
        let at = at.or_else(|| self.first());
        let stays = alike && held;
        if let Some(at) = at.filter(|at| *at != now || focus && !stays) {
            self.reach(at, focus);
            self.slide.settle(!alike);
        }
        self.quiet.set(false);
        self.hear(Pressed::Moved);
    }

    pub fn name(&self, label: &str) {
        let label = t("%s, %d rows", &[&label, &self.entries.borrow().len()]);
        self.view
            .update_property(&[gtk::accessible::Property::Label(&label)]);
    }
}
