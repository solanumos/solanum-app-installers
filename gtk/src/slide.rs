use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, glib};

const STILL: Duration = Duration::from_millis(150);
const SEEN: Duration = Duration::from_millis(600);
const GLIDE: f64 = 200_000.0;
const TURN: f64 = 96.0;
const HAIR: f64 = 0.5;
const LONG: f64 = 3.0;

pub type Span = (f64, f64);

#[derive(Default)]
pub struct Sight {
    pub rows: Vec<Span>,
    pub held: Option<Span>,
}

pub struct Slide {
    view: gtk::ScrolledWindow,
    look: Box<dyn Fn() -> Sight>,
    waits: RefCell<Option<glib::SourceId>>,
    glides: RefCell<Option<gtk::TickCallbackId>>,
    turned: Cell<f64>,
}

fn with(weak: &Weak<Slide>, act: impl FnOnce(&Rc<Slide>)) {
    if let Some(slide) = weak.upgrade() {
        act(&slide);
    }
}

impl Slide {
    pub fn new(view: &gtk::ScrolledWindow, look: impl Fn() -> Sight + 'static) -> Rc<Slide> {
        view.vscrollbar().add_css_class("edge");
        let slide = Rc::new(Slide {
            view: view.clone(),
            look: Box::new(look),
            waits: RefCell::default(),
            glides: RefCell::default(),
            turned: Cell::new(0.0),
        });
        let weak = Rc::downgrade(&slide);
        let along = view.vadjustment();
        along.connect_value_changed(move |_| with(&weak, Slide::stirred));
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&slide);
        wheel.connect_scroll(move |wheel, _, by| {
            let slide = weak.upgrade();
            slide.iter().for_each(|slide| slide.halt());
            let clicked = wheel.unit() == gdk::ScrollUnit::Wheel;
            glib::Propagation::from(clicked && slide.is_some_and(|slide| slide.turn(by)))
        });
        view.add_controller(wheel);
        let press = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let weak = Rc::downgrade(&slide);
        press.connect_pressed(move |_, _, _, _| {
            with(&weak, |slide| {
                slide.halt();
                slide.wait(STILL, Slide::still);
            });
        });
        view.add_controller(press);
        slide
    }

    fn wait(self: &Rc<Self>, time: Duration, act: impl FnOnce(&Rc<Slide>) + 'static) {
        let weak = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(time, move || {
            with(&weak, |slide| {
                slide.waits.take();
                act(slide);
            });
        });
        if let Some(before) = self.waits.replace(Some(id)) {
            before.remove();
        }
    }

    fn stirred(self: &Rc<Self>) {
        self.view.vscrollbar().add_css_class("moving");
        self.wait(STILL, Slide::still);
    }

    fn still(self: &Rc<Self>) {
        let bar = self.view.vscrollbar();
        let held = self.view.state_flags().contains(gtk::StateFlags::ACTIVE);
        if held {
            return self.wait(STILL, Slide::still);
        }
        if let Some(goal) = self.rest() {
            self.glide(goal);
        }
        self.wait(SEEN, move |_| bar.remove_css_class("moving"));
    }

    pub fn settle(self: &Rc<Self>, afresh: bool) {
        self.halt();
        let (weak, laid) = (Rc::downgrade(self), Cell::new(false));
        let id = self.view.add_tick_callback(move |view, _| {
            if !laid.replace(true) {
                return glib::ControlFlow::Continue;
            }
            let goal = weak.upgrade().and_then(|slide| {
                slide.glides.take();
                let first = afresh && slide.on_first();
                first.then_some(0.0).or_else(|| slide.rest())
            });
            goal.into_iter()
                .for_each(|goal| view.vadjustment().set_value(goal));
            glib::ControlFlow::Break
        });
        self.glides.replace(Some(id));
    }

    fn on_first(&self) -> bool {
        let along = self.view.vadjustment();
        let held = (self.look)().held;
        held.is_some_and(|(_, below)| along.value() + below < along.page_size() + HAIR)
    }

    fn rest(&self) -> Option<f64> {
        let along = self.view.vadjustment();
        let (value, page) = (along.value(), along.page_size());
        if value < HAIR || value > along.upper() - page - HAIR {
            return None;
        }
        let Sight { rows, held } = (self.look)();
        let mut rows = rows.into_iter();
        let (top, end) = rows.find(|(top, end)| *top < -HAIR && *end > HAIR)?;
        if end - top > page / LONG {
            return None;
        }
        let leaves = held.is_some_and(|(above, below)| {
            let seen = above > -HAIR && below < page + HAIR;
            seen && below - top > page + HAIR
        });
        let by = if leaves || -top > end { end } else { top };
        Some(value + by)
    }

    fn turn(&self, by: f64) -> bool {
        let before = self.turned.get();
        let turned = if before * by < 0.0 { by } else { before + by };
        let whole = turned.trunc();
        self.turned.set(turned - whole);
        let rows = (self.look)().rows;
        if rows.is_empty() || whole == 0.0 {
            return !rows.is_empty();
        }
        let goal = whole * TURN;
        let away = |top: &f64| (top - goal).abs();
        let onward = rows.into_iter().map(|(top, _)| top);
        let onward = onward.filter(|top| top * whole > HAIR);
        let nearest = onward.min_by(|one, other| away(one).total_cmp(&away(other)));
        let along = self.view.vadjustment();
        along.set_value(along.value() + nearest.unwrap_or(goal));
        true
    }

    fn halt(&self) {
        if let Some(gliding) = self.glides.take() {
            gliding.remove();
        }
    }

    fn glide(self: &Rc<Self>, goal: f64) {
        self.halt();
        let along = self.view.vadjustment();
        let moves = gtk::Settings::default().is_none_or(|all| all.is_gtk_enable_animations());
        if !moves {
            return along.set_value(goal);
        }
        let (from, began) = (along.value(), Cell::new(None));
        let weak = Rc::downgrade(self);
        let id = self.view.add_tick_callback(move |view, clock| {
            let now = clock.frame_time();
            let start = began.get().unwrap_or(now);
            began.set(Some(start));
            let part = ((now - start) as f64 / GLIDE).min(1.0);
            let eased = 1.0 - (1.0 - part).powi(5);
            let next = from + (goal - from) * eased;
            view.vadjustment().set_value(next.round());
            if part < 1.0 {
                return glib::ControlFlow::Continue;
            }
            with(&weak, |slide| {
                slide.glides.take();
            });
            glib::ControlFlow::Break
        });
        self.glides.replace(Some(id));
    }
}
