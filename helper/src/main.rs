mod engine;
mod person;
mod work;

use std::process::ExitCode;

use solanum_common::privilege::Helper;
use solanum_common::words::{self, t};

fn main() -> ExitCode {
    words::start("software");
    Helper::new("software")
        .group("apps")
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
        .serve()
}
