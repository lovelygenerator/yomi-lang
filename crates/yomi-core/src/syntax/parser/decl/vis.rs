//! Prefixes of a declaration line: visibility, `const`, `infix`.

use super::*;

/// Whether a line outside labels is a `const` declaration: the contextual word `const` followed by a name (section 1.5).
pub(crate) fn is_const_decl(t: &str) -> bool {
    const_fn_prefix(t).is_none()
        && t.strip_prefix("const").is_some_and(|r| {
            let r2 = r.trim_start_matches([' ', '\t']);
            r2.len() < r.len() && r2.chars().next().is_some_and(is_ident_start)
        })
}

/// The length of `const` and the spaces after it, when the line starts `const fn` or `const infix fn`.
pub(crate) fn const_fn_prefix(t: &str) -> Option<usize> {
    let rest = t.strip_prefix("const")?;
    let after = rest.trim_start_matches([' ', '\t']);
    (after.len() < rest.len() && (first_word(after) == "fn" || infix_prefix(after).is_some()))
        .then_some(t.len() - after.len())
}

/// The length of `pub` and the spaces after it, when the line starts with `pub` followed by a declaration word (or by
/// `use` / `impl`, which cannot be `pub`).
pub(crate) fn pub_prefix(t: &str) -> Option<usize> {
    pub_vis(t).map(|(n, _)| n)
}

/// [`pub_prefix`] with the scope written: `None` for `pub`, and `Err` when `pub(…)` holds something else
/// (`invalid_visibility`).
pub(crate) fn pub_vis(t: &str) -> Option<(usize, Result<Option<VisScope>, ()>)> {
    let (n, scope) = read_vis(t)?;
    before_decl(&t[n..]).then_some((n, scope))
}

/// The length of the removed word `private` and the spaces after it, when the line starts with `private` followed by a
/// declaration word.
pub(crate) fn private_prefix(t: &str) -> Option<usize> {
    if first_word(t) != "private" {
        return None;
    }
    let rest = &t["private".len()..];
    let after = rest.trim_start_matches([' ', '\t']);
    (after.len() < rest.len() && before_decl(after)).then_some(t.len() - after.len())
}

/// A visibility at the start of `t`: `pub` and a space (scope `None`), or `pub(…)` (its scope, or `Err` when the
/// parentheses hold something else), with its length and the spaces after it.
pub(crate) fn read_vis(t: &str) -> Option<(usize, Result<Option<VisScope>, ()>)> {
    let rest = t.strip_prefix("pub")?;
    if let Some(inner) = rest.strip_prefix('(') {
        let close = inner.find(')')?;
        let after = &inner[close + 1..];
        let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
        let n = "pub(".len() + close + 1 + spaces;
        return Some((
            n,
            vis_scope(inner[..close].trim_matches([' ', '\t'])).map(Some),
        ));
    }
    let after = rest.trim_start_matches([' ', '\t']);
    (after.len() < rest.len()).then_some((t.len() - after.len(), Ok(None)))
}

/// The scope written in the parentheses of `pub(…)`.
pub(super) fn vis_scope(inner: &str) -> Result<VisScope, ()> {
    match inner {
        "crate" => return Ok(VisScope::Crate),
        "super" => return Ok(VisScope::Super),
        "self" => return Ok(VisScope::SelfModule),
        _ => {}
    }
    let path = inner
        .strip_prefix("in")
        .filter(|r| r.starts_with([' ', '\t']))
        .ok_or(())?;
    let segs: Vec<String> = path
        .split("::")
        .map(|p| p.trim_matches([' ', '\t']).to_string())
        .collect();
    let mut leading = true;
    for (i, seg) in segs.iter().enumerate() {
        let ident = !seg.is_empty()
            && seg.chars().all(|c| c.is_alphanumeric() || c == '_')
            && !seg.starts_with(|c: char| c.is_ascii_digit());
        let ok = match seg.as_str() {
            "crate" | "self" => i == 0,
            "super" => leading,
            _ => i > 0 && ident,
        };
        if !ok {
            return Err(());
        }
        leading = seg == "super";
    }
    Ok(VisScope::In(segs))
}

/// Whether `after` (what follows a visibility) starts a declaration.
pub(super) fn before_decl(after: &str) -> bool {
    matches!(
        first_word(after),
        "label"
            | "fn"
            | "save"
            | "persistent"
            | "struct"
            | "enum"
            | "trait"
            | "type"
            | "identity"
            | "use"
            | "script"
            | "impl"
    ) || is_const_decl(after)
        || const_fn_prefix(after).is_some()
        || infix_prefix(after).is_some()
}

/// The length of `infix` and the spaces after it, when the line starts with `infix` followed by `fn`.
pub(crate) fn infix_prefix(t: &str) -> Option<usize> {
    let rest = t.strip_prefix("infix")?;
    let after = rest.trim_start_matches([' ', '\t']);
    (after.len() < rest.len() && first_word(after) == "fn").then_some(t.len() - after.len())
}

/// Whether the line is the old form `import path` (`import` followed by a space or `{`).
pub(in crate::syntax::parser) fn is_legacy_import(t: &str) -> bool {
    t.strip_prefix("import")
        .is_some_and(|r| r.starts_with([' ', '\t', '{']))
}
