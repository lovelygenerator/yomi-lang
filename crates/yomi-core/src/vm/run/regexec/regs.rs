//! Reading and writing registers.

use super::*;

/// The `int` in a value (the compiler checked the type).
#[inline(always)]
pub(super) fn int_of(v: &Value) -> i64 {
    match *v {
        Value::Int(n) => n,
        ref other => unreachable!("整数のはず: {other:?}"),
    }
}

/// Field `f` of the `struct` at `index` of `items` (the position has been checked).
#[inline(always)]
pub(super) fn item_field(items: &ListData, index: i64, f: u16) -> &Value {
    let (Value::Struct(st) | Value::Tuple(st)) = &items[index as usize] else {
        unreachable!("struct のはず")
    };
    &st.values()[f as usize]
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
pub(super) fn walk<'v>(mut v: &'v Value, path: &[u32]) -> &'v Value {
    for &f in path {
        let (Value::Struct(st) | Value::Tuple(st)) = v else {
            unreachable!("struct のはず: {v:?}")
        };
        v = &st.values()[f as usize];
    }
    v
}

/// Takes the value of a register, leaving `()` (uses a temporary without copying).
#[inline(always)]
pub(super) fn take_value(v: &mut Value) -> Value {
    std::mem::replace(v, Value::Unit)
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
    (std::mem::replace(slot, v).approx_bytes(), grow)
}

/// One step of `for i in range(..)`: if `idx < limit`, puts `idx` into `var`, advances `idx` and returns `true`.
#[inline(always)]
pub(super) fn range_step(regs: &mut [Value], idx: Reg, limit: Reg, var: Reg) -> bool {
    let i = int(regs, idx);
    if i >= int(regs, limit) {
        return false;
    }
    put_int(&mut regs[var as usize], i);
    // Since `i < limit`, it does not overflow
    put_int(&mut regs[idx as usize], i + 1);
    true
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
        std::mem::forget(std::mem::replace(slot, v));
    } else {
        *slot = v;
    }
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

/// The integer in a register (the compiler guarantees the type).
#[inline(always)]
pub(super) fn int(regs: &[Value], r: Reg) -> i64 {
    match regs[r as usize] {
        Value::Int(n) => n,
        ref other => unreachable!("整数のはず: {other:?}"),
    }
}

#[inline(always)]
pub(super) fn fixed(regs: &[Value], r: Reg) -> crate::value::Fixed {
    match regs[r as usize] {
        Value::Fixed(x) => x,
        ref other => unreachable!("固定小数点のはず: {other:?}"),
    }
}

#[inline(always)]
pub(super) fn float(regs: &[Value], r: Reg) -> f64 {
    match regs[r as usize] {
        Value::Float(x) => x,
        ref other => unreachable!("小数のはず: {other:?}"),
    }
}

#[inline(always)]
pub(super) fn boolean(regs: &[Value], r: Reg) -> bool {
    match regs[r as usize] {
        Value::Bool(b) => b,
        ref other => unreachable!("真偽のはず: {other:?}"),
    }
}

impl Vm<'_> {
    /// Takes the values of the `n` registers from `start` (they are temporaries, so they are not copied).
    pub(super) fn take_regs(&mut self, start: Reg, n: u16) -> Vec<Value> {
        let at = start as usize;
        self.locals[at..at + n as usize]
            .iter_mut()
            .map(take_value)
            .collect()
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
