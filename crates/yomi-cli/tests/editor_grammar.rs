//! Checks that the grammar of the editor extension (`editors/vscode`) and the highlighting of the playground
//! (`playground/src/yomi-mode.ts`) match the table of reserved words and the built-in names.
//!
//! If their files are missing (such as a public repository that did not export them), it finishes without checking
//! anything.

use std::path::PathBuf;

use yomi_core::{BUILTIN_TYPE_NAMES, BUILTIN_VALUE_NAMES, KEYWORDS, KeywordKind};

fn read(rel: &str) -> Option<String> {
    read_at(&["editors", "vscode", rel])
}

fn read_at(parts: &[&str]) -> Option<String> {
    let mut path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", ".."].iter().collect();
    path.extend(parts);
    std::fs::read_to_string(path).ok()
}

/// The reserved words that are not type words, and the type words with the built-in type names, both sorted.
fn want_keywords_and_types() -> (Vec<String>, Vec<String>) {
    let mut want_keywords: Vec<String> = KEYWORDS
        .iter()
        .filter(|k| k.kind != KeywordKind::Type)
        .map(|k| k.word.to_string())
        .collect();
    // The type words are the reserved type words (`Self`) and the built-in type names
    let mut want_types: Vec<String> = KEYWORDS
        .iter()
        .filter(|k| k.kind == KeywordKind::Type)
        .map(|k| k.word)
        .chain(BUILTIN_TYPE_NAMES.iter().copied())
        .map(str::to_string)
        .collect();
    want_keywords.sort();
    want_types.sort();
    (want_keywords, want_types)
}

fn sorted_values() -> Vec<String> {
    let mut values: Vec<String> = BUILTIN_VALUE_NAMES.iter().map(|w| w.to_string()).collect();
    values.sort();
    values
}

/// The words in word alternations (`\b(a|b|…)\b`) among the `match`es of `repository` names in the grammar.
fn words_of(grammar: &serde_json::Value, rule: &str) -> Vec<String> {
    let m = grammar["repository"][rule]["match"]
        .as_str()
        .expect("match がある");
    let inner = m
        .strip_prefix("\\b(")
        .and_then(|s| s.strip_suffix(")\\b"))
        .expect("単語の選択の形");
    inner.split('|').map(str::to_string).collect()
}

#[test]
fn grammar_keywords_and_type_names_match_keyword_table() {
    let Some(text) = read("syntaxes/yomi.tmLanguage.json") else {
        return;
    };
    let grammar: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let mut keywords = words_of(&grammar, "keyword");
    let mut types = words_of(&grammar, "type");
    keywords.sort();
    types.sort();
    let (want_keywords, want_types) = want_keywords_and_types();
    assert_eq!(keywords, want_keywords);
    assert_eq!(types, want_types);
    let mut values = words_of(&grammar, "builtin-value");
    values.sort();
    assert_eq!(values, sorted_values());
}

/// The words of `const <name> = new Set("a b …".split(" "))` or `new Set(["a", "b", …])` in the playground's mode.
fn set_of(source: &str, name: &str) -> Vec<String> {
    let start = source
        .find(&format!("const {name} = new Set("))
        .unwrap_or_else(|| panic!("{name} がない"));
    let rest = &source[start..];
    let body = &rest[..rest.find(");").expect("閉じの ); がある")];
    let mut words: Vec<String> = if let Some(list) = body.split_once('[') {
        list.1
            .split(']')
            .next()
            .unwrap_or_default()
            .split(',')
            .map(|w| w.trim().trim_matches('"').to_string())
            .filter(|w| !w.is_empty())
            .collect()
    } else {
        let text = body.split('"').nth(1).expect("文字列がある");
        text.split(' ').map(str::to_string).collect()
    };
    words.sort();
    words
}

#[test]
fn contract_grammar_keywords_match_the_contract_keywords() {
    let Some(text) = read("syntaxes/yomi-contract.tmLanguage.json") else {
        return;
    };
    let grammar: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let mut keywords = words_of(&grammar, "keyword");
    keywords.sort();
    let mut want: Vec<String> = yomi_contract::editor::KEYWORDS
        .iter()
        .map(|w| w.to_string())
        .collect();
    want.sort();
    assert_eq!(keywords, want);
}

#[test]
fn playground_mode_matches_keyword_table() {
    let Some(source) = read_at(&["playground", "src", "yomi-mode.ts"]) else {
        return;
    };
    let (want_keywords, want_types) = want_keywords_and_types();
    assert_eq!(set_of(&source, "keywords"), want_keywords);
    assert_eq!(set_of(&source, "types"), want_types);
    assert_eq!(set_of(&source, "values"), sorted_values());
}

#[test]
fn extension_config_files_are_valid_json() {
    for rel in [
        "package.json",
        "language-configuration.json",
        "syntaxes/yomi-contract.tmLanguage.json",
    ] {
        if let Some(text) = read(rel) {
            serde_json::from_str::<serde_json::Value>(&text)
                .unwrap_or_else(|e| panic!("{rel}: {e}"));
        }
    }
}
