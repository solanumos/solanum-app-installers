use crate::change::{Act, Key, MOST};
use crate::items::Item;
use crate::job::Named;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    marked: Vec<Named>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Queue {
    waiting: Vec<Named>,
}

impl Item {
    pub fn named(&self) -> Named {
        Named {
            change: self.change(),
            name: self.name.clone(),
        }
    }
}

impl Marks {
    pub fn toggle(&mut self, item: &Item) {
        let before = self.marked.len();
        self.marked.retain(|named| named.change.key != item.key);
        if self.marked.len() == before {
            self.marked.push(item.named());
        }
    }

    pub fn of(&self, key: &Key) -> Option<Act> {
        let named = self.marked.iter().find(|named| named.change.key == *key);
        named.map(|named| named.change.act)
    }

    pub fn all(&self) -> &[Named] {
        &self.marked
    }

    pub fn take(&mut self) -> Vec<Named> {
        std::mem::take(&mut self.marked)
    }
}

impl Queue {
    pub fn add(&mut self, changes: Vec<Named>) {
        for named in changes {
            let key = &named.change.key;
            self.waiting.retain(|other| other.change.key != *key);
            self.waiting.push(named);
        }
    }

    pub fn batch(&mut self) -> Vec<Named> {
        let most = self.waiting.len().min(MOST);
        self.waiting.drain(..most).collect()
    }

    pub fn waiting(&self) -> &[Named] {
        &self.waiting
    }

    pub fn clear(&mut self) -> Vec<Named> {
        std::mem::take(&mut self.waiting)
    }
}
