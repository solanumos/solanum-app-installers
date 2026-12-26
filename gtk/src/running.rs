use std::cell::Cell;

use software_core::job::Job;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::row::{Found, caption, exact, say, typed};

const SHOWN: usize = 8;
const PROMPT: &str = "$";

pub struct Running {
    pub root: gtk::Box,
    pub stop: gtk::Button,
    found: Found,
    title: gtk::Label,
    why: gtk::Label,
    percent: gtk::Label,
    bar: gtk::ProgressBar,
    log: gtk::Label,
    last: gtk::Label,
    again: gtk::Box,
    command: gtk::Label,
    output: gtk::Box,
    working: Cell<bool>,
}

fn line(text: &str) -> gtk::Label {
    let line = caption(text, "code");
    line.set_ellipsize(gtk::pango::EllipsizeMode::End);
    line
}

impl Running {
    pub fn new() -> Running {
        let found = Found::new();
        found.root.set_valign(gtk::Align::Center);
        let (title, why) = (caption("", "label"), caption("", "about"));
        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text.add_css_class("text");
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        for label in [&title, &why] {
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            text.append(label);
        }
        let percent = caption("", "detail");
        let stop = gtk::Button::with_label(&t("Stop", &[]));
        stop.add_css_class("flat");
        stop.set_valign(gtk::Align::Center);
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        head.add_css_class("head");
        head.append(&found.root);
        head.append(&text);
        head.append(&percent);
        head.append(&stop);
        let bar = gtk::ProgressBar::new();
        bar.update_property(&[gtk::accessible::Property::Label(&t("Progress", &[]))]);
        let (log, last, prompt) = (line(""), line(""), line(PROMPT));
        log.add_css_class("soft");
        prompt.add_css_class("soft");
        prompt.set_valign(gtk::Align::Start);
        let command = caption("", "code");
        command.set_selectable(true);
        command.set_wrap(true);
        exact(&command);
        command.set_hexpand(true);
        let typed_in = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        typed_in.append(&prompt);
        typed_in.append(&command);
        typed_in.set_direction(gtk::TextDirection::Ltr);
        let heading = caption(&t("The same in a terminal", &[]), "heading");
        heading.set_valign(gtk::Align::Center);
        let again = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        again.add_css_class("again");
        again.append(&heading);
        again.append(&typed_in);
        [&log, &last, &prompt, &command].into_iter().for_each(typed);
        let output = gtk::Box::new(gtk::Orientation::Vertical, 0);
        output.add_css_class("output");
        output.append(&log);
        output.append(&last);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("job");
        root.append(&head);
        root.append(&bar);
        root.append(&output);
        root.append(&again);
        Running {
            root,
            stop,
            found,
            title,
            why,
            percent,
            bar,
            log,
            last,
            again,
            command,
            output,
            working: Cell::new(false),
        }
    }

    fn progress(&self, job: &Job) {
        let going = !job.over() && !job.pieces.is_empty();
        let whole = job.whole();
        self.bar.set_fraction(whole as f64 / 100.0);
        let percent = if going {
            format!("{whole}%")
        } else {
            String::new()
        };
        say(&self.percent, &percent);
        self.bar.set_visible(going);
        match going {
            true => self.root.remove_css_class("still"),
            false => self.root.add_css_class("still"),
        }
    }

    fn say(&self, job: &Job) {
        let mut lines = job.told(SHOWN);
        let last = lines.pop().unwrap_or_default();
        say(&self.log, &lines.join("\n"));
        say(&self.last, &last);
        let command = job.command().filter(|_| job.over());
        self.again.set_visible(command.is_some());
        self.output.set_visible(!last.is_empty());
        match job.ok() {
            true => self.last.add_css_class("soft"),
            false => self.last.remove_css_class("soft"),
        }
        self.command.set_text(&command.unwrap_or_default());
    }

    pub fn show(&self, job: &Job) {
        let (status, title) = match job.over() {
            true => job.summary(),
            false if job.pieces.is_empty() => (Status::Running, job.doing()),
            false => (Status::Running, job.title()),
        };
        let why = job.why().unwrap_or_default();
        self.found.show(status);
        self.found.root.set_valign(match why.is_empty() {
            true => gtk::Align::Center,
            false => gtk::Align::Start,
        });
        self.title.set_text(&title);
        say(&self.why, why);
        let waits = job.stopping && !job.over();
        let stop = if waits { "Stopping" } else { "Stop" };
        self.stop.set_label(&t(stop, &[]));
        self.stop.set_sensitive(!waits);
        self.stop.set_visible(!job.over());
        self.progress(job);
        self.say(job);
        if self.working.replace(!job.over()) && job.over() && self.root.is_mapped() {
            let how = gtk::AccessibleAnnouncementPriority::High;
            let told = match why.is_empty() {
                true => title,
                false => format!("{title}. {why}"),
            };
            self.root.announce(&told, how);
        }
    }
}
