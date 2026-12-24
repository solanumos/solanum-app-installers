use std::io::BufRead;
use std::path::{Path, PathBuf};

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Error, Reader};
use solanum_common::log;

use super::icons::Icons;
use super::shots::{Shot, best};
use super::text::unescaped;
use super::{Described, desktop, group, opened, plain, web};

const ACTIVE: &str = "/var/lib/flatpak/appstream/flathub";
const NAMES: [&str; 2] = ["appstream.xml.gz", "appstream.xml"];
const SIZES: [&str; 2] = ["128x128", "64x64"];
const VERIFIED: &str = "flathub::verification::verified";
const START: &[u8] = b"<component";
const END: &[u8] = b"</component>";
const LONGEST: usize = 8 << 20;

#[derive(Default)]
struct Screenshot {
    default: bool,
    thumbnails: Vec<Shot>,
    sources: Vec<Shot>,
}

#[derive(Default)]
struct Part {
    kind: String,
    id: String,
    bundle: String,
    name: String,
    summary: String,
    about: String,
    license: String,
    homepage: String,
    stock: String,
    icons: Vec<(String, String)>,
    categories: Vec<String>,
    screenshots: Vec<Screenshot>,
    verified: bool,
}

fn folder() -> PathBuf {
    Path::new(ACTIVE)
        .join(std::env::consts::ARCH)
        .join("active")
}

pub(super) fn file() -> Option<PathBuf> {
    NAMES
        .iter()
        .map(|name| folder().join(name))
        .find(|path| path.is_file())
}

fn attribute(tag: &BytesStart, name: &str) -> String {
    let found = tag.try_get_attribute(name).ok().flatten();
    let value = found.and_then(|found| found.unescape_value().ok().map(|value| value.to_string()));
    value.unwrap_or_default()
}

fn number(tag: &BytesStart, name: &str) -> u64 {
    attribute(tag, name).parse().unwrap_or(0)
}

fn first(kept: &mut String, found: String) {
    if kept.is_empty() {
        *kept = found;
    }
}

impl Part {
    fn icon(&mut self, tag: &BytesStart, name: String) {
        match attribute(tag, "type").as_str() {
            "stock" => self.stock = name,
            "cached" => {
                let (width, height) = (number(tag, "width"), number(tag, "height"));
                let size = match number(tag, "scale") {
                    0 | 1 => format!("{width}x{height}"),
                    scale => format!("{width}x{height}@{scale}"),
                };
                self.icons.push((size, name));
            }
            _ => {}
        }
    }

    fn image(&mut self, tag: &BytesStart, url: String) {
        let shot = Shot {
            url,
            width: number(tag, "width"),
        };
        if let Some(last) = self.screenshots.last_mut() {
            match attribute(tag, "type") == "thumbnail" {
                true => last.thumbnails.push(shot),
                false => last.sources.push(shot),
            }
        }
    }

    fn leaf(&mut self, tag: &BytesStart, raw: &str) {
        let text = || unescaped(raw.trim());
        match tag.name().as_ref() {
            b"id" => first(&mut self.id, text()),
            b"name" => first(&mut self.name, text()),
            b"summary" => first(&mut self.summary, text()),
            b"description" => first(&mut self.about, plain(raw)),
            b"project_license" => first(&mut self.license, text()),
            b"bundle" => first(&mut self.bundle, text()),
            b"category" => self.categories.push(text()),
            b"icon" => self.icon(tag, text()),
            b"image" => self.image(tag, text()),
            b"url" if attribute(tag, "type") == "homepage" => {
                let address = text();
                first(
                    &mut self.homepage,
                    web(&address).unwrap_or_default().to_string(),
                );
            }
            b"value" if attribute(tag, "key") == VERIFIED => self.verified |= text() == "true",
            _ => {}
        }
    }

    fn read(text: &str) -> Result<Part, Error> {
        let mut part = Part::default();
        let mut reader = Reader::from_str(text);
        loop {
            let tag = match reader.read_event()? {
                Event::Start(tag) => tag,
                Event::Eof => return Ok(part),
                _ => continue,
            };
            match tag.name().as_ref() {
                b"component" => part.kind = attribute(&tag, "type"),
                b"categories" | b"screenshots" | b"custom" | b"metadata" => {}
                b"screenshot" => part.screenshots.push(Screenshot {
                    default: attribute(&tag, "type") == "default",
                    ..Screenshot::default()
                }),
                _ => {
                    let raw = reader.read_text(tag.name())?;
                    if attribute(&tag, "xml:lang").is_empty() {
                        part.leaf(&tag, &raw);
                    }
                }
            }
        }
    }

    fn app(self, icons: &mut Icons) -> Option<Described> {
        let mut named = self.bundle.split('/');
        let id = match (named.next(), named.next()) {
            (Some("app"), Some(id)) => id.to_string(),
            _ => self.id.trim_end_matches(".desktop").to_string(),
        };
        if !desktop(&self.kind) || id.is_empty() {
            return None;
        }
        let root = [folder().join("icons")];
        let icon = self.icons.iter().map(|(size, name)| {
            let mut sizes = SIZES.map(str::to_string).to_vec();
            sizes.push(size.clone());
            icons.find(&root, &sizes, name)
        });
        let icon = icon.into_iter().find(|found| !found.is_empty());
        let mut screenshots = self.screenshots;
        if let Some(at) = screenshots.iter().position(|shot| shot.default) {
            screenshots.swap(0, at);
        }
        let each: Vec<Vec<Shot>> = screenshots
            .into_iter()
            .map(|shot| match shot.thumbnails.is_empty() {
                true => shot.sources.into_iter().take(1).collect(),
                false => shot.thumbnails,
            })
            .collect();
        Some(Described {
            name: match self.name.is_empty() {
                true => id.clone(),
                false => self.name,
            },
            package: id.clone(),
            id,
            summary: self.summary,
            about: self.about,
            icon: icon.unwrap_or_default(),
            stock: self.stock,
            shots: best(&each),
            license: self.license,
            homepage: self.homepage,
            group: group(&self.categories),
            verified: self.verified,
        })
    }
}

fn opens(tag: &[u8]) -> Option<usize> {
    let at = tag.windows(START.len()).position(|part| part == START)?;
    let next = tag.get(at + START.len())?;
    (*next == b'>' || next.is_ascii_whitespace()).then_some(at)
}

fn each_part(mut reader: impl BufRead, mut each: impl FnMut(&str)) {
    let (mut piece, mut inside) = (Vec::new(), false);
    loop {
        let from = piece.len();
        match reader.read_until(b'>', &mut piece) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if !inside {
            match opens(&piece[from..]) {
                Some(at) => {
                    piece.drain(..from + at);
                    inside = true;
                }
                None => piece.clear(),
            }
        }
        if inside && (piece.ends_with(END) || piece.len() > LONGEST) {
            each(&String::from_utf8_lossy(&piece));
            piece.clear();
            inside = false;
        }
    }
}

pub(super) fn read() -> Vec<Described> {
    let Some(path) = file() else {
        return Vec::new();
    };
    let reader = match opened(&path) {
        Ok(reader) => reader,
        Err(error) => {
            log::warn(format_args!("{} is left out: {error}", path.display()));
            return Vec::new();
        }
    };
    let mut found = Vec::new();
    let mut icons = Icons::default();
    each_part(reader, |text| match Part::read(text) {
        Ok(part) => found.extend(part.app(&mut icons)),
        Err(error) => log::warn(format_args!("One of Flathub's apps is left out: {error}")),
    });
    found
}
