use solanum_common::words::t;

use crate::catalogue::{self, Source};
use crate::change::{Act, Change, Key, Kind};
use crate::job::Named;
use crate::keys::run;
use crate::kits::{self, Kit};
use crate::parts::Parts;
use crate::plan::{Plan, Wish};
use crate::sizes::{every, listed, size};
use crate::{flatpak, vendors};

const DEBIAN: &str = "Debian";
const FLATHUB: &str = "Flathub";
const SPARE: u64 = 100_000_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub plan: Plan,
    pub vendors: Vec<String>,
    pub releases: Vec<String>,
    pub flathub: bool,
    pub flatpaks: bool,
    pub yours: bool,
    pub services: Vec<String>,
    pub circles: Vec<String>,
    pub missing: Vec<String>,
}

fn source(key: &Key) -> &'static str {
    let app = || catalogue::apps().into_iter().find(|app| app.id == key.id);
    match key.kind {
        Kind::Tool | Kind::Extra => "",
        Kind::Package => DEBIAN,
        Kind::Flatpak => FLATHUB,
        Kind::App => match app().map(|app| app.source) {
            Some(Source::Debian) => DEBIAN,
            Some(Source::Flatpak(_)) => FLATHUB,
            Some(Source::Vendor(_) | Source::Release(_)) => "from its maker",
            Some(Source::Web(_)) | None => "",
        },
    }
}

fn sourced(named: &Named, all: &[Named]) -> String {
    let source = source(&named.change.key);
    let alike = all.iter().filter(|other| other.name == named.name).count();
    match source.is_empty() || source == DEBIAN && alike < 2 {
        true => named.name.clone(),
        false => t("%s (%s)", &[&named.name, &t(source, &[])]),
    }
}

fn told(changes: &[Named], listed: fn(&[String]) -> String) -> String {
    let names = |act: Act| -> Vec<String> {
        let some = changes.iter().filter(|named| named.change.act == act);
        some.map(|named| sourced(named, changes)).collect()
    };
    let (new, gone) = (names(Act::Install), names(Act::Remove));
    match (new.is_empty(), gone.is_empty()) {
        (false, false) => t(
            "Install %s, and remove %s",
            &[&listed(&new), &listed(&gone)],
        ),
        (_, true) => t("Install %s", &[&listed(&new)]),
        (true, _) => t("Remove %s", &[&listed(&gone)]),
    }
}

pub fn sum(changes: &[Named]) -> String {
    told(changes, listed)
}

pub fn whole(changes: &[Named]) -> String {
    told(changes, every)
}

pub fn go(changes: &[Named]) -> String {
    match changes {
        [only] if only.change.act == Act::Install => t("Install", &[]),
        [_] => t("Remove", &[]),
        all => run(all.len()),
    }
}

pub fn refusal(names: &[String]) -> String {
    t(
        "This would remove %s, which the system needs, so nothing changed",
        &[&listed(names)],
    )
}

fn free() -> Option<u64> {
    let mut disk: libc::statvfs = unsafe { std::mem::zeroed() };
    let done = unsafe { libc::statvfs(c"/".as_ptr(), &mut disk) } == 0;
    (done && disk.f_blocks > 0).then(|| disk.f_bavail * disk.f_frsize)
}

impl Preview {
    fn sets_up(&mut self, kit: &Kit) {
        let services = kit.services().into_iter();
        self.services.extend(services.map(String::from));
        let circles = kit.circles.iter().map(|circle| circle.to_string());
        self.circles.extend(circles);
    }

    fn install(&mut self, parts: &Parts, wish: &mut Wish) {
        let packages = parts.packages.iter().chain(&parts.support);
        wish.install.extend(packages.cloned());
        for vendor in &parts.vendors {
            if !vendors::on(vendor) && !self.vendors.contains(vendor) {
                self.vendors.push(vendor.clone());
            }
        }
        let releases = parts.debs.iter().map(|deb| deb.release.clone());
        self.releases.extend(releases);
        self.flathub |= !parts.flatpaks.is_empty() && !flatpak::flathub_added();
        self.flatpaks |= !parts.flatpaks.is_empty();
        self.yours |= parts.yours;
    }

