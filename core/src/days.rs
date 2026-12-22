use std::time::{SystemTime, UNIX_EPOCH};

use solanum_common::words::t;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEK: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const NOON: i32 = 12;

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

fn local(at: libc::time_t) -> libc::tm {
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&at, &mut parts) };
    parts
}

fn before(day: &libc::tm) -> libc::tm {
    let mut parts = *day;
    parts.tm_mday -= 1;
    parts.tm_hour = NOON;
    parts.tm_isdst = -1;
    unsafe { libc::mktime(&mut parts) };
    parts
}

fn named(names: &[&str], at: i32) -> String {
    let name = usize::try_from(at).ok().and_then(|at| names.get(at));
    name.map_or_else(String::new, |name| t(name, &[]))
}

pub fn clock(at: u64) -> String {
    let parts = local(at as libc::time_t);
    format!("{:02}:{:02}", parts.tm_hour, parts.tm_min)
}

pub fn day(at: u64) -> String {
    let (then, today) = (local(at as libc::time_t), local(now() as libc::time_t));
    let same = |day: &libc::tm| (day.tm_year, day.tm_yday) == (then.tm_year, then.tm_yday);
    if same(&today) {
        return t("Today", &[]);
    }
    if same(&before(&today)) {
        return t("Yesterday", &[]);
    }
    let day = format!("{} {}", then.tm_mday, named(&MONTHS, then.tm_mon));
    match then.tm_year == today.tm_year {
        true => format!("{} {day}", named(&WEEK, then.tm_wday)),
        false => format!("{day} {}", then.tm_year + 1900),
    }
}
