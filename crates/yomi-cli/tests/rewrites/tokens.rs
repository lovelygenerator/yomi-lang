//! The tokens of a core language file, so that the edits change the layout and the words without touching strings and
//! comments.

use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Word,
    Number,
    Str,
    Char,
    Comment,
    Symbol,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Kind,
    pub at: Range<usize>,
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The end of the string literal whose opening `"` is at `at` (with the code in its `${…}`), if it is closed.
fn string_end(s: &str, at: usize) -> Option<usize> {
    let mut i = at + 1;
    while i < s.len() {
        let rest = &s[i..];
        if rest.starts_with('"') {
            return Some(i + 1);
        }
        if let Some(escaped) = rest.strip_prefix('\\') {
            i += 1 + escaped.chars().next()?.len_utf8();
        } else if rest.starts_with("${") {
            i = braces_end(s, i + 2)?;
        } else {
            i += rest.chars().next()?.len_utf8();
        }
    }
    None
}

/// After the `}` that closes the brace opened before `at`.
fn braces_end(s: &str, at: usize) -> Option<usize> {
    let (mut i, mut depth) = (at, 1);
    while i < s.len() {
        let t = next(s, i)?;
        match &s[t.at.clone()] {
            "{" => depth += 1,
            "}" => depth -= 1,
            _ => {}
        }
        i = t.at.end;
        if depth == 0 {
            return Some(i);
        }
    }
    None
}

fn comment_end(s: &str, at: usize) -> Option<usize> {
    let (mut i, mut depth) = (at, 0);
    loop {
        if s[i..].starts_with("/*") {
            (i, depth) = (i + 2, depth + 1);
        } else if s[i..].starts_with("*/") {
            (i, depth) = (i + 2, depth - 1);
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += s[i..].chars().next()?.len_utf8();
        }
    }
}

/// The token at or after `at`. `None` at the end, or where a string or a comment is not closed.
fn next(s: &str, at: usize) -> Option<Token> {
    let at = at + s[at..].find(|c: char| !c.is_whitespace())?;
    let rest = &s[at..];
    let run = |from: usize| {
        rest[from..]
            .find(|c| !word(c))
            .map_or(rest.len(), |n| from + n)
    };
    let token = |kind, len: usize| {
        Some(Token {
            kind,
            at: at..at + len,
        })
    };
    if rest.starts_with("//") {
        return token(Kind::Comment, rest.find('\n').unwrap_or(rest.len()));
    }
    if rest.starts_with("/*") {
        return token(Kind::Comment, comment_end(s, at)? - at);
    }
    let c = rest.chars().next()?;
    if c == '"' {
        return token(Kind::Str, string_end(s, at)? - at);
    }
    if c == 'r' {
        let hashes = rest[1..].chars().take_while(|c| *c == '#').count();
        let open = 1 + hashes;
        if rest[open..].starts_with('"') {
            let close = format!("\"{}", "#".repeat(hashes));
            return token(
                Kind::Str,
                open + 1 + rest[open + 1..].find(&close)? + close.len(),
            );
        }
        if hashes == 1 {
            return token(Kind::Word, run(2));
        }
    }
    if c == '\'' {
        let mut cs = rest[1..].char_indices();
        let (_, first) = cs.next()?;
        if first == '\\' {
            cs.next();
            return token(Kind::Char, 2 + cs.find(|(_, c)| *c == '\'')?.0);
        }
        return match cs.next() {
            Some((n, '\'')) => token(Kind::Char, n + 2),
            _ => token(Kind::Word, run(1)),
        };
    }
    if word(c) {
        let kind = if c.is_ascii_digit() {
            Kind::Number
        } else {
            Kind::Word
        };
        return token(kind, run(0));
    }
    token(Kind::Symbol, c.len_utf8())
}

/// The tokens of `s`; `None` when a string or a comment is not closed.
pub fn tokens(s: &str) -> Option<Vec<Token>> {
    let mut out: Vec<Token> = Vec::new();
    let mut i = 0;
    while !s[i..].trim_start().is_empty() {
        let t = next(s, i)?;
        i = t.at.end;
        out.push(t);
    }
    Some(out)
}

/// The comments of `s`, in order, each with its spaces as one.
pub fn comments(s: &str) -> Option<Vec<String>> {
    let found = tokens(s)?.into_iter().filter(|t| t.kind == Kind::Comment);
    Some(
        found
            .map(|t| s[t.at].split_whitespace().collect::<Vec<_>>().join(" "))
            .collect(),
    )
}

/// A line without the comment at its end.
pub fn code(line: &str) -> &str {
    let comment = tokens(line).and_then(|ts| ts.into_iter().find(|t| t.kind == Kind::Comment));
    line[..comment.map_or(line.len(), |t| t.at.start)].trim_end()
}
