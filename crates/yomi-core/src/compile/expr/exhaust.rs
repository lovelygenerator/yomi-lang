//! Exhaustiveness and unreachable arms of patterns: the pattern matrix (usefulness) over the shapes of patterns.

use crate::prelude::*;

use crate::value::{Ty, TypeDecl, TypeKind, find_type, short_type_name};

/// The shape of a pattern, as far as which values it covers.
#[derive(Debug, Clone)]
pub(in crate::compile) enum Sp {
    Any,
    /// A `str` literal (of a domain without an end), or a pattern that matches nothing else.
    Lit(String),
    /// The `int` values from `.0` to `.1` (both included): a literal or a range.
    Int(i64, i64),
    Ctor(Ctor, Vec<Sp>),
    Or(Vec<Sp>),
    /// A `list`: the first elements, and the last ones after `..` (`None`: the length is fixed).
    List(Vec<Sp>, Option<Vec<Sp>>),
}

/// A constructor of a type whose values can be listed: `bool`, `Option`, `enum` and `struct`.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::compile) enum Ctor {
    Bool(bool),
    None,
    Some,
    /// `Ok` (true) or `Err` (false).
    Result(bool),
    /// The index of the variant.
    Variant(usize),
    Struct,
}

/// The types of the contents of constructor `c` of type `ty`.
fn fields(c: &Ctor, ty: &Ty, types: &[TypeDecl]) -> Vec<Ty> {
    match (c, ty) {
        (Ctor::Some, Ty::Option(t)) => vec![(**t).clone()],
        (Ctor::Result(true), Ty::Result(t, _)) | (Ctor::Result(false), Ty::Result(_, t)) => {
            vec![(**t).clone()]
        }
        (Ctor::Variant(i), Ty::Enum(n, a)) => {
            match find_type(types, n).map(|d| d.kind_with(a)).as_deref() {
                Some(TypeKind::Enum { variants }) => variants[*i].args.clone(),
                _ => Vec::new(),
            }
        }
        (Ctor::Struct, Ty::Tuple(ts)) => ts.to_vec(),
        (Ctor::Struct, Ty::Struct(n, a)) => match find_type(types, n)
            .map(|d| d.kind_with(a))
            .as_deref()
        {
            Some(TypeKind::Struct { fields }) => fields.iter().map(|(_, t)| t.clone()).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// All constructors of a type, if its values can be listed.
fn all_ctors(ty: &Ty, types: &[TypeDecl]) -> Option<Vec<Ctor>> {
    match ty {
        Ty::Bool => Some(vec![Ctor::Bool(false), Ctor::Bool(true)]),
        Ty::Option(_) => Some(vec![Ctor::None, Ctor::Some]),
        Ty::Result(..) => Some(vec![Ctor::Result(true), Ctor::Result(false)]),
        Ty::Enum(n, _) => match find_type(types, n).map(|d| &d.kind) {
            Some(TypeKind::Enum { variants }) => {
                Some((0..variants.len()).map(Ctor::Variant).collect())
            }
            _ => None,
        },
        Ty::Struct(n, _) => find_type(types, n).map(|_| vec![Ctor::Struct]),
        Ty::Tuple(_) => Some(vec![Ctor::Struct]),
        _ => None,
    }
}

type Row = Vec<Sp>;

/// Rows with the alternatives at the head taken apart.
fn expand(rows: &[Row]) -> Vec<Row> {
    let mut out = Vec::new();
    for row in rows {
        push_expanded(row.clone(), &mut out);
    }
    out
}

fn push_expanded(row: Row, out: &mut Vec<Row>) {
    match row.first() {
        Some(Sp::Or(alts)) => {
            for a in alts.clone() {
                let mut r = row.clone();
                r[0] = a;
                push_expanded(r, out);
            }
        }
        _ => out.push(row),
    }
}

/// The rows that match constructor `c` at the head, with its contents in place of the head.
fn specialize(rows: &[Row], c: &Ctor, arity: usize) -> Vec<Row> {
    let mut out = Vec::new();
    for row in expand(rows) {
        let (head, rest) = row.split_first().expect("空でない行");
        let mut new: Row = match head {
            Sp::Any => vec![Sp::Any; arity],
            Sp::Ctor(d, args) if d == c => args.clone(),
            _ => continue,
        };
        new.extend_from_slice(rest);
        out.push(new);
    }
    out
}

fn specialize_lit(rows: &[Row], k: &str) -> Vec<Row> {
    expand(rows)
        .into_iter()
        .filter_map(|row| match &row[0] {
            Sp::Any => Some(row[1..].to_vec()),
            Sp::Lit(l) if l == k => Some(row[1..].to_vec()),
            _ => None,
        })
        .collect()
}

/// The rows with a pattern that matches anything at the head, without the head.
fn default_rows(rows: &[Row]) -> Vec<Row> {
    expand(rows)
        .into_iter()
        .filter(|r| matches!(r[0], Sp::Any))
        .map(|r| r[1..].to_vec())
        .collect()
}

fn head_ctors(rows: &[Row]) -> Vec<Ctor> {
    let mut out: Vec<Ctor> = Vec::new();
    for row in expand(rows) {
        if let Sp::Ctor(c, _) = &row[0]
            && !out.contains(c)
        {
            out.push(c.clone());
        }
    }
    out
}

/// The `int` intervals at the heads of the rows.
fn int_heads(rows: &[Row]) -> Vec<(i64, i64)> {
    expand(rows)
        .into_iter()
        .filter_map(|r| match r[0] {
            Sp::Int(a, b) => Some((a, b)),
            _ => None,
        })
        .collect()
}

/// The values of a type matched by ranges, as an interval of [`Sp::Int`]: every `int`, or every `char` as its
/// [`char_slot`].
fn int_domain(ty: &Ty) -> Option<(i64, i64)> {
    match ty {
        Ty::Int => Some((i64::MIN, i64::MAX)),
        Ty::Char => Some((0, char_slot(char::MAX))),
        _ => None,
    }
}

/// The place of a `char` among all `char`s (the code point without the surrogates, which are not `char`s), so that
/// `'\0'..='\u{D7FF}'` and `'\u{E000}'..` together cover every `char`.
pub(in crate::compile) fn char_slot(c: char) -> i64 {
    let n = i64::from(u32::from(c));
    if n >= 0xE000 { n - 0x800 } else { n }
}

/// The `char` at a [`char_slot`].
pub(in crate::compile) fn slot_char(n: i64) -> char {
    let n = if n >= 0xD800 { n + 0x800 } else { n };
    u32::try_from(n)
        .ok()
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Whether the intervals cover all of `lo..=hi`.
fn covers_all(heads: &[(i64, i64)], (lo, hi): (i64, i64)) -> bool {
    let mut hs = heads.to_vec();
    hs.sort_unstable();
    let mut next = lo;
    for (a, b) in hs {
        if a > next {
            return false;
        }
        if b >= hi {
            return true;
        }
        next = next.max(b + 1);
    }
    false
}

/// `lo..=hi` cut where an interval of `heads` starts or ends: each piece is inside or outside each interval.
fn split(lo: i64, hi: i64, heads: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let mut cuts = vec![lo];
    for &(a, b) in heads {
        if a > lo && a <= hi {
            cuts.push(a);
        }
        if b < hi && b >= lo {
            cuts.push(b + 1);
        }
    }
    cuts.sort_unstable();
    cuts.dedup();
    cuts.iter()
        .enumerate()
        .map(|(i, &a)| (a, cuts.get(i + 1).map_or(hi, |n| n - 1)))
        .collect()
}

/// The rows that match every value of the piece `p` at the head, without the head.
fn specialize_int(rows: &[Row], p: (i64, i64)) -> Vec<Row> {
    expand(rows)
        .into_iter()
        .filter_map(|row| match row[0] {
            Sp::Any => Some(row[1..].to_vec()),
            Sp::Int(a, b) if a <= p.0 && p.1 <= b => Some(row[1..].to_vec()),
            _ => None,
        })
        .collect()
}

/// The element type of a `list` type.
fn list_elem(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::List(t) => Some(t),
        _ => None,
    }
}

fn list_heads<'a>(sp: &'a Sp, out: &mut Vec<&'a Sp>) {
    match sp {
        Sp::Or(alts) => alts.iter().for_each(|a| list_heads(a, out)),
        Sp::List(..) => out.push(sp),
        _ => {}
    }
}

/// The length that stands for every length from it up: longer than every fixed-length pattern, and as long as the
/// longest `..` pattern needs. `None` if no row has a `list` pattern at the head.
fn list_bound(rows: &[Row], extra: Option<&Sp>) -> Option<usize> {
    let mut heads = Vec::new();
    for row in rows {
        list_heads(&row[0], &mut heads);
    }
    if let Some(e) = extra {
        list_heads(e, &mut heads);
    }
    if heads.is_empty() {
        return None;
    }
    let mut bound = 0;
    for h in heads {
        match h {
            Sp::List(pre, None) => bound = bound.max(pre.len() + 1),
            Sp::List(pre, Some(post)) => bound = bound.max(pre.len() + post.len()),
            _ => {}
        }
    }
    Some(bound)
}

/// The elements of a `list` pattern (or `_`) for a list of length `n`, if it matches that length.
fn list_elems(head: &Sp, n: usize) -> Option<Vec<Sp>> {
    match head {
        Sp::Any => Some(vec![Sp::Any; n]),
        Sp::List(pre, None) if pre.len() == n => Some(pre.clone()),
        Sp::List(pre, Some(post)) if pre.len() + post.len() <= n => {
            let mut out = pre.clone();
            out.extend(core::iter::repeat_n(Sp::Any, n - pre.len() - post.len()));
            out.extend(post.iter().cloned());
            Some(out)
        }
        _ => None,
    }
}

/// The rows that match a `list` of length `n` at the head, with its elements in place of the head.
fn specialize_list(rows: &[Row], n: usize) -> Vec<Row> {
    expand(rows)
        .into_iter()
        .filter_map(|row| {
            let mut new = list_elems(&row[0], n)?;
            new.extend_from_slice(&row[1..]);
            Some(new)
        })
        .collect()
}

/// [`useful`] for a `list` of length `n` at the head (`head` is the pattern of the row tested).
fn useful_list(
    rows: &[Row],
    head: &Sp,
    n: usize,
    rest: &[Sp],
    elem: &Ty,
    rest_tys: &[Ty],
    types: &[TypeDecl],
) -> bool {
    let Some(mut w) = list_elems(head, n) else {
        return false;
    };
    w.extend_from_slice(rest);
    let mut t = vec![elem.clone(); n];
    t.extend_from_slice(rest_tys);
    useful(&specialize_list(rows, n), &w, &t, types)
}

/// Whether row `v` matches a value that none of `rows` matches.
pub(in crate::compile) fn useful(rows: &[Row], v: &[Sp], tys: &[Ty], types: &[TypeDecl]) -> bool {
    let Some((head, rest)) = v.split_first() else {
        return rows.is_empty();
    };
    let (ty, rest_tys) = (&tys[0], &tys[1..]);
    match head {
        Sp::Or(alts) => alts.iter().any(|a| {
            let mut w = vec![a.clone()];
            w.extend_from_slice(rest);
            useful(rows, &w, tys, types)
        }),
        Sp::Ctor(c, args) => {
            let ftys = fields(c, ty, types);
            let mut w = args.clone();
            w.extend_from_slice(rest);
            let mut t = ftys.clone();
            t.extend_from_slice(rest_tys);
            useful(&specialize(rows, c, ftys.len()), &w, &t, types)
        }
        Sp::Lit(k) => useful(&specialize_lit(rows, k), rest, rest_tys, types),
        Sp::List(pre, post) => {
            let (Some(elem), Some(bound)) = (list_elem(ty), list_bound(rows, Some(head))) else {
                return false;
            };
            let lens = match post {
                None => pre.len()..=pre.len(),
                Some(post) => pre.len() + post.len()..=bound,
            };
            lens.into_iter()
                .any(|n| useful_list(rows, head, n, rest, elem, rest_tys, types))
        }
        Sp::Any if let (Some(elem), Some(bound)) = (list_elem(ty), list_bound(rows, None)) => {
            (0..=bound).any(|n| useful_list(rows, head, n, rest, elem, rest_tys, types))
        }
        Sp::Int(lo, hi) => split(*lo, *hi, &int_heads(rows))
            .into_iter()
            .any(|p| useful(&specialize_int(rows, p), rest, rest_tys, types)),
        Sp::Any
            if let Some(d) = int_domain(ty)
                && covers_all(&int_heads(rows), d) =>
        {
            split(d.0, d.1, &int_heads(rows))
                .into_iter()
                .any(|p| useful(&specialize_int(rows, p), rest, rest_tys, types))
        }
        Sp::Any => {
            let present = head_ctors(rows);
            match all_ctors(ty, types) {
                Some(all) if !all.is_empty() && all.iter().all(|c| present.contains(c)) => {
                    all.iter().any(|c| {
                        let ftys = fields(c, ty, types);
                        let mut w = vec![Sp::Any; ftys.len()];
                        w.extend_from_slice(rest);
                        let mut t = ftys.clone();
                        t.extend_from_slice(rest_tys);
                        useful(&specialize(rows, c, ftys.len()), &w, &t, types)
                    })
                }
                _ => useful(&default_rows(rows), rest, rest_tys, types),
            }
        }
    }
}

/// A value (as a pattern of `Any` and constructors) that none of `rows` matches.
fn witness(rows: &[Row], tys: &[Ty], types: &[TypeDecl]) -> Option<Vec<Sp>> {
    let Some((ty, rest_tys)) = tys.split_first() else {
        return rows.is_empty().then(Vec::new);
    };
    if let Some(d) = int_domain(ty) {
        return int_witness(rows, d, rest_tys, types);
    }
    if let (Some(elem), Some(bound)) = (list_elem(ty), list_bound(rows, None)) {
        return (0..=bound).find_map(|n| list_witness(rows, n, bound, elem, rest_tys, types));
    }
    let present = head_ctors(rows);
    if let Some(all) = all_ctors(ty, types)
        && !all.is_empty()
        && all.iter().all(|c| present.contains(c))
    {
        for c in &all {
            if let Some(w) = ctor_witness(rows, c, ty, rest_tys, types) {
                return Some(w);
            }
        }
        return None;
    }
    let mut w = witness(&default_rows(rows), rest_tys, types)?;
    let head = match all_ctors(ty, types) {
        Some(all) if !present.is_empty() => {
            let c = all.into_iter().find(|c| !present.contains(c))?;
            let n = fields(&c, ty, types).len();
            Sp::Ctor(c, vec![Sp::Any; n])
        }
        _ => Sp::Any,
    };
    w.insert(0, head);
    Some(w)
}

/// [`witness`] for a `list` of length `n` at the head (`bound` stands for every length from it up).
fn list_witness(
    rows: &[Row],
    n: usize,
    bound: usize,
    elem: &Ty,
    rest_tys: &[Ty],
    types: &[TypeDecl],
) -> Option<Vec<Sp>> {
    let mut t = vec![elem.clone(); n];
    t.extend_from_slice(rest_tys);
    let w = witness(&specialize_list(rows, n), &t, types)?;
    let open = (n == bound).then(Vec::new);
    let mut out = vec![Sp::List(w[..n].to_vec(), open)];
    out.extend_from_slice(&w[n..]);
    Some(out)
}

/// [`witness`] for an `int` at the head: a piece of the intervals that is not covered.
fn int_witness(
    rows: &[Row],
    (lo, hi): (i64, i64),
    rest_tys: &[Ty],
    types: &[TypeDecl],
) -> Option<Vec<Sp>> {
    let heads = int_heads(rows);
    for p in split(lo, hi, &heads) {
        if let Some(mut w) = witness(&specialize_int(rows, p), rest_tys, types) {
            w.insert(
                0,
                if heads.is_empty() {
                    Sp::Any
                } else {
                    Sp::Int(p.0, p.1)
                },
            );
            return Some(w);
        }
    }
    None
}

fn ctor_witness(
    rows: &[Row],
    c: &Ctor,
    ty: &Ty,
    rest_tys: &[Ty],
    types: &[TypeDecl],
) -> Option<Vec<Sp>> {
    let ftys = fields(c, ty, types);
    let n = ftys.len();
    let mut t = ftys;
    t.extend_from_slice(rest_tys);
    let w = witness(&specialize(rows, c, n), &t, types)?;
    let mut out = vec![Sp::Ctor(c.clone(), w[..n].to_vec())];
    out.extend_from_slice(&w[n..]);
    Some(out)
}

/// The values of type `ty` that no row matches, written as patterns: one per constructor of the type that is not covered
/// (or `_`).
pub(in crate::compile) fn missing(rows: &[Row], ty: &Ty, types: &[TypeDecl]) -> Vec<String> {
    missing_written(rows, ty, types, &|n, _| {
        Some(short_type_name(n).to_string())
    })
}

/// How a type is written before a variant (`Some(variant)`) or as the name of a struct (`None`) in the patterns of
/// [`missing_written`]: `None` writes the variant alone (or the struct by its short name).
pub(in crate::compile) type TypeWriter<'w> = &'w dyn Fn(&str, Option<&str>) -> Option<String>;

/// [`missing`] with the types written by `write`.
pub(in crate::compile) fn missing_written(
    rows: &[Row],
    ty: &Ty,
    types: &[TypeDecl],
    write: TypeWriter<'_>,
) -> Vec<String> {
    let show = |sp: &Sp, ty: &Ty, types: &[TypeDecl]| show(sp, ty, types, write);
    match all_ctors(ty, types) {
        Some(all) if !all.is_empty() => all
            .iter()
            .filter_map(|c| ctor_witness(rows, c, ty, &[], types))
            .map(|w| show(&w[0], ty, types))
            .collect(),
        _ if let (Some(elem), Some(bound)) = (list_elem(ty), list_bound(rows, None)) => (0..=bound)
            .filter_map(|n| list_witness(rows, n, bound, elem, &[], types))
            .map(|w| show(&w[0], ty, types))
            .collect(),
        _ if let Some((lo, hi)) = int_domain(ty)
            && !int_heads(rows).is_empty() =>
        {
            // Every piece not covered, joined with its neighbours
            let mut gaps: Vec<(i64, i64)> = Vec::new();
            for p in split(lo, hi, &int_heads(rows)) {
                if witness(&specialize_int(rows, p), &[], types).is_none() {
                    continue;
                }
                match gaps.last_mut() {
                    Some(g) if g.1.checked_add(1) == Some(p.0) => g.1 = p.1,
                    _ => gaps.push(p),
                }
            }
            gaps.into_iter()
                .map(|(a, b)| show(&Sp::Int(a, b), ty, types))
                .collect()
        }
        _ => match witness(rows, core::slice::from_ref(ty), types) {
            Some(w) => vec![show(&w[0], ty, types)],
            None => Vec::new(),
        },
    }
}

/// How a missing value is shown (`Mode.Hard(_)`, `Some(_)`, `Ball { mode: Mode.Easy }`).
fn show(sp: &Sp, ty: &Ty, types: &[TypeDecl], write: TypeWriter<'_>) -> String {
    match sp {
        Sp::Any | Sp::Lit(_) | Sp::Or(_) => "_".to_string(),
        Sp::Int(a, b) if *ty == Ty::Char => {
            let c = |n: i64| crate::value::quoted_char(slot_char(n));
            match (*a, *b) {
                (0, b) if b == char_slot(char::MAX) => "_".to_string(),
                (a, b) if a == b => c(a),
                (a, b) => format!("{}..={}", c(a), c(b)),
            }
        }
        Sp::Int(a, b) => match (*a, *b) {
            (i64::MIN, i64::MAX) => "_".to_string(),
            (a, b) if a == b => a.to_string(),
            (i64::MIN, b) => format!("..{}", b as i128 + 1),
            (a, i64::MAX) => format!("{a}.."),
            (a, b) => format!("{a}..={b}"),
        },
        Sp::List(pre, post) => {
            let elem = list_elem(ty).cloned().unwrap_or(Ty::Unit);
            let mut parts: Vec<String> = pre.iter().map(|p| show(p, &elem, types, write)).collect();
            if let Some(post) = post {
                parts.push("..".to_string());
                parts.extend(post.iter().map(|p| show(p, &elem, types, write)));
            }
            format!("[{}]", parts.join(", "))
        }
        Sp::Ctor(c, args) => {
            let ftys = fields(c, ty, types);
            let shown: Vec<String> = args
                .iter()
                .zip(&ftys)
                .map(|(a, t)| show(a, t, types, write))
                .collect();
            match (c, ty) {
                (Ctor::Bool(b), _) => b.to_string(),
                (Ctor::None, _) => "None".to_string(),
                (Ctor::Some, _) => format!("Some({})", shown[0]),
                (Ctor::Result(true), _) => format!("Ok({})", shown[0]),
                (Ctor::Result(false), _) => format!("Err({})", shown[0]),
                (Ctor::Variant(i), Ty::Enum(n, _)) => {
                    let (name, named) = match find_type(types, n).map(|d| &d.kind) {
                        Some(TypeKind::Enum { variants }) => {
                            (variants[*i].name.to_string(), variants[*i].fields.clone())
                        }
                        _ => ("_".to_string(), None),
                    };
                    let short = match write(n, Some(&name)) {
                        Some(t) => format!("{t}::{name}"),
                        None => name,
                    };
                    if let Some(names) = named {
                        let parts: Vec<String> = names
                            .iter()
                            .zip(&shown)
                            .filter(|(_, s)| s.as_str() != "_")
                            .map(|(f, s)| format!("{f}: {s}"))
                            .collect();
                        return if parts.is_empty() {
                            format!("{short} {{}}")
                        } else {
                            format!("{short} {{ {} }}", parts.join(", "))
                        };
                    }
                    if shown.is_empty() {
                        short
                    } else {
                        format!("{short}({})", shown.join(", "))
                    }
                }
                (Ctor::Struct, Ty::Tuple(_)) => format!("({})", shown.join(", ")),
                (Ctor::Struct, Ty::Struct(n, _)) => {
                    let names: Vec<String> = match find_type(types, n).map(|d| &d.kind) {
                        Some(TypeKind::Struct { fields }) => {
                            fields.iter().map(|(f, _)| f.to_string()).collect()
                        }
                        _ => Vec::new(),
                    };
                    let tuple = !names.is_empty()
                        && names.iter().enumerate().all(|(i, f)| *f == i.to_string());
                    if tuple && shown.iter().any(|s| s != "_") {
                        let name = write(n, None).unwrap_or_else(|| short_type_name(n).to_string());
                        return format!("{name}({})", shown.join(", "));
                    }
                    let parts: Vec<String> = names
                        .iter()
                        .zip(&shown)
                        .filter(|(_, s)| s.as_str() != "_")
                        .map(|(f, s)| format!("{f}: {s}"))
                        .collect();
                    if parts.is_empty() {
                        "_".to_string()
                    } else {
                        let name = write(n, None).unwrap_or_else(|| short_type_name(n).to_string());
                        format!("{name} {{ {} }}", parts.join(", "))
                    }
                }
                _ => "_".to_string(),
            }
        }
    }
}
