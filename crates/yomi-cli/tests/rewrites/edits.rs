//! Edits of a core language file: other layouts of the same code, and the mistakes that `yomi fix` corrects.

use super::rng::Rng;
use super::tokens::{Kind, Token, tokens};

/// A change of the text: the bytes `at` become `new`.
type Change = (std::ops::Range<usize>, String);

fn change(s: &str, (at, new): Change) -> String {
    format!("{}{new}{}", &s[..at.start], &s[at.end..])
}

/// One of the `found` changes.
fn one(rng: &mut Rng, s: &str, mut found: Vec<Change>) -> Option<String> {
    if found.is_empty() {
        return None;
    }
    let i = rng.below(found.len());
    Some(change(s, found.swap_remove(i)))
}

/// Up to `n` of the `found` changes.
fn some(rng: &mut Rng, s: &str, mut found: Vec<Change>, n: usize) -> Option<String> {
    let mut out = s.to_string();
    for _ in 0..n {
        if found.is_empty() {
            break;
        }
        let i = rng.below(found.len());
        let (at, new) = found.swap_remove(i);
        found.retain(|(other, _)| other.end < at.start || at.end < other.start);
        let moved = new.len() as isize - at.len() as isize;
        for (other, _) in &mut found {
            if other.start > at.start {
                *other =
                    (other.start as isize + moved) as usize..(other.end as isize + moved) as usize;
            }
        }
        out = change(&out, (at, new));
    }
    (out != s).then_some(out)
}

/// The number of open `(` and `[` before each token, and whether the innermost open bracket is one of them.
fn in_parens(s: &str, ts: &[Token]) -> Vec<bool> {
    let mut open = Vec::new();
    ts.iter()
        .map(|t| {
            let inside = matches!(open.last(), Some('(' | '['));
            match s[t.at.clone()].chars().next() {
                Some(c @ ('(' | '[' | '{')) if t.kind == Kind::Symbol => open.push(c),
                Some(')' | ']' | '}') if t.kind == Kind::Symbol => drop(open.pop()),
                _ => {}
            }
            inside
        })
        .collect()
}

/// The spaces between two tokens of one line (and the indentation) written with another number of spaces or tabs.
pub fn spaces(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let mut found = Vec::new();
    for w in ts.windows(2) {
        let gap = w[0].at.end..w[1].at.start;
        if w[1].kind == Kind::Comment || w[0].kind == Kind::Comment {
            continue;
        }
        let from = match s[gap.clone()].rfind('\n') {
            Some(n) => gap.start + n + 1,
            None if gap.is_empty() => continue,
            None => gap.start,
        };
        let new = ["  ", "    ", "\t", " "][rng.below(4)];
        found.push((from..gap.end, new.to_string()));
    }
    some(rng, s, found, 6)
}

/// Line breaks put after `(`, `[`, `,` and operators, and before `)`, `]` and `.`, in parentheses.
pub fn breaks(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let inside = in_parens(s, &ts);
    let mut found = Vec::new();
    for i in 1..ts.len() {
        let gap = ts[i - 1].at.end..ts[i].at.start;
        if !inside[i] || s[gap.clone()].contains('\n') || ts[i].kind == Kind::Comment {
            continue;
        }
        let (a, b) = (&s[ts[i - 1].at.clone()], &s[ts[i].at.clone()]);
        let glued =
            gap.is_empty() && !["(", "[", ","].contains(&a) && ![")", "]", "."].contains(&b);
        if !glued {
            found.push((gap, "\n        ".to_string()));
        }
    }
    let n = 1 + rng.below(4);
    some(rng, s, found, n)
}

/// Blocks written over lines put on one line.
pub fn joins(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let mut found = Vec::new();
    for w in ts.windows(2) {
        let gap = w[0].at.end..w[1].at.start;
        if !s[gap.clone()].contains('\n') || w[0].kind == Kind::Comment {
            continue;
        }
        let (a, b) = (&s[w[0].at.clone()], &s[w[1].at.clone()]);
        let new = if ["{", "(", "[", ","].contains(&a) || ["}", ")", "]"].contains(&b) {
            " "
        } else {
            "; "
        };
        found.push((gap, new.to_string()));
    }
    // A run of neighbours, so that whole blocks end up on a line
    if found.is_empty() {
        return None;
    }
    let from = rng.below(found.len());
    let mut out = s.to_string();
    for c in found.into_iter().skip(from).take(1 + rng.below(4)).rev() {
        out = change(&out, c);
    }
    Some(out)
}

/// Comments at the end of lines, on lines of their own and between tokens.
pub fn comments(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let mut out = s.to_string();
    for k in 0..1 + rng.below(3) {
        let ts = if k == 0 { ts.clone() } else { tokens(&out)? };
        let mut found: Vec<Change> = Vec::new();
        for w in ts.windows(2) {
            let gap = w[0].at.end..w[1].at.start;
            if !out[gap.clone()].contains('\n') || w[0].kind == Kind::Comment {
                continue;
            }
            found.push((gap.start..gap.start, format!(" // c{k}")));
            found.push((gap.start..gap.start, format!("\n// l{k}")));
        }
        out = one(rng, &out, found)?;
    }
    Some(out)
}

