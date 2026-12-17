use solanum_common::words::t;

use crate::catalogue::{self, App, Source, Wanted};
use crate::change::{Key, Kind};
use crate::kits::{self, Kit};
use crate::releases;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deb {
    pub release: String,
    pub package: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub name: String,
    pub vendors: Vec<String>,
    pub packages: Vec<Wanted>,
    pub support: Vec<String>,
    pub debs: Vec<Deb>,
    pub flatpaks: Vec<String>,
    pub fallback: Option<Deb>,
    pub site: Option<String>,
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn stable(name: &str) -> Wanted {
    Wanted {
        name: name.to_string(),
        backports: false,
    }
}

impl Parts {
    fn app(app: App) -> Parts {
        let first = app.packages.first().map(|wanted| wanted.name.clone());
        let deb = |release: &str| {
            first.clone().map(|package| Deb {
                release: release.to_string(),
                package,
            })
        };
        let mut parts = Parts {
            name: app.name.clone(),
            ..Parts::default()
        };
        match &app.source {
            Source::Debian => parts.packages = app.packages,
            Source::Vendor(vendor) => {
                parts.vendors = vec![vendor.clone()];
                parts.fallback = releases::release(&app.id).and_then(|found| deb(&found.name));
                parts.packages = app.packages;
            }
            Source::Release(release) => parts.debs = deb(release).into_iter().collect(),
            Source::Flatpak(id) => parts.flatpaks = vec![id.clone()],
            Source::Web(address) => parts.site = Some(address.clone()),
        }
        parts
    }

    fn kit(kit: &Kit) -> Parts {
        let debs = kit.debs.iter().map(|name| Deb {
            release: name.to_string(),
            package: name.to_string(),
        });
        Parts {
            name: kit.title(),
            vendors: owned(kit.vendors),
            packages: kit.packages.iter().map(|name| stable(name)).collect(),
            support: owned(kit.support),
            debs: debs.collect(),
            flatpaks: owned(kit.flatpaks),
            ..Parts::default()
        }
    }

    pub fn of(key: &Key) -> Result<Parts, String> {
        let unknown = || t("There's no %s named %s", &[&key.kind.word(), &key.id]);
        match key.kind {
            Kind::App => {
                let found = catalogue::apps().into_iter().find(|app| app.id == key.id);
                found.map(Parts::app).ok_or_else(unknown)
            }
            Kind::Tool | Kind::Extra => kits::find(key).map(Parts::kit).ok_or_else(unknown),
            Kind::Package => Ok(Parts {
                name: key.id.clone(),
                packages: vec![stable(&key.id)],
                ..Parts::default()
            }),
            Kind::Flatpak => Ok(Parts {
                name: key.id.clone(),
                flatpaks: vec![key.id.clone()],
                ..Parts::default()
            }),
        }
    }

    pub fn owned(&self) -> Vec<String> {
        let packages = self.packages.iter().map(|wanted| wanted.name.clone());
        let debs = self.debs.iter().map(|deb| deb.package.clone());
        packages.chain(debs).collect()
    }
}
