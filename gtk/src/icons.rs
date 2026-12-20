use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use software_core::change::Kind;
use software_core::items::Item;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gdk, gio, glib};

const MOST: usize = 200;

type Launchers = HashMap<String, String>;

#[derive(Clone, Default)]
pub struct Icons(Rc<Kept>);

#[derive(Default)]
struct Kept {
    textures: RefCell<HashMap<String, Option<gdk::Texture>>>,
    launchers: RefCell<Launchers>,
}

#[derive(Clone)]
pub struct Icon {
    pub image: gtk::Image,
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

fn plain(kind: Kind) -> &'static str {
    match kind {
        Kind::Package => "package-x-generic-symbolic",
        Kind::Tool => "applications-engineering-symbolic",
        Kind::Extra => "application-x-addon-symbolic",
        Kind::App | Kind::Flatpak => "application-x-executable-symbolic",
    }
}

impl Icons {
    pub fn read(&self, done: impl FnOnce() + 'static) {
        let kept = self.0.clone();
        glib::spawn_future_local(async move {
            if let Ok(found) = gio::spawn_blocking(launchers).await {
                kept.launchers.replace(found);
                done();
            }
        });
    }

    fn launcher(&self, item: &Item) -> Option<gio::Icon> {
        let launchers = self.0.launchers.borrow();
        let found = launchers
            .get(&item.key.id.to_lowercase())
            .or_else(|| launchers.get(&item.name.to_lowercase()));
        gio::Icon::for_string(found.filter(|_| item.installed)?).ok()
    }
}

impl Icon {
    pub fn new(size: i32) -> Icon {
        let image = gtk::Image::new();
        image.set_pixel_size(size);
        image.set_valign(gtk::Align::Center);
        image.add_css_class("icon");
        image.update_state(&[gtk::accessible::State::Hidden(true)]);
        Icon {
            image,
            wanted: Rc::default(),
        }
    }

    pub fn show(&self, item: &Item, icons: &Icons) {
        self.wanted.replace(item.icon.clone());
        let kept = icons.0.textures.borrow().get(&item.icon).cloned();
        match kept {
            Some(Some(texture)) => self.image.set_paintable(Some(&texture)),
            Some(None) => self.named(item, icons),
            None => {
                self.named(item, icons);
                self.fetch(icons);
            }
        }
    }

    fn named(&self, item: &Item, icons: &Icons) {
        let theme = gtk::IconTheme::for_display(&self.image.display());
        if !item.stock.is_empty() && theme.has_icon(&item.stock) {
            self.image.set_icon_name(Some(&item.stock));
        } else if let Some(icon) = icons.launcher(item) {
            self.image.set_from_gicon(&icon);
        } else {
            self.image.set_icon_name(Some(plain(item.key.kind)));
        }
    }

    fn fetch(&self, icons: &Icons) {
        let path = self.wanted.borrow().clone();
        if path.is_empty() {
            return;
        }
        let (own, kept) = (self.clone(), icons.0.clone());
        glib::spawn_future_local(async move {
            let file = path.clone();
            let read = gio::spawn_blocking(move || gdk::Texture::from_filename(file).ok());
            let texture = read.await.ok().flatten();
            if let Some(texture) = texture.as_ref().filter(|_| *own.wanted.borrow() == path) {
                own.image.set_paintable(Some(texture));
            }
            let mut textures = kept.textures.borrow_mut();
            if textures.len() >= MOST {
                textures.clear();
            }
            textures.insert(path, texture);
        });
    }
}
