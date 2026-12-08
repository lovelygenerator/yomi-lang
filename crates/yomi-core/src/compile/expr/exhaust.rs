//! Exhaustiveness and unreachable arms of patterns: the pattern matrix (usefulness) over the shapes of patterns.

use crate::value::{Ty, TypeDecl, TypeKind, find_type, short_type_name};

/// The shape of a pattern, as far as which values it covers.
#[derive(Debug, Clone)]
pub(in crate::compile) enum Sp {
    Any,
    /// An `int` or `str` literal (of a domain without an end).
    Lit(String),
    Ctor(Ctor, Vec<Sp>),
    Or(Vec<Sp>),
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
        (Ctor::Struct, Ty::Tuple(ts)) => ts.clone(),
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
    match all_ctors(ty, types) {
        Some(all) if !all.is_empty() => all
            .iter()
            .filter_map(|c| ctor_witness(rows, c, ty, &[], types))
            .map(|w| show(&w[0], ty, types))
            .collect(),
        _ => match witness(rows, std::slice::from_ref(ty), types) {
            Some(w) => vec![show(&w[0], ty, types)],
            None => Vec::new(),
        },
    }
}

/// How a missing value is shown (`Mode.Hard(_)`, `Some(_)`, `Ball { mode: Mode.Easy }`).
fn show(sp: &Sp, ty: &Ty, types: &[TypeDecl]) -> String {
    match sp {
        Sp::Any | Sp::Lit(_) | Sp::Or(_) => "_".to_string(),
        Sp::Ctor(c, args) => {
            let ftys = fields(c, ty, types);
            let shown: Vec<String> = args
                .iter()
                .zip(&ftys)
                .map(|(a, t)| show(a, t, types))
                .collect();
            match (c, ty) {
                (Ctor::Bool(b), _) => b.to_string(),
                (Ctor::None, _) => "None".to_string(),
                (Ctor::Some, _) => format!("Some({})", shown[0]),
                (Ctor::Result(true), _) => format!("Ok({})", shown[0]),
                (Ctor::Result(false), _) => format!("Err({})", shown[0]),
                (Ctor::Variant(i), Ty::Enum(n, _)) => {
                    let name = match find_type(types, n).map(|d| &d.kind) {
                        Some(TypeKind::Enum { variants }) => variants[*i].name.clone(),
                        _ => "_".to_string(),
                    };
                    let short = short_type_name(n);
                    if shown.is_empty() {
                        format!("{short}::{name}")
                    } else {
                        format!("{short}::{name}({})", shown.join(", "))
                    }
                }
                (Ctor::Struct, Ty::Tuple(_)) => format!("({})", shown.join(", ")),
                (Ctor::Struct, Ty::Struct(n, _)) => {
                    let names: Vec<String> = match find_type(types, n).map(|d| &d.kind) {
                        Some(TypeKind::Struct { fields }) => {
                            fields.iter().map(|(f, _)| f.clone()).collect()
                        }
                        _ => Vec::new(),
                    };
                    let parts: Vec<String> = names
                        .iter()
                        .zip(&shown)
                        .filter(|(_, s)| s.as_str() != "_")
                        .map(|(f, s)| format!("{f}: {s}"))
                        .collect();
                    if parts.is_empty() {
                        "_".to_string()
                    } else {
                        format!("{} {{ {} }}", short_type_name(n), parts.join(", "))
                    }
                }
                _ => "_".to_string(),
            }
        }
    }
}
