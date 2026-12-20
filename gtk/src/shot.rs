use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, gio, glib};
use solanum_common::words::t;

use crate::row::{caption, say};

const HIGH: i32 = 190;

type Wanted = Rc<dyn Fn(String)>;

pub struct Shot {
    pub root: gtk::Box,
    button: gtk::Button,
    picture: gtk::Picture,
    words: gtk::Label,
    count: gtk::Label,
    urls: RefCell<Vec<String>>,
    at: Cell<usize>,
    shown: Cell<bool>,
    wanted: RefCell<Option<Wanted>>,
}

impl Shot {
    pub fn new() -> Rc<Shot> {
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .height_request(HIGH)
            .build();
        let words = caption("", "help");
        words.set_wrap(true);
        words.set_justify(gtk::Justification::Center);
        words.set_xalign(0.5);
        words.set_valign(gtk::Align::Center);
        let over = gtk::Overlay::new();
        over.set_child(Some(&picture));
        over.add_overlay(&words);
        let button = gtk::Button::builder().child(&over).build();
        button.add_css_class("shot");
        let count = caption("", "help");
        let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
        root.append(&button);
        root.append(&count);
        root.set_visible(false);
        let shot = Rc::new(Shot {
            root,
            button,
            picture,
            words,
            count,
            urls: RefCell::default(),
            at: Cell::new(0),
            shown: Cell::new(false),
            wanted: RefCell::default(),
        });
        let own = Rc::downgrade(&shot);
        shot.button.connect_clicked(move |_| {
            if let Some(shot) = own.upgrade() {
                shot.turn(1);
            }
        });
        shot
    }

    pub fn on_want(&self, wanted: impl Fn(String) + 'static) {
        self.wanted.replace(Some(Rc::new(wanted)));
    }

    pub fn offer(&self, urls: &[String]) {
        if *self.urls.borrow() == urls {
            return;
        }
        self.urls.replace(urls.to_vec());
        self.at.set(0);
        self.shown.set(false);
        self.picture.set_paintable(gdk::Paintable::NONE);
        let ask = "Right, or a click here, shows the screenshots. They come from the internet";
        self.tell(&t(ask, &[]));
        self.count.set_visible(false);
        self.root.set_visible(!urls.is_empty());
    }

    pub fn any(&self) -> bool {
        !self.urls.borrow().is_empty()
    }

    fn tell(&self, text: &str) {
        say(&self.words, text);
        self.button
            .update_property(&[gtk::accessible::Property::Label(text)]);
    }

    pub fn turn(&self, step: i32) {
        let count = self.urls.borrow().len();
        if count == 0 {
            return;
        }
        if self.shown.replace(true) {
            let step = step.rem_euclid(count as i32) as usize;
            self.at.set((self.at.get() + step) % count);
        }
        let at = self.at.get();
        let url = self.urls.borrow()[at].clone();
        self.picture.set_paintable(gdk::Paintable::NONE);
        self.tell(&t("Loading the screenshot", &[]));
        let text = t("Screenshot %d of %d", &[&(at + 1), &count]);
        say(&self.count, if count > 1 { &text } else { "" });
        let wanted = self.wanted.borrow().clone();
        if let Some(wanted) = wanted {
            wanted(url);
        }
    }

    fn wants(&self, url: &str) -> bool {
        let urls = self.urls.borrow();
        self.shown.get() && urls.get(self.at.get()).is_some_and(|own| own == url)
    }

    pub fn came(self: &Rc<Self>, url: String, shot: Result<PathBuf, String>) {
        let path = match shot {
            Ok(path) => path,
            Err(why) if self.wants(&url) => return self.missed(&why),
            Err(_) => return,
        };
        let own = self.clone();
        glib::spawn_future_local(async move {
            let read = gio::spawn_blocking(move || gdk::Texture::from_filename(path)).await;
            if !own.wants(&url) {
                return;
            }
            match read {
                Ok(Ok(texture)) => {
                    own.picture.set_paintable(Some(&texture));
                    own.words.set_visible(false);
                    let label = t("Screenshot %d", &[&(own.at.get() + 1)]);
                    own.button
                        .update_property(&[gtk::accessible::Property::Label(&label)]);
                }
                Ok(Err(error)) => own.missed(&error.to_string()),
                Err(_) => own.missed(&t("It can't be read", &[])),
            }
        });
    }

    fn missed(&self, why: &str) {
        self.tell(&t("The screenshot didn't load. %s", &[&why]));
    }
}
