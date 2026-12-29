//! The attribute lines `#[deprecated]`, `#[non_exhaustive]`, `#[test]`, `#[history(local)]`, `#[explore(skip)]`, the contract
//! attributes `#[requires]`, `#[ensures]` and `#![invariant]` (`spec/language/03-items/README.md`). Other attributes stay `rust_only_syntax` (`rust_only.rs`).

use super::decl::{const_fn_prefix, private_prefix, pub_vis};
use super::*;
use crate::syntax::ast::{AttrTarget, CondAttr, Deprecation, Expr, ItemAttrs};

/// An attribute read from its line, waiting for the declaration that follows.
#[derive(Debug, Clone)]
pub(crate) struct PendingAttr {
    pub name: &'static str,
    pub deprecated: Option<Deprecation>,
    /// The condition of `#[requires]` and `#[ensures]`.
    pub cond: Option<CondAttr>,
    /// The seed of `#[test(seed = …)]`.
    pub seed: Option<u64>,
    pub pos: Pos,
}

/// The attribute this line starts with, when it is one that Yomi reads (`t` is the line without its indent).
pub(crate) fn attr_name(t: &str) -> Option<&'static str> {
    let inner = t.strip_prefix("#[")?.trim_start_matches([' ', '\t']);
    let end = inner
        .find(|c: char| !crate::base::ident::is_ident_continue(c))
        .unwrap_or(inner.len());
    match &inner[..end] {
        "deprecated" => Some("deprecated"),
        "non_exhaustive" => Some("non_exhaustive"),
        "requires" => Some("requires"),
        "ensures" => Some("ensures"),
        "test" => Some("test"),
        "history" => Some("history"),
        "explore" => Some("explore"),
        _ => None,
    }
}

/// The word that must be in the parentheses of the attribute (`#[history(local)]`, `#[explore(skip)]`).
fn only_arg(name: &str) -> Option<&'static str> {
    match name {
        "history" => Some("local"),
        "explore" => Some("skip"),
        _ => None,
    }
}

/// Reads an attribute line (`t` without its indent; `pos` is where it starts). The error is `invalid_attribute`.
pub(crate) fn parse_attr(t: &str, pos: Pos) -> PResult<PendingAttr> {
    let name = attr_name(t).expect("呼ぶ側が確かめた");
    let invalid = || PErr {
        code: DiagCode::InvalidAttribute,
        args: vec![("name", DiagArg::Str(name.to_string()))],
        pos,
    };
    let body = t.trim_end_matches([' ', '\t']);
    let body = match body.find("//") {
        Some(i) if !in_string(&body[..i]) => body[..i].trim_end_matches([' ', '\t']),
        _ => body,
    };
    let inner = body
        .strip_prefix("#[")
        .and_then(|b| b.strip_suffix(']'))
        .ok_or_else(invalid)?
        .trim_matches([' ', '\t']);
    let rest = inner[name.len()..].trim_start_matches([' ', '\t']);
    if let Some(word) = only_arg(name) {
        let arg = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')'));
        if arg.map(|a| a.trim_matches([' ', '\t'])) != Some(word) {
            return Err(invalid());
        }
        return Ok(PendingAttr {
            name,
            deprecated: None,
            cond: None,
            seed: None,
            pos,
        });
    }
    if matches!(name, "non_exhaustive" | "test") {
        let seed = match rest {
            "" => None,
            _ if name == "test" => Some(seed_arg(rest).ok_or_else(invalid)?),
            _ => return Err(invalid()),
        };
        return Ok(PendingAttr {
            name,
            deprecated: None,
            cond: None,
            seed,
            pos,
        });
    }
    let mut d = Deprecation {
        since: None,
        note: None,
    };
    if let Some(value) = rest.strip_prefix('=') {
        let (s, after) = string_lit(value.trim_start_matches([' ', '\t'])).ok_or_else(invalid)?;
        if !after.trim().is_empty() {
            return Err(invalid());
        }
        d.note = Some(s);
    } else if let Some(args) = rest.strip_prefix('(') {
        let mut args = args.strip_suffix(')').ok_or_else(invalid)?.trim();
        while !args.is_empty() {
            let key_end = args
                .find(|c: char| !crate::base::ident::is_ident_continue(c))
                .unwrap_or(args.len());
            let key = &args[..key_end];
            let after = args[key_end..].trim_start_matches([' ', '\t']);
            let after = after.strip_prefix('=').ok_or_else(invalid)?;
            let (s, after) =
                string_lit(after.trim_start_matches([' ', '\t'])).ok_or_else(invalid)?;
            let slot = match key {
                "since" => &mut d.since,
                "note" => &mut d.note,
                _ => return Err(invalid()),
            };
            if slot.replace(s).is_some() {
                return Err(invalid());
            }
            let after = after.trim_start_matches([' ', '\t']);
            args = match after.strip_prefix(',') {
                Some(more) => more.trim_start_matches([' ', '\t']),
                None if after.is_empty() => after,
                None => return Err(invalid()),
            };
        }
    } else if !rest.is_empty() {
        return Err(invalid());
    }
    Ok(PendingAttr {
        name,
        deprecated: Some(d),
        cond: None,
        seed: None,
        pos,
    })
}

