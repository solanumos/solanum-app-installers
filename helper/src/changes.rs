use software_core::change::{Act, Change, Kind as What};
use software_core::follow::Trouble;
use software_core::kits;
use software_core::packages::unoffered;
use software_core::parts::Parts;
use software_core::preview::{Preview, refusal};
use software_core::sizes::listed;
use software_core::stop;
use solanum_common::apt::Run;
use solanum_common::events::{self, Event, Kind};
use solanum_common::lock::Held;
use solanum_common::log;
use solanum_common::privilege::{Call, FAILED, REFUSED};
use solanum_common::words::t;

use crate::awake::Awake;
use crate::packages::{self, Versions};
use crate::person::Person;
use crate::work::{Done, Work, agreed, apt_free, ending, hold, say};
use crate::{apply, repair, sources, steam, trust, vendors};

const PASS: &str = "PASS";
const FAIL: &str = "FAIL";
const NOT_RUN: &str = "NOT RUN";

pub struct Asked {
    pub change: Change,
    pub parts: Parts,
}

impl Asked {
    fn installs(&self) -> bool {
        self.change.act == Act::Install
    }

    fn packaged(&self) -> bool {
        let parts = &self.parts;
        !(parts.packages.is_empty() && parts.support.is_empty() && parts.debs.is_empty())
    }

    pub fn missing(&self, has: &Versions) -> Vec<String> {
        let names = self.parts.packages.iter().chain(&self.parts.support);
        names
            .filter(|name| !has.contains_key(*name))
            .cloned()
            .collect()
    }
}

fn asked(call: &Call, person: Option<&Person>) -> Result<Vec<Asked>, String> {
    let mut all: Vec<Asked> = Vec::new();
    for word in &call.args {
        let change = Change::parse(word).ok_or_else(|| t("%s isn't a change", &[word]))?;
        if all.iter().any(|other| other.change.key == change.key) {
            return Err(t("%s is asked for twice", &[&change.key]));
        }
        let parts = Parts::of(&change.key)?;
        if parts.site.is_some() {
            let own = "%s is a web app, and web apps are yours: none is installed as root";
            return Err(t(own, &[&parts.name]));
        }
        if person.is_none() && kits::find(&change.key).is_some_and(|kit| kit.yours) {
            let alone = "%s is set up for one person, so run this as yourself, not as root";
            return Err(t(alone, &[&parts.name]));
        }
        all.push(Asked { change, parts });
    }
    Ok(all)
}

fn previewed(all: &[Asked]) -> Result<Preview, String> {
    let changes: Vec<Change> = all.iter().map(|asked| asked.change.clone()).collect();
    Preview::make(&changes)
}

fn told(work: &Work, mut preview: Preview, said: &mut Vec<String>) -> Result<bool, Trouble> {
    if let Some(why) = preview.refused() {
        return Err(why.into());
    }
    let names: Vec<&str> = preview.plan.removes.iter().map(String::as_str).collect();
    if !names.is_empty() {
        let plan = Run::new().remove(&names).simulate();
        let refused = plan.map_err(|error| error.to_string())?.refused;
        if !refused.is_empty() {
            return Err(refusal(&refused).into());
        }
    }
    preview.missing.clear();
    if !said.is_empty() {
        preview.vendors.clear();
    }
    for line in preview.lines() {
        if !said.contains(&line) {
            say(Kind::Note, &line);
            said.push(line);
        }
    }
    let new = work.unasked(preview.plan.with.clone());
    let question = preview.question().filter(|_| !new.is_empty());
    if question.is_some_and(|question| !agreed(&question)) {
        return Err(Trouble::Stopped);
    }
    work.agree(preview.plan.gone());
    Ok(preview.plan.unknown.is_empty())
}

fn known(all: &[Asked], has: &Versions) -> Result<(), Trouble> {
    let packages = all
        .iter()
        .filter(|asked| asked.installs() && asked.change.key.kind == What::Package);
    let names: Vec<String> = packages.flat_map(|asked| asked.missing(has)).collect();
    let unknown = match names.is_empty() {
        true => Vec::new(),
        false => unoffered(&names)?,
    };
    let none = match packages::fresh() {
        _ if unknown.is_empty() => return Ok(()),
        true => "Debian's lists don't have %s, so nothing changed",
        false => {
            "The lists on this computer don't have %s, and new ones can't be fetched. Check the network, then try again"
        }
    };
    Err(Trouble::Failed(t(none, &[&listed(&unknown)])))
}

