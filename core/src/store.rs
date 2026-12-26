use std::collections::{BTreeMap, HashMap};
use std::thread;

use solanum_common::words::t;

use crate::appstream::{self, Described};
use crate::catalogue::{self, App, Source};
use crate::change::{Key, Kind};
use crate::flatpak::{self, Flatpak};
use crate::items::{Details, Item};
use crate::kits::{self, Kit};
use crate::packages::{Package, Packages, older};
use crate::{launchers, releases, web};

#[derive(Clone, Debug, Default)]
pub struct Store {
    pub apps: Vec<App>,
    pub packages: Packages,
    pub debian: Vec<Described>,
    pub flathub: Vec<Described>,
    pub flatpaks: BTreeMap<String, Flatpak>,
    pub problem: Option<String>,
    about: HashMap<String, String>,
    of_package: HashMap<String, usize>,
    of_flatpak: HashMap<String, usize>,
}

fn places(described: &[Described]) -> HashMap<String, usize> {
    let mut places = HashMap::new();
    for (at, described) in described.iter().enumerate() {
        places.entry(described.package.clone()).or_insert(at);
    }
    places
}

impl Store {
    pub fn read() -> Store {
        let (packages, debian, flathub, flatpaks) = thread::scope(|scope| {
            let packages = scope.spawn(Packages::read);
            let debian = scope.spawn(appstream::debian);
            let flathub = scope.spawn(appstream::flathub);
            let flatpaks = flatpak::installed();
            let failed = || Err(t("Reading the packages stopped short", &[]));
            (
                packages.join().unwrap_or_else(|_| failed()),
                debian.join().unwrap_or_default(),
                flathub.join().unwrap_or_default(),
                flatpaks,
            )
        });
        let problem = packages.as_ref().err().cloned();
        Store {
            apps: catalogue::apps(),
            about: catalogue::about(),
            packages: packages.unwrap_or_default(),
            of_package: places(&debian),
            of_flatpak: places(&flathub),
            debian,
            flathub,
            flatpaks,
            problem,
        }
    }

    pub fn debian_app(&self, package: &str) -> Option<&Described> {
        self.debian.get(*self.of_package.get(package)?)
    }

    pub fn flathub_app(&self, id: &str) -> Option<&Described> {
        self.flathub.get(*self.of_flatpak.get(id)?)
    }

    fn described(&self, app: &App) -> Option<&Described> {
        match &app.source {
            Source::Flatpak(id) => self.flathub_app(id),
            _ => app.packages.iter().find_map(|name| self.debian_app(name)),
        }
    }

    pub fn has(&self, app: &App) -> bool {
        match &app.source {
            Source::Flatpak(id) => flatpak::has(id),
            Source::Web(_) => web::has(&app.name),
            _ => app
                .packages
                .iter()
                .all(|name| self.packages.installed(name)),
        }
    }

    fn weight(&self, names: &[String]) -> u64 {
        names
            .iter()
            .filter_map(|name| self.packages.get(name))
            .filter(|package| package.installed)
            .map(|package| package.size)
            .sum()
    }

    fn newer(&self, app: &App) -> String {
        let Source::Release(name) = &app.source else {
            return String::new();
        };
        let installed = app
            .packages
            .first()
            .and_then(|name| self.packages.get(name));
        let Some(installed) = installed.filter(|package| package.installed) else {
            return String::new();
        };
        let pinned = releases::release(name).map(|release| release.version);
        pinned
            .filter(|pinned| older(&installed.version, pinned))
            .unwrap_or_default()
    }

