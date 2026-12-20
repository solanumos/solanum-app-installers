use software_core::job::Job;
use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::row::{caption, say};

const SHOWN: usize = 8;

pub struct Running {
    pub root: gtk::Box,
    pub stop: gtk::Button,
    mark: Mark,
    title: gtk::Label,
    queue: gtk::ProgressBar,
    saying: gtk::Label,
    change: gtk::ProgressBar,
    output: gtk::Label,
}

fn bar(label: &str) -> gtk::ProgressBar {
    let bar = gtk::ProgressBar::builder().show_text(true).build();
    bar.update_property(&[gtk::accessible::Property::Label(label)]);
    bar
}

fn step(job: &Job) -> String {
    let steps = match job.current() {
        Some(piece) => &piece.steps,
        None => &job.before,
    };
    let doing = steps
        .iter()
        .rev()
        .find(|step| step.status == Status::Running);
    match doing {
        _ if !job.saying.is_empty() => job.saying.clone(),
        Some(step) => step.text.clone(),
        None if job.started => t("Starting", &[]),
        None => t("Waiting for an administrator's password", &[]),
    }
}

fn last(job: &Job) -> String {
    let skipped = job.log.len().saturating_sub(SHOWN);
    let lines: Vec<&str> = job.log.iter().skip(skipped).map(String::as_str).collect();
    lines.join("\n")
}

impl Running {
    pub fn new() -> Running {
        let mark = Mark::new(Status::Running);
        mark.widget().set_valign(gtk::Align::Center);
        let title = caption("", "label");
        title.set_wrap(true);
        title.set_hexpand(true);
        let stop = gtk::Button::with_label(&t("Stop", &[]));
        stop.set_valign(gtk::Align::Center);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        head.append(mark.widget());
        head.append(&title);
        head.append(&stop);
        let (queue, change) = (bar(&t("The queue", &[])), bar(&t("This change", &[])));
        let saying = caption("", "help");
        saying.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let output = caption("", "code");
        output.add_css_class("output");
        output.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.add_css_class("queue");
        let parts: [&gtk::Widget; 5] = [
            head.upcast_ref(),
            queue.upcast_ref(),
            saying.upcast_ref(),
            change.upcast_ref(),
            output.upcast_ref(),
        ];
        parts.into_iter().for_each(|part| root.append(part));
        Running {
            root,
            stop,
            mark,
            title,
            queue,
            saying,
            change,
            output,
        }
    }

    fn bars(&self, job: &Job) {
        let count = job.pieces.len();
        let whole = job.total.max(1);
        self.queue
            .set_fraction(job.done.min(whole) as f64 / whole as f64);
        let place = t("%d of %d", &[&(job.at.unwrap_or(0) + 1), &count]);
        self.queue.set_text(Some(&place));
        let percent = job.percent();
        self.change.set_fraction(percent as f64 / 100.0);
        self.change.set_text(Some(&format!("{percent} %")));
        let going = job.started && !job.over();
        self.queue.set_visible(going && count > 1);
        self.change.set_visible(going && count > 0);
    }

    pub fn show(&self, job: Option<&Job>) {
        self.root.set_visible(job.is_some());
        let Some(job) = job else {
            return;
        };
        let (status, title) = match job.over() {
            true => job.summary(),
            false => (Status::Running, job.title()),
        };
        self.mark.set(status);
        self.title.set_text(&title);
        let waits = job.stopping && !job.over();
        let stop = if waits { "Stopping" } else { "Stop" };
        self.stop.set_label(&t(stop, &[]));
        self.stop.set_sensitive(!waits);
        self.stop.set_visible(!job.over());
        self.bars(job);
        let saying = if job.over() { String::new() } else { step(job) };
        say(&self.saying, &saying);
        say(&self.output, &last(job));
    }
}