/// The seed in `(seed = 7)`, a whole number of 0 or more (`_` can separate its digits).
fn seed_arg(t: &str) -> Option<u64> {
    let blank = [' ', '\t'];
    let inner = t.strip_prefix('(')?.strip_suffix(')')?;
    let value = inner
        .trim_start_matches(blank)
        .strip_prefix("seed")?
        .trim_start_matches(blank)
        .strip_prefix('=')?
        .trim_matches(blank);
    if !value.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    value.replace('_', "").parse().ok()
}

/// Reads the condition of a contract attribute on the line `raw` (`#[requires(…)]`, `#[ensures(…)]` or
/// `#![invariant(…)]`; `off` is its indent). The error is `invalid_attribute`, or the error of the expression.
pub(crate) fn parse_cond(raw: &str, no: u32, off: usize, name: &'static str) -> PResult<CondAttr> {
    let pos = Line::new(raw, no).pos(off);
    let invalid = || PErr {
        code: DiagCode::InvalidAttribute,
        args: vec![("name", DiagArg::Str(name.to_string()))],
        pos,
    };
    let t = &raw[off..];
    let body = match t.find("//") {
        Some(i) if !in_string(&t[..i]) => &t[..i],
        _ => t,
    }
    .trim_end_matches([' ', '\t']);
    let head = if t.starts_with("#![") { 3 } else { 2 };
    let after = t[head..].trim_start_matches([' ', '\t']);
    let rest = after[name.len()..].trim_start_matches([' ', '\t']);
    if !rest.starts_with('(') {
        return Err(invalid());
    }
    let open = off + t.len() - after.len() + (after.len() - rest.len());
    let inner = body
        .strip_suffix(']')
        .map(|b| b.trim_end_matches([' ', '\t']))
        .and_then(|b| b.strip_suffix(')'))
        .ok_or_else(invalid)?;
    let close = off + inner.len();
    if close <= open {
        return Err(invalid());
    }
    let line = Line::new(&raw[..close], no);
    let mut ep = ExprParser::new(&line, open + 1);
    let expr = ep.parse_expr()?;
    ep.expect_end()?;
    if name == "ensures"
        && !matches!(&expr, Expr::Lambda(l) if l.params.len() == 1
            && l.params[0].ty.is_none()
            && l.params[0].pat.is_none()
            && l.params[0].mutable.is_none()
            && l.ret.is_none())
    {
        return Err(invalid());
    }
    let mut text = raw[open + 1..close].trim_matches([' ', '\t']);
    // `#[ensures(|r| cond)]` shows the condition without the lambda's head
    if name == "ensures"
        && let Some(rest) = text.strip_prefix('|')
        && let Some(i) = rest.find('|')
    {
        text = rest[i + 1..].trim_start_matches([' ', '\t']);
    }
    Ok(CondAttr {
        expr,
        text: text.to_string(),
        pos,
    })
}

