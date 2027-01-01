//! Scans of a source before parsing: its imports, identities and re-exports.

use super::*;

#[cfg(any(feature = "repl", feature = "unstable-dialect"))]
/// Picks up the paths of `use`d modules (or packages) (`story::ch1`) from the `use` lines of the source (a
/// preliminary scan, like `scan_identities`; `{ }` is expanded and `as` aliases are skipped; the correctness of the syntax
/// is checked by the real parse).
pub(crate) fn scan_imports(source: &str) -> Vec<String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (source, _, _) = blank_block_comments(source, false);
    let mut out = Vec::new();
    for l in source.split('\n') {
        let t = l.trim_start_matches([' ', '\t']);
        if let Some(rest) = t.strip_prefix("use").or_else(|| t.strip_prefix("import"))
            && rest.starts_with([' ', '\t', '{'])
        {
            scan_import_tree(rest, &mut Vec::new(), &mut out, 0);
        }
    }
    out
}

#[cfg(any(feature = "repl", feature = "unstable-dialect"))]
/// The body of `scan_imports`. Returns the rest after reading (`None` if it cannot be read).
pub(super) fn scan_import_tree<'a>(
    s: &'a str,
    prefix: &mut Vec<String>,
    out: &mut Vec<String>,
    depth: usize,
) -> Option<&'a str> {
    const WS: [char; 2] = [' ', '\t'];
    if depth > 16 {
        return None;
    }
    let s = s.trim_start_matches(WS);
    if let Some(mut r) = s.strip_prefix('{') {
        loop {
            r = scan_import_tree(r, prefix, out, depth + 1)?.trim_start_matches(WS);
            match r.strip_prefix(',') {
                Some(n) => {
                    let n = n.trim_start_matches(WS);
                    if let Some(end) = n.strip_prefix('}') {
                        return Some(end);
                    }
                    r = n;
                }
                None => return r.strip_prefix('}'),
            }
        }
    }
    let base = prefix.len();
    let mut cur = s;
    let result = loop {
        let w = first_word(cur);
        if w.is_empty() {
            break None;
        }
        cur = cur[w.len()..].trim_start_matches(WS);
        if w == "self" && prefix.len() == base {
            // `a::{self}` is `a` itself; `self::…` is this module, which needs nothing more
            if base > 0 {
                out.push(prefix.join("::"));
            }
            prefix.push(w.to_string());
            if let Some(rest) = cur.strip_prefix("::") {
                // Paths in this module are not modules to read: skip them
                let mut ignored = Vec::new();
                let r = rest.trim_start_matches(WS);
                break scan_import_tree(r, prefix, &mut ignored, depth + 1);
            }
            break Some(match cur.strip_prefix("as") {
                Some(a) if !a.starts_with(is_ident_continue) => {
                    let a = a.trim_start_matches(WS);
                    &a[first_word(a).len()..]
                }
                _ => cur,
            });
        }
        prefix.push(crate::base::ident::normalize_name(w));
        if let Some(r) = cur.strip_prefix("::") {
            let r = r.trim_start_matches(WS);
            if r.starts_with('{') {
                break scan_import_tree(r, prefix, out, depth + 1);
            }
            cur = r;
            continue;
        }
        out.push(prefix.join("::"));
        break Some(match cur.strip_prefix("as") {
            Some(a) if !a.starts_with(is_ident_continue) => {
                let a = a.trim_start_matches(WS);
                &a[first_word(a).len()..]
            }
            _ => cur,
        });
    };
    prefix.truncate(base);
    result
}

/// Picks up declared identity names from `identity name = ...` in the source (a preliminary scan for classifying lines;
/// the correctness of the syntax is checked by the real parse).
pub(crate) fn scan_identities(source: &str) -> HashSet<String> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (source, _, _) = blank_block_comments(source, false);
    let mut out = HashSet::default();
    for l in source.split('\n') {
        let t = l.trim_start_matches([' ', '\t']);
        let t = &t[decl::pub_prefix(t)
            .or_else(|| decl::private_prefix(t))
            .unwrap_or(0)..];
        if let Some(rest) = t.strip_prefix("identity")
            && rest.starts_with([' ', '\t'])
        {
            let name = first_word(rest.trim_start_matches([' ', '\t']));
            if !name.is_empty() {
                out.insert(crate::base::ident::normalize_name(name));
            }
        }
    }
    out
}

