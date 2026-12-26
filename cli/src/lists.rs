use std::io::{self, IsTerminal};
use std::process::ExitCode;

use serde_json::json;
use software_core::actions::Does;
use software_core::change::Kind;
use software_core::items::{Entry, Item};
use software_core::lists::View;
use software_core::pages::Page;
use software_core::preview::Preview;
use software_core::sizes::size;
use software_core::store::Store;
use solanum_common::events::clean;
use solanum_common::status::Status;
use solanum_common::words::t;

use crate::{Done, Options, yours};

const WIDEST: usize = 40;

fn mark(item: &Item) -> &'static str {
    let status = match item.installed {
        _ if item.half => Status::Warn,
        true => Status::Pass,
        false => Status::NotRun,
    };
    status.square()
}

fn told(item: &Item) -> String {
    let text = match item.key.kind {
        Kind::Package if item.name == item.key.id => &item.detail,
        _ => &item.name,
    };
    let newer = match item.newer.is_empty() {
        true => String::new(),
        false => t("%s is ready", &[&item.newer]),
    };
    let size = match item.size {
        0 => String::new(),
        bytes => size(bytes),
    };
    let parts = [text.clone(), size, newer];
    let parts: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join(" · ")
}

fn put(text: &str) {
    match io::stdout().is_terminal() {
        true => println!("{}", clean(text)),
        false => println!("{text}"),
    }
}

fn plain(entries: &[Entry]) {
    let items = entries.iter().filter_map(|entry| match entry {
        Entry::Item(item) => Some(item.key.id.chars().count()),
        _ => None,
    });
    let wide = items.max().unwrap_or(0).min(WIDEST);
    for (at, entry) in entries.iter().enumerate() {
        match entry {
            Entry::Heading { text } if at == 0 => println!("{text}"),
            Entry::Heading { text } => println!("\n{text}"),
            Entry::Note { text } => println!("{text}"),
            Entry::Item(item) => {
                let (id, told) = (&item.key.id, told(item));
                put(&format!("{} {id:wide$}  {told}", mark(item)));
            }
            Entry::Button(button) if !button.value.is_empty() => {
                println!("  {}: {}", button.label, button.value);
            }
            Entry::Button(_) => {}
            Entry::Site(site) => println!("{}  {}", site.name, site.address),
            Entry::Database(database) => println!("{}", yours::line(database)),
            Entry::Did(_) => {}
        }
    }
}

fn shown(entries: Vec<Entry>, options: Options) -> Done {
    if !options.json {
        plain(&entries);
        return Ok(ExitCode::SUCCESS);
    }
    let items: Vec<Item> = entries
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Item(item) => Some(item),
            _ => None,
        })
        .collect();
    println!("{}", json!(items));
    Ok(ExitCode::SUCCESS)
}

fn lone(entries: &[Entry]) -> Option<String> {
    let [Entry::Button(button)] = entries else {
        return None;
    };
    let [first, _] = button.press.alone()?;
    let Does::Set(setting) = button.press.action().does else {
        return None;
    };
    let command = format!("solanum-software {}", setting.words().join(" add "));
    Some(format!("{first}\n{}", t("%s fetches it", &[&command])))
}

pub fn page(id: &str, options: Options) -> Done {
    let page = Page::named(id).filter(|page| *page != Page::Running);
    let page = page.ok_or_else(|| t("There's no page %s", &[&id]))?;
    if page == Page::Web {
        return yours::sites(options);
    }
    let store = Store::read();
    if let (Page::Packages, Some(problem)) = (page, &store.problem) {
        return Err(problem.clone());
    }
    let view = View {
        only_installed: options.installed,
        ..View::default()
    };
    let mut entries = store.page(page, &view);
    if let Some(words) = lone(&entries).filter(|_| !options.json && !options.installed) {
        println!("{words}");
        return Ok(ExitCode::SUCCESS);
    }
    if page != Page::Tools {
        entries.retain(|entry| !matches!(entry, Entry::Button(_)));
    }
    if options.installed {
        entries.retain(|entry| matches!(entry, Entry::Item(item) if item.installed));
    }
    shown(entries, options)
}

pub fn search(text: &str, options: Options) -> Done {
    let mut entries = Store::read().search(text);
    if options.installed {
        entries.retain(|entry| !matches!(entry, Entry::Item(item) if !item.installed));
    }
    let any = entries.iter().any(|entry| matches!(entry, Entry::Item(_)));
    shown(entries, options)?;
    Ok(match any {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    })
}

fn planned(item: &Item) -> Vec<String> {
    let Some(change) = item.change() else {
        return Vec::new();
    };
    let mut lines = vec![change.command()];
    match Preview::make(&[change]) {
        Ok(preview) => match preview.refused() {
            Some(why) => lines.push(why),
            None => lines.extend(preview.lines()),
        },
        Err(why) => lines.push(why),
    }
    lines
}

pub fn show(thing: &str, options: Options) -> Done {
    let store = Store::read();
    let none = || t("There's no app, tool or package named %s", &[&thing]);
    let item = store.find(thing).ok_or_else(none)?;
    let details = store.details(&item.key).unwrap_or_default();
    if options.json {
        println!("{}", json!({"item": item, "details": details}));
        return Ok(ExitCode::SUCCESS);
    }
    put(&format!("{} ({})", item.name, item.key));
    let lines = [&item.detail, &item.facts(&details), &details.homepage];
    for line in lines.into_iter().filter(|line| !line.is_empty()) {
        put(line);
    }
    if !details.about.is_empty() {
        println!();
        details.about.split('\n').for_each(put);
    }
    println!();
    planned(&item).iter().for_each(|line| put(line));
    Ok(ExitCode::SUCCESS)
}
