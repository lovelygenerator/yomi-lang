//! The `json` package: reads and rewrites JSON text by path (query commands only; `spec/packages/json.md`).
//!
//! The path functions keep JSON a `str` in scripts: they parse the text they are given, so a failure of any kind (invalid
//! JSON, a path that finds nothing, a value of another type) is `None` or `false`, never a runtime error. The typed
//! functions (`to_string`, `to_string_pretty`, `from_str`) turn values of `Serializable` types into JSON and back.

use crate::prelude::*;

use yomi_core::{Constraint, Ctx, Package, PackageReg, Ty};

mod document;
mod typed;

use document::Doc;
pub use typed::{Error, ErrorKind};

/// Writes `value` as `json::to_string` does (the default form of `serde_json`; `spec/packages/json.md`).
pub fn to_string(value: &yomi_core::Value) -> String {
    typed::write(value, false)
}

/// Reads `s` as a value of the type `ty` decided for a generic command, as `json::from_str` does. Values larger than
/// `max_bytes` are [`ErrorKind::TooLarge`].
pub fn from_str(
    s: &str,
    ty: &yomi_core::TypeArg,
    max_bytes: usize,
) -> Result<yomi_core::Value, Error> {
    typed::from_str(s, ty, max_bytes)
}

/// The `json` package. It has no state.
pub struct Json;

/// The deepest nesting of arrays and objects that a document may have.
const MAX_DEPTH: usize = 128;

#[derive(Debug, PartialEq)]
enum Seg {
    Key(String),
    Index(usize),
}

/// Parses a document, within the nesting limit.
fn parse_doc(s: &str) -> Option<Doc> {
    if nesting_exceeds_limit(s) {
        return None;
    }
    document::read(s).map(Doc::from)
}

fn nesting_exceeds_limit(s: &str) -> bool {
    yomi_core::__private::json_nesting_exceeds(s, MAX_DEPTH)
}

/// Parses a path. `None` when the path is malformed.
fn parse_path(path: &str) -> Option<Vec<Seg>> {
    let b = path.as_bytes();
    let mut segs = Vec::new();
    let mut i = 0;
    let mut first = true;
    while i < b.len() {
        match b[i] {
            b'[' => {
                i += 1;
                if b.get(i) == Some(&b'"') {
                    let start = i;
                    i += 1;
                    loop {
                        match b.get(i)? {
                            b'\\' => i += 2,
                            b'"' => break,
                            _ => i += 1,
                        }
                    }
                    let key: String = serde_json::from_str(&path[start..=i]).ok()?;
                    i += 1;
                    segs.push(Seg::Key(key));
                } else {
                    let start = i;
                    while b.get(i).is_some_and(u8::is_ascii_digit) {
                        i += 1;
                    }
                    segs.push(Seg::Index(path[start..i].parse().ok()?));
                }
                if b.get(i) != Some(&b']') {
                    return None;
                }
                i += 1;
            }
            b'.' if !first => {
                i += 1;
                i = push_key(path, i, &mut segs)?;
            }
            _ if first => i = push_key(path, i, &mut segs)?,
            _ => return None,
        }
        first = false;
    }
    Some(segs)
}

/// Reads a bare key starting at `i` and returns the position after it.
fn push_key(path: &str, i: usize, segs: &mut Vec<Seg>) -> Option<usize> {
    let rest = &path[i..];
    let len = rest.find(['.', '[']).unwrap_or(rest.len());
    let key = &rest[..len];
    if key.is_empty() || key.contains([']', '"']) {
        return None;
    }
    segs.push(Seg::Key(key.to_string()));
    Some(i + len)
}

fn find<'a>(v: &'a Doc, segs: &[Seg]) -> Option<&'a Doc> {
    segs.iter().try_fold(v, |v, seg| match seg {
        Seg::Key(k) => v.as_object()?.get(k),
        Seg::Index(n) => v.as_array()?.get(*n),
    })
}

fn at(s: &str, path: &str) -> Option<Doc> {
    let doc = parse_doc(s)?;
    find(&doc, &parse_path(path)?).cloned()
}

fn kind(v: &Doc) -> &'static str {
    match v {
        Doc::Null => "null",
        Doc::Bool(_) => "bool",
        Doc::Number(_) | Doc::Huge(_) => "number",
        Doc::String(_) => "string",
        Doc::Array(_) => "array",
        Doc::Object(_) => "object",
    }
}

fn dump(v: Doc) -> Option<String> {
    (v.depth() <= MAX_DEPTH).then(|| {
        let mut out = String::new();
        v.write(&mut out);
        out
    })
}

