use solanum_common::status::Status;
use solanum_common::words::t;

use crate::change::Act;
use crate::databases::Listed;
use crate::history::Did;
use crate::items::{Entry, Item};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub name: String,
    pub from: String,
    pub detail: String,
    pub badge: String,
    pub room: String,
    pub status: Option<Status>,
}

fn plain(name: &str, detail: &str, badge: &str) -> Face {
    Face {
        name: name.to_string(),
        detail: detail.to_string(),
        badge: badge.to_string(),
        ..Face::default()
    }
}

fn item(item: &Item, marked: Option<Act>) -> Face {
    Face {
        from: item.from.clone(),
        room: item.room(),
        ..plain(&item.name, &item.detail, &item.badge(marked))
    }
}

fn database(database: &Listed) -> Face {
    let (status, detail) = match (database.running, database.kept) {
        (true, _) => {
            let at = t("Running at localhost:%d", &[&database.port]);
            (Status::Pass, at)
        }
        (false, true) => (Status::NotRun, t("Stopped, with its data kept", &[])),
        (false, false) => (Status::NotRun, t("Not started yet", &[])),
    };
    Face {
        status: Some(status),
        ..plain(&database.title, &detail, "")
    }
}

fn did(did: &Did) -> Face {
    let again = did.again().map(|again| t("Try again with: %s", &[&again]));
    let lines = [Some(did.why.clone()), again].into_iter().flatten();
    let lines: Vec<String> = lines.filter(|line| !line.is_empty()).collect();
    Face {
        status: Some(did.outcome.status()),
        ..plain(&did.label(), &lines.join("\n"), "")
    }
}

impl Entry {
    pub fn face(&self, marked: Option<Act>) -> Face {
        match self {
            Entry::Heading { text } | Entry::Note { text } => plain(text, "", ""),
            Entry::Item(found) => item(found, marked),
            Entry::Button(button) => plain(&button.label, &button.detail, &button.value),
            Entry::Site(site) => plain(&site.name, &site.address, ""),
            Entry::Database(found) => database(found),
            Entry::Did(found) => did(found),
        }
    }
}
