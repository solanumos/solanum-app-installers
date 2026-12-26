use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use software_core::items::Entry;
use software_core::keys::{self, Hint};
use software_core::pages::Page;
use software_core::preview::sum;
use solanum_common::status::Status;
use solanum_common::words::t;

use super::details::Text;
use super::pages::{Notice, Over, Pages, Zone};
use super::running;
use super::text::{beating, bold, cut, dim, flip, heading, pad, tail, wide, wrap};

const APART: &str = "   ";
const SPARE: [&str; 4] = ["Up Down", "Tab", "", "Right"];
const GUTTER: usize = 2;
const TALL: usize = 14;
const SIDE: usize = 18;
const SIDE_MOST: usize = 28;
const WIDE: usize = 120;
const ROOMY: usize = 16;
const STRIP: usize = 2;
const JOB: usize = 14;

type Lines = Vec<Line<'static>>;

fn put(frame: &mut Frame, lines: Lines, at: [usize; 4]) {
    let [x, y, width, height] = at.map(|side| side as u16);
    let room = Rect::new(x, y, width, height).intersection(frame.area());
    frame.render_widget(Paragraph::new(lines), room);
}

fn keyed(hints: &[Hint]) -> Line<'static> {
    let mut line = Line::default();
    for (keys, word) in hints {
        if !line.spans.is_empty() {
            line.push_span(Span::raw(APART));
        }
        let gap = if keys.is_empty() { "" } else { " " };
        line.push_span(Span::raw(keys.replace('_', " ")));
        line.push_span(dim(format!("{gap}{word}")));
    }
    line
}

fn hinted(mut hints: Vec<Hint>, width: usize) -> Lines {
    let leaves = keyed(hints.pop().as_slice());
    let end = leaves.width() + APART.len();
    for spare in SPARE {
        if keyed(&hints).width() + end > width {
            hints.retain(|(keys, _)| *keys != spare);
        }
    }
    let (mut lines, mut row) = (Lines::new(), Vec::new());
    for hint in hints {
        row.push(hint);
        if row.len() > 1 && keyed(&row).width() + end > width {
            let next = row.split_off(row.len() - 1);
            lines.push(keyed(&std::mem::replace(&mut row, next)));
        }
    }
    lines.push(keyed(&row));
    if let Some(line) = lines.last_mut() {
        let blank = width.saturating_sub(line.width() + leaves.width());
        line.push_span(Span::raw(" ".repeat(blank)));
        line.extend(leaves.spans);
    }
    lines
}

fn noticed(notice: &Notice, beat: bool, width: usize) -> Lines {
    let tag = beating(notice.status, beat);
    let gap = wide(&tag) + 1;
    let lines = wrap(&notice.text, width.saturating_sub(gap))
        .into_iter()
        .enumerate();
    lines
        .map(|(at, line)| {
            let start = if at == 0 { tag.clone() } else { String::new() };
            let line = format!("{} {line}", pad(&start, gap - 1));
            match notice.status {
                Status::Fail => Line::from(flip(pad(&line, width))),
                _ => Line::from(line),
            }
        })
        .collect()
}

impl Pages {
    pub fn paint(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let (width, height) = (area.width as usize, area.height as usize);
        match self.over.pop() {
            Some(over) => self.paint_over(frame, over, width, height),
            None => self.paint_pages(frame, width, height),
        }
    }

    fn paint_over(&mut self, frame: &mut Frame, mut over: Over, width: usize, height: usize) {
        if let Over::Row(dialog, entry) = &mut over {
            dialog.title = entry.face(None).name;
            dialog.text = Text::of(entry, &self.known(entry));
            if let Entry::Did(did) = entry {
                dialog.text.output(&self.desk.output(did));
            }
            let actions = self.desk.actions(Some(entry)).into_iter();
            dialog.items = actions.map(|action| action.label).collect();
        }
        let notice = self.notice.as_ref();
        let mut foot = notice.map_or(Vec::new(), |notice| noticed(notice, self.beat, width));
        let room = height.saturating_sub(foot.len() + 3);
        let (lines, hints) = match &mut over {
            Over::Question(dialog, _)
            | Over::Answer(dialog, _)
            | Over::Row(dialog, _)
            | Over::Keys(dialog) => (dialog.draw(width, room), dialog.hints()),
            Over::Form(form) => (form.draw(width), form.hints()),
        };
        foot.extend(hinted(hints, width));
        let top = height.saturating_sub(foot.len());
        put(frame, lines, [0, 0, width, top]);
        put(frame, foot, [0, top, width, height - top]);
        self.over.push(over);
    }

