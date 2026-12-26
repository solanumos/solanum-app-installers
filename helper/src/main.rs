mod apply;
mod awake;
mod changes;
mod engine;
mod flathub;
mod packages;
mod person;
mod pinned;
mod placed;
mod repair;
mod setup;
mod sources;
mod steam;
mod trust;
mod vendors;
mod work;
mod yours;

use std::process::ExitCode;
use std::time::Duration;

use software_core::change::{self, MOST};
use software_core::vendors::NAME;
use solanum_common::privilege::Helper;
use solanum_common::words::{self, t};

const LONGEST: Duration = Duration::from_secs(24 * 60 * 60);

fn main() -> ExitCode {
    words::start("software");
    Helper::new("software")
        .group("apps")
        .verb("changes", &change::pattern(), changes::run)
        .takes(1..=MOST)
        .within(LONGEST)
        .kept()
        .describe(
            &t("Install and remove apps and packages", &[]),
            &t("Installing and removing apps needs an administrator", &[]),
        )
        .verb("engine", "docker|podman", engine::switch)
        .describe(
            &t("Choose what the docker command runs", &[]),
            &t(
                "Choosing what the docker command runs needs an administrator",
                &[],
            ),
        )
        .verb("docker-ports", "localhost|all", engine::ports)
        .describe(
            &t("Choose who can reach the ports containers publish", &[]),
            &t(
                "Choosing who can reach containers' ports needs an administrator",
                &[],
            ),
        )
        .verb(
            "sources",
            &format!("flathub|debian|repository:{NAME}"),
            sources::add,
        )
        .describe(
            &t("Add a place software comes from", &[]),
            &t(
                "Adding a place software comes from needs an administrator",
                &[],
            ),
        )
        .serve()
}
