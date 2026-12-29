//! Typed reading and writing: `json::to_string`, `json::to_string_pretty` and `json::from_str` (the default forms of
//! `serde_json`).

use crate::prelude::*;

use alloc::collections::{BTreeMap as HashMap, BTreeSet as HashSet};
use core::fmt::Write as _;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use yomi_core::{
    EnumValue, Fixed, MAX_VALUE_DEPTH, MapData, Shared, StructShape, StructValue, Ty, TypeArg,
    TypeKind, Value, YomiType,
};

/// An error of `json::from_str` (`json::Error`).
#[derive(Debug, Clone, PartialEq, Eq, YomiType)]
#[yomi(namespace = "json")]
#[non_exhaustive]
pub struct Error {
    /// What went wrong.
    pub kind: ErrorKind,
    /// Where, in the path notation of the package (`items[0].name`; `""` for the whole document).
    pub path: String,
}

/// The kind of a [`Error`] (`json::ErrorKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "json")]
#[non_exhaustive]
pub enum ErrorKind {
    /// Not one valid JSON value.
    Syntax,
    /// The value read would be larger than the limit of one value.
    TooLarge,
    /// The document or the value read nests too deeply.
    TooDeep,
    /// A JSON value of another kind than the type wants.
    WrongType,
    /// A field without a default value is missing.
    MissingField,
    /// A variant name the `enum` does not have.
    UnknownVariant,
    /// A number outside the range of the type.
    OutOfRange,
    /// An object has the same key twice.
    DuplicateKey,
}

/// A parsed document. Objects keep their keys in order, repeated keys included (they are reported, not merged).
enum J {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl<'de> Deserialize<'de> for J {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(JVisitor)
    }
}

struct JVisitor;

impl<'de> Visitor<'de> for JVisitor {
    type Value = J;

    fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_unit<E>(self) -> Result<J, E> {
        Ok(J::Null)
    }
    fn visit_bool<E>(self, b: bool) -> Result<J, E> {
        Ok(J::Bool(b))
    }
    fn visit_i64<E>(self, n: i64) -> Result<J, E> {
        Ok(J::Int(n))
    }
    fn visit_u64<E>(self, n: u64) -> Result<J, E> {
        Ok(i64::try_from(n).map_or(J::UInt(n), J::Int))
    }
    fn visit_f64<E>(self, x: f64) -> Result<J, E> {
        Ok(J::Float(x))
    }
    fn visit_str<E>(self, s: &str) -> Result<J, E> {
        Ok(J::Str(s.to_string()))
    }
    fn visit_string<E>(self, s: String) -> Result<J, E> {
        Ok(J::Str(s))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<J, A::Error> {
        let mut out = Vec::new();
        while let Some(v) = seq.next_element()? {
            out.push(v);
        }
        Ok(J::Arr(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<J, A::Error> {
        let mut out = Vec::new();
        while let Some((k, v)) = map.next_entry::<String, J>()? {
            out.push((k, v));
        }
        Ok(J::Obj(out))
    }
}

/// A step of a path.
enum Seg<'a> {
    Key(&'a str),
    Index(usize),
}

/// Writes a path in the notation `json::get_str` reads.
fn path_text(segs: &[Seg<'_>]) -> String {
    let mut out = String::new();
    for seg in segs {
        push_seg(&mut out, seg);
    }
    out
}

fn push_seg(out: &mut String, seg: &Seg<'_>) {
    match seg {
        Seg::Index(n) => {
            let _ = write!(out, "[{n}]");
        }
        Seg::Key(k) if !k.is_empty() && !k.contains(['.', '[', ']', '"']) => {
            if !out.is_empty() {
                out.push('.');
            }
            out.push_str(k);
        }
        Seg::Key(k) => {
            let _ = write!(out, "[{}]", serde_json::Value::String((*k).to_string()));
        }
    }
}

type Fail = (ErrorKind, String);

fn fail(kind: ErrorKind, path: &[Seg<'_>]) -> Fail {
    (kind, path_text(path))
}

/// The first object (in document order) that has a key twice.
fn duplicate<'a>(j: &'a J, path: &mut Vec<Seg<'a>>) -> Option<Fail> {
    match j {
        J::Arr(items) => items.iter().enumerate().find_map(|(i, v)| {
            path.push(Seg::Index(i));
            let r = duplicate(v, path);
            path.pop();
            r
        }),
        J::Obj(entries) => {
            let mut seen = HashSet::new();
            for (k, v) in entries {
                path.push(Seg::Key(k));
                if !seen.insert(k.as_str()) {
                    return Some(fail(ErrorKind::DuplicateKey, path));
                }
                let r = duplicate(v, path);
                path.pop();
                if r.is_some() {
                    return r;
                }
            }
            None
        }
        _ => None,
    }
}

/// Reads `s` as a value of the type in `arg`.
pub(super) fn from_str(s: &str, arg: &TypeArg, max_bytes: usize) -> Result<Value, Error> {
    let err = |(kind, path): Fail| Error { kind, path };
    if super::nesting_exceeds_limit(s) {
        return Err(err((ErrorKind::TooDeep, String::new())));
    }
    let mut de = serde_json::Deserializer::from_str(s);
    de.disable_recursion_limit();
    let doc = J::deserialize(&mut de)
        .and_then(|j| de.end().map(|()| j))
        .map_err(|_| err((ErrorKind::Syntax, String::new())))?;
    if let Some(f) = duplicate(&doc, &mut Vec::new()) {
        return Err(err(f));
    }
    let mut dec = Decoder {
        arg,
        shapes: HashMap::new(),
    };
    let v = dec.value(&doc, arg.ty(), &mut Vec::new(), 1).map_err(err)?;
    if v.approx_bytes() > max_bytes {
        return Err(err((ErrorKind::TooLarge, String::new())));
    }
    Ok(v)
}

struct Decoder<'a> {
    arg: &'a TypeArg,
    shapes: HashMap<String, Shared<StructShape>>,
}

impl Decoder<'_> {
    fn value<'j>(
        &mut self,
        j: &'j J,
        ty: &Ty,
        path: &mut Vec<Seg<'j>>,
        depth: u32,
    ) -> Result<Value, Fail> {
        if depth > MAX_VALUE_DEPTH {
            return Err(fail(ErrorKind::TooDeep, path));
        }
        let wrong = |path: &[Seg<'_>]| fail(ErrorKind::WrongType, path);
        Ok(match (ty, j) {
            (Ty::Int, J::Int(n)) => Value::Int(*n),
            (Ty::Int, J::UInt(_)) => return Err(fail(ErrorKind::OutOfRange, path)),
            // An integer too large for `u64` is read as a float
            (Ty::Int, J::Float(x)) if x.fract() == 0.0 && x.abs() >= 9.223_372_036_854_776e18 => {
                return Err(fail(ErrorKind::OutOfRange, path));
            }
            (Ty::Float, J::Int(n)) => Value::Float(*n as f64),
            (Ty::Float, J::UInt(n)) => Value::Float(*n as f64),
            (Ty::Float, J::Float(x)) if x.is_finite() => Value::Float(*x),
            (Ty::Float, J::Float(_)) => return Err(fail(ErrorKind::OutOfRange, path)),
            (Ty::Fixed, J::Str(t)) => match Fixed::parse_decimal(t) {
                Some(x) => Value::Fixed(x),
                None if t.trim().parse::<f64>().is_ok() => {
                    return Err(fail(ErrorKind::OutOfRange, path));
                }
                None => return Err(wrong(path)),
            },
            (Ty::Fixed, J::Int(n)) => {
                Value::Fixed(Fixed::from_int(*n).ok_or_else(|| fail(ErrorKind::OutOfRange, path))?)
            }
            (Ty::Fixed, J::UInt(n)) => Value::Fixed(
                Fixed::from_f64(*n as f64).ok_or_else(|| fail(ErrorKind::OutOfRange, path))?,
            ),
            (Ty::Fixed, J::Float(x)) => {
                Value::Fixed(Fixed::from_f64(*x).ok_or_else(|| fail(ErrorKind::OutOfRange, path))?)
            }
            (Ty::Unit, J::Null) => Value::Unit,
            (Ty::Bool, J::Bool(b)) => Value::Bool(*b),
            (Ty::Str, J::Str(t)) => Value::Str(t.as_str().into()),
            (Ty::List(t), J::Arr(items)) => {
                let mut out = Vec::with_capacity(items.len());
                for (i, v) in items.iter().enumerate() {
                    path.push(Seg::Index(i));
                    out.push(self.value(v, t, path, depth + 1)?);
                    path.pop();
                }
                Value::List(out.into())
            }
            (Ty::Tuple(ts), J::Arr(items)) if items.len() == ts.len() => {
                let mut out = Vec::with_capacity(items.len());
                for (i, (v, t)) in items.iter().zip(ts.iter()).enumerate() {
                    path.push(Seg::Index(i));
                    out.push(self.value(v, t, path, depth + 1)?);
                    path.pop();
                }
                Value::tuple(out)
            }
            (Ty::Map(kt, vt), J::Obj(entries)) => {
                let mut pairs = Vec::with_capacity(entries.len());
                let mut ints = HashSet::new();
                for (k, v) in entries {
                    path.push(Seg::Key(k));
                    let key = match **kt {
                        Ty::Int => {
                            let n = int_key(k).ok_or_else(|| wrong(path))?;
                            if !ints.insert(n) {
                                return Err(fail(ErrorKind::DuplicateKey, path));
                            }
                            Value::Int(n)
                        }
                        _ => Value::Str(k.as_str().into()),
                    };
                    pairs.push((key, self.value(v, vt, path, depth + 1)?));
                    path.pop();
                }
                Value::Map(MapData::from_pairs(pairs))
            }
            (Ty::Option(_), J::Null) => Value::none(),
            (Ty::Option(t), _) => Value::some(self.value(j, t, path, depth + 1)?),
            (Ty::Result(t, e), J::Obj(entries)) if entries.len() == 1 => {
                let (k, v) = &entries[0];
                path.push(Seg::Key(k));
                let r = match k.as_str() {
                    "Ok" => Ok(self.value(v, t, path, depth + 1)?),
                    "Err" => Err(self.value(v, e, path, depth + 1)?),
                    _ => return Err(fail(ErrorKind::UnknownVariant, path)),
                };
                path.pop();
                Value::result(r)
            }
            (Ty::Struct(n, args), _) => self.struct_value(n, args, j, path, depth)?,
            (Ty::Enum(n, args), _) => self.enum_value(n, args, j, path, depth)?,
            _ => return Err(wrong(path)),
        })
    }

    fn struct_value<'j>(
        &mut self,
        name: &str,
        args: &[Ty],
        j: &'j J,
        path: &mut Vec<Seg<'j>>,
        depth: u32,
    ) -> Result<Value, Fail> {
        let arg = self.arg;
        let decl = arg
            .decl(name)
            .ok_or_else(|| fail(ErrorKind::WrongType, path))?;
        let TypeKind::Struct { fields } = &*decl.kind_with(args) else {
            return Err(fail(ErrorKind::WrongType, path));
        };
        let values = if is_tuple_struct(fields.iter().map(|(f, _)| f.as_ref())) {
            let types: Vec<&Ty> = fields.iter().map(|(_, t)| t).collect();
            match (types.as_slice(), j) {
                ([t], _) => vec![self.value(j, t, path, depth + 1)?],
                (ts, J::Arr(items)) if items.len() == ts.len() => {
                    self.items(items, ts, path, depth)?
                }
                _ => return Err(fail(ErrorKind::WrongType, path)),
            }
        } else {
            let J::Obj(entries) = j else {
                return Err(fail(ErrorKind::WrongType, path));
            };
            self.fields(fields, entries, |f| arg.field_default(name, f), path, depth)?
        };
        let shape = self
            .shapes
            .entry(name.to_string())
            .or_insert_with(|| StructShape::new(name, fields.iter().map(|(f, _)| f.to_string())))
            .clone();
        Ok(Value::Struct(yomi_core::Shared::new(StructValue::new(
            shape, values,
        ))))
    }

    /// The elements of an array, one for each type.
    fn items<'j>(
        &mut self,
        items: &'j [J],
        types: &[&Ty],
        path: &mut Vec<Seg<'j>>,
        depth: u32,
    ) -> Result<Vec<Value>, Fail> {
        let mut out = Vec::with_capacity(types.len());
        for (i, (item, t)) in items.iter().zip(types).enumerate() {
            path.push(Seg::Index(i));
            out.push(self.value(item, t, path, depth + 1)?);
            path.pop();
        }
        Ok(out)
    }

    /// The values of named fields read from an object: a missing field takes `default`, or `None` for an `Option`.
    fn fields<'j, 'd>(
        &mut self,
        fields: &[(Shared<str>, Ty)],
        entries: &'j [(String, J)],
        default: impl Fn(&str) -> Option<&'d Value>,
        path: &mut Vec<Seg<'j>>,
        depth: u32,
    ) -> Result<Vec<Value>, Fail> {
        let mut values = Vec::with_capacity(fields.len());
        for (f, t) in fields {
            match entries.iter().find(|(k, _)| **k == **f) {
                Some((k, v)) => {
                    path.push(Seg::Key(k));
                    values.push(self.value(v, t, path, depth + 1)?);
                    path.pop();
                }
                None => match (default(f), t) {
                    (Some(v), _) => values.push(v.clone()),
                    (None, Ty::Option(_)) => values.push(Value::none()),
                    (None, _) => {
                        let mut at = path_text(path);
                        push_seg(&mut at, &Seg::Key(f));
                        return Err((ErrorKind::MissingField, at));
                    }
                },
            }
        }
        Ok(values)
    }

    fn enum_value<'j>(
        &mut self,
        name: &str,
        args: &[Ty],
        j: &'j J,
        path: &mut Vec<Seg<'j>>,
        depth: u32,
    ) -> Result<Value, Fail> {
        let decl = self
            .arg
            .decl(name)
            .ok_or_else(|| fail(ErrorKind::WrongType, path))?;
        let TypeKind::Enum { variants } = &*decl.kind_with(args) else {
            return Err(fail(ErrorKind::WrongType, path));
        };
        let find = |v: &str, path: &[Seg<'_>]| {
            variants
                .iter()
                .find(|d| *d.name() == *v)
                .ok_or_else(|| fail(ErrorKind::UnknownVariant, path))
        };
        let (variant, values) = match j {
            J::Str(v) => {
                let d = find(v, path)?;
                if !d.args().is_empty() {
                    return Err(fail(ErrorKind::WrongType, path));
                }
                (v, Vec::new())
            }
            J::Obj(entries) if entries.len() == 1 => {
                let (v, inner) = &entries[0];
                path.push(Seg::Key(v));
                let d = find(v, path)?;
                let types: Vec<&Ty> = d.args().iter().collect();
                let values = match (&d.field_names(), types.as_slice(), inner) {
                    (_, [], _) => return Err(fail(ErrorKind::WrongType, path)),
                    (Some(names), _, J::Obj(entries)) => {
                        let fields: Vec<(Shared<str>, Ty)> = names
                            .iter()
                            .cloned()
                            .zip(d.args().iter().cloned())
                            .collect();
                        let values = self.fields(&fields, entries, |_| None, path, depth)?;
                        path.pop();
                        return Ok(Value::Enum(yomi_core::Shared::new(EnumValue::named(
                            name,
                            v.as_str(),
                            names.iter().map(|n| &**n).zip(values),
                        ))));
                    }
                    (Some(_), _, _) => return Err(fail(ErrorKind::WrongType, path)),
                    (None, [t], _) => vec![self.value(inner, t, path, depth + 1)?],
                    (None, ts, J::Arr(items)) if items.len() == ts.len() => {
                        self.items(items, ts, path, depth)?
                    }
                    _ => return Err(fail(ErrorKind::WrongType, path)),
                };
                path.pop();
                (v, values)
            }
            _ => return Err(fail(ErrorKind::WrongType, path)),
        };
        Ok(Value::Enum(yomi_core::Shared::new(EnumValue::new(
            name,
            variant.as_str(),
            values,
        ))))
    }
}