/// A block comment between two tokens.
pub fn block_comment(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let found = ts
        .windows(2)
        .filter(|w| w[0].kind != Kind::Comment && !s[w[0].at.end..w[1].at.start].is_empty())
        .map(|w| (w[0].at.end..w[0].at.end, " /* b */".to_string()))
        .collect();
    one(rng, s, found)
}

/// Trailing `,` and `;` where they may be written.
pub fn trailing(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let mut found = Vec::new();
    for w in ts.windows(2) {
        let (a, b) = (&s[w[0].at.clone()], &s[w[1].at.clone()]);
        if w[0].kind == Kind::Comment {
            continue;
        }
        let gap = w[0].at.end..w[0].at.end;
        if [")", "]", "}"].contains(&b) && !["(", "[", "{", ","].contains(&a) {
            found.push((gap.clone(), ",".to_string()));
        }
        if s[w[0].at.end..w[1].at.start].contains('\n') && !["{", "(", "[", ",", ";"].contains(&a) {
            found.push((gap, ";".to_string()));
        }
    }
    one(rng, s, found)
}

/// The edits that change only how the code is laid out, by name.
pub const LAYOUTS: &[(&str, Edit)] = &[
    ("spaces", spaces),
    ("breaks", breaks),
    ("joins", joins),
    ("comments", comments),
    ("block comment", block_comment),
    ("trailing", trailing),
];

pub type Edit = fn(&mut Rng, &str) -> Option<String>;

/// Whether the words at `ts[i..]` are `want` (each a token).
fn seq(s: &str, ts: &[Token], i: usize, want: &[&str]) -> bool {
    want.iter()
        .enumerate()
        .all(|(k, w)| ts.get(i + k).is_some_and(|t| &s[t.at.clone()] == *w))
}

/// The changes that write `new` in the place of the tokens `old` (`mut` with the space after it).
fn words(s: &str, ts: &[Token], old: &[&str], new: &str) -> Vec<Change> {
    (0..ts.len())
        .filter(|&i| seq(s, ts, i, old))
        .map(|i| {
            let mut end = ts[i + old.len() - 1].at.end;
            if new.is_empty() {
                end += s[end..].len() - s[end..].trim_start_matches(' ').len();
            }
            (ts[i].at.start..end, new.to_string())
        })
        .collect()
}

macro_rules! mistake {
    ($name:ident, $([$($old:literal),+] => $new:literal),+) => {
        fn $name(rng: &mut Rng, s: &str) -> Option<String> {
            let ts = tokens(s)?;
            let mut found = Vec::new();
            $(found.extend(words(s, &ts, &[$($old),+], $new));)+
            one(rng, s, found)
        }
    };
}

mistake!(no_mut, ["mut"] => "");
mistake!(foreign_words, ["&", "&"] => "and", ["|", "|"] => "or", ["else", "if"] => "elif", ["let", "mut"] => "var", ["let"] => "var", ["join"] => "await", ["recv"] => "await");
mistake!(foreign_types, ["int"] => "Int", ["int"] => "i64", ["float"] => "Double", ["bool"] => "Bool", ["str"] => "String",
    ["list", "<"] => "List<", ["map", "<"] => "Map<", ["Option", "<", "int", ">"] => "Int?", ["Option", "<", "int", ">"] => "Optional[int]",
    ["list", "<", "int", ">"] => "list[int]", ["list", "<", "int", ">"] => "[i32]");
mistake!(drop_at, ["@"] => "");
mistake!(old_sort, ["sorted"] => "sort", ["reversed"] => "reverse", ["sorted_by"] => "sort_by", ["sorted_by_key"] => "sort_by_key");
mistake!(no_pub, ["pub"] => "");

fn no_at(rng: &mut Rng, s: &str) -> Option<String> {
    // In an embedded script DSL block, the line without `@` is text
    let embedded = s.lines().any(|l| l.trim_start().starts_with("script {"));
    (!embedded).then(|| drop_at(rng, s)).flatten()
}

fn extra_mut(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let found = (1..ts.len())
        .filter(|&i| {
            ts[i].kind == Kind::Word
                && ["let", "for", "(", ",", "|"].contains(&&s[ts[i - 1].at.clone()])
                && &s[ts[i].at.clone()] != "mut"
        })
        .map(|i| (ts[i].at.start..ts[i].at.start, "mut ".to_string()))
        .collect();
    one(rng, s, found)
}

