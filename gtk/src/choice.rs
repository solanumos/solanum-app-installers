use std::cell::{Cell, RefCell};
use std::rc::Rc;

use software_core::desk::Choice as Offered;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};

type Heard = Rc<dyn Fn(Picked)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    At(usize),
    Down,
}

pub struct Choice {
    pub root: gtk::DropDown,
    shown: RefCell<Option<Offered>>,
    quiet: Cell<bool>,
    heard: RefCell<Option<Heard>>,
}

fn popped(widget: &gtk::Widget) -> bool {
    let popover = gtk::Popover::static_type();
    let focus = widget.root().and_then(|root| root.focus());
    focus.is_some_and(|focus| focus.ancestor(popover).is_some())
}

impl Choice {
    pub fn new() -> Rc<Choice> {
        let root = gtk::DropDown::from_strings(&[]);
        root.add_css_class("choice");
        root.set_halign(gtk::Align::Start);
        root.set_valign(gtk::Align::Start);
        root.set_visible(false);
        let choice = Rc::new(Choice {
            root,
            shown: RefCell::default(),
            quiet: Cell::new(false),
            heard: RefCell::default(),
        });
        choice.listen();
        choice
    }

    fn listen(self: &Rc<Self>) {
        let choice = Rc::downgrade(self);
        self.root.connect_selected_notify(move |root| {
            let choice = choice.upgrade().filter(|choice| !choice.quiet.get());
            if let Some(choice) = choice {
                choice.picked(root.selected() as usize);
            }
        });
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let choice = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            glib::Propagation::from(choice.upgrade().is_some_and(|choice| choice.key(key)))
        });
        self.root.add_controller(keys);
    }

    fn key(&self, key: gdk::Key) -> bool {
        if popped(self.root.upcast_ref()) {
            return false;
        }
        match key {
            gdk::Key::Left | gdk::Key::KP_Left | gdk::Key::Right | gdk::Key::KP_Right => {
                self.root.set_selected(1 - self.root.selected().min(1));
            }
            gdk::Key::Down | gdk::Key::KP_Down => self.hear(Picked::Down),
            gdk::Key::Up | gdk::Key::KP_Up => {}
            _ => return false,
        }
        true
    }

    fn said(&self) -> String {
        let shown = self.shown.borrow();
        let at = self.root.selected() as usize;
        let said = shown.as_ref().and_then(|shown| {
            let word = shown.words.get(at)?;
            Some(format!("{}: {word}", shown.label))
        });
        said.unwrap_or_default()
    }

    fn name(&self) {
        let label = self.said();
        self.root
            .reset_relation(gtk::AccessibleRelation::LabelledBy);
        self.root
            .update_property(&[gtk::accessible::Property::Label(&label)]);
    }

    fn picked(&self, at: usize) {
        self.name();
        let how = gtk::AccessibleAnnouncementPriority::Medium;
        self.root.announce(&self.said(), how);
        self.hear(Picked::At(at));
    }

    pub fn on_pick(&self, heard: impl Fn(Picked) + 'static) {
        self.heard.replace(Some(Rc::new(heard)));
    }

    fn hear(&self, picked: Picked) {
        let heard = self.heard.borrow().clone();
        if let Some(heard) = heard {
            heard(picked);
        }
    }

    pub fn show(&self, offered: Option<Offered>) {
        self.root.set_visible(offered.is_some());
        let last = self.shown.replace(offered.clone());
        let Some(offered) = offered else {
            return;
        };
        if last.as_ref() == Some(&offered) {
            return;
        }
        self.quiet.set(true);
        if last.is_none_or(|last| last.words != offered.words) {
            let words = offered.words.each_ref().map(String::as_str);
            self.root.set_model(Some(&gtk::StringList::new(&words)));
        }
        self.root.set_selected(offered.at as u32);
        self.quiet.set(false);
        self.name();
    }

    pub fn held(&self) -> bool {
        self.root.focus_child().is_some()
    }

    pub fn enter(&self) -> bool {
        self.root.is_mapped() && self.root.child_focus(gtk::DirectionType::TabForward)
    }
}
