//! VM: the built-in `list` and `map` methods that make a new value ([`ListOp`]).

use crate::base::ops::{ListOp, NumKind};
use crate::vm::*;

/// The result of `op` on the receiver `a` (and the argument `b` for those that take one), with its cost (elements ÷ 16).
pub(in crate::vm) fn apply(op: ListOp, a: &Value, b: &Value) -> Result<(Value, u64), VmErrorKind> {
    if let (ListOp::Entries, Value::Map(m)) = (op, a) {
        let pairs: ListData = m
            .iter()
            .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
            .collect();
        return Ok((Value::List(pairs), m.len() as u64 / 16));
    }
    let Value::List(xs) = a else {
        unreachable!("list のはず: {a:?}")
    };
    let cost = xs.len() as u64 / 16;
    let list = |items: Vec<Value>| Value::List(items.into());
    let opt = |v: Option<&Value>| Value::Option(v.map(|v| Box::new(v.clone())));
    let v = match op {
        ListOp::First => opt(xs.first()),
        ListOp::Last => opt(xs.last()),
        ListOp::Get => {
            let i = count_arg(b);
            opt(usize::try_from(i).ok().and_then(|i| xs.get(i)))
        }
        ListOp::Enumerate => list(
            xs.iter()
                .enumerate()
                .map(|(i, x)| Value::tuple(vec![Value::Int(i as i64), x.clone()]))
                .collect(),
        ),
        ListOp::Zip => {
            let Value::List(ys) = b else {
                unreachable!("list のはず")
            };
            list(
                xs.iter()
                    .zip(ys.iter())
                    .map(|(x, y)| Value::tuple(vec![x.clone(), y.clone()]))
                    .collect(),
            )
        }
        ListOp::Unzip => {
            let (mut l, mut r) = (Vec::with_capacity(xs.len()), Vec::with_capacity(xs.len()));
            for p in xs.iter() {
                let Value::Tuple(t) = p else {
                    unreachable!("組のはず")
                };
                l.push(t.values()[0].clone());
                r.push(t.values()[1].clone());
            }
            Value::tuple(vec![list(l), list(r)])
        }
        ListOp::Take | ListOp::Skip => {
            let n = non_negative(method_name(op), b)?.min(xs.len());
            if op == ListOp::Take {
                list(xs[..n].to_vec())
            } else {
                list(xs[n..].to_vec())
            }
        }
        ListOp::Chunks | ListOp::Windows => {
            let n = count_arg(b);
            if n <= 0 {
                return Err(VmErrorKind::InvalidCount {
                    method: method_name(op),
                    value: n,
                });
            }
            let n = usize::try_from(n).unwrap_or(usize::MAX);
            let parts: Vec<Value> = if op == ListOp::Chunks {
                xs.chunks(n).map(|c| list(c.to_vec())).collect()
            } else {
                xs.windows(n).map(|c| list(c.to_vec())).collect()
            };
            let cost = cost + parts.len() as u64 * n.min(xs.len()) as u64 / 16;
            return Ok((list(parts), cost));
        }
        ListOp::Flatten => {
            let mut out = Vec::new();
            for x in xs.iter() {
                match x {
                    Value::List(inner) => out.extend(inner.iter().cloned()),
                    Value::Option(Some(v)) => out.push((**v).clone()),
                    Value::Option(None) => {}
                    other => unreachable!("list か Option のはず: {other:?}"),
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
            for x in xs.iter() {
                total = arith(ArithOp::Mul, total, x.clone())?;
            }
            total
        }
        ListOp::Unique => {
            let mut seen = MapData::new();
            let mut out = Vec::new();
            for x in xs.iter() {
                if seen.push_new(x.clone(), Value::Unit) {
                    out.push(x.clone());
                }
            }
            list(out)
        }
        ListOp::Partition => {
            let Value::List(flags) = b else {
                unreachable!("list のはず")
            };
            let (mut yes, mut no) = (Vec::new(), Vec::new());
            for (x, f) in xs.iter().zip(flags.iter()) {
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
                unreachable!("list のはず")
            };
            // The position of each key's group, so that the groups keep the order the keys first appear in
            let mut index = MapData::new();
            let mut groups: Vec<(Value, Vec<Value>)> = Vec::new();
            for (x, k) in xs.iter().zip(keys.iter()) {
                match index.get(k) {
                    Some(Value::Int(i)) => groups[*i as usize].1.push(x.clone()),
                    _ => {
                        index.push_new(k.clone(), Value::Int(groups.len() as i64));
                        groups.push((k.clone(), vec![x.clone()]));
                    }
                }
            }
            Value::Map(MapData::from_pairs(
                groups.into_iter().map(|(k, g)| (k, list(g))).collect(),
            ))
        }
        ListOp::Entries => unreachable!("map のはず"),
    };
    Ok((v, cost))
}

fn count_arg(b: &Value) -> i64 {
    match b {
        Value::Int(n) => *n,
        other => unreachable!("整数のはず: {other:?}"),
    }
}

/// The count argument of `take`, `skip` or `truncate` (`invalid_count` if negative).
pub(in crate::vm) fn non_negative(method: &'static str, b: &Value) -> Result<usize, VmErrorKind> {
    let n = count_arg(b);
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
