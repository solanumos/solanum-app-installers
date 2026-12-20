use std::collections::HashSet;

use rust_apt::cache::{Cache, PackageSort};
use rust_apt::package::Package;
use solanum_common::words::t;

use crate::packages::{kept, open, said};
use crate::sizes::listed;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wish {
    pub install: Vec<String>,
    pub remove: Vec<Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub installs: Vec<String>,
    pub brings: Vec<String>,
    pub removes: Vec<String>,
    pub with: Vec<String>,
    pub freed: Vec<String>,
    pub stays: Vec<String>,
    pub kept: Vec<String>,
    pub unknown: Vec<String>,
    pub download: u64,
    pub space: i64,
}

fn garbage(cache: &Cache) -> Result<HashSet<String>, String> {
    let installed = cache
        .packages(&PackageSort::default().installed())
        .map_err(|error| t("apt's packages can't be listed: %s", &[&said(&error)]))?;
    Ok(installed
        .filter(|package| !package.marked_delete() && cache.depcache().is_garbage(package))
        .map(|package| package.fullname(true))
        .collect())
}

fn marked(cache: &Cache, which: impl Fn(&Package) -> bool) -> Result<Vec<String>, String> {
    let all = cache
        .packages(&PackageSort::default().names())
        .map_err(|error| t("apt's packages can't be listed: %s", &[&said(&error)]))?;
    Ok(all
        .filter(which)
        .map(|package| package.fullname(true))
        .collect())
}

fn stuck(cache: &Cache, asked: &[String]) -> String {
    let broken = marked(cache, |package| package.is_inst_broken());
    let broken = broken.unwrap_or_default();
    let names = if broken.is_empty() { asked } else { &broken };
    let none = "apt finds no way to fit %s in with the rest, so nothing changed. apt-get -s install %s says why";
    t(none, &[&listed(names), &asked.join(" ")])
}

impl Plan {
    pub fn gone(&self) -> Vec<String> {
        [&self.removes, &self.with, &self.freed]
            .into_iter()
            .flatten()
            .cloned()
            .collect()
    }

    pub fn extra(&self) -> Vec<String> {
        [&self.with, &self.freed]
            .into_iter()
            .flatten()
            .cloned()
            .collect()
    }

    fn mark_removal(&mut self, cache: &Cache, names: &[String]) {
        let unknown = names.iter().filter(|name| cache.get(name).is_none());
        self.unknown.extend(unknown.cloned());
        let mut there: Vec<Package> = names
            .iter()
            .filter_map(|name| cache.get(name))
            .filter(|package| package.is_installed())
            .collect();
        for package in there.drain(1.min(there.len())..) {
            package.mark_auto(true);
            self.stays.push(package.name().to_string());
        }
        for package in there {
            if kept(&package) {
                self.kept.push(package.name().to_string());
                continue;
            }
            package.mark_delete(false);
            package.protect();
            self.removes.push(package.name().to_string());
        }
    }

    fn mark_install(&mut self, cache: &Cache, name: &str) {
        let Some(package) = cache.get(name).filter(|found| found.candidate().is_some()) else {
            self.unknown.push(name.to_string());
            return;
        };
        if !package.is_installed() || package.is_upgradable() {
            package.mark_install(true, true);
            package.protect();
            self.installs.push(name.to_string());
        }
    }

    fn settle(
        &mut self,
        cache: &Cache,
        before: &HashSet<String>,
        freeable: &dyn Fn(&String) -> bool,
    ) -> Result<(), String> {
        let mut with = marked(cache, |package| package.marked_delete())?;
        let mut brings = marked(cache, |package| package.marked_install())?;
        let garbage = garbage(cache)?;
        let freed = garbage.difference(before).filter(|name| freeable(name));
        let mut freed: Vec<String> = freed.cloned().collect();
        freed.sort();
        for name in &freed {
            if let Some(package) = cache.get(name) {
                package.mark_delete(false);
            }
        }
        let own = std::mem::take(&mut self.stays).into_iter();
        let (gone, stays) = own.partition(|name| freed.contains(name) || with.contains(name));
        self.removes.extend::<Vec<String>>(gone);
        self.stays = stays;
        with.retain(|name| !self.removes.contains(name) && !self.installs.contains(name));
        brings.retain(|name| !self.installs.contains(name));
        freed.retain(|name| !self.removes.contains(name));
        (self.with, self.brings, self.freed) = (with, brings, freed);
        self.kept = marked(cache, |package| package.marked_delete() && kept(package))?;
        self.download = cache.depcache().download_size();
        self.space = match cache.depcache().disk_size() {
            rust_apt::util::DiskSpace::Require(bytes) => bytes as i64,
            rust_apt::util::DiskSpace::Free(bytes) => -(bytes as i64),
        };
        Ok(())
    }

    fn freed_by(wish: &Wish) -> Result<HashSet<String>, String> {
        if wish.remove.is_empty() {
            return Ok(HashSet::new());
        }
        let alone = Plan::make(&Wish {
            remove: wish.remove.clone(),
            ..Wish::default()
        })?;
        Ok(alone.freed.into_iter().collect())
    }

    pub fn make(wish: &Wish) -> Result<Plan, String> {
        let freed = match wish.install.is_empty() {
            true => None,
            false => Some(Plan::freed_by(wish)?),
        };
        let freeable = |name: &String| freed.as_ref().is_none_or(|freed| freed.contains(name));
        let opened = open()?;
        let cache = &opened.cache;
        let mut plan = Plan::default();
        let before = garbage(cache)?;
        for names in &wish.remove {
            plan.mark_removal(cache, names);
        }
        for name in &wish.install {
            plan.mark_install(cache, name);
        }
        let nothing = plan.installs.is_empty() && plan.removes.is_empty();
        if nothing || !plan.kept.is_empty() {
            return Ok(plan);
        }
        if cache.resolve(true).is_err() {
            let needed = opened.needed()?;
            plan.kept = plan.removes.clone();
            plan.kept.retain(|name| needed.contains(name));
            return match plan.kept.is_empty() {
                true => Err(stuck(cache, &plan.installs)),
                false => Ok(plan),
            };
        }
        plan.settle(cache, &before, &freeable)?;
        Ok(plan)
    }
}
