use solanum_common::words::t;

use crate::items::Entry;

pub type Hint = (&'static str, String);

pub const SHEET: [(&str, &str); 10] = [
    ("Up Down", "Go to the row above or below"),
    ("Space", "Mark a row, to change several at once"),
    (
        "Enter",
        "Do what the row's first button says, or run what you marked",
    ),
    ("Delete", "Remove the row's app, web app or database"),
    ("Left Right", "Show an app's screenshots, and turn them"),
    ("Tab", "Go between the rows, the buttons and the pages"),
    ("/", "Search every app and package; typing does too"),
    ("Esc", "Go back: clear the search, close"),
    ("Page_Up Page_Down", "Go ten rows up or down"),
    ("?", "Show this sheet"),
];

pub fn run(marked: usize) -> String {
    match marked {
        1 => t("Run 1 change", &[]),
        _ => t("Run %d changes", &[&marked]),
    }
}

pub fn hints(entry: Option<&Entry>, marked: usize) -> Vec<Hint> {
    let mut hints = vec![("Up Down", t("move", &[]))];
    let Some(entry) = entry else {
        return hints;
    };
    let item = matches!(entry, Entry::Item(_));
    let mut actions = entry.actions().into_iter();
    match actions.next() {
        Some(_) if item && marked > 0 => hints.push(("Enter", run(marked).to_lowercase())),
        Some(first) => hints.push(("Enter", first.label.to_lowercase())),
        None => {}
    }
    if item {
        hints.push(("Space", t("mark", &[])));
    }
    if let Some(remove) = actions.find(|action| action.does.removes()) {
        hints.push(("Delete", remove.label.to_lowercase()));
    }
    hints
}
