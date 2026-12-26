use std::path::Path;

use software_core::flatpak;
use software_core::kits::STEAM;
use solanum_common::events::Kind;
use solanum_common::{log, privilege};

const PROGRAMS: [&str; 2] = ["/usr/games/steam", "/usr/bin/steam"];
const SNAPSHOTS: &str = "/etc/snapper/configs/home";

pub fn there() -> bool {
    flatpak::has(STEAM) || PROGRAMS.iter().any(|path| Path::new(path).exists())
}

fn refresh() -> Result<(), String> {
    let restore = privilege::root("restore").verb("refresh", &[]);
    if !restore.path().exists() || !Path::new(SNAPSHOTS).exists() {
        return Ok(());
    }
    let mut started = restore.run().map_err(|error| error.to_string())?;
    let failed = started.by_ref().filter(|event| event.kind == Kind::Fail);
    let why = failed.last().map(|event| event.text);
    let ending = started.end();
    match ending.ok() {
        true => Ok(()),
        false => Err(why.unwrap_or_else(|| ending.to_string())),
    }
}

pub fn leave_out() {
    if let Err(why) = refresh() {
        log::warn(format_args!(
            "Steam's games stay in the snapshots of /home: {why}"
        ));
    }
}
