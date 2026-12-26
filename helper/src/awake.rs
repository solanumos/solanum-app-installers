use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

use solanum_common::log;
use solanum_common::words::t;

const HELD_OFF: &str = "--what=sleep:shutdown:handle-lid-switch";

pub struct Awake(Option<Child>);

impl Awake {
    pub fn keep() -> Awake {
        let held = Command::new("systemd-inhibit")
            .args([HELD_OFF, "--who=solanum-software", "--mode=block"])
            .arg(format!("--why={}", t("Installing and removing apps", &[])))
            .arg("cat")
            .process_group(0)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let held = held.inspect_err(|error| {
            log::warn(format_args!(
                "the computer may sleep while apps change: {error}"
            ));
        });
        Awake(held.ok())
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        if let Some(mut held) = self.0.take() {
            drop(held.stdin.take());
            let _ = held.wait();
        }
    }
}
