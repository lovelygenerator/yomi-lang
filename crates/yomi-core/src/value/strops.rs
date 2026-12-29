//! The built-in methods of `str` (`s.len()`, `s.contains(x)`, …). Lengths and positions are in bytes of UTF-8, as in
//! Rust; matching compares code points. Characters as they appear (grapheme clusters; [`crate::text`]) are
//! `s.graphemes()`.

use crate::prelude::*;
use crate::value::OptionValue;

use crate::value::{ListData, Ty, Value};

/// A failure of a `str` method (made into a runtime error by the VM).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StrError {
    /// An empty separator or pattern (`empty_pattern`).
    EmptyPattern { method: &'static str },
    /// A negative count (`invalid_count`).
    InvalidCount { method: &'static str, value: i64 },
    /// The result would exceed the size limit (`value_too_large`).
    TooLarge,
    /// A byte position outside the string or inside a `char` (`str_index`).
    Index { index: i64, len: i64 },
    /// An argument of another type than the method takes (a broken program read from bytes; `corrupt_program`).
    Corrupt,
}

/// A method of `str`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum StrMethod {
    Len,
    IsEmpty,
    Contains,
    StartsWith,
    EndsWith,
    Find,
    Trim,
    TrimStart,
    TrimEnd,
    Split,
    Replace,
    Repeat,
    ToAsciiUppercase,
    ToAsciiLowercase,
    ToUppercase,
    ToLowercase,
    /// The `char`s as a `list<char>` (the compiler wraps it into an `Iter<char>`).
    Chars,
    SplitN,
    SplitWhitespace,
    Lines,
    StripPrefix,
    StripSuffix,
    RFind,
    /// `parse()` into an `int`, `float`, `fixed` or `bool` (the compiler picks one from the expected type).
    ParseInt,
    ParseFloat,
    ParseFixed,
    ParseBool,
    /// The characters as they appear (grapheme clusters) as a `list<str>` (the compiler wraps it into an `Iter<str>`).
    Graphemes,
    /// Whether a byte position is at the start or the end of a `char` (as in Rust).
    IsCharBoundary,
    /// The `char`s with their byte positions as a `list<(int, char)>` (the compiler wraps it into an `Iter`).
    CharIndices,
    SplitAt,
}

/// (name, method, parameter types, return type).
pub(crate) type StrSig = (&'static str, StrMethod, &'static [Ty], fn() -> Ty);

/// The methods of `str`. `chars` returns `Iter<char>` and `graphemes` `Iter<str>` to scripts.
pub(crate) const STR_METHODS: &[StrSig] = &[
    ("len", StrMethod::Len, &[], || Ty::Int),
    ("is_empty", StrMethod::IsEmpty, &[], || Ty::Bool),
    ("contains", StrMethod::Contains, &[Ty::Str], || Ty::Bool),
    ("starts_with", StrMethod::StartsWith, &[Ty::Str], || {
        Ty::Bool
    }),
    ("ends_with", StrMethod::EndsWith, &[Ty::Str], || Ty::Bool),
    ("find", StrMethod::Find, &[Ty::Str], || Ty::option(Ty::Int)),
    ("trim", StrMethod::Trim, &[], || Ty::Str),
    ("trim_start", StrMethod::TrimStart, &[], || Ty::Str),
    ("trim_end", StrMethod::TrimEnd, &[], || Ty::Str),
    ("split", StrMethod::Split, &[Ty::Str], || Ty::list(Ty::Str)),
    ("replace", StrMethod::Replace, &[Ty::Str, Ty::Str], || {
        Ty::Str
    }),
    ("repeat", StrMethod::Repeat, &[Ty::Int], || Ty::Str),
    (
        "to_ascii_uppercase",
        StrMethod::ToAsciiUppercase,
        &[],
        || Ty::Str,
    ),
    (
        "to_ascii_lowercase",
        StrMethod::ToAsciiLowercase,
        &[],
        || Ty::Str,
    ),
    ("to_uppercase", StrMethod::ToUppercase, &[], || Ty::Str),
    ("to_lowercase", StrMethod::ToLowercase, &[], || Ty::Str),
    ("chars", StrMethod::Chars, &[], || Ty::list(Ty::Char)),
    ("graphemes", StrMethod::Graphemes, &[], || Ty::list(Ty::Str)),
    ("splitn", StrMethod::SplitN, &[Ty::Int, Ty::Str], || {
        Ty::list(Ty::Str)
    }),
    ("split_whitespace", StrMethod::SplitWhitespace, &[], || {
        Ty::list(Ty::Str)
    }),
    ("lines", StrMethod::Lines, &[], || Ty::list(Ty::Str)),
    ("strip_prefix", StrMethod::StripPrefix, &[Ty::Str], || {
        Ty::option(Ty::Str)
    }),
    ("strip_suffix", StrMethod::StripSuffix, &[Ty::Str], || {
        Ty::option(Ty::Str)
    }),
    ("rfind", StrMethod::RFind, &[Ty::Str], || {
        Ty::option(Ty::Int)
    }),
    (
        "is_char_boundary",
        StrMethod::IsCharBoundary,
        &[Ty::Int],
        || Ty::Bool,
    ),
    ("char_indices", StrMethod::CharIndices, &[], || {
        Ty::list(Ty::Tuple(vec![Ty::Int, Ty::Char].into()))
    }),
    ("split_at", StrMethod::SplitAt, &[Ty::Int], || {
        Ty::Tuple(vec![Ty::Str, Ty::Str].into())
    }),
];

