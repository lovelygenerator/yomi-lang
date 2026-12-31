//! VM: the built-in `list` and `map` methods that make a new value ([`ListOp`]).

use crate::value::OptionValue;

use crate::base::ops::{ListOp, NumKind};
use crate::vm::run::regexec::list_cost;
use crate::vm::*;

/// `s[a..b]` and `s[a..]` of a `str`: the bytes from `a` to before `b` (as in Rust). A position outside the string or
/// inside a `char` is `str_index`. The cost is that of building a string (bytes ÷ 64).
fn str_slice(text: &str, op: ListOp, b: &Value) -> Result<(Value, u64), VmErrorKind> {
    let len = text.len() as i64;
    let (start, end) = if op == ListOp::Slice {
        let Some(bounds) = range_bounds(b) else {
            return Err(VmErrorKind::CorruptProgram);
        };
        bounds
    } else {
        (count_arg(b)?, len)
    };
    let bad = |i: i64| usize::try_from(i).map_or(true, |i| !text.is_char_boundary(i));
    for index in [start, end] {
        if bad(index) {
            return Err(VmErrorKind::StrIndex { index, len });
        }
    }
    if start > end {
        return Err(VmErrorKind::StrIndex { index: start, len });
    }
    let part = &text[start as usize..end as usize];
    Ok((Value::Str(part.into()), part.len() as u64 / 64))
}