/// The text of an attribute in the standard form (`yomi fmt`).
#[cfg(feature = "fmt")]
pub(crate) fn attr_text(a: &PendingAttr) -> String {
    if let Some(word) = only_arg(a.name) {
        return format!("#[{}({word})]", a.name);
    }
    match &a.deprecated {
        None => match a.seed {
            Some(seed) => format!("#[{}(seed = {seed})]", a.name),
            None => format!("#[{}]", a.name),
        },
        Some(Deprecation {
            since: None,
            note: None,
        }) => "#[deprecated]".to_string(),
        Some(Deprecation {
            since: None,
            note: Some(n),
        }) => format!("#[deprecated = {}]", quote(n)),
        Some(Deprecation { since, note }) => {
            let mut parts = Vec::new();
            if let Some(s) = since {
                parts.push(format!("since = {}", quote(s)));
            }
            if let Some(n) = note {
                parts.push(format!("note = {}", quote(n)));
            }
            format!("#[deprecated({})]", parts.join(", "))
        }
    }
}

#[cfg(feature = "fmt")]
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A string literal at the start of `t` (`"…"` with `\"`, `\\`, `\n` and `\t`): its value and the rest after it.
fn string_lit(t: &str) -> Option<(String, &str)> {
    let mut chars = t.strip_prefix('"')?.char_indices();
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &t[1 + i + 1..])),
            '\\' => match chars.next()?.1 {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                _ => return None,
            },
            _ => out.push(c),
        }
    }
    None
}

/// Whether the end of `t` is inside a string literal (a `//` there is not a comment).
fn in_string(t: &str) -> bool {
    let mut inside = false;
    let mut escaped = false;
    for c in t.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if inside => escaped = true,
            '"' => inside = !inside,
            _ => {}
        }
    }
    inside
}

/// What a declaration line declares, for its attributes: the keyword (`fn`, `struct`, `save`…) and the name.
pub(crate) fn member_decl(t: &str) -> Option<(&str, String)> {
    let mut t = t;
    if let Some(n) = private_prefix(t) {
        t = t[n..].trim_start_matches([' ', '\t']);
    }
    if let Some((n, _)) = pub_vis(t) {
        t = &t[n..];
    }
    if let Some(n) = const_fn_prefix(t) {
        t = t[n..].trim_start_matches([' ', '\t']);
    }
    let word = first_word(t);
    let rest = t[word.len()..].trim_start_matches([' ', '\t']);
    let name = first_word(rest);
    (matches!(word, "fn" | "const") && !name.is_empty())
        .then(|| (word, crate::base::ident::normalize_name(name)))
}