/// Whether the argument `i` (from 0, without the receiver) of `op` is a pattern, which can be a `str` or a `char` (as in
/// Rust).
pub(crate) fn pattern_arg(op: StrMethod, i: usize) -> bool {
    use StrMethod as M;
    match op {
        M::Contains
        | M::StartsWith
        | M::EndsWith
        | M::Find
        | M::RFind
        | M::Split
        | M::Replace
        | M::StripPrefix
        | M::StripSuffix => i == 0,
        M::SplitN => i == 1,
        _ => false,
    }
}

/// The result of `parse()`: `Ok(value)` or `Err(())`.
fn parsed(v: Option<Value>) -> Value {
    Value::result(v.ok_or(Value::Unit))
}

/// Reads a decimal number: at most one leading sign, digits, a decimal point and an exponent (`1.5`, `.5`, `2.`, `1e3`).
/// Names such as `inf` and `NaN`, and results that are not finite, are `None`. `-0.0` becomes `0.0`.
fn parse_float(s: &str) -> Option<f64> {
    let ok = s.bytes().any(|b| b.is_ascii_digit())
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'));
    let x = s.parse::<f64>().ok().filter(|x| ok && x.is_finite())?;
    Some(if x == 0.0 { 0.0 } else { x })
}

/// The `parse()` method for the type `t` (the `T` of the expected `Result<T, ()>`).
pub(crate) fn parse_method(t: &Ty) -> Option<StrMethod> {
    Some(match t {
        Ty::Int => StrMethod::ParseInt,
        Ty::Float => StrMethod::ParseFloat,
        Ty::Fixed => StrMethod::ParseFixed,
        Ty::Bool => StrMethod::ParseBool,
        _ => return None,
    })
}

/// The number of arguments (without the receiver).
pub(crate) fn arity(op: StrMethod) -> usize {
    STR_METHODS
        .iter()
        .find(|(_, m, ..)| *m == op)
        .map_or(0, |(_, _, params, _)| params.len())
}