/// The result of `op` on the receiver `a` (and the argument `b` for those that take one), with its cost (elements ÷ 16).
/// Strings longer than `max_bytes` are refused before they are built.
pub(in crate::vm) fn apply(
    op: ListOp,
    a: &Value,
    b: &Value,
    max_bytes: usize,
) -> Result<(Value, u64), VmErrorKind> {
    if let (ListOp::Entries, Value::Map(m)) = (op, a) {
        let pairs: ListData = m
            .iter()
            .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
            .collect();
        return Ok((Value::List(pairs), made_cost(m.len())));
    }
    if let Some((start, end)) = range_bounds(a) {
        let v = match op {
            ListOp::RangeLen => Value::Int(end.saturating_sub(start).max(0)),
            ListOp::RangeIsEmpty => Value::Bool(start >= end),
            _ => Value::Bool((start..end).contains(&count_arg(b)?)),
        };
        return Ok((v, 0));
    }
    if let (Value::Str(text), ListOp::Slice | ListOp::SliceFrom) = (a, op) {
        return str_slice(text, op, b);
    }
    if matches!(op, ListOp::GetSlice | ListOp::GetSliceFrom) {
        let exact = if op == ListOp::GetSlice {
            ListOp::Slice
        } else {
            ListOp::SliceFrom
        };
        let part = apply(exact, a, b, max_bytes).ok();
        let cost = part.as_ref().map_or(0, |p| p.1);
        let v = Value::Option(OptionValue(part.map(|p| Shared::new(p.0))));
        return Ok((v, cost));
    }
    let Value::List(xs) = a else {
        return Err(VmErrorKind::CorruptProgram);
    };
    if op == ListOp::Slice {
        let Some((start, end)) = range_bounds(b) else {
            return Err(VmErrorKind::CorruptProgram);
        };
        let len = xs.len() as i64;
        if start > end || end > len || start < 0 {
            let index = if start > end || start < 0 { start } else { end };
            return Err(VmErrorKind::IndexOutOfRange { index, len });
        }
        let part = xs.as_slice()[start as usize..end as usize].to_vec();
        return Ok((Value::List(part.into()), part_cost(end - start)));
    }
    if op == ListOp::SliceFrom {
        let (start, len) = (count_arg(b)?, xs.len() as i64);
        if start < 0 || start > len {
            return Err(VmErrorKind::IndexOutOfRange { index: start, len });
        }
        let part = xs.as_slice()[start as usize..].to_vec();
        return Ok((Value::List(part.into()), part_cost(len - start)));
    }
    let cost = xs.len() as u64 / 16;
    let list = |items: Vec<Value>| Value::List(items.into());
    let opt = |v: Option<&Value>| Value::Option(OptionValue(v.map(|v| Shared::new(v.clone()))));
    let v = match op {
        // Reading one element does not grow with the list
        ListOp::First => return Ok((opt(xs.as_slice().first()), 0)),
        ListOp::Last => return Ok((opt(xs.as_slice().last()), 0)),
        ListOp::Get => {
            let i = usize::try_from(count_arg(b)?).ok();
            return Ok((opt(i.and_then(|i| xs.at(i))), 0));
        }
        ListOp::Enumerate => {
            let pairs = xs
                .as_slice()
                .iter()
                .enumerate()
                .map(|(i, x)| Value::tuple(vec![Value::Int(i as i64), x.clone()]))
                .collect();
            return Ok((list(pairs), made_cost(xs.len())));
        }
        ListOp::Zip => {
            let Value::List(ys) = b else {
                return Err(VmErrorKind::CorruptProgram);
            };
            let pairs = xs
                .as_slice()
                .iter()
                .zip(ys.as_slice().iter())
                .map(|(x, y)| Value::tuple(vec![x.clone(), y.clone()]))
                .collect();
            return Ok((list(pairs), cost.max(made_cost(xs.len().min(ys.len())))));
        }
        ListOp::Unzip => {
            let (mut l, mut r) = (Vec::with_capacity(xs.len()), Vec::with_capacity(xs.len()));
            for p in xs.as_slice() {
                let Value::Tuple(t) = p else {
                    return Err(VmErrorKind::CorruptProgram);
                };
                let [a, b] = t.values() else {
                    return Err(VmErrorKind::CorruptProgram);
                };
                l.push(a.clone());
                r.push(b.clone());
            }
            Value::tuple(vec![list(l), list(r)])
        }
        ListOp::Take | ListOp::Skip => {
            let n = non_negative(method_name(op), b)?.min(xs.len());
            if op == ListOp::Take {
                list(xs.as_slice()[..n].to_vec())
            } else {
                list(xs.as_slice()[n..].to_vec())
            }
        }
        ListOp::Chunks | ListOp::Windows => {
            let n = count_arg(b)?;
            if n <= 0 {
                return Err(VmErrorKind::InvalidCount {
                    method: method_name(op),
                    value: n,
                });
            }
            let n = usize::try_from(n).unwrap_or(usize::MAX);
            let parts: Vec<Value> = if op == ListOp::Chunks {
                xs.as_slice().chunks(n).map(|c| list(c.to_vec())).collect()
            } else {
                xs.as_slice().windows(n).map(|c| list(c.to_vec())).collect()
            };
            let copied = parts.len() as u64 * n.min(xs.len()) as u64 / 16;
            let cost = cost + copied + made_cost(parts.len());
            return Ok((list(parts), cost));
        }
        ListOp::Flatten => {
            let mut out = Vec::new();
            for x in xs.as_slice() {
                match x {
                    Value::List(inner) => out.extend(inner.as_slice().iter().cloned()),
                    Value::Option(OptionValue(Some(v))) => out.push((**v).clone()),
                    Value::Option(OptionValue(None)) => {}
                    _ => return Err(VmErrorKind::CorruptProgram),
                }
            }
            let cost = cost + out.len() as u64 / 16;
            return Ok((list(out), cost));
        }
        ListOp::Product(kind) => {
            let mut total = match kind {
                NumKind::Int => Value::Int(1),
                NumKind::Float => Value::Float(1.0),
                NumKind::Fixed => Value::Fixed(crate::value::Fixed::ONE),
            };
            for x in xs.as_slice() {
                total = arith(ArithOp::Mul, total, x.clone())?;
            }
            total
        }
        ListOp::Unique => {
            let mut seen = MapData::new();
            let mut out = Vec::new();
            for x in xs.as_slice() {
                if seen.push_new(x.clone(), Value::Unit) {
                    out.push(x.clone());
                }
            }
            return Ok((list(out), list_cost(xs)));
        }
        ListOp::Partition => {
            let Value::List(flags) = b else {
                return Err(VmErrorKind::CorruptProgram);
            };
            let (mut yes, mut no) = (Vec::new(), Vec::new());
            for (x, f) in xs.as_slice().iter().zip(flags.as_slice().iter()) {
                if matches!(f, Value::Bool(true)) {
                    yes.push(x.clone());
                } else {
                    no.push(x.clone());
                }
            }
            Value::tuple(vec![list(yes), list(no)])
        }
        ListOp::GroupBy => {
            let Value::List(keys) = b else {
                return Err(VmErrorKind::CorruptProgram);
            };
            // The position of each key's group, so that the groups keep the order the keys first appear in
            let mut index = MapData::new();
            let mut groups: Vec<(Value, Vec<Value>)> = Vec::new();
            for (x, k) in xs.as_slice().iter().zip(keys.as_slice().iter()) {
                match index.get(k) {
                    Some(Value::Int(i)) => groups[*i as usize].1.push(x.clone()),
                    _ => {
                        index.push_new(k.clone(), Value::Int(groups.len() as i64));
                        groups.push((k.clone(), vec![x.clone()]));
                    }
                }
            }
            let groups = groups.into_iter().map(|(k, g)| (k, list(g))).collect();
            let cost = cost.max(list_cost(keys));
            return Ok((Value::Map(MapData::from_pairs(groups)), cost));
        }
        ListOp::Join => {
            let Value::Str(sep) = b else {
                return Err(VmErrorKind::CorruptProgram);
            };
            // `char`s are joined by the collecting of an `Iter<char>` into a `str`
            let parts: Vec<alloc::borrow::Cow<'_, str>> = xs
                .as_slice()
                .iter()
                .map(|x| match x {
                    Value::Str(s) => Ok(alloc::borrow::Cow::Borrowed(s.as_str())),
                    Value::Char(c) => Ok(alloc::borrow::Cow::Owned(c.to_string())),
                    _ => Err(VmErrorKind::CorruptProgram),
                })
                .collect::<Result<_, _>>()?;
            let size = parts
                .iter()
                .map(|p| p.len())
                .sum::<usize>()
                .checked_add(parts.len().saturating_sub(1).saturating_mul(sep.len()));
            if size.is_none_or(|n| n > max_bytes) {
                return Err(VmErrorKind::ValueTooLarge);
            }
            let joined = parts.join(sep.as_str());
            let cost = cost + joined.len() as u64 / 64;
            return Ok((Value::Str(joined.into()), cost));
        }
        ListOp::RotateLeft | ListOp::RotateRight => {
            let n = count_arg(b)?;
            let method = if op == ListOp::RotateLeft {
                "rotate_left"
            } else {
                "rotate_right"
            };
            let k = usize::try_from(n)
                .ok()
                .filter(|k| *k <= xs.len())
                .ok_or(VmErrorKind::InvalidCount { method, value: n })?;
            let mut out = xs.as_slice().to_vec();
            if op == ListOp::RotateLeft {
                out.rotate_left(k);
            } else {
                out.rotate_right(k);
            }
            list(out)
        }
        ListOp::SplitAt => {
            let i = count_arg(b)?;
            let len = xs.len();
            let at = usize::try_from(i).ok().filter(|&k| k <= len).ok_or(
                VmErrorKind::IndexOutOfRange {
                    index: i,
                    len: len as i64,
                },
            )?;
            Value::tuple(vec![
                list(xs.as_slice()[..at].to_vec()),
                list(xs.as_slice()[at..].to_vec()),
            ])
        }
        ListOp::BinarySearch | ListOp::Entries => return Err(VmErrorKind::CorruptProgram),
        ListOp::Slice
        | ListOp::SliceFrom
        | ListOp::GetSlice
        | ListOp::GetSliceFrom
        | ListOp::RangeLen
        | ListOp::RangeIsEmpty
        | ListOp::RangeContains => return Err(VmErrorKind::CorruptProgram),
    };
    Ok((v, cost))
}

