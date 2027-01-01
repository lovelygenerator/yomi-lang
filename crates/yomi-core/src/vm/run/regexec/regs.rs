//! Reading and writing registers.

use super::*;

/// The `int` in a value (the compiler checked the type).
#[inline(always)]
pub(super) fn int_of(v: &Value) -> Result<i64, Corrupt> {
    match *v {
        Value::Int(n) => Ok(n),
        // A `char` is compared by its code point (the ranges of `match`). Rare: keeps `int` the straight path.
        Value::Char(c) => {
            core::hint::cold_path();
            Ok(i64::from(u32::from(c)))
        }
        _ => {
            core::hint::cold_path();
            Err(Corrupt)
        }
    }
}

/// The `int` field `f` of the `struct` at `index` of `items`.
#[inline(always)]
pub(super) fn item_int(items: &ListData, index: i64, f: u16) -> Result<i64, Corrupt> {
    match usize::try_from(index).ok().and_then(|i| items.at(i)) {
        Some(Value::Struct(st) | Value::Tuple(st)) => match st.values().get(f as usize) {
            Some(Value::Int(n)) => Ok(*n),
            Some(Value::Char(c)) => Ok(i64::from(u32::from(*c))),
            _ => Err(Corrupt),
        },
        _ => Err(Corrupt),
    }
}

/// Whether `index` is a position in `items`.
#[inline(always)]
pub(super) fn check_index(items: &ListData, index: i64) -> Result<(), VmErrorKind> {
    if usize::try_from(index).ok().is_none_or(|k| k >= items.len()) {
        return Err(VmErrorKind::IndexOutOfRange {
            index,
            len: items.len() as i64,
        });
    }
    Ok(())
}

/// The value of an operand: the one taken by [`own`] if any, otherwise the register itself.
#[inline(always)]
pub(super) fn arg<'v>(regs: &'v [Value], owned: &'v Option<Value>, r: Reg) -> &'v Value {
    match owned {
        Some(v) => v,
        None => &regs[r as usize],
    }
}

/// The value reached by following the field numbers of `path` from `v` (the compiler checked the types).
#[inline(always)]
pub(super) fn walk<'v>(mut v: &'v Value, path: &[u32]) -> Result<&'v Value, Corrupt> {
    for &f in path {
        let (Value::Struct(st) | Value::Tuple(st)) = v else {
            return Err(Corrupt);
        };
        v = st.values().get(f as usize).ok_or(Corrupt)?;
    }
    Ok(v)
}

/// What [`RegOp::IndexConst`] reads.
pub(super) fn const_item<'v>(
    base: &'v Value,
    regs: &[Value],
    index: Reg,
    path: &[u32],
) -> Result<&'v Value, VmErrorKind> {
    let mut keys = regs[index as usize..].iter();
    let mut key = || keys.next().ok_or(Corrupt);
    let mut v = keyed_item(base, key()?)?;
    for step in path.chunk_by(|a, b| *a != NEXT_INDEX && *b != NEXT_INDEX) {
        v = match step {
            [NEXT_INDEX] => keyed_item(v, key()?)?,
            fields => walk(v, fields)?,
        };
    }
    Ok(v)
}

/// The keys that [`RegOp::IndexConst`] looks up.
#[inline]
pub(super) fn const_keys(index: Reg, path: &[u32]) -> core::ops::Range<usize> {
    let more = path.iter().filter(|&&s| s == NEXT_INDEX).count();
    index as usize..index as usize + 1 + more
}

/// Empties the temporaries among `keys`, as [`own`] does (a number may stay).
#[inline]
pub(super) fn drop_keys(regs: &mut [Value], keys: core::ops::Range<usize>, vars: usize) {
    for v in &mut regs[keys.start.max(vars).min(keys.end)..keys.end] {
        if !matches!(v, Value::Int(_)) {
            take_value(v);
        }
    }
}

/// Takes the value of a register, leaving `()` (uses a temporary without copying).
#[inline(always)]
pub(super) fn take_value(v: &mut Value) -> Value {
    core::mem::replace(v, Value::Unit)
}

/// The value of an operand to keep: taken if a temporary, copied if a local variable.
#[inline(always)]
pub(super) fn own_or_clone(regs: &mut [Value], r: Reg, vars: usize) -> Value {
    own(regs, r, vars).unwrap_or_else(|| regs[r as usize].clone())
}

/// Replaces a stored value, returning the sizes of the old and the new value (to count with `account`).
#[inline(always)]
pub(super) fn replace_sized(slot: &mut Value, v: Value) -> (usize, usize) {
    let grow = v.approx_bytes();
    (core::mem::replace(slot, v).approx_bytes(), grow)
}