    pub fn app_item(&self, app: &App) -> Item {
        let described = self.described(app);
        let from = app.source.label();
        let first = app.packages.first();
        let package = first.and_then(|name| self.packages.get(name));
        let summary = described
            .map(|described| &described.summary)
            .filter(|summary| !summary.is_empty())
            .or(package.map(|package| &package.summary));
        let detail = Some(self.about(app)).filter(|about| !about.is_empty());
        let detail = detail.or(summary.map(String::as_str));
        let size = match &app.source {
            Source::Flatpak(id) => self.flatpaks.get(id).map_or(0, |flatpak| flatpak.size),
            _ => self.weight(&app.packages),
        };
        let installed = self.has(app);
        let mut names = vec![app.id.as_str()];
        names.extend(app.packages.iter().map(String::as_str));
        names.extend(described.map(|described| described.id.as_str()));
        if let Source::Flatpak(id) = &app.source {
            names.push(id);
        }
        let item = Item {
            opens: launchers::of(installed, &names),
            key: app.key(),
            name: app.name.clone(),
            detail: detail.unwrap_or_default().to_string(),
            from,
            group: app.group_label(),
            installed,
            half: app.packages.iter().any(|name| self.half(name)),
            needed: app.packages.iter().any(|name| self.needed(name)),
            size,
            newer: self.newer(app),
            icon: String::new(),
            stock: String::new(),
        };
        item.pictured(described)
    }

    fn needed(&self, name: &str) -> bool {
        self.packages
            .get(name)
            .is_some_and(|package| package.needed)
    }

    fn half(&self, name: &str) -> bool {
        self.packages.get(name).is_some_and(|package| package.half)
    }

    pub fn kit_item(&self, kit: &Kit) -> Item {
        let installed = |name: &str| self.packages.installed(name);
        let names: Vec<String> = kit.packages.iter().map(|name| name.to_string()).collect();
        Item {
            opens: String::new(),
            key: kit.key(),
            name: kit.title(),
            detail: t(kit.help, &[]),
            from: match kit.kind {
                Kind::Extra => t("Extra", &[]),
                _ => t("Dev tool", &[]),
            },
            group: if kit.group.is_empty() {
                String::new()
            } else {
                t(kit.group, &[])
            },
            installed: kit.there(&installed),
            half: names.iter().any(|name| self.half(name)),
            needed: names.iter().any(|name| self.needed(name)),
            size: self.weight(&names),
            newer: String::new(),
            icon: String::new(),
            stock: String::new(),
        }
    }

    pub fn package_item(&self, package: &Package) -> Item {
        let described = self.debian_app(&package.name);
        let names: Vec<&str> = described
            .iter()
            .flat_map(|described| [described.id.as_str(), described.package.as_str()])
            .collect();
        let item = Item {
            opens: launchers::of(package.installed, &names),
            key: Key::new(Kind::Package, &package.name),
            name: package.name.clone(),
            detail: package.summary.clone(),
            from: package.origin.clone(),
            group: String::new(),
            installed: package.installed,
            half: package.half,
            needed: package.needed,
            size: if package.installed { package.size } else { 0 },
            newer: String::new(),
            icon: String::new(),
            stock: String::new(),
        };
        item.pictured(described)
    }

    pub(crate) fn about(&self, app: &App) -> &str {
        self.about.get(&app.id).map_or("", String::as_str)
    }

    pub fn debian_item(&self, described: &Described) -> Item {
        let package = self.packages.get(&described.package);
        let installed = package.filter(|package| package.installed);
        let names = [described.id.as_str(), described.package.as_str()];
        let item = Item {
            opens: launchers::of(installed.is_some(), &names),
            key: Key::new(Kind::Package, &described.package),
            name: described.name.clone(),
            detail: described.summary.clone(),
            from: t("Debian", &[]),
            group: described.group_label(),
            installed: installed.is_some(),
            half: installed.is_some_and(|package| package.half),
            needed: package.is_some_and(|package| package.needed),
            size: installed.map_or(0, |package| package.size),
            newer: String::new(),
            icon: String::new(),
            stock: String::new(),
        };
        item.pictured(Some(described))
    }