/// A key of `map<int, V>`: the integer notation of JSON (`-12`), within `i64`.
fn int_key(k: &str) -> Option<i64> {
    let digits = k.strip_prefix('-').unwrap_or(k);
    let leading_zero = digits.len() > 1 && digits.starts_with('0');
    if digits.is_empty() || leading_zero || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    k.parse().ok()
}

/// Writes a value as JSON. `indent` is `Some(level)` for the pretty form (two spaces per level).
pub(super) fn write(v: &Value, pretty: bool) -> String {
    let mut out = String::new();
    write_value(v, pretty.then_some(0), &mut out);
    out
}

fn write_str(s: &str, out: &mut String) {
    out.push_str(&serde_json::Value::String(s.to_string()).to_string());
}

fn newline(indent: Option<usize>, out: &mut String) {
    if let Some(level) = indent {
        out.push('\n');
        for _ in 0..level {
            out.push_str("  ");
        }
    }
}

/// Writes `[a, b]` or `{"k": v}`, one item per line in the pretty form.
fn write_seq<T>(
    (open, close): (char, char),
    items: impl ExactSizeIterator<Item = T>,
    indent: Option<usize>,
    out: &mut String,
    mut each: impl FnMut(T, Option<usize>, &mut String),
) {
    out.push(open);
    if items.len() == 0 {
        out.push(close);
        return;
    }
    let inner = indent.map(|l| l + 1);
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push(',');
        }
        newline(inner, out);
        each(item, inner, out);
    }
    newline(indent, out);
    out.push(close);
}

