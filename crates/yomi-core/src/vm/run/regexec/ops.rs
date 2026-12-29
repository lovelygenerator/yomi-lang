//! Operations on values shared by several instructions.

use super::*;

/// The order of two sort keys (both `int`, `float`, `str` or `bool`, or tuples of them compared from the front; floats are
/// always finite).
pub(super) fn compare_keys(a: &Value, b: &Value) -> Result<core::cmp::Ordering, Corrupt> {
    let mut bad = false;
    let o = key_order(a, b, &mut bad);
    if bad { Err(Corrupt) } else { Ok(o) }
}

/// [`compare_keys`] that is a total order on any values (for `sort_by`): keys of different kinds, which only a broken
/// program gives, are ordered by kind and set `bad`.
pub(super) fn key_order(a: &Value, b: &Value, bad: &mut bool) -> core::cmp::Ordering {
    use core::cmp::Ordering;
    match (a, b) {
        (Value::Tuple(x), Value::Tuple(y)) => x
            .values()
            .iter()
            .zip(y.values())
            .map(|(p, q)| key_order(p, q, bad))
            .find(|o| o.is_ne())
            .unwrap_or_else(|| x.values().len().cmp(&y.values().len())),
        (Value::Unit, Value::Unit) => Ordering::Equal,
        (Value::Int(a), Value::Int(b)) => a.cmp(b),
        (Value::Float(a), Value::Float(b)) => a.total_cmp(b),
        (Value::Fixed(a), Value::Fixed(b)) => a.cmp(b),
        (Value::Str(a), Value::Str(b)) => a.cmp(b),
        (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
        (Value::Char(a), Value::Char(b)) => a.cmp(b),
        _ => {
            *bad = true;
            key_rank(a).cmp(&key_rank(b))
        }
    }
}

#[cold]
fn key_rank(v: &Value) -> u8 {
    match v {
        Value::Unit => 0,
        Value::Int(_) => 1,
        Value::Float(_) => 2,
        Value::Fixed(_) => 3,
        Value::Str(_) => 4,
        Value::Bool(_) => 5,
        Value::Char(_) => 6,
        Value::Tuple(_) => 7,
        _ => 8,
    }
}

/// A bit operation on two `int`s or two `bool`s (the compiler checked the types).
pub(super) fn bits(op: BinOp, a: &Value, b: &Value) -> Result<Value, VmErrorKind> {
    Ok(match (a, b) {
        (Value::Int(x), Value::Int(y)) => Value::Int(match op {
            BinOp::BitAnd => x & y,
            BinOp::BitOr => x | y,
            BinOp::BitXor => x ^ y,
            BinOp::Shl | BinOp::Shr => {
                let n = shift_amount(*y)?;
                if op == BinOp::Shl { x << n } else { x >> n }
            }
            _ => return Err(VmErrorKind::CorruptProgram),
        }),
        (Value::Bool(x), Value::Bool(y)) => Value::Bool(match op {
            BinOp::BitAnd => x & y,
            BinOp::BitOr => x | y,
            _ => x ^ y,
        }),
        _ => return Err(VmErrorKind::CorruptProgram),
    })
}

/// A shift amount in 0..=63 (`invalid_shift` otherwise).
pub(super) fn shift_amount(n: i64) -> Result<u32, VmErrorKind> {
    crate::base::ops::shift_amount(n).ok_or_else(|| VmErrorKind::InvalidShift { amount: n })
}

/// The cost of comparing two values (section 1.9): `list`s and `map`s of the same length, elements ÷ 16; strings of the
/// same length, bytes ÷ 64 (values of different lengths are told apart at once).
pub(super) fn eq_cost(a: &Value, b: &Value) -> u64 {
    match (a, b) {
        (Value::List(x), Value::List(y)) if x.len() == y.len() => x.len() as u64 / 16,
        (Value::Map(x), Value::Map(y)) if x.len() == y.len() => x.len() as u64 / 16,
        (Value::Str(x), Value::Str(y)) if x.len() == y.len() => x.len() as u64 / 64,
        _ => 0,
    }
}
