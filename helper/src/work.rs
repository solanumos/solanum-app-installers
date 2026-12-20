use std::error::Error;
use std::thread;
use std::time::{Duration, Instant};

use software_core::follow::Trouble;
use software_core::stop;
use solanum_common::events::{self, Ending, Event, Kind};
use solanum_common::lock::{self, Busy, Held};
use solanum_common::run::Limit;
use solanum_common::words::t;

pub type Done = Result<(), Box<dyn Error>>;

pub const STOPPED: i32 = 130;
const WAITING: Duration = Duration::from_secs(10 * 60);
const PAUSE: Duration = Duration::from_secs(2);

pub fn say(kind: Kind, text: &str) {
    events::send(&Event::new(kind, text));
}

pub fn ending(code: i32) -> Ending {
    Ending {
        code: Some(code),
        stopped: code == STOPPED,
        ..Ending::default()
    }
}

pub fn attempt(act: impl FnOnce() -> Result<(), Trouble>) -> Done {
    stop::listen();
    match act() {
        Ok(()) => Ok(()),
        Err(Trouble::Stopped) => {
            say(Kind::Skip, &t("Stopped, nothing changed", &[]));
            Err(ending(STOPPED).into())
        }
        Err(trouble) => Err(trouble.into()),
    }
}

fn once_free<T>(
    mut attempt: impl FnMut() -> Result<Result<T, String>, Trouble>,
) -> Result<T, Trouble> {
    let started = Instant::now();
    let mut said = false;
    loop {
        let holder = match attempt()? {
            Ok(free) if said => {
                say(Kind::Done, "");
                return Ok(free);
            }
            Ok(free) => return Ok(free),
            Err(holder) => holder,
        };
        if !said {
            said = true;
            say(Kind::Busy, &t("Waiting for %s to finish", &[&holder]));
        }
        if started.elapsed() >= WAITING {
            let long = "%s went on for 10 minutes, so nothing changed: try again once it ends";
            return Err(Trouble::Failed(t(long, &[&holder])));
        }
        if stop::stopped() {
            return Err(Trouble::Stopped);
        }
        thread::sleep(PAUSE);
    }
}

pub fn hold() -> Result<Held, Trouble> {
    once_free(|| match lock::changing("solanum-software") {
        Ok(held) => Ok(Ok(held)),
        Err(Busy::Held(holder)) => Ok(Err(holder.to_string())),
        Err(busy) => Err(Trouble::Failed(busy.to_string())),
    })
}

pub fn quiet(seconds: u64, program: &str, args: &[&str]) -> bool {
    let output = Limit::secs(seconds).english().capture(program, args);
    output.is_ok_and(|output| output.ok())
}
