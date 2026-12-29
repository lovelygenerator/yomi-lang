//! The paths, groups and aliases of `use`.

use super::*;

/// The maximum nesting depth of `{ }` (so deeply nested input on one line does not exhaust the stack).
pub(super) const IMPORT_MAX_DEPTH: usize = 16;

/// The `local` of an `use path::*`.
pub(crate) const GLOB: &str = "*";

/// Reads the tree of a `use`.
///
/// ```text
/// import_tree = "{" import_tree { "," import_tree } [ "," ] "}"
///             | path [ "as" identifier ]
///             | path "::" "{" import_tree { "," import_tree } [ "," ] "}" ;
/// path        = identifier { "::" identifier } ;
/// ```
///
/// `prefix` is the first part of the path already read. For each leaf (one name, including `as`), adds an `Import` to
/// `out`.
pub(in crate::syntax::parser) fn parse_import_tree(
    ep: &mut ExprParser<'_>,
    prefix: &mut Vec<String>,
    out: &mut Vec<Import>,
    depth: usize,
    legacy: bool,
) -> PResult<()> {
    ep.skip_ws()?;
    if ep.peek() == Some('{') {
        return parse_import_group(ep, prefix, out, depth, legacy);
    }
    let base = prefix.len();
    let result = parse_import_path(ep, prefix, out, depth, legacy);
    prefix.truncate(base);
    result
}

/// Reads one path of an `use` (`a::b::c`, an `as` alias, `{…}` groups) and adds it to `out`. `prefix` is the levels so
/// far.
pub(super) fn parse_import_path(
    ep: &mut ExprParser<'_>,
    prefix: &mut Vec<String>,
    out: &mut Vec<Import>,
    depth: usize,
    legacy: bool,
) -> PResult<()> {
    // Attach diagnostics to the start of this item (the first word of the path)
    let mut item_pos = None;
    loop {
        let save = ep.pos;
        let (seg, seg_pos) = match ep.ident()? {
            // `self` at the start of a path: this module (`use self::Color::Red`); in a group: the path before it
            // (`use story::{self, ch1}`)
            Some((w, p)) if w == "self" && !legacy && item_pos.is_none() => {
                if prefix.is_empty() {
                    if !ep.eat("::")? {
                        return unexpected_eol(ep.here());
                    }
                    prefix.push(w);
                    item_pos = Some(p);
                    ep.skip_ws()?;
                    if ep.peek() == Some('{') {
                        return parse_import_group(ep, prefix, out, depth, legacy);
                    }
                    continue;
                }
                if prefix.len() == 1 && prefix[0] == "self" {
                    return unexpected(&w, p);
                }
                let local = match import_alias(ep)? {
                    Some(a) => (a, true),
                    None => (prefix[prefix.len() - 1].clone(), false),
                };
                out.push(Import {
                    path: prefix.join("::"),
                    local: local.0,
                    aliased: local.1,
                    pos: p,
                    leaf: p,
                    decl_at: p,
                    reexport: None,
                    lowered: false,
                });
                return Ok(());
            }
            _ => {
                ep.pos = save;
                ep.expect_name()?
            }
        };
        let item_pos = *item_pos.get_or_insert(seg_pos);
        prefix.push(seg.clone());
        if ep.eat("::")? || (legacy && ep.eat(".")?) {
            ep.skip_ws()?;
            if ep.peek() == Some('{') {
                return parse_import_group(ep, prefix, out, depth, legacy);
            }
            if !legacy && ep.peek() == Some('*') {
                let leaf = ep.here();
                ep.bump();
                out.push(Import {
                    path: prefix.join("::"),
                    local: GLOB.to_string(),
                    aliased: false,
                    pos: item_pos,
                    leaf,
                    decl_at: item_pos,
                    reexport: None,
                    lowered: false,
                });
                return Ok(());
            }
            continue;
        }
        // A leaf. Read `as alias` if present
        let (local, aliased) = match import_alias(ep)? {
            Some(alias) => (alias, true),
            None => (seg, false),
        };
        out.push(Import {
            path: prefix.join("::"),
            local,
            aliased,
            pos: item_pos,
            leaf: seg_pos,
            decl_at: item_pos,
            reexport: None,
            lowered: false,
        });
        return Ok(());
    }
}

/// Reads `as alias` after a leaf of an `use`, if it is there.
pub(super) fn import_alias(ep: &mut ExprParser<'_>) -> PResult<Option<String>> {
    ep.skip_ws()?;
    match ep.rest().strip_prefix("as") {
        Some(after) if !after.chars().next().is_some_and(is_ident_continue) => {
            ep.bump();
            ep.bump();
            Ok(Some(ep.expect_name()?.0))
        }
        _ => Ok(None),
    }
}

/// Reads a `{…}` group of an `use` (`a::{b, c}`).
pub(super) fn parse_import_group(
    ep: &mut ExprParser<'_>,
    prefix: &mut Vec<String>,
    out: &mut Vec<Import>,
    depth: usize,
    legacy: bool,
) -> PResult<()> {
    if depth >= IMPORT_MAX_DEPTH {
        return unexpected_char(ep.peek(), ep.here());
    }
    ep.expect_char('{')?;
    loop {
        parse_import_tree(ep, prefix, out, depth + 1, legacy)?;
        if ep.eat(",")? {
            // A trailing comma is allowed
            ep.skip_ws()?;
            if ep.peek() == Some('}') {
                break;
            }
            continue;
        }
        break;
    }
    ep.expect_char('}')
}
