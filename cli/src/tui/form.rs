use crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::{Line, Span};
use software_core::keys::Hint;
use solanum_common::words::t;

use super::press::{control, rubs, typed};
use super::text::{bold, choice, dim, flip, tail};

const START: &str = "https://";
const FIELDS: usize = 3;
const BACK: usize = FIELDS;
const ADD: usize = FIELDS + 1;

pub enum Filled {
    Nothing,
    Back,
    Add(String, String, String),
}

pub struct Form {
    fields: [Field; FIELDS],
    at: usize,
}

struct Field {
    label: String,
    hint: String,
    text: String,
}

fn field(label: &str, hint: &str, text: &str) -> Field {
    Field {
        label: t(label, &[]),
        hint: t(hint, &[]),
        text: text.to_string(),
    }
}

impl Form {
    pub fn new() -> Form {
        let own = "A picture or an icon's name; left empty, the site's own";
        Form {
            fields: [
                field("Name", "Mail", ""),
                field("Address", "https://mail.example.org", START),
                field("Icon", own, ""),
            ],
            at: 0,
        }
    }

    fn add(&self) -> Filled {
        let [name, address, icon] = &self.fields;
        let text = |field: &Field| field.text.trim().to_string();
        Filled::Add(text(name), text(address), text(icon))
    }

    fn write(&mut self, key: &KeyEvent) {
        let Some(field) = self.fields.get_mut(self.at) else {
            return;
        };
        if control(key, 'u') {
            field.text.clear();
        } else if rubs(key) {
            field.text.pop();
        } else {
            field.text.extend(typed(key));
        }
    }

    pub fn press(&mut self, key: &KeyEvent) -> Filled {
        match key.code {
            KeyCode::Up | KeyCode::BackTab => self.at = self.at.saturating_sub(1),
            KeyCode::Down | KeyCode::Tab => self.at = (self.at + 1).min(ADD),
            KeyCode::Enter if self.at == BACK => return Filled::Back,
            KeyCode::Enter => return self.add(),
            KeyCode::Esc => return Filled::Back,
            _ if control(key, 'c') => return Filled::Back,
            _ => self.write(key),
        }
        Filled::Nothing
    }

    pub fn hints(&self) -> Vec<Hint> {
        let enter = if self.at == BACK {
            "goes back"
        } else {
            "add it"
        };
        vec![
            ("Up Down", t("move", &[])),
            ("Enter", t(enter, &[])),
            ("Esc", t("goes back", &[])),
        ]
    }

    pub fn draw(&self, width: usize) -> Vec<Line<'static>> {
        let mut lines = vec![Line::from(bold(t("Add a web app", &[]))), Line::default()];
        let room = width.saturating_sub(4);
        for (at, field) in self.fields.iter().enumerate() {
            let on = at == self.at;
            lines.push(Line::from(format!("  {}", field.label)));
            lines.push(match (on, field.text.is_empty()) {
                (true, true) => Line::from(vec![
                    Span::raw("> "),
                    flip("_"),
                    dim(format!(" {}", field.hint)),
                ]),
                (true, false) => Line::from(vec![
                    Span::raw("> "),
                    flip(format!("{}_", tail(&field.text, room))),
                ]),
                (false, true) => Line::from(dim(format!("  {}", field.hint))),
                (false, false) => Line::from(format!("  {}", tail(&field.text, room))),
            });
            lines.push(Line::default());
        }
        let items = [(BACK, "Go back"), (ADD, "Add the web app")];
        lines.extend(items.map(|(at, item)| choice(&t(item, &[]), at == self.at, width)));
        lines
    }
}
