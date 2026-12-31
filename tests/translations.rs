//! Every text of the interface must have a French translation.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// `(singular, plural)`; the plural is empty for simple texts.
type Key = (String, String);

/// Reads a string literal starting at `text`, and returns it with what follows.
fn literal(text: &str) -> Option<(String, &str)> {
    let body = text.trim_start().strip_prefix('"')?;
    let mut escaped = false;
    for (index, c) in body.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some((body[..index].to_owned(), &body[index + 1..])),
            _ => {}
        }
    }
    None
}

fn interface_files() -> Vec<PathBuf> {
    let files = fs::read_dir("ui").unwrap().map(|item| item.unwrap().path());
    files.filter(|path| path.extension().is_some_and(|e| e == "slint")).collect()
}

fn source_texts() -> Vec<Key> {
    let mut keys = Vec::new();
    for path in interface_files() {
        let text = fs::read_to_string(path).unwrap();
        for call in text.split("@tr(").skip(1) {
            let (singular, rest) = literal(call).expect("@tr must start with a literal");
            assert!(!rest.trim_start().starts_with("=>"), "contexts are not supported here");
            let plural = rest.trim_start().strip_prefix('|').and_then(literal);
            keys.push((singular, plural.map(|(text, _)| text).unwrap_or_default()));
        }
    }
    keys
}

fn parse_po(text: &str) -> BTreeMap<Key, Vec<String>> {
    let mut entries = BTreeMap::new();
    for block in text.split("\n\n") {
        let mut key = Key::default();
        let mut forms = Vec::new();
        for line in block.lines().filter(|l| !l.starts_with('#')) {
            let Some((keyword, value)) = line.split_once(' ') else { continue };
            let Some((value, _)) = literal(value) else { continue };
            match keyword {
                "msgid" => key.0 = value,
                "msgid_plural" => key.1 = value,
                _ if keyword.starts_with("msgstr") => forms.push(value),
                _ => {}
            }
        }
        if !key.0.is_empty() {
            assert!(entries.insert(key.clone(), forms).is_none(), "duplicate entry: {key:?}");
        }
    }
    entries
}

/// Placeholders such as `{}`, `{0}` or `{n}`.
fn placeholders(text: &str) -> Vec<&str> {
    let mut found: Vec<_> =
        text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|(name, _)| name).collect();
    found.sort_unstable();
    found
}

fn problems(po: &str) -> Vec<String> {
    let entries = parse_po(po);
    let sources = source_texts();
    let mut problems = Vec::new();
    for key in &sources {
        let expected = if key.1.is_empty() { 1 } else { 2 };
        match entries.get(key) {
            None => problems.push(format!("missing: {key:?}")),
            Some(forms) if forms.len() != expected || forms.iter().any(String::is_empty) => {
                problems.push(format!("incomplete: {key:?}"));
            }
            Some(forms) => {
                if forms.iter().any(|form| placeholders(form) != placeholders(&key.0)) {
                    problems.push(format!("different placeholders: {key:?}"));
                }
            }
        }
    }
    problems
        .extend(entries.keys().filter(|k| !sources.contains(k)).map(|k| format!("unused: {k:?}")));
    problems
}

fn french() -> String {
    fs::read_to_string("translations/fr/LC_MESSAGES/ptitbrun-backup.po").unwrap().replace('\r', "")
}

#[test]
fn french_is_complete() {
    assert!(source_texts().len() > 80);
    assert_eq!(problems(&french()), Vec::<String>::new());
}

#[test]
fn removing_any_entry_is_detected() {
    let po = french();
    let blocks: Vec<&str> = po.split("\n\n").collect();
    for removed in 1..blocks.len() {
        if !blocks[removed].contains("msgid") {
            continue;
        }
        let mut rest = blocks.clone();
        rest.remove(removed);
        assert!(!problems(&rest.join("\n\n")).is_empty(), "not detected: {}", blocks[removed]);
    }
}

/// Texts written directly in the interface would escape translation.
#[test]
fn no_untranslated_literal() {
    for path in interface_files() {
        for line in fs::read_to_string(&path).unwrap().lines() {
            let line = line.trim();
            let is_text = ["text:", "title:", "action:", "detail:", "accessible-label:"]
                .iter()
                .any(|property| line.starts_with(property));
            let has_literal = line.replace("@tr(\"", "").contains(": \"");
            assert!(
                !(is_text && has_literal) || line.ends_with(": \"PtitBrunBackup\";"),
                "{path:?}: {line}"
            );
        }
    }
}
