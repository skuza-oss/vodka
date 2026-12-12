//! Display-only overlay localization. Never translate serialized setting values.
use std::{borrow::Cow, collections::HashMap, sync::OnceLock};

const ZH_CN: &str = include_str!("locales/zh-CN.tsv");

pub fn chinese_locale(locale: &str) -> bool {
    matches!(locale.to_ascii_lowercase().replace('_', "-").as_str(),
        "zh" | "zh-cn" | "zh-hans" | "zh-hans-cn")
}

pub fn chinese() -> bool {
    static LANGUAGE: OnceLock<bool> = OnceLock::new();
    *LANGUAGE.get_or_init(|| {
        let locale = std::env::var("LARP_OVERLAY_LANGUAGE")
            .or_else(|_| std::env::var("LARP_GAME_LANGUAGE"))
            .unwrap_or_default();
        chinese_locale(&locale)
    })
}

/// ASCII occupies one grid cell, CJK and its punctuation occupy two.
pub fn columns(text: &str) -> usize {
    text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

/// Keep the end of a path/status within the panel, without splitting UTF-8.
pub fn clip_tail(input: &str, width: usize) -> Cow<'_, str> {
    if columns(input) <= width { return Cow::Borrowed(input); }
    if width < 3 { return Cow::Owned(".".repeat(width)); }
    let mut used = 3;
    let mut tail = Vec::new();
    for c in input.chars().rev() {
        let cells = if c.is_ascii() { 1 } else { 2 };
        if used + cells > width { break; }
        used += cells;
        tail.push(c);
    }
    tail.reverse();
    Cow::Owned(format!("...{}", tail.into_iter().collect::<String>()))
}

#[derive(Debug)]
struct Pattern {
    parts: Vec<&'static str>,
    fields: Vec<String>,
}

impl Pattern {
    fn parse(text: &'static str) -> Option<Self> {
        let mut parts = Vec::new();
        let mut fields = Vec::new();
        let mut rest = text;
        let mut implicit = 0;
        while let Some(open) = rest.find('{') {
            parts.push(&rest[..open]);
            rest = &rest[open + 1..];
            let close = rest.find('}')?;
            let field = rest[..close].split(':').next()?;
            if field.is_empty() {
                fields.push(implicit.to_string());
                implicit += 1;
            } else {
                fields.push(field.to_owned());
            }
            rest = &rest[close + 1..];
        }
        parts.push(rest);
        Some(Self { parts, fields })
    }

    fn capture<'a>(&self, input: &'a str) -> Option<HashMap<&str, &'a str>> {
        let mut rest = input.strip_prefix(self.parts[0])?;
        let mut values = HashMap::new();
        for (i, field) in self.fields.iter().enumerate() {
            let delimiter = self.parts[i + 1];
            let (value, next) = if i + 1 == self.fields.len() {
                (rest.strip_suffix(delimiter)?, "")
            } else {
                if delimiter.is_empty() { return None; }
                let end = rest.find(delimiter)?;
                (&rest[..end], &rest[end + delimiter.len()..])
            };
            if let Some(previous) = values.insert(field.as_str(), value)
                && previous != value { return None; }
            rest = next;
        }
        rest.is_empty().then_some(values)
    }
}

struct Catalog {
    exact: HashMap<&'static str, &'static str>,
    patterns: Vec<(Pattern, Pattern)>,
}

fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let mut exact = HashMap::new();
        let mut patterns = Vec::new();
        for line in ZH_CN.lines().filter(|s| !s.starts_with('#') && !s.is_empty()) {
            let (en, zh) = line.split_once('\t').expect("translation TSV needs two columns");
            if en.contains('{') {
                patterns.push((Pattern::parse(en).expect("English pattern"), Pattern::parse(zh).expect("Chinese pattern")));
            } else {
                exact.insert(en, zh);
            }
        }
        // Prefer specific sentences over short generic status patterns.
        patterns.sort_by_key(|(en, _)| std::cmp::Reverse(en.parts.iter().map(|s| s.len()).sum::<usize>()));
        Catalog { exact, patterns }
    })
}

fn translate(input: &str, depth: usize) -> Cow<'_, str> {
    if depth > 4 || input.is_empty() { return Cow::Borrowed(input); }
    let c = catalog();
    if let Some(text) = c.exact.get(input) { return Cow::Borrowed(*text); }
    for (en, zh) in &c.patterns {
        if let Some(values) = en.capture(input) {
            let mut result = zh.parts[0].to_owned();
            for (i, field) in zh.fields.iter().enumerate() {
                let Some(value) = values.get(field.as_str()) else { return Cow::Borrowed(input); };
                result.push_str(&translate(value, depth + 1));
                result.push_str(zh.parts[i + 1]);
            }
            return Cow::Owned(result);
        }
    }
    for (left, right) in [("[", "]"), ("< ", " >")] {
        if let Some(inner) = input.strip_prefix(left).and_then(|s| s.strip_suffix(right)) {
            let text = translate(inner, depth + 1);
            if text != inner { return Cow::Owned(format!("{left}{text}{right}")); }
        }
    }
    if input.contains(", ") && input.split(", ").all(|s| s.len() < 16) {
        return Cow::Owned(input.split(", ").map(|s| translate(s, depth + 1)).collect::<Vec<_>>().join("、"));
    }
    Cow::Borrowed(input)
}

pub fn text(input: &str) -> Cow<'_, str> {
    if chinese() { translate(input, 0) } else { Cow::Borrowed(input) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn locales_are_explicit_and_english_remains_the_default() {
        for s in ["zh-CN", "zh_Hans", "zh", "ZH-hans-CN"] { assert!(chinese_locale(s)); }
        for s in ["", "auto", "en", "zh-TW", "ja"] { assert!(!chinese_locale(s)); }
    }
    #[test]
    fn formatted_values_keep_numbers_and_translate_nested_choices() {
        assert_eq!(translate("default (quality)", 0), "默认（质量）");
        assert_eq!(translate("< off >", 0), "< 关闭 >");
        assert_eq!(translate("[Picture]", 0), "[画面]");
        assert_eq!(translate("2 now, 127 queued", 0), "2 编译 / 127 排队");
        assert_eq!(translate("Mouse1, Mouse2", 0), "鼠标左键、鼠标右键");
        assert_eq!(translate("LARP_FRAME_RATE=60", 0), "LARP_FRAME_RATE=60");
        assert_eq!(columns("默认（DLSS）"), 12);
        assert_eq!(clip_tail("设置路径中文abc", 9), "...文abc");
        assert_eq!(clip_tail("short", 9), "short");
        assert_eq!(clip_tail("long", 2), "..");
    }
    #[test]
    fn catalog_is_complete_and_placeholder_names_agree() {
        let mut seen = std::collections::HashSet::new();
        for line in ZH_CN.lines().filter(|s| !s.starts_with('#') && !s.is_empty()) {
            let (en, zh) = line.split_once('\t').unwrap();
            assert!(seen.insert(en), "duplicate: {en}");
            assert!(!zh.is_empty(), "empty: {en}");
            let mut left = Pattern::parse(en).unwrap().fields;
            let mut right = Pattern::parse(zh).unwrap().fields;
            left.sort(); right.sort();
            assert_eq!(left, right, "placeholder mismatch: {en}");
        }
        assert!(seen.len() > 400);
    }
}
