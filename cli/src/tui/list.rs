use ratatui::text::{Line, Span};
use software_core::desk::{Aim, Desk, Spot};
use software_core::items::{Entry, near, retire, step};
use software_core::pages::Page;
use solanum_common::status::Status;
use solanum_common::words::t;

use super::text::{cut, dim, flip, heading, pad, tag, wide, wrap};

const NAME: usize = 18;
const NAME_MOST: usize = 34;
const LEAST: usize = 10;
const GUTTER: usize = 2;
const UNDER: usize = 10;

#[derive(Default)]
pub struct List {
    entries: Vec<Entry>,
    names: usize,
    at: Option<usize>,
    top: usize,
}

struct Row {
    mark: String,
    name: String,
    detail: String,
    badge: String,
    fails: bool,
    even: bool,
}

fn named(entry: &Entry) -> usize {
    match entry {
        Entry::Item(item) => wide(&item.name),
        Entry::Site(site) => wide(&site.name),
        Entry::Did(did) => wide(&did.label()),
        _ => 0,
    }
}

impl Row {
    fn of(entry: &Entry, desk: &Desk) -> Row {
        let marked = desk.marked(entry);
        let face = entry.face(marked);
        let mark = match (entry, face.status) {
            (Entry::Item(item), _) => match marked {
                Some(_) => "[x] ".to_string(),
                None if item.acts().is_empty() => "    ".to_string(),
                None => "[ ] ".to_string(),
            },
            (_, Some(status)) => format!("{} ", tag(status)),
            _ => String::new(),
        };
        let fails = face.status == Some(Status::Fail);
        let owned = desk.on(Page::Installed) && marked.is_none() || matches!(entry, Entry::Did(_));
        let owned = owned && !face.room.is_empty();
        Row {
            mark,
            name: face.name,
            detail: if fails { String::new() } else { face.detail },
            badge: if owned { face.room } else { face.badge },
            fails,
            even: matches!(entry, Entry::Item(item) if item.name != item.key.id),
        }
    }

    fn name(&self, room: usize, names: usize) -> String {
        let badge = match wide(&self.badge) {
            0 => 0,
            badge => badge + 2,
        };
        let name = cut(&self.name, room.saturating_sub(badge));
        let column = match names <= room * 9 / 20 {
            true => names.max(NAME),
            false => (room / 3).clamp(NAME, NAME_MOST),
        };
        let column = match self.even {
            true => column,
            false => wide(&name).max(column),
        };
        let left = room.saturating_sub(badge + column + 2);
        if self.detail.is_empty() || left < LEAST {
            return name;
        }
        match name.split_once(" (") {
            Some((short, _)) if wide(&name) > column => pad(short, column),
            _ => pad(&name, column),
        }
    }

    fn line(&self, current: bool, held: bool, width: usize, names: usize) -> Line<'static> {
        let room = width.saturating_sub(GUTTER + 1 + wide(&self.mark));
        let name = self.name(room, names);
        let badge = cut(&self.badge, room);
        let left = room.saturating_sub(wide(&name) + wide(&badge));
        let apart = if badge.is_empty() { 2 } else { 4 };
        let detail = match left.saturating_sub(apart) {
            some if some >= LEAST => cut(&self.detail, some),
            _ => String::new(),
        };
        let gap = if detail.is_empty() { 0 } else { 2 };
        let blank = " ".repeat(left.saturating_sub(gap + wide(&detail)));
        let start = format!("{}{name}{}", self.mark, " ".repeat(gap));
        let cursor = if current { ">" } else { " " };
        if self.fails || current && held {
            let text = format!(" {start}{detail}{blank}{badge} ");
            return Line::from(vec![Span::raw(cursor), flip(text)]);
        }
        Line::from(vec![
            Span::raw(format!("{cursor} {start}")),
            dim(detail),
            Span::raw(format!("{blank}{badge}")),
        ])
    }
}

fn under(entry: &Entry, width: usize) -> Vec<String> {
    let Entry::Did(did) = entry else {
        return Vec::new();
    };
    let Some(again) = did.again() else {
        return Vec::new();
    };
    let went = did.went().into_iter().chain([again.as_str()]);
    went.flat_map(|line| wrap(line, width.saturating_sub(UNDER)))
        .collect()
}