/// `Rank::Common` written `Common`.
fn bare_variant(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let upper = |t: &Token| s[t.at.clone()].starts_with(|c: char| c.is_uppercase());
    let found = (0..ts.len().saturating_sub(3))
        .filter(|&i| upper(&ts[i]) && seq(s, &ts, i + 1, &[":", ":"]) && upper(&ts[i + 3]))
        .map(|i| (ts[i].at.start..ts[i + 3].at.start, String::new()))
        .collect();
    one(rng, s, found)
}

/// A `use` line removed.
fn no_use(rng: &mut Rng, s: &str) -> Option<String> {
    let mut at = 0;
    let mut found = Vec::new();
    for l in s.split_inclusive('\n') {
        if l.starts_with("use ") {
            found.push((at..at + l.len(), String::new()));
        }
        at += l.len();
    }
    one(rng, s, found)
}

/// The module's own name written before a name.
fn own_path(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let mut names = Vec::new();
    for w in ts.windows(2) {
        let kw = &s[w[0].at.clone()];
        if ["fn", "label", "var", "const", "struct", "enum"].contains(&kw)
            && w[1].kind == Kind::Word
        {
            names.push(&s[w[1].at.clone()]);
        }
    }
    let found = (1..ts.len())
        .filter(|&i| {
            names.contains(&&s[ts[i].at.clone()])
                && ![
                    "fn", "label", "var", "const", "struct", "enum", ":", ".", "impl",
                ]
                .contains(&&s[ts[i - 1].at.clone()])
        })
        .map(|i| (ts[i].at.start..ts[i].at.start, "main::".to_string()))
        .collect();
    one(rng, s, found)
}

/// `"${n}"` written `"{n}"`.
fn no_dollar(rng: &mut Rng, s: &str) -> Option<String> {
    let mut found = Vec::new();
    for t in tokens(s)?.iter().filter(|t| t.kind == Kind::Str) {
        for (i, _) in s[t.at.clone()].match_indices("${") {
            found.push((t.at.start + i..t.at.start + i + 1, String::new()));
        }
    }
    one(rng, s, found)
}

/// A word before a declaration that cannot go there.
fn extra_vis(rng: &mut Rng, s: &str) -> Option<String> {
    let ts = tokens(s)?;
    let mut found = Vec::new();
    for i in 0..ts.len() {
        let before = i.checked_sub(1).map_or("", |j| &s[ts[j].at.clone()]);
        let w = &s[ts[i].at.clone()];
        if before != "pub"
            && before != "const"
            && before != "infix"
            && [
                "fn", "struct", "enum", "const", "impl", "use", "save", "label", "trait",
            ]
            .contains(&w)
        {
            for vis in [
                "pub ",
                "private ",
                "pub(crate) ",
                "pub(super) ",
                "pub(self) ",
            ] {
                found.push((ts[i].at.start..ts[i].at.start, vis.to_string()));
            }
        }
    }
    one(rng, s, found)
}

/// An arm of a `match` removed.
fn no_arm(rng: &mut Rng, s: &str) -> Option<String> {
    let mut at = 0;
    let mut found = Vec::new();
    for l in s.split_inclusive('\n') {
        let code = l.trim_end().trim_end_matches(',');
        if l.contains(" => ") && !code.ends_with('{') {
            found.push((at..at + l.len(), String::new()));
        }
        at += l.len();
    }
    let ts = tokens(s)?;
    for i in 1..ts.len() {
        if seq(s, &ts, i, &["_", "=", ">"])
            && s[ts[i - 1].at.clone()] == *","
            && ts.get(i + 4).is_some_and(|t| &s[t.at.clone()] == "}")
        {
            found.push((ts[i - 1].at.start..ts[i + 3].at.end, String::new()));
        }
    }
    one(rng, s, found)
}

fn rust_use(_: &mut Rng, s: &str) -> Option<String> {
    Some(format!("use std::collections::HashMap;\n{s}"))
}

/// A mistake that `yomi fix` corrects.
pub struct Mistake {
    pub name: &'static str,
    pub edit: Edit,
    /// Whether the fix gives the same script back when it can. Without a `$` or an arm, a script can also compile with
    /// another meaning.
    pub undone: bool,
}

const fn mistake(name: &'static str, edit: Edit, undone: bool) -> Mistake {
    Mistake { name, edit, undone }
}

pub const MISTAKES: &[Mistake] = &[
    mistake("no mut", no_mut, true),
    mistake("foreign words", foreign_words, true),
    mistake("foreign types", foreign_types, true),
    mistake("no @", no_at, true),
    mistake("old sort", old_sort, true),
    mistake("no pub", no_pub, true),
    mistake("extra mut", extra_mut, true),
    mistake("bare variant", bare_variant, true),
    mistake("no use", no_use, true),
    mistake("own path", own_path, true),
    mistake("no dollar", no_dollar, false),
    mistake("extra visibility", extra_vis, true),
    mistake("no arm", no_arm, false),
    mistake("rust use", rust_use, true),
];