    pub fn flatpak_item(&self, id: &str) -> Item {
        let described = self.flathub_app(id);
        let mine = self.flatpaks.get(id);
        let named = described
            .map(|described| described.name.clone())
            .or_else(|| mine.map(|mine| mine.name.clone()));
        let elsewhere = mine.is_some_and(|mine| mine.origin != flatpak::FLATHUB);
        let item = Item {
            opens: launchers::of(mine.is_some(), &[id]),
            key: Key::new(Kind::Flatpak, id),
            name: named.unwrap_or_else(|| id.to_string()),
            detail: described.map_or(String::new(), |described| described.summary.clone()),
            from: match elsewhere {
                true => t("Flatpak", &[]),
                false => t("Flathub", &[]),
            },
            group: described.map_or_else(|| t("Other", &[]), Described::group_label),
            installed: mine.is_some(),
            half: false,
            needed: false,
            size: mine.map_or(0, |mine| mine.size),
            newer: String::new(),
            icon: String::new(),
            stock: String::new(),
        };
        item.pictured(described)
    }

    pub fn item(&self, key: &Key) -> Option<Item> {
        match key.kind {
            Kind::App => {
                let app = self.apps.iter().find(|app| app.id == key.id)?;
                Some(self.app_item(app))
            }
            Kind::Tool | Kind::Extra => kits::find(key).map(|kit| self.kit_item(kit)),
            Kind::Package => self
                .packages
                .get(&key.id)
                .map(|package| self.package_item(package)),
            Kind::Flatpak => {
                let known = self.flathub_app(&key.id).is_some();
                (known || self.flatpaks.contains_key(&key.id)).then(|| self.flatpak_item(&key.id))
            }
        }
    }

    pub fn find(&self, word: &str) -> Option<Item> {
        let unlisted = |key: Key| match key.kind {
            Kind::Flatpak => Some(self.flatpak_item(&key.id)),
            Kind::Package if !self.packages.listed() => {
                Some(self.package_item(&Package::named(&key.id)))
            }
            _ => None,
        };
        if let Some(key) = Key::parse(word) {
            return self.item(&key).or_else(|| unlisted(key));
        }
        let typed = |kind: Kind| Key::parse(&format!("{}:{word}", kind.word()));
        let mut kinds = [Kind::App, Kind::Tool, Kind::Extra, Kind::Package].into_iter();
        let named = |app: &&App| app.name.eq_ignore_ascii_case(word);
        kinds
            .find_map(|kind| self.item(&Key::new(kind, word)))
            .or_else(|| self.apps.iter().find(named).map(|app| self.app_item(app)))
            .or_else(|| typed(Kind::Flatpak).and_then(unlisted))
            .or_else(|| typed(Kind::Package).and_then(unlisted))
    }

    pub fn details(&self, key: &Key) -> Option<Details> {
        let app = self.apps.iter().find(|app| app.key() == *key);
        let packages = match key.kind {
            Kind::App => app?.packages.clone(),
            Kind::Tool | Kind::Extra => {
                let kit = kits::find(key)?;
                let names = kit.packages.iter().chain(kit.debs).chain(kit.support);
                names.map(|name| name.to_string()).collect()
            }
            Kind::Package => vec![key.id.clone()],
            Kind::Flatpak => Vec::new(),
        };
        let described = match (app, key.kind) {
            (Some(app), _) => self.described(app),
            (None, Kind::Flatpak) => self.flathub_app(&key.id),
            (None, Kind::Package) => self.debian_app(&key.id),
            _ => None,
        };
        let found = || packages.iter().filter_map(|name| self.packages.get(name));
        let kit = matches!(key.kind, Kind::Tool | Kind::Extra);
        let first = found().next().filter(|_| !kit);
        let mut details = Details {
            version: first.map_or(String::new(), |package| package.version.clone()),
            download: found().map(|package| package.download).sum(),
            ..Details::default()
        };
        if let Some(described) = described {
            let hub = self.flathub_app(&described.package).is_some();
            details.about = described.about.clone();
            details.license = described.license.clone();
            details.homepage = described.homepage.clone();
            details.shots = described.shots.clone();
            details.verified = hub.then_some(described.verified);
        }
        details.packages = packages;
        Some(details)
    }
}
