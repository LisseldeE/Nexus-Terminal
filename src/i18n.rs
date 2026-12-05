use std::collections::HashMap;
use std::sync::OnceLock;

static MESSAGES: OnceLock<HashMap<String, String>> = OnceLock::new();

fn messages() -> &'static HashMap<String, String> {
    MESSAGES.get_or_init(|| {
        let raw = if detect_language() == "zh" {
            include_str!("../locales/zh.json")
        } else {
            include_str!("../locales/en.json")
        };
        serde_json::from_str(raw).unwrap_or_default()
    })
}

pub fn detect_language() -> &'static str {
    match sys_locale::get_locale() {
        Some(locale) if locale.to_lowercase().starts_with("zh") => "zh",
        _ => "en",
    }
}

pub fn msg(key: &str) -> &'static str {
    messages().get(key).map(String::as_str).unwrap_or("")
}

/// Replace Python-style placeholders: `{}` for positional values and
/// `{name}` / `{name:.1f}` for named values. Values are expected to be
/// pre-formatted strings, so format specs are ignored.
pub fn fmt(key: &str, args: &[(&str, &str)]) -> String {
    let template = msg(key);
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::with_capacity(template.len());
    let mut positional = 0usize;
    let mut i = 0usize;

    while i < chars.len() {
        if chars[i] == '{' {
            if let Some(rel) = chars[i + 1..].iter().position(|&c| c == '}') {
                let end = i + 1 + rel;
                let inner: String = chars[i + 1..end].iter().collect();
                let name = inner.split(':').next().unwrap_or("");
                let value = if name.is_empty() {
                    let value = args.get(positional).map(|(_, v)| *v).unwrap_or("");
                    positional += 1;
                    value
                } else {
                    args.iter()
                        .find(|(k, _)| *k == name)
                        .map(|(_, v)| *v)
                        .unwrap_or("")
                };
                out.push_str(value);
                i = end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    out
}

pub fn fmt1(key: &str, value: &str) -> String {
    fmt(key, &[("", value)])
}