impl List {
    pub fn fill(&mut self, entries: Vec<Entry>, aim: &Aim) {
        self.at = aim.place(&entries).or_else(|| near(&entries, 0, true));
        self.names = entries.iter().map(named).max().unwrap_or(0);
        retire(std::mem::replace(&mut self.entries, entries));
    }

    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.at?)
    }

    pub fn spot(&self) -> Option<Spot> {
        self.current().cloned().zip(self.at)
    }

    pub fn step(&mut self, by: isize) {
        self.at = step(&self.entries, self.at.unwrap_or(0), by);
    }

    fn long(&self, width: usize, room: usize) -> bool {
        let mut tall = 0;
        (0..self.entries.len()).any(|at| {
            tall += self.height(at, width);
            tall > room + 1
        })
    }

    pub fn place(&self, width: usize, room: usize) -> String {
        if !self.long(width, room) {
            return String::new();
        }
        let counted = |entry: &&Entry| entry.chosen() && !matches!(entry, Entry::Button(_));
        let Some(at) = self
            .at
            .filter(|_| self.current().as_ref().is_some_and(counted))
        else {
            return String::new();
        };
        let before = self.entries[..at].iter().filter(counted).count();
        let after = self.entries[at..].iter().filter(counted).count();
        match before + after {
            0 | 1 => String::new(),
            all => t("%d of %d", &[&(before + 1), &all]),
        }
    }

    fn lines(&self, at: usize, desk: &Desk, held: bool, width: usize) -> Vec<Line<'static>> {
        let entry = &self.entries[at];
        let room = width.saturating_sub(GUTTER);
        match entry {
            Entry::Heading { text } if at == self.top => {
                return vec![heading(text, width)];
            }
            Entry::Heading { text } => {
                return vec![Line::default(), heading(text, width)];
            }
            Entry::Note { text } => {
                let lines = wrap(text, room).into_iter();
                return lines.map(|line| Line::from(format!("  {line}"))).collect();
            }
            _ => {}
        }
        let current = self.at == Some(at);
        let first = Row::of(entry, desk).line(current, held, width, self.names);
        let start = " ".repeat(UNDER);
        let under = under(entry, width).into_iter();
        let under = under.map(|line| Line::from(dim(format!("{start}{line}"))));
        std::iter::once(first).chain(under).collect()
    }

    fn height(&self, at: usize, width: usize) -> usize {
        match &self.entries[at] {
            Entry::Heading { .. } => 2,
            Entry::Note { text } => wrap(text, width.saturating_sub(GUTTER)).len(),
            entry => 1 + under(entry, width).len(),
        }
    }

    fn settle(&mut self, width: usize, room: usize) {
        let last = self.entries.len().saturating_sub(1);
        let at = self.at.unwrap_or(0).min(last);
        self.top = self.top.min(last);
        if at + room < self.top || at > self.top + 2 * room {
            self.top = at.saturating_sub(room / 2);
        }
        self.top = self.top.min(at);
        let heads = |at: usize| matches!(self.entries.get(at), Some(Entry::Heading { .. }));
        if self.top == at && at > 0 && heads(at - 1) {
            self.top -= 1;
        }
        let tall = |from: usize, to: usize| -> usize {
            let rows = (from..=to).map(|at| self.height(at, width));
            rows.sum::<usize>() - usize::from(heads(from))
        };
        let mut top = self.top;
        while top < at && tall(top, at) > room {
            top += 1;
        }
        while top > 0 && last - top < room && tall(top - 1, last) <= room {
            top -= 1;
        }
        self.top = top;
    }

    pub fn draw(
        &mut self,
        desk: &Desk,
        held: bool,
        width: usize,
        room: usize,
    ) -> Vec<Line<'static>> {
        if self.entries.is_empty() {
            return Vec::new();
        }
        self.settle(width, room);
        let mut lines = Vec::with_capacity(room);
        for at in self.top..self.entries.len() {
            if lines.len() >= room {
                break;
            }
            lines.extend(self.lines(at, desk, held, width));
        }
        lines.truncate(room);
        lines
    }
}
