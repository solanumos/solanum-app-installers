use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, gio, glib};
use solanum_common::words::t;

use crate::row::{caption, say, stack};

const HIGHEST: i32 = 320;

type Wanted = Rc<dyn Fn(String)>;

pub struct Shot {
    pub root: gtk::Box,
    offer: gtk::Box,
    show: gtk::Button,
    from: gtk::Label,
    button: gtk::Button,
    picture: gtk::Picture,
    words: gtk::Label,
    wide: i32,
    room: Cell<i32>,
    urls: RefCell<Vec<String>>,
    at: Cell<usize>,
    asked: Cell<bool>,
    fetching: RefCell<Option<String>>,
    wanted: RefCell<Option<Wanted>>,
}

fn after<'a>(why: &'a str, url: &str) -> &'a str {
    why.rsplit_once(url).map_or(why, |(_, why)| why).trim()
}

impl Shot {
    pub fn new(wide: i32) -> Rc<Shot> {
        let show = gtk::Button::with_label(&t("Show screenshots", &[]));
        show.add_css_class("flat");
        show.set_halign(gtk::Align::Start);
        show.set_valign(gtk::Align::Center);
        let from = caption("", "help");
        from.set_wrap(true);
        let offer = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        offer.append(&show);
        offer.append(&from);
        let picture = gtk::Picture::builder()
            .content_fit(gtk::ContentFit::Contain)
            .can_shrink(true)
            .build();
        let button = gtk::Button::builder().child(&picture).build();
        button.add_css_class("shot");
        button.set_halign(gtk::Align::Start);
        let words = caption("", "help");
        words.set_wrap(true);
        words.set_max_width_chars(1);
        words.set_hexpand(true);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.append(&offer);
        root.append(&button);
        root.append(&words);
        root.set_visible(false);
        let shot = Rc::new(Shot {
            root,
            offer,
            show,
            from,
            button,
            picture,
            words,
            wide,
            room: Cell::new(wide),
            urls: RefCell::default(),
            at: Cell::new(0),
            asked: Cell::new(false),
            fetching: RefCell::default(),
            wanted: RefCell::default(),
        });
        for button in [&shot.show, &shot.button] {
            let own = Rc::downgrade(&shot);
            button.connect_clicked(move |_| {
                if let Some(shot) = own.upgrade() {
                    shot.turn(1);
                }
            });
        }
        shot
    }

    pub fn on_want(&self, wanted: impl Fn(String) + 'static) {
        self.wanted.replace(Some(Rc::new(wanted)));
    }

    fn offers(&self) {
        self.asked.set(false);
        self.offer.set_visible(true);
        self.button.set_visible(false);
        self.from.set_text(&t("from the internet", &[]));
        stack(&self.offer, 8, Some(self.room.get()));
    }

    pub fn fit(&self, room: i32) {
        self.room.set(room);
        stack(&self.offer, 8, Some(room));
    }

    pub fn offer(&self, urls: &[String]) {
        if *self.urls.borrow() == urls {
            return;
        }
        self.urls.replace(urls.to_vec());
        self.fetching.take();
        self.at.set(0);
        self.picture.set_paintable(gdk::Paintable::NONE);
        self.offers();
        say(&self.words, "");
        self.root.set_visible(!urls.is_empty());
    }

    pub fn any(&self) -> bool {
        !self.urls.borrow().is_empty()
    }

    fn place(&self) -> String {
        let (at, count) = (self.at.get() + 1, self.urls.borrow().len());
        match count {
            1 => t("Screenshot", &[]),
            _ => t("Screenshot %d of %d", &[&at, &count]),
        }
    }

    pub fn turn(&self, step: i32) {
        let count = self.urls.borrow().len();
        if count == 0 {
            return;
        }
        if self.asked.replace(true) {
            let step = step.rem_euclid(count as i32) as usize;
            self.at.set((self.at.get() + step) % count);
        }
        match self.button.get_visible() {
            true => say(&self.words, &t("Loading the screenshot", &[])),
            false => self.from.set_text(&t("loading", &[])),
        }
        self.fetch();
    }

    fn fetch(&self) {
        let url = self.urls.borrow().get(self.at.get()).cloned();
        let url = url.filter(|_| self.asked.get() && self.fetching.borrow().is_none());
        let wanted = self.wanted.borrow().clone();
        if let Some((url, wanted)) = url.zip(wanted) {
            self.fetching.replace(Some(url.clone()));
            wanted(url);
        }
    }

    fn wants(&self, url: &str) -> bool {
        let urls = self.urls.borrow();
        self.asked.get() && urls.get(self.at.get()).is_some_and(|own| own == url)
    }

    pub fn came(self: &Rc<Self>, url: String, shot: Result<PathBuf, String>) {
        let ours = self.fetching.borrow().as_ref() == Some(&url);
        if ours {
            self.fetching.take();
        }
        if !self.wants(&url) {
            return self.fetch();
        }
        let path = match shot {
            Ok(path) => path,
            Err(why) => return self.missed(after(&why, &url)),
        };
        let own = self.clone();
        glib::spawn_future_local(async move {
            let read = gio::spawn_blocking(move || gdk::Texture::from_filename(path)).await;
            if !own.wants(&url) {
                return;
            }
            match read {
                Ok(Ok(texture)) => own.draw(&texture),
                Ok(Err(error)) => own.missed(&error.to_string()),
                Err(_) => own.missed(&t("It can't be read", &[])),
            }
        });
    }

    fn draw(&self, texture: &gdk::Texture) {
        let high = self.wide * texture.height() / texture.width().max(1);
        self.picture.set_size_request(self.wide, high.min(HIGHEST));
        self.picture.set_paintable(Some(texture));
        self.button.set_visible(true);
        if self.show.has_focus() {
            self.button.grab_focus();
        }
        self.offer.set_visible(false);
        let place = self.place();
        let many = self.urls.borrow().len() > 1;
        say(&self.words, if many { &place } else { "" });
        self.button
            .update_property(&[gtk::accessible::Property::Label(&place)]);
        self.tell(&place);
    }

    fn missed(&self, why: &str) {
        let missed = match why {
            "" => t("The screenshot didn't load", &[]),
            why => t("The screenshot didn't load. %s", &[&why]),
        };
        if !self.button.get_visible() {
            self.offers();
        }
        say(&self.words, &missed);
        self.tell(&missed);
    }

    fn tell(&self, text: &str) {
        self.root
            .announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }
}
