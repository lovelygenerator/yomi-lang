//! The script DSL (`spec/dsl/script/`): quote lines, plain lines and the `「text」` of options, read into the core syntax
//! tree as calls of the stop commands bound to their sugar.

use super::*;

/// The script DSL (`name.script.yomi`).
pub(super) struct Script;

impl Dsl for Script {
    fn name(&self) -> &'static str {
        "script"
    }

    /// Reads a quote line (④⑤), or else a plain line (⑥).
    fn line(&self, p: &mut Parser<'_>, line: &Line<'_>, off: usize) -> PResult<Stmt> {
        let t = &line.text[off..];
        let pos = line.pos(off);
        if let Some(q) = p.script_quote(line, off)? {
            return Ok(q);
        }
        let (body_text, id) = split_stable_id(t, line, off)?;
        // A `\` at the start of a line followed by a character that is not an escape: a mark that forces a plain line (the `\`
        // is not kept in the body).
        let mut start = off;
        if let Some(rest) = body_text.strip_prefix('\\')
            && let Some(n) = rest.chars().next()
            && !matches!(n, '「' | '」' | '"' | '$' | '\\' | '=' | '#')
        {
            start += 1;
        }
        let parts = parse_body(line, start, off + body_text.len())?;
        // The line starts with `name「` or `name "` and the name is not an identity: a plain line (warn if there is an identity
        // with a close spelling)
        let typo = {
            let word = first_word(t);
            (!word.is_empty()
                && quote_open(&t[word.len()..]).is_some()
                && !p.is_identity(&crate::base::ident::nfc(word)))
            .then(|| (crate::base::ident::normalize_name(word), pos))
        };
        Ok(Stmt::Sugar(Box::new(SugarLine {
            dsl: self.name(),
            kind: SugarLineKind::Plain {
                raw: body_text.to_string(),
                typo,
            },
            parts,
            id,
            id_at: line.pos(off + body_text.len()),
            pos,
        })))
    }

    fn option_text(
        &self,
        p: &mut Parser<'_>,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<(Joined, Vec<StrPart>)> {
        let following = &p.lines[p.i.min(p.lines.len())..];
        let Some(joined) = join_quote(line, off, following, p.i as u32 + 1) else {
            return err(DiagCode::UnterminatedQuote, vec![], line.pos(off));
        };
        let jl = Line::joined(&joined.text, line.no, joined.segs.clone());
        let parts = if line.text[off..].starts_with('"') {
            parse_body(&jl, off + 1, joined.end - 1)?
        } else {
            parse_body(&jl, off, joined.end)?
        };
        Ok((joined, parts))
    }

    /// A plain line is its body, and a quote line is as written; a stable ID is put after one space.
    fn canonical(&self, line: &SugarLine, written: &str) -> String {
        match (&line.kind, &line.id) {
            // `raw` is the text before the ID, and may end with something that looks like the same ID
            (SugarLineKind::Plain { raw, .. }, Some(id)) => {
                format!("{} #{}", raw.trim_end_matches([' ', '\t']), id.id)
            }
            (SugarLineKind::Plain { raw, .. }, None) => with_stable_id(raw, &None),
            (SugarLineKind::Quote { .. }, id) => with_stable_id(written, id),
        }
    }
}

/// `text` without trailing whitespace, with the stable ID after one space (an ID already written at the end is not
/// repeated).
#[cfg_attr(
    not(feature = "fmt"),
    allow(dead_code, reason = "used only by the formatter")
)]
pub(crate) fn with_stable_id(text: &str, id: &Option<StableId>) -> String {
    match id {
        Some(id) => {
            let t = text.trim_end_matches([' ', '\t']);
            let t = t.strip_suffix(&format!("#{}", id.id)).unwrap_or(t);
            format!("{} #{}", t.trim_end_matches([' ', '\t']), id.id)
        }
        None => text.trim_end_matches([' ', '\t']).to_string(),
    }
}

