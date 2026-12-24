use std::path::Path;

use solanum_common::log;
use solanum_common::run::{Limit, Output};

const REFRESH: &str = "/usr/lib/solanum/trust-refresh";
const LONGEST: u64 = 30;

fn why(output: &Output) -> String {
    let errors = output.errors();
    match (errors.trim().lines().last(), output.code) {
        _ if output.timed_out => format!("it took longer than {LONGEST} seconds"),
        (Some(line), _) => line.to_string(),
        (None, Some(code)) => format!("it ended with code {code}"),
        (None, None) => "it was ended by a signal".to_string(),
    }
}

pub fn refresh() {
    if !Path::new(REFRESH).exists() {
        return;
    }
    let ran = Limit::secs(LONGEST).english().capture::<&str>(REFRESH, &[]);
    let why = match ran {
        Ok(output) if output.ok() => return,
        Ok(output) => why(&output),
        Err(error) => error.to_string(),
    };
    log::warn(format_args!(
        "The apps' ports on trusted networks aren't brought up to date: {why}"
    ));
}
