use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_yaml::Value;
use sha2::{Digest, Sha256};
use solanum_common::words::t;

pub const NAME: &str = "[A-Za-z0-9][A-Za-z0-9._-]{0,63}";
const DATA: &str = "/usr/share/extrepo/offline-data/debian/trixie";
pub const SOURCES: &str = "/etc/apt/sources.list.d";
const KEYS: &str = "/etc/apt/keyrings";
const COMPONENTS: &str = "<COMPONENTS>";
const FIELDS: [&str; 3] = ["URIs", "Suites", "Components"];

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
struct Entry {
    source: BTreeMap<String, Value>,
    policies: BTreeMap<String, String>,
    gpg_key_file: String,
    gpg_key_checksum: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vendor {
    pub name: String,
    pub address: String,
    pub source: String,
    pub key: Vec<u8>,
}

pub fn source_file(name: &str) -> PathBuf {
    Path::new(SOURCES).join(format!("solanum-{name}.sources"))
}

pub fn key_file(name: &str) -> PathBuf {
    Path::new(KEYS).join(format!("solanum-{name}.asc"))
}

pub fn extrepo_file(name: &str) -> PathBuf {
    Path::new(SOURCES).join(format!("extrepo_{name}.sources"))
}

fn enabled(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| {
        !text.lines().any(|line| {
            let field = line.split_once(':').map(|(key, value)| (key, value.trim()));
            field.is_some_and(|(key, value)| key.eq_ignore_ascii_case("enabled") && value == "no")
        })
    })
}

pub fn on(name: &str) -> bool {
    enabled(&source_file(name)) || enabled(&extrepo_file(name))
}

pub fn arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    }
}

fn plain(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    let fine = text.chars().all(|letter| (' '..='~').contains(&letter));
    (fine && !text.trim().is_empty()).then(|| text.trim().to_string())
}

impl Entry {
    fn find(name: &str) -> Result<Entry, String> {
        let path = Path::new(DATA).join("index.yaml");
        let text = fs::read_to_string(&path).map_err(|error| {
            let missing = "The list of makers' repositories can't be read: %s";
            t(missing, &[&format!("{}: {error}", path.display())])
        })?;
        let mut all: BTreeMap<String, Value> = serde_yaml::from_str(&text)
            .map_err(|error| t("The list of makers' repositories is damaged: %s", &[&error]))?;
        let entry = all
            .remove(name)
            .ok_or_else(|| t("There's no maker's repository named %s", &[&name]))?;
        serde_yaml::from_value(entry)
            .map_err(|error| t("The entry of %s is damaged: %s", &[&name, &error]))
    }

    fn value(&self, field: &str) -> Option<String> {
        let (_, value) = self
            .source
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(field))?;
        let components: Vec<&str> = self.policies.keys().map(String::as_str).collect();
        let value = plain(value)?.replace(COMPONENTS, &components.join(" "));
        (!value.trim().is_empty()).then(|| value.trim().to_string())
    }

    fn has(&self, field: &str) -> bool {
        self.source
            .keys()
            .any(|key| key.eq_ignore_ascii_case(field))
    }

    fn source(&self, name: &str) -> Result<String, String> {
        let odd = || {
            t(
                "The entry of %s has no address, suite or components apt can use",
                &[&name],
            )
        };
        let architectures = self.value("Architectures").unwrap_or_default();
        let here = architectures.is_empty()
            || architectures
                .split_whitespace()
                .any(|each| each == arch() || each == "all");
        if !here {
            return Err(t("%s has nothing for this kind of computer", &[&name]));
        }
        let mut text = String::from("Types: deb\n");
        for field in FIELDS {
            match self.value(field) {
                Some(value) => text.push_str(&format!("{field}: {value}\n")),
                None if field == "Components" && !self.has(field) => {}
                None => return Err(odd()),
            }
        }
        let key = key_file(name);
        text.push_str(&format!("Architectures: {}\n", arch()));
        text.push_str(&format!("Signed-By: {}\n", key.display()));
        Ok(text)
    }

    fn key(&self, name: &str) -> Result<Vec<u8>, String> {
        let wrong = || t("The key of %s isn't the one its entry names", &[&name]);
        let file = Path::new(&self.gpg_key_file);
        if file.file_name() != Some(file.as_os_str()) {
            return Err(wrong());
        }
        let key = fs::read(Path::new(DATA).join(file))
            .map_err(|error| t("The key of %s can't be read: %s", &[&name, &error]))?;
        let sum = format!("{:x}", Sha256::digest(&key));
        match self.gpg_key_checksum.get("sha256") {
            Some(wanted) if *wanted == sum => Ok(key),
            _ => Err(wrong()),
        }
    }
}

impl Vendor {
    pub fn find(name: &str) -> Result<Vendor, String> {
        let entry = Entry::find(name)?;
        let source = entry.source(name)?;
        let address = entry.value("URIs").unwrap_or_default();
        let address = address.split_whitespace().next().unwrap_or_default();
        Ok(Vendor {
            name: name.to_string(),
            address: address.trim_end_matches('/').to_string(),
            source,
            key: entry.key(name)?,
        })
    }
}
