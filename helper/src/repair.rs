use std::process::Command;

use software_core::follow::{Trouble, follow};
use software_core::preview::refusal;
use software_core::sizes::listed;
use solanum_common::apt::{LIMIT, Run};
use solanum_common::events::{self, Kind};
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::packages::damaged;
use crate::work::{Work, agreed, quiet, say};

const MOST: usize = 16 << 20;
const UNASKED: [(&str, &str); 6] = [
    ("DEBIAN_FRONTEND", "noninteractive"),
    ("NEEDRESTART_MODE", "a"),
    ("NEEDRESTART_SUSPEND", "1"),
    ("APT_LISTCHANGES_FRONTEND", "none"),
    ("LC_ALL", "C.UTF-8"),
    ("LANGUAGE", ""),
];
const CONFIGURE: [&str; 4] = ["--force-confdef", "--force-confold", "--configure", "-a"];
const PLAN: [&str; 3] = ["-s", "--fix-broken", "install"];
const FIX: [&str; 11] = [
    "-y",
    "-o",
    "Dpkg::Use-Pty=0",
    "-o",
    "DPkg::Lock::Timeout=600",
    "-o",
    "Dpkg::Options::=--force-confdef",
    "-o",
    "Dpkg::Options::=--force-confold",
    "--fix-broken",
    "install",
];

fn removed() -> Option<Vec<String>> {
    let asked = Limit::secs(120).most(MOST).english();
    let output = asked.capture("apt-get", &PLAN).ok()?;
    let text = output.text();
    let removed = text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        words
            .next()
            .filter(|word| matches!(*word, "Remv" | "Purg"))?;
        words.next()?.split(':').next().map(str::to_string)
    });
    output.ok().then(|| removed.collect())
}

fn ran(program: &str, args: &[&str]) -> bool {
    let mut command = Command::new(program);
    command.args(args).envs(UNASKED);
    let each = &mut |line: &str| say(Kind::Log, line);
    follow(&mut command, LIMIT, &|| false, each).is_ok_and(|ended| ended.ok())
}

fn fixed(work: &Work) -> Result<bool, Trouble> {
    let Some(removed) = removed() else {
        return Ok(false);
    };
    let kept = |name: &&String| Run::new().protected(name);
    let kept: Vec<String> = removed.iter().filter(kept).cloned().collect();
    if !kept.is_empty() {
        return Err(Trouble::Failed(refusal(&kept)));
    }
    if !removed.is_empty() {
        if !agreed(&t("Go ahead? This also removes %s", &[&listed(&removed)])) {
            return Err(Trouble::Stopped);
        }
        work.agree(removed);
    }
    let _changing = events::hold();
    let done = ran("apt-get", &FIX);
    let damaged = damaged();
    if damaged.is_empty() {
        return Ok(done);
    }
    let unpacked = |names: Vec<&str>| {
        let mut again = FIX.to_vec();
        again.extend(["--no-remove", "--reinstall"]);
        again.extend(names);
        ran("apt-get", &again)
    };
    let named = damaged.iter().filter_map(|name| name.split('=').next());
    Ok(unpacked(named.collect()) || unpacked(damaged.iter().map(String::as_str).collect()))
}

pub fn finish(work: &Work) -> Result<(), Trouble> {
    if !Run::new().interrupted() || damaged().is_empty() && quiet(60, "apt-get", &["check"]) {
        return Ok(());
    }
    say(Kind::Busy, &t("Finishing what dpkg left undone", &[]));
    {
        let _changing = events::hold();
        ran("dpkg", &CONFIGURE);
    }
    if fixed(work)? {
        say(Kind::Ok, &t("Finished what dpkg left undone", &[]));
        return Ok(());
    }
    let failed = "Finishing what dpkg left undone failed, so apt-get tries anyway";
    say(Kind::Warn, &t(failed, &[]));
    Ok(())
}
