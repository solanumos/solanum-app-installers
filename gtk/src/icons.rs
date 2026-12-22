use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use software_core::items::{Entry, Item};
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, gio, glib};

use crate::row::caption;

const MOST: usize = 200;
const LEAST: usize = 4;
const SAMPLE: usize = 200;
const LARGE: &str = "/128x128/";
const SMALL: &str = "/64x64/";
const SMALL_FITS: i32 = 32;

type Launchers = HashMap<String, String>;
type Textures = HashMap<(String, i32), Option<gdk::Texture>>;

#[derive(Clone, Default)]
pub struct Icons(Rc<Kept>);

#[derive(Default)]
struct Kept {
    textures: RefCell<Textures>,
    launchers: RefCell<Launchers>,
    known: Cell<bool>,
}

#[derive(Clone)]
pub struct Picture {
    pub root: gtk::Box,
    size: i32,
    image: gtk::Image,
    letter: Option<gtk::Label>,
    wanted: Rc<RefCell<String>>,
}

fn launchers() -> Launchers {
    let mut found = Launchers::new();
    for app in gio::AppInfo::all() {
        let icon = app.icon().and_then(|icon| IconExt::to_string(&icon));
        let Some(icon) = icon else {
            continue;
        };
        let id = app.id().unwrap_or_default().to_lowercase();
        let id = id.trim_end_matches(".desktop").to_string();
        found.entry(id).or_insert_with(|| icon.to_string());
        if app.should_show() {
            let name = app.name().to_lowercase();
            found.entry(name).or_insert_with(|| icon.to_string());
        }
    }
    found
}

fn fitting(path: &str, size: i32) -> PathBuf {
    let small = PathBuf::from(path.replace(LARGE, SMALL));
    match size <= SMALL_FITS && small.is_file() {
        true => small,
        false => PathBuf::from(path),
    }
}

fn first(name: &str) -> String {
    let letter = name.chars().find(|letter| letter.is_alphanumeric());
    letter.map_or_else(String::new, |letter| letter.to_uppercase().collect())
}

impl Icons {
    pub fn known(&self) -> bool {
        self.0.known.get()
    }

    pub fn read(&self, done: impl FnOnce() + 'static) {
        let kept = self.0.clone();
        glib::spawn_future_local(async move {
            if let Ok(found) = gio::spawn_blocking(launchers).await {
                kept.launchers.replace(found);
            }
            kept.known.set(true);
            done();
        });
    }

    fn launcher(&self, item: &Item) -> Option<gio::Icon> {
        let launchers = self.0.launchers.borrow();
        let found = launchers
            .get(&item.key.id.to_lowercase())
            .or_else(|| launchers.get(&item.name.to_lowercase()));
        gio::Icon::for_string(found.filter(|_| item.installed)?).ok()
    }

    fn themed(&self, item: &Item) -> Option<gio::Icon> {
        let theme = gtk::IconTheme::for_display(&gdk::Display::default()?);
        if !item.stock.is_empty() && theme.has_icon(&item.stock) {
            return Some(gio::ThemedIcon::new(&item.stock).upcast());
        }
        self.launcher(item).filter(|icon| theme.has_gicon(icon))
    }

    pub fn enough(&self, entries: &[Entry]) -> bool {
        let (mut apps, mut pictured) = (0, 0);
        let items = entries.iter().filter_map(|entry| match entry {
            Entry::Item(item) => Some(item),
            _ => None,
        });
        for item in items.take(SAMPLE) {
            let real = !item.icon.is_empty() || self.themed(item).is_some();
            pictured += usize::from(real);
            apps += usize::from(real || item.app());
        }
        pictured > 0 && pictured * LEAST >= apps
    }
}

impl Picture {
    fn build(size: i32, letter: Option<gtk::Label>) -> Picture {
        let image = gtk::Image::new();
        image.set_pixel_size(size);
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        root.add_css_class("picture");
        root.set_valign(gtk::Align::Center);
        root.update_state(&[gtk::accessible::State::Hidden(true)]);
        root.append(&image);
        if let Some(letter) = &letter {
            letter.add_css_class("letter");
            letter.set_xalign(0.5);
            letter.set_size_request(size, size);
            root.append(letter);
        }
        Picture {
            root,
            size,
            image,
            letter,
            wanted: Rc::default(),
        }
    }

    pub fn new(size: i32) -> Picture {
        Picture::build(size, None)
    }

    pub fn or_letter(size: i32) -> Picture {
        Picture::build(size, Some(caption("", "title")))
    }

    fn draws(&self, real: bool) {
        self.image.set_visible(real);
        match &self.letter {
            Some(letter) => letter.set_visible(!real),
            None => self.root.set_visible(real),
        }
    }

    pub fn show(&self, item: &Item, icons: &Icons) {
        if let Some(letter) = &self.letter {
            letter.set_text(&first(&item.name));
        }
        self.wanted.replace(item.icon.clone());
        let key = (item.icon.clone(), self.size);
        let kept = icons.0.textures.borrow().get(&key).cloned();
        match kept {
            Some(Some(texture)) => {
                self.image.set_paintable(Some(&texture));
                self.draws(true);
            }
            None if !item.icon.is_empty() => {
                self.image.clear();
                self.draws(true);
                self.fetch(icons, icons.themed(item));
            }
            _ => self.stands_in(icons.themed(item).as_ref()),
        }
    }

    fn stands_in(&self, other: Option<&gio::Icon>) {
        if let Some(icon) = other {
            self.image.set_from_gicon(icon);
        }
        self.draws(other.is_some());
    }

    fn fetch(&self, icons: &Icons, other: Option<gio::Icon>) {
        let path = self.wanted.borrow().clone();
        let (own, kept) = (self.clone(), icons.0.clone());
        glib::spawn_future_local(async move {
            let (file, size) = (path.clone(), own.size);
            let read =
                gio::spawn_blocking(move || gdk::Texture::from_filename(fitting(&file, size)).ok());
            let texture = read.await.ok().flatten();
            if *own.wanted.borrow() == path {
                match &texture {
                    Some(texture) => own.image.set_paintable(Some(texture)),
                    None => own.stands_in(other.as_ref()),
                }
            }
            let mut textures = kept.textures.borrow_mut();
            if textures.len() >= MOST {
                textures.clear();
            }
            textures.insert((path, own.size), texture);
        });
    }
}
