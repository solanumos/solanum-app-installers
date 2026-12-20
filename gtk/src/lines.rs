use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use solanum_common::look::gtk::gio::subclass::prelude::*;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{gio, glib};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Lines {
        pub(super) count: Cell<u32>,
        pub(super) made: RefCell<HashMap<u32, glib::BoxedAnyObject>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Lines {
        const NAME: &'static str = "SoftwareLines";
        type Type = super::Lines;
        type Interfaces = (gio::ListModel,);
    }

    impl ObjectImpl for Lines {}

    impl ListModelImpl for Lines {
        fn item_type(&self) -> glib::Type {
            glib::BoxedAnyObject::static_type()
        }

        fn n_items(&self) -> u32 {
            self.count.get()
        }

        fn item(&self, position: u32) -> Option<glib::Object> {
            if position >= self.count.get() {
                return None;
            }
            let mut made = self.made.borrow_mut();
            let line = made
                .entry(position)
                .or_insert_with(|| glib::BoxedAnyObject::new(position));
            Some(line.clone().upcast())
        }
    }
}

glib::wrapper! {
    pub struct Lines(ObjectSubclass<imp::Lines>) @implements gio::ListModel;
}

impl Default for Lines {
    fn default() -> Lines {
        glib::Object::new()
    }
}

impl Lines {
    pub fn reset(&self, count: usize) {
        let count = u32::try_from(count).unwrap_or(u32::MAX);
        let before = self.imp().count.replace(count);
        self.imp().made.take();
        self.items_changed(0, before, count);
    }
}
