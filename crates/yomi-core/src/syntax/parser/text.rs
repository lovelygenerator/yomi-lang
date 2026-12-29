//! Parsing text lines: stable IDs, quotes joined across lines, statements split on one line and bodies with `${expr}`.

use super::*;

/// Checks the notation of a stable ID (lowercase letters, digits and `_`, up to 32 characters).
pub(super) fn check_stable_id(id: &str, pos: Pos) -> PResult<()> {
    let ok = !id.is_empty()
        && id.chars().count() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ok {
        Ok(())
    } else {
        err(
            DiagCode::InvalidStableId,
            vec![("id", DiagArg::Str(id.to_string()))],
            pos,
        )
    }
}

/// Whether it consists only of stable ID characters (the length limit is checked by `check_stable_id`).
pub(super) fn is_stable_id_shape(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Reads `#id` after whitespace, if present (the stable ID of a command or option).
pub(crate) fn read_stable_id(ep: &mut ExprParser<'_>) -> PResult<Option<StableId>> {
    ep.skip_ws()?;
    if ep.peek() != Some('#') {
        return Ok(None);
    }
    let p = ep.here();
    ep.bump();
    let start = ep.pos;
    while let Some(c) = ep.peek() {
        if c.is_ascii_alphanumeric() || c == '_' {
            ep.bump();
        } else {
            break;
        }
    }
    let id = &ep.line.text[start..ep.pos];
    check_stable_id(id, p)?;
    Ok(Some(StableId {
        id: id.to_string(),
        pos: p,
    }))
}

/// The maximum number of physical lines (excluding the first) that a quote line or option text can have as one quote.
pub(super) const MAX_QUOTE_LINES: usize = 256;

/// A quote joined from physical lines.
pub(crate) struct Joined {
    /// The joined string (the whole first line and the continuation lines; the last physical line includes what follows
    /// `」`).
    pub(crate) text: String,
    pub(crate) segs: Vec<Seg>,
    /// Right after the matching `」` (bytes).
    pub(crate) end: usize,
    /// The number of continuation physical lines read.
    pub(crate) consumed: usize,
}

/// Searches from `from` (the position of `「` or `"`) in `line` to the matching `」` or `"`, joining following physical
/// lines (`following`; the number of the first line is `first_no`) if needed. Counts the nesting of `「」` (`"` does not
/// nest) and does not count the character after `\`. `None` if not found.
pub(super) fn join_quote(
    line: &Line<'_>,
    from: usize,
    following: &[&str],
    first_no: u32,
) -> Option<Joined> {
    let mut text = line.text.to_string();
    let mut segs = line.segments();
    let mut pos = from;
    let mut depth = 0u32;
    let mut escaped = false;
    let mut consumed = 0;
    let straight = text[from..].starts_with('"');
    let mut interp = 0u32;
    let mut in_str = false;
    loop {
        while pos < text.len() {
            let c = text[pos..].chars().next().expect("範囲の中");
            pos += c.len_utf8();
            if escaped {
                escaped = false;
                continue;
            }
            // Inside `${…}` of a `"…"` quote: strings and braces of the expression do not close the quote
            if interp > 0 {
                match c {
                    '\\' if in_str => escaped = true,
                    '"' => in_str = !in_str,
                    '{' if !in_str => interp += 1,
                    '}' if !in_str => interp -= 1,
                    _ => {}
                }
                continue;
            }
            match c {
                '\\' => escaped = true,
                '$' if straight && text[pos..].starts_with('{') => {
                    pos += 1;
                    interp = 1;
                }
                '"' if straight && pos > from + 1 => {
                    return Some(Joined {
                        text,
                        segs,
                        end: pos,
                        consumed,
                    });
                }
                '「' if !straight => depth += 1,
                '」' if !straight => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(Joined {
                            text,
                            segs,
                            end: pos,
                            consumed,
                        });
                    }
                }
                _ => {}
            }
        }
        if line.single || consumed >= following.len() || consumed >= MAX_QUOTE_LINES {
            return None;
        }
        // Join after removing the newline and the leading half-width spaces and tabs of continuation lines
        let raw = following[consumed];
        let stripped = raw.trim_start_matches([' ', '\t']);
        segs.push(Seg {
            start: text.len(),
            line: first_no + consumed as u32,
            col_base: (raw.len() - stripped.len()) as u32,
        });
        text.push_str(stripped);
        consumed += 1;
    }
}