fn write_entry(key: &str, v: &Value, indent: Option<usize>, out: &mut String) {
    write_str(key, out);
    out.push(':');
    if indent.is_some() {
        out.push(' ');
    }
    write_value(v, indent, out);
}

fn write_value(v: &Value, indent: Option<usize>, out: &mut String) {
    match v {
        Value::Int(n) => {
            let _ = write!(out, "{n}");
        }
        Value::Float(x) => out.push_str(&serde_json::Value::from(*x).to_string()),
        Value::Fixed(x) => write_str(&x.to_string(), out),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Str(s) => write_str(s, out),
        Value::List(items) => {
            write_seq(('[', ']'), items.iter(), indent, out, |x, i, o| {
                write_value(&x, i, o);
            });
        }
        Value::Tuple(t) => {
            write_seq(('[', ']'), t.values().iter(), indent, out, |x, i, o| {
                write_value(x, i, o);
            });
        }
        Value::Map(entries) => {
            write_seq(('{', '}'), entries.iter(), indent, out, |(k, x), i, o| {
                let key = match k {
                    Value::Str(s) => s.to_string(),
                    other => other.to_text(),
                };
                write_entry(&key, x, i, o);
            });
        }
        Value::Unit => out.push_str("null"),
        Value::Option(o) => match o.get() {
            None => out.push_str("null"),
            Some(x) => write_value(x, indent, out),
        },
        Value::Result(r) => {
            let (k, x) = match r.get() {
                Ok(x) => ("Ok", x),
                Err(x) => ("Err", x),
            };
            write_seq(('{', '}'), core::iter::once(()), indent, out, |(), i, o| {
                write_entry(k, x, i, o);
            });
        }
        // A tuple struct (fields named by position): one field is its value, more are an array (serde's newtype and tuple
        // structs)
        Value::Struct(st) if is_tuple_struct(st.fields().map(|(n, _)| n)) => match st.values() {
            [x] => write_value(x, indent, out),
            xs => write_seq(('[', ']'), xs.iter(), indent, out, write_value),
        },
        Value::Struct(st) => {
            write_seq(('{', '}'), st.fields(), indent, out, |(k, x), i, o| {
                write_entry(k, x, i, o);
            });
        }
        Value::Enum(e) => {
            if e.args().is_empty() {
                write_str(e.variant(), out);
                return;
            }
            write_seq(('{', '}'), core::iter::once(()), indent, out, |(), i, o| {
                write_str(e.variant(), o);
                o.push(':');
                if i.is_some() {
                    o.push(' ');
                }
                match (e.field_names(), e.args()) {
                    (Some(names), xs) => {
                        let pairs = names.iter().zip(xs);
                        write_seq(('{', '}'), pairs, i, o, |(k, x), i, o| {
                            write_entry(k, x, i, o)
                        });
                    }
                    (None, [x]) => write_value(x, i, o),
                    (None, xs) => write_seq(('[', ']'), xs.iter(), i, o, write_value),
                }
            });
        }
        // Not `Serializable`: the compiler does not let them through
        _ => out.push_str("null"),
    }
}

/// Whether the field names are those of a tuple struct (`0`, `1`, …).
fn is_tuple_struct<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let mut n = 0;
    for (i, name) in names.enumerate() {
        if name != i.to_string() {
            return false;
        }
        n += 1;
    }
    n > 0
}

/// The type `json::Error`, for the registration.
pub(super) fn error_ty() -> Ty {
    Error::ty()
}
