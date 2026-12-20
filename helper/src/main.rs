mod apply;
mod changes;
mod engine;
mod flathub;
mod packages;
mod person;
mod pinned;
mod placed;
mod setup;
mod sources;
mod vendors;
mod work;
mod yours;

use std::process::ExitCode;
use std::time::Duration;

use software_core::change::MOST;
use software_core::vendors::NAME;
use solanum_common::privilege::Helper;
use solanum_common::words::{self, t};

const PATTERN: &str = "(?:install|remove):(?:(?:app|extra):[a-z0-9][a-z0-9-]{0,39}|tool:(?:docker|podman|kubernetes|mise|mise-[a-z]+|rust|go|python|neovim|vscode|vscodium|toolbox)|tool:(?:docker|podman|kubernetes|mise|mise-[a-z]+|rust|go|python|vscode|vscodium|toolbox)|package:[a-z0-9](?:[a-z0-9+.-]{0,98}[a-z0-9+.])?|flatpak:[A-Za-z_][A-Za-z0-9_-]{0,63}(?:\\.[A-Za-z_][A-Za-z0-9_-]{0,63}){2,7})";
const LONGEST: Duration = Duration::from_secs(24 * 60 * 60);

fn main() -> ExitCode {
    words::start("software");
    Helper::new("software")
        .group("apps")
        .verb("changes", PATTERN, changes::run)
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
            &format!("flathub|repository:{NAME}"),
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