/// Splits the contents of a one-line block into statements (byte ranges of each part with surrounding whitespace
/// removed; empty parts are dropped). A statement ends at `;` outside brackets and strings, or, as in Rust, at the `}`
/// that closes a statement opening a block (`{ if x > 0 { return 1 } 0 }`) when what follows is not `else` or a
/// continuation of an expression.
pub(crate) fn split_statements(s: &str) -> Vec<(usize, usize)> {
    split_parts(s, starts_block_statement)
}

/// Splits the contents of a one-line `trait` or `impl` body into items, as [`split_statements`] does: an item ends at `;`,
/// or at the `}` that closes the body of a `fn` (`{ fn a() -> int { 1 } fn b() -> int { 2 } }`).
pub(crate) fn split_items(s: &str) -> Vec<(usize, usize)> {
    split_parts(s, starts_fn_item)
}

/// Whether an item starting `s` is a `fn` (after `pub` and `const`), whose body ends it.
pub(crate) fn starts_fn_item(s: &str) -> bool {
    let mut t = s.trim_start_matches([' ', '\t']);
    loop {
        let w = crate::syntax::expr::first_word(t);
        match w {
            "pub" => {
                t = t[w.len()..].trim_start_matches([' ', '\t']);
                if let Some(rest) = t.strip_prefix('(') {
                    t = rest
                        .split_once(')')
                        .map_or("", |(_, r)| r)
                        .trim_start_matches([' ', '\t']);
                }
            }
            "const" | "private" => t = t[w.len()..].trim_start_matches([' ', '\t']),
            "fn" => return true,
            _ => return false,
        }
    }
}

fn split_parts(s: &str, opens_block: fn(&str) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut start = 0;
    let mut block_stmt = opens_block(s);
    let mut push = |a: usize, b: usize| {
        let part = &s[a..b];
        let t = part.trim_start_matches([' ', '\t']);
        let lead = part.len() - t.len();
        let t = t.trim_end_matches([' ', '\t']);
        if !t.is_empty() {
            out.push((a + lead, a + lead + t.len()));
        }
    };
    for (i, c) in s.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' | '{' | '[' => depth += 1,
            '}' if depth == 1 && block_stmt && ends_block_statement(&s[i + 1..]) => {
                depth = 0;
                push(start, i + 1);
                start = i + 1;
                block_stmt = opens_block(&s[start..]);
            }
            ')' | '}' | ']' => depth -= 1,
            ';' if depth == 0 => {
                push(start, i);
                start = i + 1;
                block_stmt = opens_block(&s[start..]);
            }
            _ => {}
        }
    }
    push(start, s.len());
    out
}

/// Whether a statement starting `s` opens a block (`if`, `match`, `loop`, a labeled loop and so on).
pub(crate) fn starts_block_statement(s: &str) -> bool {
    let t = s.trim_start_matches([' ', '\t']);
    let t = match t.strip_prefix('\'') {
        Some(rest) => {
            let end = rest.find(':').unwrap_or(0);
            rest[end..]
                .strip_prefix(':')
                .unwrap_or("")
                .trim_start_matches([' ', '\t'])
        }
        None => t,
    };
    let word = crate::syntax::expr::first_word(t);
    word != "else" && crate::syntax::keywords::is_block_statement(word)
}

/// Whether the text after the `}` of a block statement starts another statement (not `else`, `;`, the end, or a
/// continuation such as `.`, `?` or a binary operator).
fn ends_block_statement(rest: &str) -> bool {
    let t = rest.trim_start_matches([' ', '\t']);
    let Some(c) = t.chars().next() else {
        return false;
    };
    if crate::syntax::expr::first_word(t) == "else" {
        return false;
    }
    !matches!(
        c,
        ';' | '.'
            | '?'
            | '='
            | '+'
            | '/'
            | '%'
            | '<'
            | '>'
            | '|'
            | '^'
            | ','
            | ')'
            | ']'
            | '{'
            | '}'
    )
}

