//! Reading a JSON text into a tree: [`J`], which keeps everything the document has (for the typed reading), and [`Doc`],
//! what the path functions look into and write.

use crate::prelude::*;

use alloc::borrow::Cow;
use alloc::collections::BTreeMap;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Number;

/// A parsed document. Objects keep their keys in order, repeated keys included.
pub(super) enum J {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    /// A number outside the range of `f64`, as written.
    Huge(String),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

/// Parses a document. `None` when it is not one valid JSON value. The caller checks the nesting first, so that
/// `serde_json`'s own limit (one level lower) is switched off.
pub(super) fn read(s: &str) -> Option<J> {
    let (s, mut huge) = readable(s);
    let mut de = serde_json::Deserializer::from_str(&s);
    de.disable_recursion_limit();
    let mut j = J::deserialize(&mut de).ok()?;
    de.end().ok()?;
    if !huge.is_empty() {
        // Taken from the end, so the first is last
        huge.reverse();
        put_huge(&mut j, &mut 0, &mut huge);
    }
    Some(j)
}

/// `s` as `serde_json` can read it with the meaning of the package. The integer `-0` is written as `0` (it would be read
/// as the float `-0.0`), and a number outside the range of `f64`, which would make the whole document invalid, as `0`;
/// those numbers are returned with how many numbers come before each.
fn readable(s: &str) -> (Cow<'_, str>, Vec<(usize, String)>) {
    let b = s.as_bytes();
    let mut out = String::new();
    let mut huge = Vec::new();
    let (mut i, mut copied, mut in_str, mut numbers) = (0, 0, false, 0);
    while i < b.len() {
        match b[i] {
            b'\\' if in_str => i += 1,
            b'"' => in_str = !in_str,
            b'-' | b'0'..=b'9' if !in_str => {
                let len = b[i..]
                    .iter()
                    .take_while(|c| matches!(c, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E'))
                    .count();
                let number = &s[i..i + len];
                let is_huge = is_huge(number);
                if is_huge {
                    huge.push((numbers, number.to_string()));
                }
                if is_huge || number == "-0" {
                    out.push_str(&s[copied..i]);
                    out.push('0');
                    copied = i + len;
                }
                numbers += 1;
                i += len;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    if copied == 0 {
        return (Cow::Borrowed(s), huge);
    }
    out.push_str(&s[copied..]);
    (Cow::Owned(out), huge)
}

/// Whether `s` is a JSON number too large for `f64`.
fn is_huge(s: &str) -> bool {
    // The largest `f64` has 309 digits
    let may = s.len() > 308 || s.contains(['e', 'E']);
    may && is_number(s) && s.parse::<f64>().is_ok_and(f64::is_infinite)
}

/// Whether `s` is a number in the notation of JSON.
fn is_number(s: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let s = s.strip_prefix('-').unwrap_or(s);
    let (s, exponent) = match s.split_once(['e', 'E']) {
        Some((s, e)) => (s, Some(e)),
        None => (s, None),
    };
    let (int, fraction) = match s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (s, None),
    };
    digits(int)
        && (int == "0" || !int.starts_with('0'))
        && fraction.is_none_or(digits)
        && exponent.is_none_or(|e| digits(e.strip_prefix(['+', '-']).unwrap_or(e)))
}

/// Puts the numbers of `huge` (the next one last) in their places. `seen` counts the numbers before `j`.
fn put_huge(j: &mut J, seen: &mut usize, huge: &mut Vec<(usize, String)>) {
    match j {
        J::Int(_) | J::UInt(_) | J::Float(_) | J::Huge(_) => {
            if let Some((_, number)) = huge.pop_if(|(at, _)| *at == *seen) {
                *j = J::Huge(number);
            }
            *seen += 1;
        }
        J::Arr(items) => {
            for v in items {
                put_huge(v, seen, huge);
            }
        }
        J::Obj(entries) => {
            for (_, v) in entries {
                put_huge(v, seen, huge);
            }
        }
        J::Null | J::Bool(_) | J::Str(_) => {}
    }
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

/// A document of the path functions. Of repeated keys the last one stays.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Doc {
    Null,
    Bool(bool),
    Number(Number),
    /// A number outside the range of `f64`, as written.
    Huge(String),
    String(String),
    Array(Vec<Doc>),
    Object(BTreeMap<String, Doc>),
}

impl From<J> for Doc {
    fn from(j: J) -> Doc {
        match j {
            J::Null => Doc::Null,
            J::Bool(b) => Doc::Bool(b),
            J::Int(n) => Doc::Number(n.into()),
            J::UInt(n) => Doc::Number(n.into()),
            // Never infinite: such a number is `Huge`
            J::Float(x) => Number::from_f64(x).map_or(Doc::Null, Doc::Number),
            J::Huge(n) => Doc::Huge(n),
            J::Str(s) => Doc::String(s),
            J::Arr(items) => Doc::Array(items.into_iter().map(Doc::from).collect()),
            J::Obj(entries) => {
                Doc::Object(entries.into_iter().map(|(k, v)| (k, v.into())).collect())
            }
        }
    }
}

impl Doc {
    pub(super) fn as_object(&self) -> Option<&BTreeMap<String, Doc>> {
        match self {
            Doc::Object(o) => Some(o),
            _ => None,
        }
    }

    pub(super) fn as_object_mut(&mut self) -> Option<&mut BTreeMap<String, Doc>> {
        match self {
            Doc::Object(o) => Some(o),
            _ => None,
        }
    }

    pub(super) fn as_array(&self) -> Option<&Vec<Doc>> {
        match self {
            Doc::Array(a) => Some(a),
            _ => None,
        }
    }

    pub(super) fn as_array_mut(&mut self) -> Option<&mut Vec<Doc>> {
        match self {
            Doc::Array(a) => Some(a),
            _ => None,
        }
    }

    pub(super) fn as_i64(&self) -> Option<i64> {
        match self {
            Doc::Number(n) => n.as_i64(),
            _ => None,
        }
    }

    pub(super) fn as_f64(&self) -> Option<f64> {
        match self {
            Doc::Number(n) => n.as_f64(),
            _ => None,
        }
    }

    pub(super) fn as_bool(&self) -> Option<bool> {
        match self {
            Doc::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The number of arrays and objects around the deepest value.
    pub(super) fn depth(&self) -> usize {
        match self {
            Doc::Array(a) => 1 + a.iter().map(Doc::depth).max().unwrap_or(0),
            Doc::Object(o) => 1 + o.values().map(Doc::depth).max().unwrap_or(0),
            _ => 0,
        }
    }

    /// Writes the document in the compact form, with the keys in order.
    pub(super) fn write(&self, out: &mut String) {
        match self {
            Doc::Null => out.push_str("null"),
            Doc::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Doc::Number(n) => out.push_str(&n.to_string()),
            Doc::Huge(n) => out.push_str(n),
            Doc::String(s) => write_str(s, out),
            Doc::Array(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    v.write(out);
                }
                out.push(']');
            }
            Doc::Object(o) => {
                out.push('{');
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_str(k, out);
                    out.push(':');
                    v.write(out);
                }
                out.push('}');
            }
        }
    }
}

/// Writes a string literal.
pub(super) fn write_str(s: &str, out: &mut String) {
    out.push_str(&serde_json::Value::String(s.to_string()).to_string());
}
