use std::rc::Rc;

use software_core::items::Entry;
use software_core::model::Ask;

use crate::window::Window;

impl Window {
    pub fn looked(self: &Rc<Self>) {
        let entry = self.list.current().filter(Entry::chosen);
        if let Some(Entry::Item(item)) = &entry {
            self.model.ask(Ask::Details(item.key.clone()));
        }
        self.pane.show(entry.as_ref());
        self.hint();
    }
}