/// The byte position of the `;` that ends an item line (`use std::flow;`, `const N: int = 3;`, `fn f(self) -> int;` in a
/// trait), as Rust writes it; the item is read without it. `None` if the line does not end with `;`.
pub(crate) fn item_semi(text: &str) -> Option<usize> {
    let code = strip_comment(text).trim_end_matches([' ', '\t']);
    code.ends_with(';').then(|| code.len() - 1)
}

/// Splits the arms of a `match` written on one line at the `,` outside brackets and strings, as [`split_statements`] does.
pub(crate) fn split_arms(s: &str) -> Vec<(usize, usize)> {
    split_top_level(s, ',')
}

fn split_top_level(s: &str, sep: char) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut start = 0;
    let mut push = |a: usize, b: usize| {
        let part = &s[a..b];
        let t = part.trim_start_matches([' ', '\t']);
        let lead = part.len() - t.len();
        let t = t.trim_end_matches([' ', '\t']);
        if !t.is_empty() {
            out.push((a + lead, a + lead + t.len()));
        }
    };
    for (i, c) in s.char_indices() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            c if c == sep && depth == 0 => {
                push(start, i);
                start = i + 1;
            }
            _ => {}
        }
    }
    push(start, s.len());
    out
}

/// Splits off the stable ID at the end of the line (whitespace + `#id`). Returns the body.
pub(super) fn split_stable_id<'t>(
    t: &'t str,
    line: &Line<'_>,
    off: usize,
) -> PResult<(&'t str, Option<StableId>)> {
    let trimmed = t.trim_end_matches([' ', '\t']);
    if let Some(idx) = trimmed.rfind('#')
        && idx > 0
    {
        let before = trimmed.as_bytes()[idx - 1];
        let after = &trimmed[idx + 1..];
        let shape_ok = is_stable_id_shape(after);
        if (before == b' ' || before == b'\t') && shape_ok {
            let pos = line.pos(off + idx);
            check_stable_id(after, pos)?;
            let body = trimmed[..idx].trim_end_matches([' ', '\t']);
            return Ok((
                body,
                Some(StableId {
                    id: after.to_string(),
                    pos,
                }),
            ));
        }
    }
    Ok((trimmed, None))
}

/// Splits a body into runs of characters and `${expr}` (unescaping). `start..end` is the byte range within the line.
pub(super) fn parse_body(line: &Line<'_>, start: usize, end: usize) -> PResult<Vec<StrPart>> {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut written = String::new();
    let mut loc = TextLoc::default();
    let mut count = 0u32;
    let mut pos = start;
    while pos < end {
        let c = line.text[pos..].chars().next().expect("範囲の中");
        let here = pos;
        pos += c.len_utf8();
        match c {
            '\\' => {
                let n = line.text[pos..end].chars().next();
                match n {
                    Some(n @ ('「' | '」' | '"' | '$' | '\\' | '=' | '#')) => {
                        text.push(n);
                        written.push('\\');
                        written.push(n);
                        loc.push(count, line.pos(here), 2);
                        count += 1;
                        pos += n.len_utf8();
                    }
                    Some(n) => {
                        return err(
                            DiagCode::InvalidEscape,
                            vec![("found", DiagArg::Str(format!("\\{n}")))],
                            line.pos(here),
                        );
                    }
                    None => {
                        return err(
                            DiagCode::InvalidEscape,
                            vec![("found", DiagArg::Str("\\".to_string()))],
                            line.pos(here),
                        );
                    }
                }
            }
            '$' if line.text[pos..end].starts_with('{') => {
                if !text.is_empty() {
                    parts.push(StrPart::Text(
                        core::mem::take(&mut text),
                        core::mem::take(&mut written),
                        core::mem::take(&mut loc),
                    ));
                    count = 0;
                }
                let mut ep = ExprParser::new(line, pos + 1);
                let e = ep.parse_expr()?;
                ep.expect_char('}')?;
                pos = ep.pos;
                parts.push(StrPart::Interp(e, InterpLoc(line.pos(here), line.pos(pos))));
            }
            c => {
                text.push(c);
                written.push(c);
                loc.push(count, line.pos(here), 0);
                count += 1;
            }
        }
    }
    if !text.is_empty() || parts.is_empty() {
        parts.push(StrPart::Text(text, written, loc));
    }
    Ok(parts)
}