/// Adds to each module's identities the ones its `pub use` lines re-export (`pub use cast::門番`, `pub use cast::*`), so
/// that lines naming them are read as quote lines where the module is `use`d, and the modules they re-export
/// (`pub use game::cast` in `facade` is `facade::cast`). A preliminary scan like `scan_identities` (an identity renamed
/// with `as` is not added).
pub(crate) fn add_reexported_identities(idents: &mut IdentMap, sources: &[(&str, &str)]) {
    let uses: Vec<(String, Vec<(String, String)>)> = sources
        .iter()
        .map(|(m, s)| {
            (
                (*m).to_string(),
                scan_reexports(m, crate_root(idents, m), s),
            )
        })
        .filter(|(_, u)| !u.is_empty())
        .collect();
    for _ in 0..=uses.len() {
        let mut changed = false;
        for (m, list) in &uses {
            for (path, local) in list {
                let has = |h: &str, n: &str| idents.get(h).is_some_and(|s| s.contains(n));
                let (to, add): (String, Vec<String>) = if let Some(all) = idents.get(path) {
                    // A module: all of it with `*`, or the module under its name here (`facade::cast`)
                    let to = match local.as_str() {
                        "*" => m.clone(),
                        _ => format!("{m}::{local}"),
                    };
                    (to, all.iter().cloned().collect())
                } else if path
                    .rsplit_once("::")
                    .is_some_and(|(h, n)| n == local && has(h, n))
                {
                    (m.clone(), vec![local.clone()])
                } else {
                    continue;
                };
                let set = idents.entry(to).or_default();
                for n in add {
                    changed |= set.insert(n);
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// The root of the crate of `module`: its first word when that is a package ([`CRATES`]), `""` for the program's own modules.
fn crate_root<'m>(idents: &IdentMap, module: &'m str) -> &'m str {
    let head = module.split("::").next().unwrap_or(module);
    match idents.get(CRATES) {
        Some(packages) if packages.contains(head) => head,
        _ => "",
    }
}

/// The path of a `use` written in `module`, with `self::`, `super::` and `crate::` read from it.
pub(crate) fn use_path(idents: &IdentMap, module: &str, path: &str) -> String {
    reexport_entry(module, crate_root(idents, module), path).0
}

/// The `pub use` lines of a module: (path with `self::`, `super::` and `crate::` read from `module`, the name it brings
/// in, `*` for a glob). `{ }` groups are read item by item.
pub(super) fn scan_reexports(module: &str, root: &str, source: &str) -> Vec<(String, String)> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let (source, _, _) = blank_block_comments(source, false);
    let mut out = Vec::new();
    for l in source.split('\n') {
        let t = l.trim_start_matches([' ', '\t']);
        let Some(n) = decl::pub_prefix(t) else {
            continue;
        };
        let Some(rest) = t[n..].strip_prefix("use") else {
            continue;
        };
        if !rest.starts_with([' ', '\t']) {
            continue;
        }
        let tree = rest.split("//").next().unwrap_or("").trim();
        let mut items = Vec::new();
        expand_use_tree(tree, "", &mut items, 0);
        for (path, alias) in items {
            let (path, local) = reexport_entry(module, root, &path);
            out.push((path, alias.unwrap_or(local)));
        }
    }
    out
}

/// One re-exported path read from `module` of the crate at `root`: (full path, the name it brings in, `*` for a glob).
pub(crate) fn reexport_entry(module: &str, root: &str, path: &str) -> (String, String) {
    let mut segs: Vec<String> = Vec::new();
    let mut base = module.to_string();
    for (i, seg) in path.split("::").enumerate() {
        match seg {
            "self" if i == 0 => {}
            "crate" if i == 0 => base = root.to_string(),
            "super" if segs.is_empty() => {
                base = base
                    .rsplit_once("::")
                    .map_or(String::new(), |(a, _)| a.to_string())
            }
            _ => segs.push(crate::base::ident::normalize_name(seg)),
        }
    }
    let relative =
        path.starts_with("self::") || path.starts_with("super::") || path.starts_with("crate::");
    if relative && !base.is_empty() {
        segs.insert(0, base);
    }
    let leaf = segs.last().cloned().unwrap_or_default();
    if leaf == "*" {
        segs.pop();
    }
    (segs.join("::"), leaf)
}

/// The leaves of the tree of an `use` written as text (`a::{b, c as d, e::*}`): (path, alias). A preliminary reading for
/// [`scan_reexports`]; text that is not a valid tree gives what could be read (the parser reports the error).
pub(super) fn expand_use_tree(
    text: &str,
    prefix: &str,
    out: &mut Vec<(String, Option<String>)>,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    let text = text.trim();
    let join = |p: &str, s: &str| {
        if p.is_empty() {
            s.to_string()
        } else {
            format!("{p}::{s}")
        }
    };
    if let Some(open) = text.find('{') {
        let head = text[..open].trim().trim_end_matches("::").trim();
        let Some(close) = text.rfind('}') else {
            return;
        };
        if close < open {
            return;
        }
        let inner_prefix = if head.is_empty() {
            prefix.to_string()
        } else {
            join(prefix, head)
        };
        for part in split_top_commas(&text[open + 1..close]) {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if part == "self" {
                // `a::{self}`: the module `a` itself
                out.push((inner_prefix.clone(), None));
                continue;
            }
            expand_use_tree(part, &inner_prefix, out, depth + 1);
        }
        return;
    }
    let mut words = text.split_whitespace();
    let Some(path) = words.next() else {
        return;
    };
    let alias = match (words.next(), words.next()) {
        (Some("as"), Some(a)) => Some(a.to_string()),
        _ => None,
    };
    out.push((join(prefix, path), alias));
}

/// Splits the inside of a `{ }` group at the commas outside nested groups.
pub(super) fn split_top_commas(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reexported_paths_are_read_from_the_module() {
        let entry = |path| reexport_entry("game::town::shop", "", path);
        assert_eq!(
            entry("self::clerk"),
            ("game::town::shop::clerk".into(), "clerk".into())
        );
        assert_eq!(
            entry("super::clerk"),
            ("game::town::clerk".into(), "clerk".into())
        );
        assert_eq!(entry("crate::clerk"), ("clerk".into(), "clerk".into()));
        assert_eq!(
            entry("other::clerk"),
            ("other::clerk".into(), "clerk".into())
        );
        assert_eq!(
            entry("super::people::*"),
            ("game::town::people".into(), "*".into())
        );
        assert_eq!(
            reexport_entry("kit::shop", "kit", "crate::clerk").0,
            "kit::clerk"
        );
    }
}