/// Runs a method. `vals[0]` is the receiver. Results larger than `max_bytes` are refused before they are built.
pub(crate) fn apply(op: StrMethod, vals: &[Value], max_bytes: usize) -> Result<Value, StrError> {
    // A pattern argument can be a `char` (`s.split(',')`); it is matched as its text
    let held: Vec<Option<String>> = vals
        .iter()
        .map(|v| match v {
            Value::Char(c) => Some(c.to_string()),
            _ => None,
        })
        .collect();
    let s = |i: usize| match (vals.get(i), held.get(i)) {
        (Some(Value::Str(s)), _) => Ok(s.as_str()),
        (_, Some(Some(c))) => Ok(c.as_str()),
        _ => Err(StrError::Corrupt),
    };
    let text = |t: &str| Value::Str(t.into());
    let this = s(0)?;
    Ok(match op {
        StrMethod::Len => Value::Int(this.len() as i64),
        StrMethod::IsEmpty => Value::Bool(this.is_empty()),
        StrMethod::Contains => Value::Bool(this.contains(s(1)?)),
        StrMethod::StartsWith => Value::Bool(this.starts_with(s(1)?)),
        StrMethod::EndsWith => Value::Bool(this.ends_with(s(1)?)),
        StrMethod::Find => Value::Option(OptionValue(
            this.find(s(1)?)
                .map(|at| Shared::new(Value::Int(at as i64))),
        )),
        StrMethod::RFind => Value::Option(OptionValue(
            this.rfind(s(1)?)
                .map(|at| Shared::new(Value::Int(at as i64))),
        )),
        StrMethod::IsCharBoundary => {
            let Some(&Value::Int(i)) = vals.get(1) else {
                return Err(StrError::Corrupt);
            };
            Value::Bool(usize::try_from(i).is_ok_and(|i| this.is_char_boundary(i)))
        }
        StrMethod::CharIndices => Value::List(
            this.char_indices()
                .map(|(i, c)| Value::tuple(vec![Value::Int(i as i64), Value::Char(c)]))
                .collect::<ListData>(),
        ),
        StrMethod::SplitAt => {
            let Some(&Value::Int(i)) = vals.get(1) else {
                return Err(StrError::Corrupt);
            };
            let len = this.len() as i64;
            let Some(at) = usize::try_from(i)
                .ok()
                .filter(|&at| this.is_char_boundary(at))
            else {
                return Err(StrError::Index { index: i, len });
            };
            let (a, b) = this.split_at(at);
            Value::tuple(vec![text(a), text(b)])
        }
        StrMethod::ParseInt => parsed(this.parse::<i64>().ok().map(Value::Int)),
        StrMethod::ParseFloat => parsed(parse_float(this).map(Value::Float)),
        StrMethod::ParseFixed => parsed(crate::value::Fixed::parse_decimal(this).map(Value::Fixed)),
        StrMethod::ParseBool => parsed(match this {
            "true" => Some(Value::Bool(true)),
            "false" => Some(Value::Bool(false)),
            _ => None,
        }),
        StrMethod::Trim => text(this.trim()),
        StrMethod::TrimStart => text(this.trim_start()),
        StrMethod::TrimEnd => text(this.trim_end()),
        StrMethod::Split => {
            let sep = s(1)?;
            if sep.is_empty() {
                return Err(StrError::EmptyPattern { method: "split" });
            }
            Value::List(this.split(sep).map(text).collect::<ListData>())
        }
        StrMethod::Replace => {
            let (from, to) = (s(1)?, s(2)?);
            if from.is_empty() {
                return Err(StrError::EmptyPattern { method: "replace" });
            }
            let count = this.matches(from).count();
            let size =
                (this.len() - count * from.len()).checked_add(count.saturating_mul(to.len()));
            if size.is_none_or(|n| n > max_bytes) {
                return Err(StrError::TooLarge);
            }
            text(&this.replace(from, to))
        }
        StrMethod::Repeat => {
            let Some(&Value::Int(n)) = vals.get(1) else {
                return Err(StrError::Corrupt);
            };
            let Ok(n) = usize::try_from(n) else {
                return Err(StrError::InvalidCount {
                    method: "repeat",
                    value: n,
                });
            };
            if this.len().checked_mul(n).is_none_or(|b| b > max_bytes) {
                return Err(StrError::TooLarge);
            }
            text(&this.repeat(n))
        }
        StrMethod::ToAsciiUppercase => text(&this.to_ascii_uppercase()),
        StrMethod::ToAsciiLowercase => text(&this.to_ascii_lowercase()),
        StrMethod::ToUppercase | StrMethod::ToLowercase => {
            let changed = if op == StrMethod::ToUppercase {
                this.to_uppercase()
            } else {
                this.to_lowercase()
            };
            if changed.len() > max_bytes {
                return Err(StrError::TooLarge);
            }
            text(&changed)
        }
        StrMethod::Chars => Value::List(this.chars().map(Value::Char).collect::<ListData>()),
        StrMethod::Graphemes => {
            Value::List(crate::text::graphemes(this).map(text).collect::<ListData>())
        }
        StrMethod::SplitN => {
            let Some(&Value::Int(n)) = vals.get(1) else {
                return Err(StrError::Corrupt);
            };
            let Ok(n) = usize::try_from(n) else {
                return Err(StrError::InvalidCount {
                    method: "splitn",
                    value: n,
                });
            };
            let sep = s(2)?;
            if sep.is_empty() {
                return Err(StrError::EmptyPattern { method: "splitn" });
            }
            Value::List(this.splitn(n, sep).map(text).collect::<ListData>())
        }
        StrMethod::SplitWhitespace => {
            Value::List(this.split_whitespace().map(text).collect::<ListData>())
        }
        StrMethod::Lines => Value::List(this.lines().map(text).collect::<ListData>()),
        StrMethod::StripPrefix => Value::Option(OptionValue(
            this.strip_prefix(s(1)?).map(|t| Shared::new(text(t))),
        )),
        StrMethod::StripSuffix => Value::Option(OptionValue(
            this.strip_suffix(s(1)?).map(|t| Shared::new(text(t))),
        )),
    })
}