/// The `start` and `end` of a `Range` value.
pub(in crate::vm) fn range_bounds(v: &Value) -> Option<(i64, i64)> {
    match v {
        Value::Struct(st) if st.ty() == "Range" => match st.values() {
            [Value::Int(a), Value::Int(b)] => Some((*a, *b)),
            _ => None,
        },
        _ => None,
    }
}

/// The cost of making `n` values that hold others (the pairs of `zip`, the `list`s of `chunks`): ÷ 4, since each takes the
/// time of several elements copied.
pub(in crate::vm::run) fn made_cost(n: usize) -> u64 {
    n as u64 / 4
}

fn part_cost(n: i64) -> u64 {
    n as u64 / 16
}

fn count_arg(b: &Value) -> Result<i64, VmErrorKind> {
    match b {
        Value::Int(n) => Ok(*n),
        _ => Err(VmErrorKind::CorruptProgram),
    }
}

/// The count argument of `take`, `skip` or `truncate` (`invalid_count` if negative).
pub(in crate::vm) fn non_negative(method: &'static str, b: &Value) -> Result<usize, VmErrorKind> {
    let n = count_arg(b)?;
    usize::try_from(n).map_err(|_| VmErrorKind::InvalidCount { method, value: n })
}

fn method_name(op: ListOp) -> &'static str {
    match op {
        ListOp::Take => "take",
        ListOp::Skip => "skip",
        ListOp::Chunks => "chunks",
        _ => "windows",
    }
}