    pub fn make(changes: &[Change]) -> Result<Preview, String> {
        let mut preview = Preview::default();
        let mut wish = Wish::default();
        for change in changes {
            let parts = Parts::of(&change.key)?;
            match change.act {
                Act::Install => {
                    preview.install(&parts, &mut wish);
                    kits::find(&change.key)
                        .into_iter()
                        .for_each(|kit| preview.sets_up(kit));
                }
                Act::Remove => wish.remove.push(parts.owned()),
            }
        }
        wish.remove.retain(|names| !names.is_empty());
        preview.plan = Plan::make(&wish)?;
        if preview.vendors.is_empty() && preview.releases.is_empty() {
            let unknown = preview.plan.unknown.iter();
            let wanted = unknown.filter(|name| wish.install.contains(name));
            preview.missing = wanted.cloned().collect();
        }
        Ok(preview)
    }

    pub fn refused(&self) -> Option<String> {
        let kept = &self.plan.kept;
        match kept.is_empty() {
            true => self.tight(),
            false => Some(refusal(kept)),
        }
    }

    fn tight(&self) -> Option<String> {
        let takes = self.plan.download + self.plan.space.max(0) as u64;
        let needs = takes + SPARE;
        let free = free().filter(|free| takes > 0 && *free < needs)?;
        let little = "This needs %s, and only %s is free, so nothing changed. Make some room, then try again";
        Some(t(little, &[&size(needs), &size(free)]))
    }

    pub fn question(&self) -> Option<String> {
        let (with, removes) = (&self.plan.with, &self.plan.removes);
        if with.is_empty() {
            return None;
        }
        Some(match removes.is_empty() {
            true => t("Go ahead? This also removes %s", &[&listed(with)]),
            false => t(
                "Go ahead? Removing %s also removes %s",
                &[&listed(removes), &listed(with)],
            ),
        })
    }

    fn weight(&self) -> Option<String> {
        let space = size(self.plan.space.unsigned_abs());
        match (self.plan.download, self.plan.space) {
            (0, 0) => None,
            (0, ..0) => Some(t("Frees %s", &[&space])),
            (0, _) => Some(t("Takes %s", &[&space])),
            (bytes, 0) => Some(t("Downloads %s", &[&size(bytes)])),
            (bytes, ..0) => Some(t("Downloads %s, and frees %s", &[&size(bytes), &space])),
            (bytes, _) => Some(t("Downloads %s, and takes %s", &[&size(bytes), &space])),
        }
    }

    fn uncounted(&self) -> Option<String> {
        let makers = self.yours || !self.releases.is_empty() || !self.vendors.is_empty();
        let from = [(self.flatpaks, FLATHUB), (makers, "the makers")];
        let from = from.into_iter().filter(|(there, _)| *there);
        let from: Vec<String> = from.map(|(_, name)| t(name, &[])).collect();
        let text = match self.weight() {
            _ if from.is_empty() => return None,
            Some(_) => "That leaves out what comes from %s",
            None => "The size of what comes from %s isn't known yet",
        };
        Some(t(text, &[&listed(&from)]))
    }

    fn joins(&self) -> Option<String> {
        let whole = self.circles.iter().any(|circle| circle == "docker");
        let text = match (self.circles.len(), whole) {
            (0, _) => return None,
            (1, true) => {
                "Puts you in the group %s, and whoever is in it can do anything on this computer"
            }
            (1, false) => "Puts you in the group %s",
            (_, true) => {
                "Puts you in the groups %s, and whoever is in docker can do anything on this computer"
            }
            (_, false) => "Puts you in the groups %s",
        };
        Some(t(text, &[&every(&self.circles)]))
    }

    pub fn lines(&self) -> Vec<String> {
        let plan = &self.plan;
        let said =
            |names: &[String], text: &str| (!names.is_empty()).then(|| t(text, &[&every(names)]));
        let flathub = "Adds Flathub first. Its apps come from their makers rather than from Debian";
        [
            said(&self.vendors, "Adds the makers' own repositories: %s"),
            self.flathub.then(|| t(flathub, &[])),
            said(&plan.brings, "Brings what it needs: %s"),
            said(&self.services, "Runs from now on, also after a restart: %s"),
            self.joins(),
            said(
                &self.missing,
                "The lists on this computer don't have %s, so what it brings isn't known yet",
            ),
            said(&plan.with, "Also removes %s"),
            said(&plan.freed, "Also removes what nothing else needs: %s"),
            said(&plan.stays, "Leaves %s, since something else needs it"),
            self.weight(),
            self.uncounted(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}
