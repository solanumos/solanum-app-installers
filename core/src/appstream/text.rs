use std::sync::OnceLock;

use quick_xml::escape;
use regex::Regex;

const LONGEST: usize = 1500;
const ENDS: [(&str, &str); 7] = [
    ("</p>", "\n\n"),
    ("<li>", "• "),
    ("</li>", "\n"),
    ("<br/>", "\n"),
    ("<br>", "\n"),
    ("</ul>", "\n"),
    ("</ol>", "\n"),
];

struct Marks {
    translated: Regex,
    tag: Regex,
    gaps: Regex,
}

fn marks() -> Option<&'static Marks> {
    static MARKS: OnceLock<Option<Marks>> = OnceLock::new();
    MARKS
        .get_or_init(|| {
            Some(Marks {
                translated: Regex::new("(?s)<(p|li)\\s[^>]*xml:lang=[^>]*>.*?</(p|li)>").ok()?,
                tag: Regex::new("<[^>]*>").ok()?,
                gaps: Regex::new("\n{3,}").ok()?,
            })
        })
        .as_ref()
}

pub(super) fn unescaped(text: &str) -> String {
    match escape::unescape(text) {
        Ok(text) => text.into_owned(),
        Err(_) => text.to_string(),
    }
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((at, _)) => format!("{}…", text[..at].trim()),
        None => text.to_string(),
    }
}

pub fn plain(markup: &str) -> String {
    let Some(marks) = marks() else {
        return String::new();
    };
    let markup = markup.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = marks.translated.replace_all(&markup, "").into_owned();
    for (mark, end) in ENDS {
        text = text.replace(mark, end);
    }
    let text = unescaped(&marks.tag.replace_all(&text, ""));
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let text = lines.join("\n");
    cut(marks.gaps.replace_all(&text, "\n\n").trim())
}
