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

pub fn every(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => t("%s and %s", &[&first.join(", "), last]),
    }
}

pub fn listed(names: &[String]) -> String {
    match names.len().saturating_sub(MOST) {
        0 => every(names),
        more => t("%s and %d more", &[&names[..MOST].join(", "), &more]),
    }
}
