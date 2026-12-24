use solanum_common::words::t;

use super::{Desk, Shows};
use crate::pages::Page;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub label: String,
    pub words: [String; 2],
    pub at: usize,
}

impl Desk {
    pub fn choice(&self) -> Option<Choice> {
        let (label, words, second) = match self.page {
            Page::Installed if !self.searching() => (
                "Order",
                ["By name", "Largest first"],
                self.view.largest_first,
            ),
            Page::Packages => (
                "Shown",
                ["All packages", "Only installed"],
                self.view.only_installed,
            ),
            _ => return None,
        };
        Some(Choice {
            label: t(label, &[]),
            words: words.map(|word| t(word, &[])),
            at: usize::from(second),
        })
    }

    pub fn choose(&mut self, at: usize) -> Vec<Shows> {
        match self.page {
            Page::Installed => self.view.largest_first = at == 1,
            _ => self.view.only_installed = at == 1,
        }
        vec![Shows::Load]
    }
}
