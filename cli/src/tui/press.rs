use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use software_core::desk::Desk;
use software_core::pages::Page;

use super::dialog::Picked;
use super::form::{Filled, Form};
use super::pages::{Over, Pages, Zone};

const FAR: isize = 10;
const HELD: Duration = Duration::from_millis(700);
const REPEATS: Duration = Duration::from_millis(350);

pub fn control(key: &KeyEvent, letter: char) -> bool {
    key.code == KeyCode::Char(letter) && key.modifiers.contains(KeyModifiers::CONTROL)
}

pub fn rubs(key: &KeyEvent) -> bool {
    key.code == KeyCode::Backspace || control(key, 'h')
}

pub fn typed(key: &KeyEvent) -> Option<char> {
    let held = KeyModifiers::CONTROL | KeyModifiers::ALT;
    match key.code {
        KeyCode::Char(letter) if !letter.is_control() && !key.modifiers.intersects(held) => {
            Some(letter)
        }
        _ => None,
    }
}

fn tab(key: &KeyEvent) -> Option<isize> {
    match key.code {
        KeyCode::Tab if key.modifiers.contains(KeyModifiers::ALT) => Some(-1),
        KeyCode::Tab => Some(1),
        KeyCode::BackTab => Some(-1),
        _ => None,
    }
}

impl Pages {
    fn repeats(&mut self, key: &KeyEvent) -> bool {
        let now = Instant::now();
        let held = |until: &Instant| key.code == KeyCode::Enter && now < *until;
        let held = self.enters.take().filter(held);
        self.enters = held.map(|_| now + REPEATS);
        held.is_some()
    }

    pub fn press(&mut self, key: KeyEvent) {
        if self.repeats(&key) {
            return;
        }
        let asked = !self.over.is_empty();
        self.pressed(&key);
        if key.code == KeyCode::Enter && (asked || !self.over.is_empty()) {
            self.wary();
        }
    }

    pub fn wary(&mut self) {
        self.enters = Some(Instant::now() + HELD);
    }

    fn pressed(&mut self, key: &KeyEvent) {
        if let Some(over) = self.over.pop() {
            return self.press_over(over, key);
        }
        if let Some(by) = tab(key) {
            return self.tab(by);
        }
        if control(key, 'c') {
            return self.act(|desk, _| desk.close());
        }
        match self.zone {
            Zone::Rows => self.press_rows(key),
            Zone::Search => self.press_search(key),
            Zone::Marks => self.press_marks(key),
            Zone::Pages => self.press_pages(key),
        }
    }

    fn tab(&mut self, by: isize) {
        let marks = !self.desk.marks.all().is_empty();
        let zones: &[Zone] = match marks {
            true => &[Zone::Rows, Zone::Marks, Zone::Pages],
            false => &[Zone::Rows, Zone::Pages],
        };
        let now = zones.iter().position(|zone| *zone == self.zone);
        let next = (now.unwrap_or(0) as isize + by).rem_euclid(zones.len() as isize);
        self.zone = zones[next as usize];
    }

    fn press_rows(&mut self, key: &KeyEvent) {
        match key.code {
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            KeyCode::PageUp => self.step(-FAR),
            KeyCode::PageDown => self.step(FAR),
            KeyCode::Home => self.step(isize::MIN),
            KeyCode::End => self.step(isize::MAX),
            KeyCode::Enter => self.act(Desk::enter),
            KeyCode::Char(' ') => self.act(Desk::mark),
            KeyCode::Delete => self.act(Desk::remove),
            KeyCode::Left => self.zone = Zone::Pages,
            KeyCode::Right => self.open_row(),
            _ => self.press_any(key),
        }
    }

