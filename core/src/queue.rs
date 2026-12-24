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

impl Marks {
    pub fn toggle(&mut self, item: &Item) {
        let acts = item.acts();
        let next = match self.of(&item.key) {
            None => acts.first(),
            Some(marked) => acts.iter().skip_while(|act| **act != marked).nth(1),
        };
        self.marked.retain(|named| named.change.key != item.key);
        self.marked.extend(next.map(|act| item.named(*act)));
    }

    pub fn of(&self, key: &Key) -> Option<Act> {
        let named = self.marked.iter().find(|named| named.change.key == *key);
        named.map(|named| named.change.act)
    }

    pub fn all(&self) -> &[Named] {
        &self.marked
    }

    pub fn forget(&mut self, ran: &[Named]) {
        self.marked.retain(|named| !ran.contains(named));
    }

    pub fn clear(&mut self) {
        self.marked.clear();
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
