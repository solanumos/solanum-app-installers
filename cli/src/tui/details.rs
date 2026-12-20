use ratatui::text::Line;
use software_core::history::Did;
use software_core::items::{Details, Entry, Item};
use solanum_common::words::t;

use super::text::{bold, dim, wrap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    Soft,
    Strong,
}

#[derive(Clone, Debug, Default)]
pub struct Text(Vec<(Look, String)>);

impl Text {
    pub fn add(&mut self, look: Look, text: &str) {
        if !text.is_empty() {
            self.0.push((look, text.to_string()));
        }
    }

    fn apart(&mut self, look: Look, text: &str) {
        if !text.is_empty() && !self.0.is_empty() {
            self.0.push((Look::Plain, String::new()));
        }
        self.add(look, text);
    }

    pub fn lines(&self, room: usize) -> Vec<Line<'static>> {
        let mut lines = Vec::new();
        for (look, text) in &self.0 {
            let wrapped = wrap(text, room).into_iter();
            lines.extend(wrapped.map(|line| match look {
                Look::Plain => Line::from(line),
                Look::Soft => Line::from(dim(line)),
                Look::Strong => Line::from(bold(line)),
            }));
        }
        lines
    }

    fn item(&mut self, item: &Item, known: &Details) {
        self.add(Look::Plain, &item.detail);
        self.add(Look::Soft, &item.facts(known));
        self.add(Look::Soft, &known.maker());
        self.apart(Look::Plain, &known.about);
        self.apart(Look::Soft, &item.holds(known));
        self.apart(Look::Soft, &known.homepage);
    }

    fn did(&mut self, did: &Did) {
        self.add(Look::Plain, &did.went());
        if let Some(again) = did.again() {
            self.add(Look::Soft, &t("Try again with: %s", &[&again]));
        }
    }

    pub fn output(&mut self, lines: &[&str]) {
        if !lines.is_empty() {
            self.apart(Look::Strong, &t("Output", &[]));
            lines.iter().for_each(|line| self.add(Look::Plain, line));
        }
    }

    pub fn of(entry: &Entry, known: &Details) -> Text {
        let mut text = Text::default();
        match entry {
            Entry::Item(item) => text.item(item, known),
            Entry::Did(did) => text.did(did),
            entry => {
                let face = entry.face(None);
                text.add(Look::Plain, &face.detail);
                text.add(Look::Soft, &face.badge);
            }
        }
        if let Entry::Database(database) = entry {
            text.apart(Look::Plain, database.address.as_deref().unwrap_or_default());
        }
        text
    }
}