/// One step of `for i in range(..)`: if `idx < limit`, puts `idx` into `var`, advances `idx` and returns `true`.
#[inline(always)]
pub(super) fn range_step(
    regs: &mut [Value],
    idx: Reg,
    limit: Reg,
    var: Reg,
) -> Result<bool, Corrupt> {
    let i = int(regs, idx)?;
    if i >= int(regs, limit)? {
        return Ok(false);
    }
    put_int(&mut regs[var as usize], i);
    // Since `i < limit`, it does not overflow
    put_int(&mut regs[idx as usize], i + 1);
    Ok(true)
}

/// If the operand is a temporary (at or after `vars`), takes it (discarded after use). For a local variable, `None`
/// (borrow and read). Leaving a copy of a variable's value in a temporary would keep `list`s and `map`s shared, causing a
/// copy on every update.
#[inline(always)]
pub(super) fn own(regs: &mut [Value], r: Reg, vars: usize) -> Option<Value> {
    ((r as usize) >= vars).then(|| take_value(&mut regs[r as usize]))
}

#[inline(always)]
pub(super) fn is_scalar(v: &Value) -> bool {
    matches!(
        v,
        Value::Unit | Value::Int(_) | Value::Float(_) | Value::Fixed(_) | Value::Bool(_)
    )
}

/// Writes a value to a register. If the previous value is a number, boolean or `()`, the drop is not called.
#[inline(always)]
pub(super) fn put(slot: &mut Value, v: Value) {
    if is_scalar(slot) {
        core::mem::forget(core::mem::replace(slot, v));
    } else {
        *slot = v;
    }
}

/// Writes a value to a register known to hold a number, boolean or `()` (the registers of a reused array): the drop is
/// not called.
#[inline(always)]
pub(super) fn put_over_scalar(slot: &mut Value, v: Value) {
    debug_assert!(is_scalar(slot));
    core::mem::forget(core::mem::replace(slot, v));
}

/// Writes a number or boolean to a register. If the previous value is the same kind, only overwrites it (the drop is not
/// called).
#[inline(always)]
pub(super) fn put_int(slot: &mut Value, n: i64) {
    match slot {
        Value::Int(x) => *x = n,
        _ => put(slot, Value::Int(n)),
    }
}

#[inline(always)]
pub(super) fn put_bool(slot: &mut Value, b: bool) {
    match slot {
        Value::Bool(x) => *x = b,
        _ => put(slot, Value::Bool(b)),
    }
}

#[inline(always)]
pub(super) fn put_float(slot: &mut Value, f: f64) {
    match slot {
        Value::Float(x) => *x = f,
        _ => put(slot, Value::Float(f)),
    }
}

/// The integer in a register (the compiler guarantees the type). A `char` gives its code point (range patterns of
/// `char`s are matched as integers).
#[inline(always)]
pub(super) fn int(regs: &[Value], r: Reg) -> Result<i64, Corrupt> {
    int_of(&regs[r as usize])
}

#[inline(always)]
pub(super) fn fixed(regs: &[Value], r: Reg) -> Result<crate::value::Fixed, Corrupt> {
    match regs[r as usize] {
        Value::Fixed(x) => Ok(x),
        _ => Err(Corrupt),
    }
}

#[inline(always)]
pub(super) fn float(regs: &[Value], r: Reg) -> Result<f64, Corrupt> {
    match regs[r as usize] {
        Value::Float(x) => Ok(x),
        _ => Err(Corrupt),
    }
}

#[inline(always)]
pub(super) fn boolean(regs: &[Value], r: Reg) -> Result<bool, Corrupt> {
    match regs[r as usize] {
        Value::Bool(b) => Ok(b),
        _ => Err(Corrupt),
    }
}

impl Vm<'_> {
    /// Takes the values of the `n` registers from `start` (they are temporaries, so they are not copied).
    pub(super) fn take_regs(&mut self, start: Reg, n: u16) -> Result<Vec<Value>, Corrupt> {
        let at = start as usize;
        Ok(self
            .locals
            .get_mut(at..at + n as usize)
            .ok_or(Corrupt)?
            .iter_mut()
            .map(take_value)
            .collect())
    }

    /// Puts a built value into a register after checking the size limit.
    pub(super) fn put_checked(&mut self, dst: Reg, v: Value) -> Result<(), VmErrorKind> {
        if v.approx_bytes() > self.cfg.max_value_bytes {
            return Err(VmErrorKind::ValueTooLarge);
        }
        self.locals[dst as usize] = v;
        Ok(())
    }

    /// Puts into a local variable and counts the size.
    pub(super) fn set_local(&mut self, dst: Reg, v: Value) -> Result<(), VmErrorKind> {
        let (shrink, grow) = replace_sized(&mut self.locals[dst as usize], v);
        self.account(shrink, grow)
    }
}