fn set(s: &str, path: &str, value: &str) -> Option<String> {
    let mut doc = parse_doc(s)?;
    let new = parse_doc(value)?;
    let segs = parse_path(path)?;
    let Some((last, parents)) = segs.split_last() else {
        return dump(new);
    };
    let parent = parents.iter().try_fold(&mut doc, |v, seg| match seg {
        Seg::Key(k) => v.as_object_mut()?.get_mut(k),
        Seg::Index(n) => v.as_array_mut()?.get_mut(*n),
    })?;
    match last {
        Seg::Key(k) => {
            parent.as_object_mut()?.insert(k.clone(), new);
        }
        Seg::Index(n) => {
            let a = parent.as_array_mut()?;
            match (*n).cmp(&a.len()) {
                core::cmp::Ordering::Less => a[*n] = new,
                core::cmp::Ordering::Equal => a.push(new),
                core::cmp::Ordering::Greater => return None,
            }
        }
    }
    dump(doc)
}

fn remove(s: &str, path: &str) -> Option<String> {
    let mut doc = parse_doc(s)?;
    let segs = parse_path(path)?;
    let (last, parents) = segs.split_last()?;
    let parent = parents.iter().try_fold(&mut doc, |v, seg| match seg {
        Seg::Key(k) => v.as_object_mut()?.get_mut(k),
        Seg::Index(n) => v.as_array_mut()?.get_mut(*n),
    })?;
    match last {
        Seg::Key(k) => {
            parent.as_object_mut()?.remove(k)?;
        }
        Seg::Index(n) => {
            let a = parent.as_array_mut()?;
            if *n >= a.len() {
                return None;
            }
            a.remove(*n);
        }
    }
    dump(doc)
}

fn quote(s: &str) -> String {
    let mut out = String::new();
    document::write_str(s, &mut out);
    out
}

impl Package for Json {
    const NAME: &'static str = "json";
    const STD: bool = true;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<ErrorKind>();
        reg.ty::<Error>();
        let t = || Ty::Param("T".into());
        for (name, pretty) in [("json::to_string", false), ("json::to_string_pretty", true)] {
            reg.query_generic(
                name,
                Some(Constraint::Serializable),
                (vec![t()], Ty::Str),
                move |_: &Ctx<Json>, _, args| {
                    Ok(yomi_core::Value::Str(typed::write(&args[0], pretty).into()))
                },
            )
            .charge_by_size()
            .param_names(&["value"]);
        }
        reg.query_generic(
            "json::from_str",
            Some(Constraint::Serializable),
            (vec![Ty::Str], Ty::result(t(), typed::error_ty())),
            |ctx: &Ctx<Json>, ty, args| {
                let yomi_core::Value::Str(s) = &args[0] else {
                    return Ok(yomi_core::Value::Unit);
                };
                Ok(yomi_core::Value::result(
                    typed::from_str(s, ty, ctx.max_value_bytes())
                        .map_err(yomi_core::IntoValue::into_value),
                ))
            },
        )
        .charge_by_size()
        .param_names(&["s"]);
        reg.query_const("json::valid", |s: String| parse_doc(&s).is_some())
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("json::has", |s: String, path: String| {
            at(&s, &path).is_some()
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::kind", |s: String, path: String| {
            at(&s, &path).map(|v| kind(&v).to_string())
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::get_str", |s: String, path: String| {
            match at(&s, &path)? {
                Doc::String(x) => Some(x),
                _ => None,
            }
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::get_int", |s: String, path: String| {
            at(&s, &path)?.as_i64()
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::get_float", |s: String, path: String| {
            at(&s, &path)?.as_f64().filter(|x| x.is_finite())
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::get_bool", |s: String, path: String| {
            at(&s, &path)?.as_bool()
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::get_raw", |s: String, path: String| {
            dump(at(&s, &path)?)
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::len", |s: String, path: String| {
            match at(&s, &path)? {
                Doc::Array(a) => i64::try_from(a.len()).ok(),
                Doc::Object(o) => i64::try_from(o.len()).ok(),
                _ => None,
            }
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::keys", |s: String, path: String| {
            match at(&s, &path)? {
                Doc::Object(o) => Some(o.into_keys().collect::<Vec<String>>()),
                _ => None,
            }
        })
        .charge_by_size()
        .param_names(&["s", "path"]);
        reg.query_const("json::quote", |s: String| quote(&s))
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("json::set", |s: String, path: String, value: String| {
            set(&s, &path, &value)
        })
        .charge_by_size()
        .param_names(&["s", "path", "value"]);
        reg.query_const("json::remove", |s: String, path: String| remove(&s, &path))
            .charge_by_size()
            .param_names(&["s", "path"]);
    }
}

#[cfg(test)]
mod tests;
