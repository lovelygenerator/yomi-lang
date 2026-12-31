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

/// The cost of going through a value once (section 1.9): the size of what it holds ÷ 128, which for a `list` of numbers is
/// the elements ÷ 16.
pub(in crate::vm::run) fn size_cost(v: &Value) -> u64 {
    let bytes = match v {
        Value::List(items) => items.content_bytes(),
        Value::Map(entries) => entries.content_bytes(),
        v => v.approx_bytes(),
    };
    bytes as u64 / 128
}

/// The cost of going through the elements of a `list` once: their size ÷ 128, at least their number ÷ 16.
pub(in crate::vm::run) fn list_cost(items: &ListData) -> u64 {
    items.len().max(items.content_bytes() / 8) as u64 / 16
}

/// The cost of the hash of a `map` key: the bytes ÷ 64 of a string, the size ÷ 128 of any other.
#[inline]
pub(in crate::vm::run) fn key_cost(key: &Value) -> u64 {
    match key {
        Value::Str(s) => s.len() as u64 / 64,
        v if is_scalar(v) => 0,
        v => size_cost(v),
    }
}

/// The cost of the hashes of the indices and keys of a path.
#[inline]
pub(in crate::vm::run) fn keys_cost(idxs: &[Value]) -> u64 {
    idxs.iter().map(key_cost).sum()
}

/// Records the cost of the hashes of a path with the copies that a change makes.
#[inline]
pub(in crate::vm::run) fn note_keys(idxs: &[Value]) {
    let cost = keys_cost(idxs);
    if cost > 0 {
        crate::value::note_copy(cost as usize * 16);
    }
}

impl Vm<'_> {
    /// The cost of following the path of a `&mut` parameter each time its place is read.
    #[inline]
    pub(super) fn place_cost(&self, place: PlaceRef) -> u64 {
        match place {
            PlaceRef::Ref(k) => self.refs.get(k as usize).map_or(0, |t| keys_cost(&t.idxs)),
            _ => 0,
        }
    }
}

/// The cost of telling whether two values are equal (section 1.9): that of going through the smaller one. `list`s, `map`s
/// and strings of different lengths are told apart at once.
#[inline]
pub(super) fn eq_cost(a: &Value, b: &Value) -> u64 {
    match (a, b) {
        (Value::List(x), Value::List(y)) if x.len() != y.len() => 0,
        (Value::Map(x), Value::Map(y)) if x.len() != y.len() => 0,
        (Value::Str(x), Value::Str(y)) if x.len() != y.len() => 0,
        _ => cmp_cost(a, b),
    }
}

/// The cost of telling which of two values comes first: that of going through the smaller one.
#[inline]
pub(super) fn cmp_cost(a: &Value, b: &Value) -> u64 {
    match (a, b) {
        (Value::Str(x), Value::Str(y)) => x.len().min(y.len()) as u64 / 64,
        (a, _) if is_scalar(a) => 0,
        _ => size_cost(a).min(size_cost(b)),
    }
}
