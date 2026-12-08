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

/// Searches from `from` (the position of `「`) in `line` to the matching `」`, joining following physical lines
/// (`following`; the number of the first line is `first_no`) if needed. Counts nesting and does not count the character
/// after `\`. `None` if not found.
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
    loop {
        while pos < text.len() {
            let c = text[pos..].chars().next().expect("範囲の中");
            pos += c.len_utf8();
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '\\' => escaped = true,
                '「' => depth += 1,
                '」' => {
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

/// Splits the contents of a one-line block by `;` outside brackets and strings (byte ranges of each part with surrounding
/// whitespace removed; empty parts are dropped).
pub(crate) fn split_statements(s: &str) -> Vec<(usize, usize)> {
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
            ';' if depth == 0 => {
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
                    Some(n @ ('「' | '」' | '$' | '\\' | '=' | '#')) => {
                        text.push(n);
                        written.push('\\');
                        written.push(n);
                        loc.push(count, line.pos(here), true);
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
                        std::mem::take(&mut text),
                        std::mem::take(&mut written),
                        std::mem::take(&mut loc),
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
                loc.push(count, line.pos(here), false);
                count += 1;
            }
        }
    }
    if !text.is_empty() || parts.is_empty() {
        parts.push(StrPart::Text(text, written, loc));
    }
    Ok(parts)
}
