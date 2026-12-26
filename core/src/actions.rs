use solanum_common::words::t;

use crate::change::{Act, Change};
use crate::databases::Listed;
use crate::engine::{Engine, Ports};
use crate::history::{Did, Outcome};
use crate::items::{Entry, Item, Press};
use crate::job::Named;
use crate::model::{Care, Setting};
use crate::web::Site;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does {
    Change(Named),
    Set(Setting),
    OnlyInstalled(bool),
    LargestFirst(bool),
    AddSite,
    SearchAll,
    Launch(String),
    OpenSite(String),
    RemoveSite(String),
    Database(Care, String),
    Copy(String),
    Stop,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    pub does: Does,
    pub question: Option<String>,
    pub risky: bool,
}

fn action(label: &str, does: Does) -> Action {
    Action {
        label: t(label, &[]),
        does,
        question: None,
        risky: false,
    }
}

impl Does {
    pub fn removes(&self) -> bool {
        match self {
            Does::Change(named) => named.change.act == Act::Remove,
            Does::RemoveSite(_) | Does::Database(Care::Remove, _) => true,
            _ => false,
        }
    }
}

impl Action {
    fn asks(mut self, question: String) -> Action {
        self.question = Some(question);
        self.risky = self.does.removes() || self.does == Does::Set(Setting::Ports(Ports::All));
        self
    }
}

impl Item {
    fn action(&self, act: Act) -> Action {
        let label = match act {
            Act::Install if self.half => "Finish setting up",
            Act::Install if self.installed => "Update",
            Act::Install => "Install",
            Act::Remove => "Remove",
        };
        action(label, Does::Change(self.named(act)))
    }
}

fn engine(engine: Engine) -> Action {
    let (label, question) = match engine {
        Engine::Docker => (
            "Use Docker",
            "Use Docker for the docker command? Podman keeps its containers, and the docker command no longer shows them",
        ),
        Engine::Podman => (
            "Use Podman",
            "Use Podman for the docker command? Docker stops, with the containers it runs, until you choose it again",
        ),
    };
    action(label, Does::Set(Setting::Engine(engine))).asks(t(question, &[]))
}

fn ports(ports: Ports) -> Action {
    let (label, question) = match ports {
        Ports::Localhost => (
            "Keep them to this computer",
            "Keep the ports containers publish to this computer? Docker restarts, with the containers it runs",
        ),
        Ports::All => (
            "Open them to every network",
            "Open the ports containers publish to every network this computer is on? The firewall doesn't cover them, and Docker restarts, with the containers it runs",
        ),
    };
    action(label, Does::Set(Setting::Ports(ports))).asks(t(question, &[]))
}

impl Press {
    pub fn action(self) -> Action {
        let flathub = "Add Flathub? Its apps come from their makers rather than from Debian";
        let switch = |on: bool| if on { "Turn it on" } else { "Turn it off" };
        match self {
            Press::AddFlathub => action("Add", Does::Set(Setting::Flathub)).asks(t(flathub, &[])),
            Press::FetchFlathub => action("Fetch", Does::Set(Setting::Flathub)),
            Press::FetchDebian => action("Fetch", Does::Set(Setting::Debian)),
            Press::AddSite => action("Add", Does::AddSite),
            Press::SearchAll => action("Search", Does::SearchAll),
            Press::AllPackages => action("Show all", Does::OnlyInstalled(false)),
            Press::OnlyInstalled(on) => action(switch(on), Does::OnlyInstalled(on)),
            Press::LargestFirst(on) => action(switch(on), Does::LargestFirst(on)),
            Press::Engine(to) => engine(to),
            Press::Ports(to) => ports(to),
        }
    }
}

fn site(site: &Site) -> Vec<Action> {
    let question = t("Remove the web app %s?", &[&site.name]);
    vec![
        action("Open", Does::OpenSite(site.slug.clone())),
        action("Remove", Does::RemoveSite(site.name.clone())).asks(question),
    ]
}

fn database(database: &Listed) -> Vec<Action> {
    let care = |care: Care| Does::Database(care, database.name.clone());
    let mut actions = vec![match database.running {
        true => action("Stop", care(Care::Stop)),
        false => action("Start", care(Care::Start)),
    }];
    if database.kept {
        let question = t("Go ahead? This deletes %s's data too", &[&database.title]);
        let remove = action("Remove it and its data", care(Care::Remove));
        actions.push(remove.asks(question));
    }
    if let Some(address) = &database.address {
        actions.push(action("Copy its address", Does::Copy(address.clone())));
    }
    actions
}

fn did(did: &Did) -> Vec<Action> {
    if did.outcome == Outcome::Running {
        return vec![action("Stop", Does::Stop)];
    }
    let offer = |label: &str, change: Change| {
        let name = did.name.clone();
        action(label, Does::Change(Named { change, name }))
    };
    let undone = did.undone();
    let half = undone.clone().filter(|_| did.half);
    let remove = half.map(|change| offer("Remove", Change::new(Act::Remove, change.key)));
    let again = undone.map(|change| offer("Try again", change));
    let opens = Some(&did.opens).filter(|file| !file.is_empty());
    let open = opens.map(|file| action("Open", Does::Launch(file.clone())));
    again.or(open).into_iter().chain(remove).collect()
}

impl Entry {
    pub fn switch(&self) -> bool {
        let press = match self {
            Entry::Button(button) => button.press,
            _ => return false,
        };
        matches!(press, Press::OnlyInstalled(_) | Press::LargestFirst(_))
    }

    pub fn chosen(&self) -> bool {
        !matches!(self, Entry::Heading { .. } | Entry::Note { .. })
    }

    pub fn actions(&self) -> Vec<Action> {
        match self {
            Entry::Heading { .. } | Entry::Note { .. } => Vec::new(),
            Entry::Item(item) => {
                let opens = Some(&item.opens).filter(|file| !file.is_empty() && !item.half);
                let open = opens.map(|file| action("Open", Does::Launch(file.clone())));
                let acts = item.acts().iter().map(|act| item.action(*act));
                open.into_iter().chain(acts).collect()
            }
            Entry::Button(button) => vec![button.press.action()],
            Entry::Site(found) => site(found),
            Entry::Database(found) => database(found),
            Entry::Did(found) => did(found),
        }
    }
}
