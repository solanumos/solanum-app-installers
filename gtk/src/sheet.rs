use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;

use crate::row::caption;

pub fn caps(keys: &str) -> gtk::Box {
    let caps = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    for key in keys.split_whitespace() {
        caps.append(&caption(&key.replace('_', " "), "key"));
    }
    caps
}
