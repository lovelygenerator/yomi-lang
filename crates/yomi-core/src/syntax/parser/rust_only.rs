//! Forms that only Rust has. They are reported as `rust_only_syntax`, whose text shows the way to write them in Yomi.

use crate::base::ident::{is_ident_continue, is_ident_start};
use crate::prelude::*;

/// A form only Rust has at the start of `t` (a line without its indent): its kind (`what`) and what was written
/// (`name`). `item` is whether `t` is at the top of a file, where `mod` and `extern` are also looked for.
pub(crate) fn at_line_start(t: &str, item: bool) -> Option<(&'static str, String)> {
    let mut t = t.trim_start_matches([' ', '\t']);
    if item && let Some(after) = t.strip_prefix("pub") {
        let after = match after.strip_prefix('(') {
            Some(scope) => scope.split_once(')').map_or("", |(_, r)| r),
            None => after,
        };
        let trimmed = after.trim_start_matches([' ', '\t']);
        if trimmed.len() < after.len() {
            t = trimmed;
        }
    }
    if let Some(inner) = t.strip_prefix("#[").or_else(|| t.strip_prefix("#![")) {
        return Some(("attribute", format!("#[{}]", ident_prefix(inner))));
    }
    let word = ident_prefix(t);
    let rest = &t[word.len()..];
    if let Some(name) = macro_name(word, rest) {
        return Some((macro_kind(&name), name));
    }
    let next = rest.trim_start_matches([' ', '\t']);
    let spaced = next.len() < rest.len();
    let then_ident = spaced && next.starts_with(is_ident_start);
    let what = match word {
        "unsafe"
            if next.starts_with(['{', super::BLOCK_MARK])
                || (spaced && next_word_in(next, &["fn", "impl", "trait"])) =>
        {
            "unsafe"
        }
        "static" if then_ident => "static",
        "mod" if item && then_ident => "mod",
        "extern" if item && spaced && (next_word_in(next, &["crate"]) || next.starts_with('"')) => {
            return Some(("extern_crate", "extern crate".to_string()));
        }
        _ => return None,
    };
    Some((what, word.to_string()))
}

/// The macro written as `word` followed by `rest` (`println!(…)`, `vec![…]`), as `println!`.
pub(crate) fn macro_name(word: &str, rest: &str) -> Option<String> {
    let after = rest.strip_prefix('!')?.trim_start_matches([' ', '\t']);
    (!word.is_empty() && after.starts_with(['(', '[', '{', super::BLOCK_MARK]))
        .then(|| format!("{word}!"))
}

/// The `what` of a macro: `assert` for those that Yomi has as built-in functions of the same name.
pub(crate) fn macro_kind(name: &str) -> &'static str {
    match name {
        "assert!" | "assert_eq!" | "assert_ne!" => "assert",
        _ => "macro",
    }
}

/// The lifetime at the start of `t` (`'a`), when `t` starts with one and not a `char` literal.
pub(crate) fn lifetime(t: &str) -> Option<String> {
    let after = t.strip_prefix('\'')?;
    let name = ident_prefix(after);
    (!name.is_empty() && !after[name.len()..].starts_with('\'')).then(|| format!("'{name}"))
}

fn next_word_in(t: &str, words: &[&str]) -> bool {
    let w = ident_prefix(t);
    words.contains(&w)
}

fn ident_prefix(t: &str) -> &str {
    if !t.starts_with(is_ident_start) {
        return "";
    }
    let end = t.find(|c: char| !is_ident_continue(c)).unwrap_or(t.len());
    &t[..end]
}