impl Parser<'_> {
    /// Reads `raw` as an attribute line into the pending attributes, when it is one. `off` is its indent.
    pub(super) fn attr_line(&mut self, raw: &str, no: u32, off: usize) -> bool {
        let t = &raw[off..];
        if let Some(inner) = t.strip_prefix("#![")
            && first_word(inner.trim_start_matches([' ', '\t'])) == "invariant"
        {
            if self.seen_decl || self.in_lowered.is_some_and(|(_, before)| before) || off > 0 {
                self.push(PErr {
                    code: DiagCode::MisplacedAttribute,
                    args: vec![("name", DiagArg::Str("invariant".to_string()))],
                    pos: Line::new(raw, no).pos(off),
                });
            } else {
                match parse_cond(raw, no, off, "invariant") {
                    Ok(c) => self.out.invariants.push(c),
                    Err(e) => self.push(e),
                }
            }
            return true;
        }
        if attr_name(t).is_none() {
            return false;
        }
        let name = attr_name(t).expect("確かめた");
        if matches!(name, "requires" | "ensures") {
            match parse_cond(raw, no, off, name) {
                Ok(c) => self.pending_attrs.push(PendingAttr {
                    name,
                    deprecated: None,
                    pos: c.pos,
                    cond: Some(c),
                    seed: None,
                }),
                Err(e) => self.push(e),
            }
            return true;
        }
        match parse_attr(t, Line::new(raw, no).pos(off)) {
            Ok(a) => {
                if self.pending_attrs.iter().any(|p| p.name == a.name) {
                    self.push(PErr {
                        code: DiagCode::DuplicateAttribute,
                        args: vec![("name", DiagArg::Str(a.name.to_string()))],
                        pos: a.pos,
                    });
                } else {
                    self.pending_attrs.push(a);
                }
            }
            Err(e) => self.push(e),
        }
        true
    }

    /// Reports the pending attributes as written where no declaration that takes them follows (`misplaced_attribute`).
    pub(super) fn drop_attrs(&mut self) {
        for a in core::mem::take(&mut self.pending_attrs) {
            self.push(PErr {
                code: DiagCode::MisplacedAttribute,
                args: vec![("name", DiagArg::Str(a.name.to_string()))],
                pos: a.pos,
            });
        }
    }

    /// Takes the pending attributes for the declaration about to be read. `word` is its keyword; `member` is whether it
    /// is an item of an inherent `impl` or a `trait`. Attributes that cannot be written on it are reported, and `None` is
    /// returned when none is left.
    pub(super) fn take_attrs(
        &mut self,
        word: &str,
        member: bool,
        target: Option<AttrTarget>,
    ) -> Option<(AttrTarget, Vec<PendingAttr>)> {
        if self.pending_attrs.is_empty() {
            return None;
        }
        let Some(target) = target else {
            self.drop_attrs();
            return None;
        };
        let mut kept = Vec::new();
        for a in core::mem::take(&mut self.pending_attrs) {
            let fits = match a.name {
                "history" | "explore" => !member && word == "label",
                "test" => !member && matches!(word, "fn" | "label"),
                "requires" | "ensures" if member => word == "fn",
                "requires" | "ensures" => matches!(word, "fn" | "label"),
                "deprecated" if member => matches!(word, "fn" | "const"),
                "deprecated" => matches!(
                    word,
                    "fn" | "label"
                        | "const"
                        | "struct"
                        | "enum"
                        | "trait"
                        | "type"
                        | "save"
                        | "persistent"
                ),
                _ => !member && matches!(word, "struct" | "enum"),
            };
            if fits {
                kept.push(a);
            } else {
                self.push(PErr {
                    code: DiagCode::MisplacedAttribute,
                    args: vec![("name", DiagArg::Str(a.name.to_string()))],
                    pos: a.pos,
                });
            }
        }
        (!kept.is_empty()).then_some((target, kept))
    }

    /// Records the attributes taken for a declaration, now that it has been read (up to the line before `self.i`).
    pub(super) fn record_attrs(&mut self, taken: Option<(AttrTarget, Vec<PendingAttr>)>) {
        let Some((target, attrs)) = taken else {
            return;
        };
        let start = attrs[0].pos;
        let end = Pos {
            line: self.i as u32 + 1,
            col: 0,
        };
        let has = |name| attrs.iter().any(|a| a.name == name);
        let non_exhaustive = has("non_exhaustive");
        let (local_history, explore_skip) = (has("history"), has("explore"));
        let test = attrs
            .iter()
            .find(|a| a.name == "test")
            .map(|a| a.seed.unwrap_or(0));
        let mut requires = Vec::new();
        let mut ensures = Vec::new();
        let mut deprecated = None;
        for a in attrs {
            match (a.name, a.cond) {
                ("requires", Some(c)) => requires.push(c),
                ("ensures", Some(c)) => ensures.push(c),
                _ => deprecated = deprecated.or(a.deprecated),
            }
        }
        self.out.attrs.push(ItemAttrs {
            target,
            deprecated,
            non_exhaustive,
            local_history,
            explore_skip,
            test,
            requires,
            ensures,
            span: (start, end),
        });
    }
}
