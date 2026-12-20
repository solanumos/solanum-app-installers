use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use software_core::pages::Page;

use super::pages::{Pages, Zone};

const FAR: isize = 10;

fn control(key: &KeyEvent, letter: char) -> bool {
    key.code == KeyCode::Char(letter) && key.modifiers.contains(KeyModifiers::CONTROL)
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
    pub fn press(&mut self, key: KeyEvent) {
        if let Some(by) = tab(&key) {
            return self.tab(by);
        }
        if control(&key, 'c') {
            return self.act(|desk, _| desk.close());
        }
        match self.zone {
            Zone::Rows => self.press_rows(&key),
            Zone::Pages => self.press_pages(&key),
        }
    }

    fn tab(&mut self, by: isize) {
        let zones = [Zone::Rows, Zone::Pages];
        let now = zones.iter().position(|zone| *zone == self.zone);
        let next = (now.unwrap_or(0) as isize + by).rem_euclid(zones.len() as isize);
        self.zone = zones[next as usize];
    }

    fn press_rows(&mut self, key: &KeyEvent) {
        match key.code {
            KeyCode::Up => self.list.step(-1),
            KeyCode::Down => self.list.step(1),
            KeyCode::PageUp => self.list.step(-FAR),
            KeyCode::PageDown => self.list.step(FAR),
            KeyCode::Home => self.list.step(isize::MIN),
            KeyCode::End => self.list.step(isize::MAX),
            KeyCode::Left => self.zone = Zone::Pages,
            _ => self.press_any(key),
        }
    }

    fn press_any(&mut self, key: &KeyEvent) {
        if key.code == KeyCode::Esc {
            self.act(|desk, _| desk.close());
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
        if next != now {
            self.turn(Page::ALL[next]);
        }
        if matches!(
            key.code,
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ')
        ) {
            self.zone = Zone::Rows;
        }
    }
}
