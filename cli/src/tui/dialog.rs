use crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::Line;
use software_core::keys::Hint;
use solanum_common::words::t;

use super::details::Text;
use super::press::control;
use super::text::{bold, choice, cut};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Nothing,
    Back,
    Item(usize),
}

pub struct Dialog {
    pub title: String,
    pub text: Text,
    pub items: Vec<String>,
    at: usize,
    top: usize,
    last: usize,
    page: usize,
    tail: bool,
}

impl Dialog {
    pub fn new(title: &str, text: Text, items: Vec<String>) -> Dialog {
        Dialog {
            title: title.to_string(),
            text,
            items,
            at: 0,
            top: 0,
            last: 0,
            page: 1,
            tail: false,
        }
    }

    pub fn starts(mut self, at: usize) -> Dialog {
        self.at = at;
        self
    }

    pub fn follows(mut self) -> Dialog {
        self.tail = true;
        self
    }

    fn scroll(&mut self, by: isize) {
        self.top = self.top.saturating_add_signed(by).min(self.last);
        self.tail &= self.top == self.last;
    }

    fn walk(&mut self, by: isize) {
        match self.items.is_empty() {
            true => self.scroll(by),
            false => self.at = self.at.saturating_add_signed(by).min(self.items.len()),
        }
    }

    pub fn press(&mut self, key: &KeyEvent) -> Picked {
        let page = self.page as isize;
        match key.code {
            KeyCode::Up | KeyCode::BackTab => self.walk(-1),
            KeyCode::Down | KeyCode::Tab => self.walk(1),
            KeyCode::PageUp => self.scroll(-page),
            KeyCode::PageDown => self.scroll(page),
            KeyCode::Home => self.scroll(isize::MIN),
            KeyCode::End => self.scroll(isize::MAX),
            KeyCode::Enter if self.at > 0 => return Picked::Item(self.at - 1),
            KeyCode::Enter | KeyCode::Esc | KeyCode::Left => return Picked::Back,
            _ if control(key, 'c') => return Picked::Back,
            _ => {}
        }
        Picked::Nothing
    }

    pub fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        if !self.items.is_empty() {
            hints.push(("Up Down", t("move", &[])));
            hints.push(("Enter", t("picks", &[])));
        }
        if self.last > 0 {
            let keys = match self.items.is_empty() {
                true => "Up Down",
                false => "Page_Up Page_Down",
            };
            hints.push((keys, t("scroll", &[])));
        }
        hints.push(("Esc", t("goes back", &[])));
        hints
    }

    pub fn draw(&mut self, width: usize, height: usize) -> Vec<Line<'static>> {
        self.at = self.at.min(self.items.len());
        let text = self.text.lines(width);
        let head = if text.is_empty() { 2 } else { 3 };
        let items = self.items.len() + 1;
        self.page = height.saturating_sub(head + items).max(1);
        self.last = text.len().saturating_sub(self.page);
        self.top = match self.tail {
            true => self.last,
            false => self.top.min(self.last),
        };
        let mut lines = vec![Line::from(bold(cut(&self.title, width))), Line::default()];
        lines.extend(text.into_iter().skip(self.top).take(self.page));
        if head == 3 {
            lines.push(Line::default());
        }
        let back = t("Go back", &[]);
        let items = std::iter::once(&back).chain(&self.items).enumerate();
        lines.extend(items.map(|(at, item)| choice(item, at == self.at, width)));
        lines
    }
}