    fn press_any(&mut self, key: &KeyEvent) {
        match key.code {
            KeyCode::Esc if self.desk.searching() => {
                self.zone = Zone::Rows;
                self.find(String::new());
            }
            KeyCode::Esc => self.act(|desk, _| desk.close()),
            KeyCode::Char('?') => self.open_keys(),
            KeyCode::Char('/') => self.zone = Zone::Search,
            KeyCode::Backspace if self.desk.searching() => {
                self.zone = Zone::Search;
                self.press_search(key);
            }
            _ => {
                if let Some(letter) = typed(key).filter(|letter| *letter != ' ') {
                    self.zone = Zone::Search;
                    let found = format!("{}{letter}", self.typed);
                    self.find(found);
                }
            }
        }
    }

    fn press_search(&mut self, key: &KeyEvent) {
        let mut text = self.typed.clone();
        match key.code {
            KeyCode::Esc => {
                self.zone = Zone::Rows;
                text.clear();
            }
            KeyCode::Enter | KeyCode::Down => self.zone = Zone::Rows,
            _ if control(key, 'u') => text.clear(),
            _ if rubs(key) => {
                text.pop();
            }
            _ => text.extend(typed(key)),
        }
        if text != self.typed {
            self.find(text);
        }
    }

    fn press_marks(&mut self, key: &KeyEvent) {
        match key.code {
            KeyCode::Left | KeyCode::Right => self.clears = !self.clears,
            KeyCode::Up => self.zone = Zone::Rows,
            KeyCode::Enter | KeyCode::Char(' ') if self.clears => self.act(|desk, _| desk.unmark()),
            KeyCode::Enter | KeyCode::Char(' ') => self.act(|desk, _| desk.run_marked()),
            _ => self.press_any(key),
        }
    }

    fn press_pages(&mut self, key: &KeyEvent) {
        let now = Page::ALL.iter().position(|page| *page == self.desk.page);
        let now = now.unwrap_or(0);
        let last = Page::ALL.len() - 1;
        let next = match key.code {
            KeyCode::Up => now.saturating_sub(1),
            KeyCode::Down => (now + 1).min(last),
            KeyCode::Home | KeyCode::PageUp => 0,
            KeyCode::End | KeyCode::PageDown => last,
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ') => now,
            _ => return self.press_any(key),
        };
        if next != now || self.desk.searching() {
            self.turn(Page::ALL[next]);
        }
        if matches!(
            key.code,
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ')
        ) {
            self.zone = Zone::Rows;
        }
    }

    fn press_over(&mut self, over: Over, key: &KeyEvent) {
        match over {
            Over::Form(form) => self.press_form(form, key),
            Over::Keys(dialog) if key.code == KeyCode::Char('?') => drop(dialog),
            Over::Keys(mut dialog) => {
                if dialog.press(key) == Picked::Nothing {
                    self.over.push(Over::Keys(dialog));
                }
            }
            Over::Question(mut dialog, then) => match dialog.press(key) {
                Picked::Nothing => self.over.push(Over::Question(dialog, then)),
                Picked::Back => {}
                Picked::Item(_) => self.act(|desk, _| desk.agreed(then)),
            },
            Over::Answer(mut dialog, items) => {
                let picked = match dialog.press(key) {
                    Picked::Nothing => return self.over.push(Over::Answer(dialog, items)),
                    Picked::Back => 0,
                    Picked::Item(at) => at + 1,
                };
                let answer = items.get(picked).cloned().unwrap_or_default();
                self.desk.answer(&answer);
            }
            Over::Row(mut dialog, entry) => match dialog.press(key) {
                Picked::Nothing => self.over.push(Over::Row(dialog, entry)),
                Picked::Back => {}
                Picked::Item(at) => self.act(|desk, _| desk.press(Some(&entry), at)),
            },
        }
    }

    fn press_form(&mut self, mut form: Form, key: &KeyEvent) {
        match form.press(key) {
            Filled::Back => return self.desk.leave_form(),
            Filled::Add(name, address, icon) => self.desk.add_site(name, address, icon),
            Filled::Nothing => {}
        }
        self.over.push(Over::Form(form));
    }
}
