use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};
use solanum_common::paths;
use solanum_common::words::t;

use crate::releases::download;
use crate::web::picture;

const BIGGEST: u64 = 16 << 20;
const PATIENCE: Duration = Duration::from_secs(30);
const KEPT: usize = 60;

static TURN: AtomicU32 = AtomicU32::new(0);

fn tidy(folder: &Path) {
    let mut shots: Vec<(SystemTime, PathBuf)> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    shots.sort_by_key(|(changed, _)| std::cmp::Reverse(*changed));
    for (_, path) in shots.into_iter().skip(KEPT) {
        let _ = fs::remove_file(path);
    }
}

pub fn fetch(url: &str) -> Result<PathBuf, String> {
    let folder = paths::cache().join("software/shots");
    let file = folder.join(format!("{:x}", Sha256::digest(url.as_bytes())));
    if picture(&file, BIGGEST) {
        return Ok(file);
    }
    let failed = |error: io::Error| t("The screenshot can't be kept: %s", &[&error]);
    fs::create_dir_all(&folder).map_err(failed)?;
    let turn = TURN.fetch_add(1, Ordering::Relaxed);
    let part = file.with_extension(format!("{}-{turn}", std::process::id()));
    let fetched = download(url, &part, None, PATIENCE, &|| false, &mut |_| {});
    let kept = match fetched {
        Err(why) => Err(why.to_string()),
        Ok(()) if !picture(&part, BIGGEST) => Err(t("It isn't a picture", &[])),
        Ok(()) => fs::rename(&part, &file).map_err(failed),
    };
    let _ = fs::remove_file(&part);
    tidy(&folder);
    kept.map(|()| file)
}
