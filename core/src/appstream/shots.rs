use super::web;

const WIDTH: u64 = 752;
const MOST: usize = 3;

#[derive(Clone, Debug)]
pub(super) struct Shot {
    pub(super) url: String,
    pub(super) width: u64,
}

fn distance(width: u64) -> u64 {
    match width {
        0 => WIDTH,
        width if width > WIDTH => (width - WIDTH).saturating_mul(2),
        width => WIDTH - width,
    }
}

pub(super) fn best(each: &[Vec<Shot>]) -> Vec<String> {
    each.iter()
        .filter_map(|sizes| sizes.iter().min_by_key(|shot| distance(shot.width)))
        .filter_map(|shot| web(&shot.url))
        .take(MOST)
        .map(str::to_string)
        .collect()
}
