//! The steps of `for` loops.

use super::*;

impl Vm<'_> {
    /// One step of `for x in xs`. If there is an element, puts it into `var`, advances `idx` and returns `true`.
    pub(super) fn for_next(&mut self, list: Reg, idx: Reg, var: Reg) -> Result<bool, VmErrorKind> {
        let regs = &mut self.locals;
        let i = int(regs, idx)?;
        let item = match &regs[list as usize] {
            Value::List(items) => usize::try_from(i).ok().and_then(|i| items.at(i)),
            _ => return Err(Corrupt.into()),
        };
        let Some(v) = item.cloned() else {
            return Ok(false);
        };
        let grow = v.approx_bytes();
        let shrink = regs[var as usize].approx_bytes();
        regs[var as usize] = v;
        put_int(&mut regs[idx as usize], i.checked_add(1).ok_or(Corrupt)?);
        self.account(shrink, grow)?;
        Ok(true)
    }

    /// One step of `for i, x in xs`. If there is an element, puts it into `var` and `key` and returns `true`.
    /// Not inlined, to keep the execution loop small (avoiding slowing down other instructions).
    #[inline(never)]
    pub(super) fn for_next_at(
        &mut self,
        list: Reg,
        idx: Reg,
        var: Reg,
        key: Reg,
    ) -> Result<bool, VmErrorKind> {
        let regs = &mut self.locals;
        let i = int(regs, idx)?;
        let item = match &regs[list as usize] {
            Value::List(items) => usize::try_from(i).ok().and_then(|i| items.at(i)),
            _ => return Err(Corrupt.into()),
        };
        let Some(v) = item.cloned() else {
            return Ok(false);
        };
        let grow = v.approx_bytes();
        let shrink = regs[var as usize].approx_bytes();
        regs[var as usize] = v;
        put_int(&mut regs[key as usize], i);
        put_int(&mut regs[idx as usize], i.checked_add(1).ok_or(Corrupt)?);
        self.account(shrink, grow)?;
        Ok(true)
    }

    /// One step of `for k, v in m`. If there is a pair, puts it into `key` and `var` and returns `true`. Not inlined for the
    /// same reason as `for_next_at`.
    #[inline(never)]
    pub(super) fn for_map_next(
        &mut self,
        map: Reg,
        idx: Reg,
        key: Reg,
        var: Reg,
    ) -> Result<bool, VmErrorKind> {
        let regs = &mut self.locals;
        let i = int(regs, idx)?;
        let pair = match &regs[map as usize] {
            Value::Map(m) => usize::try_from(i).ok().and_then(|i| m.entry_at(i)),
            _ => return Err(Corrupt.into()),
        };
        let Some((k, v)) = pair.cloned() else {
            return Ok(false);
        };
        let grow = k.approx_bytes() + v.approx_bytes();
        let shrink = regs[key as usize].approx_bytes() + regs[var as usize].approx_bytes();
        regs[key as usize] = k;
        regs[var as usize] = v;
        put_int(&mut regs[idx as usize], i.checked_add(1).ok_or(Corrupt)?);
        self.account(shrink, grow)?;
        Ok(true)
    }
}