impl Parser<'_> {
    /// Reads as a quote line (`identity「…」`, `「…」`). `None` if it is not a quote line (a plain line).
    /// For a quote line, also reads the following physical lines (multi-line quote lines).
    pub(super) fn script_quote(&mut self, line: &Line<'_>, off: usize) -> PResult<Option<Stmt>> {
        let t = &line.text[off..];
        let pos = line.pos(off);
        let (identity, quote_at) = if t.starts_with(['「', '"']) {
            (None, off)
        } else {
            let word = first_word(t);
            if word.is_empty() {
                return Ok(None);
            }
            let after = &t[word.len()..];
            if let Some(gap) = quote_open(after)
                && self.is_identity(&crate::base::ident::nfc(word))
            {
                let ident = IdentRef {
                    module: None,
                    name: crate::base::ident::normalize_name(word),
                    pos,
                };
                (Some(ident), off + word.len() + gap)
            } else if let Some((sep, r)) = after
                .strip_prefix("::")
                .map(|r| ("::", r))
                .or_else(|| after.strip_prefix('.').map(|r| (".", r)))
                && r.chars().next().is_some_and(is_ident_start)
            {
                let member = first_word(r);
                if let Some(gap) = quote_open(&r[member.len()..])
                    && self.is_qualified_identity(
                        &crate::base::ident::nfc(word),
                        &crate::base::ident::nfc(member),
                    )
                {
                    if sep == "." {
                        return crate::syntax::expr::legacy_dot(&format!("{word}.{member}"), pos);
                    }
                    let ident = IdentRef {
                        module: Some((crate::base::ident::normalize_name(word), pos)),
                        name: crate::base::ident::normalize_name(member),
                        pos: line.pos(off + word.len() + sep.len()),
                    };
                    (
                        Some(ident),
                        off + word.len() + sep.len() + member.len() + gap,
                    )
                } else {
                    return Ok(None);
                }
            } else {
                return Ok(None);
            }
        };
        let quote_pos = line.pos(quote_at);
        let following = &self.lines[self.i.min(self.lines.len())..];
        let Some(joined) = join_quote(line, quote_at, following, self.i as u32 + 1) else {
            return match identity {
                Some(_) => err(DiagCode::UnterminatedQuote, vec![], quote_pos),
                None => Ok(None),
            };
        };
        let jl = Line::joined(&joined.text, line.no, joined.segs.clone());
        // After `」`: only whitespace, a stable ID and a comment can be written
        let rest = &joined.text[joined.end..];
        let trimmed = rest.trim_start_matches([' ', '\t']);
        let tail_at = joined.end + (rest.len() - trimmed.len());
        let id_text = strip_tail_comment(trimmed).trim_end_matches([' ', '\t']);
        let id = if id_text.is_empty() {
            None
        } else if let Some(name) = id_text.strip_prefix('#')
            && is_stable_id_shape(name)
        {
            let id_pos = jl.pos(tail_at);
            if let Err(e) = check_stable_id(name, id_pos) {
                self.i += joined.consumed;
                return Err(e);
            }
            Some(StableId {
                id: name.to_string(),
                pos: id_pos,
            })
        } else {
            // Characters follow: an error with an identity, a plain line without one
            if identity.is_none() {
                return Ok(None);
            }
            self.i += joined.consumed;
            return err(DiagCode::TextAfterQuote, vec![], jl.pos(tail_at));
        };
        self.i += joined.consumed;
        // `"` only delimits the body; `「」` are part of it
        let parts = if joined.text[quote_at..].starts_with('"') {
            parse_body(&jl, quote_at + 1, joined.end - 1)?
        } else {
            parse_body(&jl, quote_at, joined.end)?
        };
        Ok(Some(Stmt::Sugar(Box::new(SugarLine {
            dsl: Script.name(),
            kind: SugarLineKind::Quote { identity },
            parts,
            id,
            id_at: jl.pos(joined.end),
            pos,
        }))))
    }
}

/// The part after `」` (after the leading whitespace) without the comment that ends it: a comment starts at the beginning or
/// after the stable ID (`#id // …`).
fn strip_tail_comment(t: &str) -> &str {
    let id_end = t.strip_prefix('#').map_or(0, |r| {
        1 + r
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(r.len())
    });
    let after = t[id_end..].trim_start_matches([' ', '\t']);
    if after.starts_with("//") {
        &t[..t.len() - after.len()]
    } else {
        t
    }
}

/// Whether `s` ends with a closing quote, before a stable ID and the `,` of an arm.
pub(super) fn after_quote(s: &str) -> bool {
    let s = s.trim_end_matches([' ', '\t', ',']);
    let quote = match s.rsplit_once('#') {
        Some((quote, id)) if id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => quote,
        _ => s,
    };
    quote.trim_end_matches([' ', '\t']).ends_with(['」', '"'])
}

/// Splits the last physical line of a quote line at the comment after the quote: `close` is the byte position right after
/// `」` (or the closing `"`). The text before the comment, and the comment.
#[cfg_attr(
    not(feature = "fmt"),
    allow(dead_code, reason = "used only by the formatter")
)]
pub(crate) fn split_quote_comment(line: &str, close: usize) -> (&str, Option<&str>) {
    let tail = &line[close..];
    let trimmed = tail.trim_start_matches([' ', '\t']);
    let kept = strip_tail_comment(trimmed);
    if kept.len() == trimmed.len() {
        return (line, None);
    }
    let cut = close + (tail.len() - trimmed.len()) + kept.len();
    (
        line[..cut].trim_end_matches([' ', '\t']),
        Some(line[cut..].trim_end()),
    )
}

/// Where the quote starts after an identity's name: `「` right after it, or `"` after any half-width spaces and tabs (the
/// number of bytes before the quote). `None` if no quote follows.
pub(crate) fn quote_open(after: &str) -> Option<usize> {
    if after.starts_with('「') {
        return Some(0);
    }
    let rest = after.trim_start_matches([' ', '\t']);
    rest.starts_with('"').then(|| after.len() - rest.len())
}

/// Whether an option of a script file written from `"` is one `"…"` and nothing else up to `once`, `if`, `#id` or `=>`: such
/// an option is a body (like `「…」`), and any other is an expression. The `"…"` of an option is on one line.
pub(crate) fn straight_option_text(t: &str) -> bool {
    let Some(end) = straight_close(t) else {
        return false;
    };
    let rest = &t[end..];
    let after = rest.trim_start_matches([' ', '\t']);
    if after.starts_with("=>") {
        return true;
    }
    rest.len() > after.len()
        && (after.starts_with('#') || matches!(first_word(after), "once" | "if"))
}

/// Right after the `"` that closes the `"` at the start of `t` on the same line (skipping `\` escapes and strings inside
/// `${…}`).
fn straight_close(t: &str) -> Option<usize> {
    let mut chars = t.char_indices().skip(1);
    let mut interp = 0u32;
    let mut in_str = false;
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            _ if interp > 0 => match c {
                '"' => in_str = !in_str,
                '{' if !in_str => interp += 1,
                '}' if !in_str => interp -= 1,
                _ => {}
            },
            '$' if t[i + 1..].starts_with('{') => {
                chars.next();
                interp = 1;
            }
            '"' => return Some(i + 1),
            _ => {}
        }
    }
    None
}
