use ratatui::text::{Line, Span};
use software_core::job::Job;
use solanum_common::status::Status;
use solanum_common::words::t;

use super::text::{beating, bold, console, cut, dim, flip, pad, wide, wrap};

const LEAST: usize = 10;
const MOST: usize = 40;

fn bar(done: u64, whole: u64, room: usize) -> String {
    let (full, empty) = if console() {
        ("█", "░")
    } else {
        ("■", "□")
    };
    let filled = (done.min(whole) * room as u64 / whole.max(1)) as usize;
    format!("{}{}", full.repeat(filled), empty.repeat(room - filled))
}

fn bars(job: &Job, width: usize) -> Vec<Line<'static>> {
    let mut bars = Vec::new();
    if job.pieces.len() > 1 {
        bars.push((t("The queue", &[]), job.done, job.total, job.turn()));
    }
    if !job.pieces.is_empty() {
        let percent = job.percent();
        bars.push((t("This change", &[]), percent, 100, format!("{percent}%")));
    }
    let label = bars.iter().map(|bar| wide(&bar.0)).max().unwrap_or(0);
    let said = bars.iter().map(|bar| wide(&bar.3)).max().unwrap_or(0);
    let room = width.saturating_sub(label + said + 6).clamp(LEAST, MOST);
    let line = |(name, done, whole, said): (String, u64, u64, String)| {
        let name = pad(&name, label);
        Line::from(format!("  {name}  {}  {said}", bar(done, whole, room)))
    };
    bars.into_iter().map(line).collect()
}

pub fn head(job: &Job, beat: bool, width: usize, room: usize) -> Vec<Line<'static>> {
    let (status, title) = match job.over() {
        true => job.summary(),
        false => (Status::Running, job.title()),
    };
    let title = cut(&title, width.saturating_sub(10));
    let tag = beating(status, beat);
    let mut lines = vec![match status {
        Status::Fail => Line::from(vec![Span::raw("  "), flip(format!("{tag} {title}"))]),
        _ => Line::from(vec![Span::raw(format!("  {tag} ")), bold(title)]),
    }];
    let inner = width.saturating_sub(2);
    if job.started && !job.over() {
        lines.extend(bars(job, width));
    }
    if !job.over() {
        let doing = match job.stopping {
            true => t("Stopping", &[]),
            false => job.doing(),
        };
        lines.push(Line::from(format!("  {}", cut(&doing, inner))));
    }
    if let Some(why) = job.why() {
        let why = wrap(why, inner).into_iter();
        lines.extend(why.map(|line| Line::from(format!("  {line}"))));
        lines.truncate(room.max(1));
    }
    let left = room.saturating_sub(lines.len());
    let output = job.last(left).into_iter();
    lines.extend(output.map(|line| Line::from(dim(format!("  {}", cut(line, inner))))));
    lines
}