    fn paint_pages(&mut self, frame: &mut Frame, width: usize, height: usize) {
        let labels = Page::ALL.iter().map(|page| wide(&page.label()) + 3);
        let side = labels
            .max()
            .unwrap_or(0)
            .clamp(SIDE, SIDE_MOST)
            .min(width / 3);
        let pane = match width >= WIDE {
            true => (width - side) * 2 / 5,
            false => 0,
        };
        let strip = pane == 0 && height >= ROOMY && !self.desk.on(Page::Running);
        let foot = self.foot(width, strip);
        let top = height.saturating_sub(foot.len());
        let body = width.saturating_sub(side + 2 + pane);
        let gap = usize::from(pane > 0);
        let (names, here) = self.side(side, top);
        put(frame, names, [0, 0, side, top]);
        let wall = |_| Line::from(dim("│"));
        let edge = (0..top).map(|line| match here == Some(line) {
            true => Line::raw("▌"),
            false => wall(line),
        });
        put(frame, edge.collect(), [side, 0, 1, top]);
        let lines = self.body(body - gap, top);
        put(frame, lines, [side + 2, 0, body, top]);
        if pane > 0 {
            let lines = self.beside(pane - 3);
            let far = side + 2 + body;
            put(frame, (0..top).map(wall).collect(), [far, 0, 1, top]);
            put(frame, lines, [side + 4 + body, 0, pane - 3, top]);
        }
        put(frame, foot, [0, top, width, height - top]);
    }

    fn side(&self, width: usize, height: usize) -> (Lines, Option<usize>) {
        let mut lines = vec![Line::from(bold(t("Software", &[]))), Line::default()];
        let held = self.zone == Zone::Pages;
        let (mut here, mut group) = (None, String::new());
        for page in Page::ALL {
            if height >= TALL && page.group() != group {
                if !group.is_empty() {
                    lines.push(Line::default());
                }
                group = page.group();
                let mut heading = heading(&group, width.saturating_sub(GUTTER + 1));
                heading.spans.insert(0, Span::raw(" ".repeat(GUTTER)));
                lines.push(heading);
            }
            let word = match page {
                Page::Running => self.desk.word(),
                _ => String::new(),
            };
            let room = width.saturating_sub(3 + wide(&word) + usize::from(!word.is_empty()));
            let label = cut(&page.label(), room);
            let current = self.desk.page == page && (held || !self.desk.searching());
            if current && !held {
                here = Some(lines.len());
            }
            lines.push(match (current, held) {
                (true, true) => {
                    let label = pad(&format!(" {label}"), width.saturating_sub(1));
                    Line::from(vec![Span::raw(">"), flip(label)])
                }
                (true, _) => {
                    Line::from(vec![Span::raw("  "), bold(label), dim(format!(" {word}"))])
                }
                (false, _) => Line::from(dim(format!("  {label} {word}"))),
            });
        }
        lines.truncate(height);
        (lines, here)
    }

