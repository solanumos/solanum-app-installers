use std::cell::{Cell, RefCell};
use std::rc::Rc;

use software_core::keys::Hint;
use software_core::pages::Page;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{gdk, glib};
use solanum_common::look::{self, Hints, Pane, SIDE};
use solanum_common::words::t;

use crate::choice::Choice;
use crate::row::{caption, say};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    Page(Page),
    Typed,
    Searched,
    Enter,
    Leave,
}

type Heard = Rc<dyn Fn(Moved)>;

pub struct Frame {
    pub root: gtk::Box,
    pub side: gtk::Box,
    pub room: gtk::ScrolledWindow,
    pub across: gtk::Box,
    pub column: gtk::Box,
    pub body: gtk::Box,
    pub foot: gtk::Box,
    pub choice: Rc<Choice>,
    top: gtk::Box,
    search: gtk::SearchEntry,
    pages: gtk::ListBox,
    pane: Pane,
    words: Vec<gtk::Label>,
    title: gtk::Label,
    help: gtk::Label,
    hints: Hints,
    quiet: Cell<bool>,
    heard: RefCell<Option<Heard>>,
}

fn search() -> gtk::SearchEntry {
    let search = look::search();
    search.set_width_chars(8);
    search.set_max_width_chars(8);
    search
}

fn entry(page: Page) -> (gtk::ListBoxRow, gtk::Label) {
    let (label, word) = (caption(&page.label(), "page"), caption("", "word"));
    label.set_hexpand(true);
    word.set_visible(false);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&label);
    line.append(&word);
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&line));
    row.update_property(&[gtk::accessible::Property::Label(&page.label())]);
    (row, word)
}

fn head(row: &gtk::ListBoxRow, before: Option<&gtk::ListBoxRow>) {
    let page = |row: &gtk::ListBoxRow| Page::ALL.get(usize::try_from(row.index()).ok()?);
    let group = page(row).map(|page| page.group());
    let first = before.and_then(page).map(|page| page.group()) != group;
    let head = group
        .filter(|_| first)
        .map(|text| caption(&text, "heading"));
    let head = head.inspect(|head| match before {
        Some(_) => {}
        None => head.add_css_class("first"),
    });
    row.set_header(head.as_ref());
}

impl Frame {
    pub fn new() -> Rc<Frame> {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("frame");
        let search = search();
        search.set_key_capture_widget(Some(&root));
        let pages = gtk::ListBox::new();
        pages.add_css_class("pages");
        pages.update_property(&[gtk::accessible::Property::Label(&t("Pages", &[]))]);
        let entries = Page::ALL.map(entry);
        entries.iter().for_each(|(row, _)| pages.append(row));
        pages.set_header_func(head);
        let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
        side.add_css_class("sidebar");
        side.set_size_request(SIDE, -1);
        let pane = Pane::new(&pages);
        side.append(&search);
        side.append(pane.widget());
        pane.middle();
        let (title, help) = (caption("", "title"), caption("", "help"));
        title.set_wrap(true);
        help.set_wrap(true);
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        body.set_vexpand(true);
        let names = gtk::Box::new(gtk::Orientation::Vertical, 0);
        names.add_css_class("content");
        names.set_hexpand(true);
        names.append(&title);
        names.append(&help);
        let choice = Choice::new();
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        top.append(&names);
        top.append(&choice.root);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_hexpand(true);
        column.append(&top);
        column.append(&body);
        let across = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        across.set_vexpand(true);
        across.append(&column);
        let foot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let hints = Hints::new();
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.append(&across);
        page.append(&foot);
        page.append(hints.widget());
        let room = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_width(true)
            .hexpand(true)
            .vexpand(true)
            .child(&page)
            .build();
        root.append(&side);
        root.append(&room);
        let frame = Rc::new(Frame {
            root,
            side,
            room,
            across,
            column,
            body,
            foot,
            choice,
            top,
            search,
            pages,
            pane,
            words: entries.map(|(_, word)| word).to_vec(),
            title,
            help,
            hints,
            quiet: Cell::new(false),
            heard: RefCell::default(),
        });
        frame.listen();
        frame
    }