fn ready(work: &Work, all: &[Asked]) -> Result<Held, Trouble> {
    let held = hold()?;
    if !all.iter().any(Asked::packaged) {
        return Ok(held);
    }
    apt_free()?;
    repair::finish(work)?;
    let mut said = Vec::new();
    let whole = match previewed(all) {
        Ok(preview) => told(work, preview, &mut said)?,
        Err(why) if all.iter().any(|asked| !asked.installs()) => return Err(why.into()),
        Err(_) => false,
    };
    let has = packages::installed();
    let installs = || all.iter().filter(|asked| asked.installs());
    if !installs().any(|asked| !asked.missing(&has).is_empty() || !asked.parts.debs.is_empty()) {
        return Ok(held);
    }
    let wanting = installs().filter(|asked| !asked.missing(&has).is_empty());
    let mut names: Vec<String> = wanting
        .flat_map(|asked| asked.parts.vendors.clone())
        .collect();
    names.sort();
    names.dedup();
    work.ahead(|| sources::ready(work, &names))?;
    known(all, &has)?;
    if !whole {
        told(work, previewed(all)?, &mut said)?;
    }
    Ok(held)
}

fn rule(asked: &Asked) {
    let token = asked.change.to_string();
    events::send(&Event::new(Kind::Rule, &asked.parts.name).with(&[&token]));
}

fn result(asked: &Asked, outcome: &str) {
    let token = asked.change.to_string();
    log::info(format_args!("{token}: {outcome}"));
    events::send(&Event::new(Kind::Result, &asked.parts.name).with(&[&token, outcome]));
}

fn left(rest: &[Asked], code: i32) -> Done {
    for asked in rest {
        result(asked, NOT_RUN);
    }
    let names: Vec<String> = rest.iter().map(|asked| asked.parts.name.clone()).collect();
    if !names.is_empty() {
        say(Kind::Skip, &t("Not run: %s", &[&listed(&names)]));
    }
    Err(ending(code).into())
}

fn each(work: &Work, all: &[Asked]) -> Done {
    for (at, asked) in all.iter().enumerate() {
        if stop::stopped() {
            return left(&all[at..], stop::CODE);
        }
        work.change(at);
        rule(asked);
        let had = steam::there();
        let done = match asked.change.act {
            Act::Install => apply::install(work, asked),
            Act::Remove => apply::remove(work, asked),
        };
        if !had && steam::there() {
            steam::leave_out();
        }
        match done {
            Ok(()) => {
                work.settle();
                work.progress(&asked.parts.name, 100);
                result(asked, PASS);
            }
            Err(Trouble::Stopped) if !work.changed() => return left(&all[at..], stop::CODE),
            Err(trouble) => {
                let (why, code) = match trouble {
                    Trouble::Stopped => (t("It was stopped before it was done", &[]), stop::CODE),
                    Trouble::Failed(why) => (why, FAILED),
                };
                work.settle();
                say(Kind::Fail, &why);
                result(asked, FAIL);
                return left(&all[at + 1..], code);
            }
        }
    }
    Ok(())
}

pub fn run(call: &Call) -> Done {
    stop::listen();
    let person = Person::of(&call.caller);
    let all = match asked(call, person.as_ref()) {
        Ok(all) => all,
        Err(why) => {
            say(Kind::Fail, &why);
            return Err(ending(REFUSED).into());
        }
    };
    let work = Work::new(person, all.len());
    let ready = ready(&work, &all);
    let done = match &ready {
        Ok(_) => {
            let _awake = Awake::keep();
            each(&work, &all)
        }
        Err(Trouble::Stopped) => {
            say(Kind::Skip, &t("Stopped, nothing changed", &[]));
            left(&all, stop::CODE)
        }
        Err(Trouble::Failed(why)) => {
            say(Kind::Fail, why);
            left(&all, FAILED)
        }
    };
    vendors::tidy(&work.added(), &packages::installed());
    if work.ran() {
        trust::refresh();
    }
    done
}