    fn title(&self, title: &str, place: String, width: usize) -> Line<'static> {
        let room = width.saturating_sub(wide(&place) + 2);
        let title = match self.zone {
            Zone::Search => {
                let search = t("Search:", &[]);
                let typed = tail(&self.typed, room.saturating_sub(wide(&search) + 2));
                format!("{search} {typed}_")
            }
            _ => cut(title, room),
        };
        let blank = width.saturating_sub(wide(&title) + wide(&place));
        Line::from(vec![bold(title), Span::raw(" ".repeat(blank)), dim(place)])
    }

    fn body(&mut self, width: usize, height: usize) -> Lines {
        let (title, help) = self.desk.head();
        let help = wrap(&help, width).into_iter();
        let mut lines: Lines = help.map(|line| Line::from(dim(line))).collect();
        lines.push(Line::default());
        let works = self.desk.on(Page::Running);
        if let Some(job) = self.desk.job.as_ref().filter(|_| works) {
            let room = (height.saturating_sub(lines.len()) / 2).min(JOB);
            lines.extend(running::head(job, self.beat, width, room));
            lines.push(Line::default());
        }
        let held = matches!(self.zone, Zone::Rows);
        let room = height.saturating_sub(lines.len() + 1);
        let place = self.list.place(width, room);
        lines.insert(0, self.title(&title, place, width));
        lines.extend(self.list.draw(&self.desk, held, width, room));
        lines
    }

    fn beside(&self, width: usize) -> Lines {
        let Some(entry) = self.list.current().filter(|entry| entry.chosen()) else {
            return Vec::new();
        };
        let name = entry.face(None).name;
        let mut lines = vec![Line::from(bold(cut(&name, width))), Line::default()];
        lines.extend(Text::of(entry, &self.known(entry)).lines(width));
        lines
    }

    fn strip(&self, width: usize) -> Lines {
        let mut lines: Vec<String> = match self.list.current() {
            Some(entry @ Entry::Item(item)) => {
                vec![item.detail.clone(), item.facts(&self.known(entry))]
            }
            Some(entry) => wrap(&entry.face(None).detail, width),
            None => Vec::new(),
        };
        lines.retain(|line| !line.is_empty());
        lines.resize(STRIP, String::new());
        let line = |line: String| Line::from(dim(cut(&line, width)));
        std::iter::once(Line::default())
            .chain(lines.into_iter().map(line))
            .collect()
    }

    fn marks(&self, width: usize) -> Option<Line<'static>> {
        let marked = self.desk.marks.all();
        if marked.is_empty() {
            return None;
        }
        let held = self.zone == Zone::Marks;
        let button = |text: &str, on: bool| match held && on {
            true => flip(format!("[ {text} ]")),
            false => Span::raw(format!("[ {text} ]")),
        };
        let run = button(&keys::run(marked.len()), !self.clears);
        let clear = button(&t("Clear the marks", &[]), self.clears);
        let room = width.saturating_sub(run.width() + clear.width() + 4);
        let sum = pad(&sum(marked), room);
        Some(Line::from(vec![
            Span::raw(sum),
            Span::raw("  "),
            run,
            Span::raw("  "),
            clear,
        ]))
    }

    fn hints(&self) -> Vec<Hint> {
        let marked = self.desk.marks.all().len();
        let searching = self.desk.searching();
        let mut hints = match self.zone {
            Zone::Rows => {
                let entry = self.list.current();
                keys::hints(entry, &self.desk.actions(entry), marked)
            }
            Zone::Search => vec![("Down", t("results", &[]))],
            Zone::Marks => vec![("Left Right", t("move", &[])), ("Enter", t("press", &[]))],
            Zone::Pages => vec![("Up Down", t("pages", &[])), ("Enter", t("open", &[]))],
        };
        if self.zone == Zone::Rows {
            if self.list.current().is_some() {
                hints.push(("Right", t("more", &[])));
            }
            hints.push(("", t("type to search", &[])));
        }
        hints.push(("Tab", t("next", &[])));
        if self.zone != Zone::Search {
            hints.push(("?", t("keys", &[])));
        }
        let leaves = match self.zone {
            _ if searching => "clear",
            Zone::Search => "go back",
            _ => "close",
        };
        hints.push(("Esc", t(leaves, &[])));
        hints
    }

    fn foot(&self, width: usize, strip: bool) -> Lines {
        let mut lines = match strip {
            true => self.strip(width),
            false => vec![Line::default()],
        };
        if let Some(notice) = &self.notice {
            lines.extend(noticed(notice, self.beat, width));
        }
        lines.extend(self.marks(width));
        lines.extend(hinted(self.hints(), width));
        lines
    }
}
