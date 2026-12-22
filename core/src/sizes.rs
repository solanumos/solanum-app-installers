use solanum_common::words::t;

pub const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
const MOST: usize = 12;

pub fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    if value < 1000.0 {
        return t("%d bytes", &[&bytes]);
    }
    let mut unit = "";
    for next in UNITS {
        if value < 999.5 && !unit.is_empty() {
            break;
        }
        value /= 1000.0;
        unit = next;
    }
    match value < 9.95 {
        true => format!("{value:.1} {unit}"),
        false => format!("{value:.0} {unit}"),
    }
}

pub fn listed(names: &[String]) -> String {
    let more = names.len().saturating_sub(MOST);
    match names {
        [] => String::new(),
        [only] => only.clone(),
        names if more > 0 => t("%s and %d more", &[&names[..MOST].join(", "), &more]),
        [first @ .., last] => t("%s and %s", &[&first.join(", "), last]),
    }
}
