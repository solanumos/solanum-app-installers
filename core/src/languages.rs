use std::fs;
use std::path::PathBuf;

use solanum_common::paths;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language {
    pub id: &'static str,
    pub tool: &'static str,
    pub version: &'static str,
}

const LANGUAGES: [Language; 4] = [
    Language {
        id: "mise-node",
        tool: "node",
        version: "lts",
    },
    Language {
        id: "mise-python",
        tool: "python",
        version: "latest",
    },
    Language {
        id: "mise-java",
        tool: "java",
        version: "temurin-25",
    },
    Language {
        id: "mise-go",
        tool: "go",
        version: "latest",
    },
];

pub fn find(id: &str) -> Option<Language> {
    LANGUAGES.into_iter().find(|language| language.id == id)
}

fn config() -> PathBuf {
    paths::home().join(".config/mise/config.toml")
}

impl Language {
    pub fn there(&self) -> bool {
        let text = fs::read_to_string(config()).unwrap_or_default();
        let table = text.parse::<toml::Table>().unwrap_or_default();
        table
            .get("tools")
            .and_then(toml::Value::as_table)
            .is_some_and(|tools| tools.contains_key(self.tool))
    }

    pub fn spec(&self) -> String {
        format!("{}@{}", self.tool, self.version)
    }
}