    fn listen(self: &Rc<Self>) {
        let frame = Rc::downgrade(self);
        self.pages.connect_row_selected(move |_, row| {
            let frame = frame.upgrade().filter(|frame| !frame.quiet.get());
            let page = row.and_then(|row| Page::ALL.get(usize::try_from(row.index()).ok()?));
            if let (Some(frame), Some(page)) = (frame, page) {
                frame.hear(Moved::Page(*page));
            }
        });
        let frame = Rc::downgrade(self);
        self.pages.connect_row_activated(move |_, _| {
            frame
                .upgrade()
                .iter()
                .for_each(|frame| frame.hear(Moved::Enter));
        });
        let frame = Rc::downgrade(self);
        self.search.connect_search_changed(move |_| {
            let frame = frame.upgrade();
            frame.iter().for_each(|frame| frame.hear(Moved::Searched));
        });
        let frame = Rc::downgrade(self);
        self.search.connect_changed(move |_| {
            let frame = frame.upgrade().filter(|frame| !frame.query().is_empty());
            if let Some(frame) = frame {
                frame.find();
                frame.hear(Moved::Typed);
            }
        });
        let frame = Rc::downgrade(self);
        self.search.connect_activate(move |_| {
            frame
                .upgrade()
                .iter()
                .for_each(|frame| frame.hear(Moved::Enter));
        });
        let frame = Rc::downgrade(self);
        self.search.connect_stop_search(move |_| {
            frame
                .upgrade()
                .iter()
                .for_each(|frame| frame.hear(Moved::Leave));
        });
        let down = gtk::EventControllerKey::new();
        down.set_propagation_phase(gtk::PropagationPhase::Capture);
        let frame = Rc::downgrade(self);
        down.connect_key_pressed(move |_, key, _, _| {
            let down = matches!(key, gdk::Key::Down | gdk::Key::KP_Down);
            let frame = frame.upgrade().filter(|_| down);
            frame.iter().for_each(|frame| frame.hear(Moved::Enter));
            glib::Propagation::from(down)
        });
        self.search.add_controller(down);
    }

    pub fn on_move(&self, heard: impl Fn(Moved) + 'static) {
        self.heard.replace(Some(Rc::new(heard)));
    }

    fn hear(&self, moved: Moved) {
        let heard = self.heard.borrow().clone();
        if let Some(heard) = heard {
            heard(moved);
        }
    }

    pub fn query(&self) -> String {
        self.search.text().trim().to_lowercase()
    }

    pub fn clear(&self) {
        self.search.set_text("");
    }

    pub fn typing(&self) -> bool {
        let focus = self.root.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus.is_ancestor(&self.search))
    }

    pub fn find(&self) {
        if !self.typing() {
            self.search.grab_focus();
            self.search.set_position(-1);
        }
    }

    pub fn listing(&self) -> bool {
        let focus = self.root.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus.is_ancestor(&self.pages))
    }

    pub fn enter(&self) -> bool {
        let row = self.pages.selected_row();
        let row = row.or_else(|| self.pages.row_at_index(0));
        row.is_some_and(|row| row.grab_focus())
    }

    pub fn select(&self, page: Option<Page>) {
        let at = Page::ALL.iter().position(|each| Some(*each) == page);
        let row = at.and_then(|at| self.pages.row_at_index(at as i32));
        self.quiet.set(true);
        self.pages.select_row(row.as_ref());
        self.quiet.set(false);
        self.pane.follow();
    }

    pub fn fit(&self, room: i32) {
        let across = gtk::Orientation::Horizontal;
        let (title, choice) = (&self.title, &self.choice.root);
        let needs = title.measure(across, -1).1 + choice.measure(across, -1).1;
        match needs > room {
            true => {
                self.top.set_orientation(gtk::Orientation::Vertical);
                choice.add_css_class("under");
            }
            false => {
                self.top.set_orientation(across);
                choice.remove_css_class("under");
            }
        }
    }

    pub fn head(&self, title: &str, help: &str) {
        self.title.set_text(title);
        say(&self.help, help);
    }

    pub fn word(&self, page: Page, text: &str) {
        let at = Page::ALL.iter().position(|each| *each == page);
        if let Some(word) = at.and_then(|at| self.words.get(at)) {
            say(word, text);
        }
    }

    pub fn hint(&self, own: &[Hint], always: &[Hint]) {
        fn pairs(hints: &[Hint]) -> Vec<(&str, &str)> {
            hints
                .iter()
                .map(|(keys, word)| (*keys, word.as_str()))
                .collect()
        }
        self.hints.tell(&pairs(own), &pairs(always));
    }
}
