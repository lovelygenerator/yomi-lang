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
            && !matches!(n, '「' | '」' | '$' | '\\' | '=' | '#')
        {
            start += 1;
        }
        let parts = parse_body(line, start, off + body_text.len())?;
        // The line starts with `name「` and the name is not an identity: a plain line (warn if there is an identity with a close
        // spelling)
        let typo = {
            let word = first_word(t);
            (!word.is_empty()
                && t[word.len()..].starts_with('「')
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
        let parts = parse_body(&jl, off, joined.end)?;
        Ok((joined, parts))
    }

    /// A plain line is its body, and a quote line is as written; a stable ID is put after one space.
    fn canonical(&self, line: &SugarLine, written: &str) -> String {
        let text = match &line.kind {
            SugarLineKind::Plain { raw, .. } => raw.as_str(),
            SugarLineKind::Quote { .. } => written,
        };
        with_stable_id(text, &line.id)
    }
}

/// `text` without trailing whitespace, with the stable ID after one space (an ID already written at the end is not
/// repeated).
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
        let (identity, quote_at) = if t.starts_with('「') {
            (None, off)
        } else {
            let word = first_word(t);
            if word.is_empty() {
                return Ok(None);
            }
            let after = &t[word.len()..];
            if after.starts_with('「') && self.is_identity(&crate::base::ident::nfc(word)) {
                let ident = IdentRef {
                    module: None,
                    name: crate::base::ident::normalize_name(word),
                    pos,
                };
                (Some(ident), off + word.len())
            } else if let Some((sep, r)) = after
                .strip_prefix("::")
                .map(|r| ("::", r))
                .or_else(|| after.strip_prefix('.').map(|r| (".", r)))
                && r.chars().next().is_some_and(is_ident_start)
            {
                let member = first_word(r);
                if r[member.len()..].starts_with('「')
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
                    (Some(ident), off + word.len() + sep.len() + member.len())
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
        // After `」`: only whitespace and a stable ID can be written
        let rest = &joined.text[joined.end..];
        let trimmed = rest.trim_start_matches([' ', '\t']);
        let tail_at = joined.end + (rest.len() - trimmed.len());
        let id_text = trimmed.trim_end_matches([' ', '\t']);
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
        let parts = parse_body(&jl, quote_at, joined.end)?;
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
