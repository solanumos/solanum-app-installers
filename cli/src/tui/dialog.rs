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
}

pub struct Dialog {
    pub title: String,
    pub text: Text,
    top: usize,
    last: usize,
    page: usize,
}

impl Dialog {
    pub fn new(title: &str, text: Text) -> Dialog {
        Dialog {
            title: title.to_string(),
            text,
            top: 0,
            last: 0,
            page: 1,
        }
    }

    fn scroll(&mut self, by: isize) {
        self.top = self.top.saturating_add_signed(by).min(self.last);
    }

    pub fn press(&mut self, key: &KeyEvent) -> Picked {
        let page = self.page as isize;
        match key.code {
            KeyCode::Up | KeyCode::BackTab => self.scroll(-1),
            KeyCode::Down | KeyCode::Tab => self.scroll(1),
            KeyCode::PageUp => self.scroll(-page),
            KeyCode::PageDown => self.scroll(page),
            KeyCode::Home => self.scroll(isize::MIN),
            KeyCode::End => self.scroll(isize::MAX),
            KeyCode::Enter | KeyCode::Esc | KeyCode::Left => return Picked::Back,
            _ if control(key, 'c') => return Picked::Back,
            _ => {}
        }
        Picked::Nothing
    }

    pub fn hints(&self) -> Vec<Hint> {
        let mut hints = Vec::new();
        if self.last > 0 {
            hints.push(("Up Down", t("scroll", &[])));
        }
        hints.push(("Esc", t("goes back", &[])));
        hints
    }

    pub fn draw(&mut self, width: usize, height: usize) -> Vec<Line<'static>> {
        let text = self.text.lines(width);
        let head = if text.is_empty() { 2 } else { 3 };
        self.page = height.saturating_sub(head + 1).max(1);
        self.last = text.len().saturating_sub(self.page);
        self.top = self.top.min(self.last);
        let mut lines = vec![Line::from(bold(cut(&self.title, width))), Line::default()];
        lines.extend(text.into_iter().skip(self.top).take(self.page));
        if head == 3 {
            lines.push(Line::default());
        }
        lines.push(choice(&t("Go back", &[]), true, width));
        lines
    }
}
