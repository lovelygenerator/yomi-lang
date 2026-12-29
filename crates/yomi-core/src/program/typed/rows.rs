//! The instructions that work on `struct`s held as rows ([`Kind::Row`]).

use super::step::item;
use super::*;

impl TypedStep<'_> {
    /// The form of the instruction at `pc` that works on rows. `Some(None)`, with `s` as it was, if it has none.
    #[allow(clippy::option_option)]
    pub(super) fn row_step(&self, pc: usize, s: &mut State) -> Option<Option<(Made, Next)>> {
        // A call is always made here
        if let RegOp::CallFn { dst, start, n, f } = self.fc.reg.ops[pc] {
            return self.call(s, (dst, start, n, f)).map(|m| Some((m, FALL)));
        }
        Some(self.row_op(pc, s))
    }

    fn opt_row(&self, s: &State, r: Reg) -> Option<Slot> {
        self.row(s, r).filter(|row| self.is_opt(row.t))
    }

    /// The type of the row that the `None` put in `r` at `pc` is used as, if the instruction that takes it is near: that
    /// of the `Some` in the other arm of an `if`, of the variable it is stored in, of the parameter it is given for,
    /// or of the value of the `fn`.
    fn none_row(&self, pc: usize, s: &State, r: Reg) -> Option<u8> {
        let ops = &self.fc.reg.ops;
        // The other arm, just before or just after
        let before = (pc.saturating_sub(3)..pc)
            .rev()
            .find_map(|at| match ops[at] {
                RegOp::MakeSome { dst, .. } if dst == r => self.some_at(at),
                _ => None,
            });
        let after = || match (ops.get(pc + 1)?, ops.get(pc + 2)?) {
            (RegOp::Jump { .. }, RegOp::MakeSome { dst, a }) if *dst == r => {
                let inner = self.type_of(*s.get(*a as usize)?)?;
                match self.kind_of(&Ty::Option(crate::prelude::Shared::new(inner))) {
                    Kind::Row(t) => Some(t),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(t) = before.or_else(after) {
            return Some(t);
        }
        let given = |fc: &FnCode, start: Reg, n: u16| {
            (start..start + n)
                .contains(&r)
                .then(|| self.local_kind(fc, (r - start) as usize))
        };
        let (mut pc, mut r) = (pc + 1, r);
        for _ in 0..16 {
            let kind = match *ops.get(pc)? {
                RegOp::Jump { to } => {
                    pc = to as usize;
                    continue;
                }
                RegOp::Set { dst, src } | RegOp::SetMove { dst, src } if src == r => {
                    self.declared.get(dst as usize).copied().flatten()
                }
                RegOp::Move { dst, src } if src == r => {
                    (pc, r) = (pc + 1, dst);
                    continue;
                }
                RegOp::ReturnFn { src: Some(src) } if src == r => Some(self.ret_kind(self.fc)),
                RegOp::InlineReturn {
                    site,
                    src: Some(src),
                } if src == r => {
                    let at = self.fc.reg.inlines.get(site as usize)?;
                    Some(self.ret_kind(self.program.fns.get(at.f as usize)?))
                }
                RegOp::CallFn { start, n, f, .. } => {
                    given(self.program.fns.get(f as usize)?, start, n)
                }
                RegOp::InlineCall { site } => {
                    let at = self.fc.reg.inlines.get(site as usize)?;
                    given(self.program.fns.get(at.f as usize)?, at.args, at.n)
                }
                // Tested where the ways with `Some` and with `None` meet: as the `Some` put in the register before
                RegOp::MatchSome { src, .. } | RegOp::MatchNone { src, .. } if src == r => {
                    return self.opt_in(r);
                }
                RegOp::ReturnFn { .. } | RegOp::InlineReturn { .. } => return None,
                _ => None,
            };
            match kind {
                Some(Kind::Row(t)) if self.is_opt(t) => return Some(t),
                Some(_) => return None,
                None => pc += 1,
            }
        }
        None
    }

    fn row(&self, s: &State, r: Reg) -> Option<Slot> {
        match s.get(r as usize)? {
            Kind::Row(t) => self.slot(r, *t),
            _ => None,
        }
    }

    /// Where the row to write in the register is.
    fn set_row(&self, s: &mut State, r: Reg, t: u8) -> Option<u8> {
        let slot = s.get_mut(r as usize).filter(|k| k.is_off_frame())?;
        let at = self.slot(r, t)?.at;
        *slot = Kind::Row(t);
        Some(at)
    }

    fn row_op(&self, pc: usize, s: &mut State) -> Option<(Made, Next)> {
        use TypedOp as T;
        let r = |r: Reg| u8::try_from(r).ok();
        let int = |s: &State, x: Reg| s.get(x as usize)?.is_int().then(|| r(x))?;
        let val = |s: &State, x: Reg| matches!(s.get(x as usize)?, Kind::Val(_)).then(|| r(x))?;
        let elem = |s: &State, list: Reg| match self.kind_of(&item(self.type_of(s[list as usize]))?)
        {
            Kind::Row(t) if !self.is_opt(t) => Some(t),
            _ => None,
        };
        let is_var = |x: Reg| self.declared.get(x as usize).is_some_and(Option::is_some);
        let paths = &self.fc.reg.paths;
        // The word of a field, and its kind
        let word = |row: Slot, f: u32| {
            let kind = self.row_field(row.t, f)?;
            Some((row.at + 1 + f as u8, kind))
        };
        let field = |row: Slot, path: Idx<Box<[u32]>>| match paths[path][..] {
            [f] => word(row, f),
            _ => None,
        };
        let set = |s: &mut State, x: Reg, k: Kind| {
            *s.get_mut(x as usize).filter(|k| k.is_off_frame())? = k;
            r(x)
        };
        let op = match &self.fc.reg.ops[pc] {
            RegOp::Move { dst, src } | RegOp::Dup { dst, src } => {
                let row = self.row(s, *src)?;
                T::RowCopy {
                    dst: self.set_row(s, *dst, row.t)?,
                    src: row.at,
                    n: self.row_len(row.t),
                }
            }
            RegOp::Set { dst, src } | RegOp::SetMove { dst, src } => {
                let row = self.row(s, *src)?;
                let to = self.var_slot(*dst).filter(|to| to.t == row.t)?;
                T::RowSet {
                    dst: to.at,
                    src: row.at,
                    n: self.row_n(row.t),
                }
            }
            RegOp::Take { dst, src, counted } => {
                let row = self.row(s, *src)?;
                T::RowTake {
                    dst: self.set_row(s, *dst, row.t)?,
                    src: row.at,
                    n: self.row_n(row.t),
                    counted: *counted,
                }
            }
            RegOp::Clear { r } => match self.row(s, *r).filter(|_| is_var(*r))? {
                // Its field says that it is not `None`
                row if self.is_opt(row.t) => T::RowTake {
                    dst: row.at,
                    src: row.at,
                    n: self.row_n(row.t),
                    counted: false,
                },
                row => T::Word {
                    dst: row.at,
                    word: 0,
                },
            },
            RegOp::MakeSome { dst, a } if !is_var(*dst) => {
                let k = Kind8::of(*s.get(*a as usize)?).filter(|k| *k != Kind8::Unit)?;
                let inner = self.type_of(k.kind())?;
                let Kind::Row(t) = self.kind_of(&Ty::Option(crate::prelude::Shared::new(inner)))
                else {
                    return None;
                };
                let at = self.set_row(s, *dst, t)?;
                self.note_some(pc, t);
                let words = [(at + 1, r(*a)?)].into();
                return Some((Made::RowMake(RowMake { dst: at, words }), FALL));
            }
            RegOp::Const { dst, k } if !is_var(*dst) => {
                let Value::Option(OptionValue(None)) = self.fc.reg.consts[*k] else {
                    return None;
                };
                let t = self.none_row(pc, s, *dst)?;
                T::RowNone {
                    dst: self.set_row(s, *dst, t)?,
                }
            }
            RegOp::MatchSome { src, next } | RegOp::MatchNone { src, next } => {
                let cond = self.opt_row(s, *src)?.at;
                let op = match self.fc.reg.ops[pc] {
                    RegOp::MatchSome { .. } => T::JumpIfFalse { cond, to: *next },
                    _ => T::JumpIfTrue { cond, to: *next },
                };
                let next = Next {
                    fall: true,
                    to: Some(*next),
                };
                return Some((Made::Op(op), next));
            }
            RegOp::Payload { dst, src, i: 0 } => {
                let row = self.opt_row(s, *src)?;
                let (src, k) = word(row, 0)?;
                T::Copy {
                    dst: set(s, *dst, k)?,
                    src,
                }
            }
            RegOp::LoadField {
                dst,
                place: PlaceRef::Local(src),
                path,
            } => {
                let (src, k) = field(self.row(s, *src as Reg)?, *path)?;
                T::Copy {
                    dst: set(s, *dst, k)?,
                    src,
                }
            }
            RegOp::GetField { dst, src, field } => {
                let (src, k) = word(self.row(s, *src)?, *field)?;
                T::Copy {
                    dst: set(s, *dst, k)?,
                    src,
                }
            }
            RegOp::ArithFieldsI { op, dst, src, a, b } => {
                let row = self.row(s, *src)?;
                let (a, _) = field(row, *a).filter(|(_, k)| k.is_int())?;
                let (b, _) = field(row, *b).filter(|(_, k)| k.is_int())?;
                arith(*op, Kind::Int, set(s, *dst, Kind::Int)?, a, b)?
            }
            RegOp::Mutate {
                place: PlaceRef::Local(var),
                plan,
                start,
            } => {
                let (path, action) = &self.fc.reg.plans[*plan];
                match action {
                    Action::Push if path.is_empty() => {
                        let row = self.row(s, *start).filter(|row| !self.is_opt(row.t))?;
                        let op = T::RowPush {
                            list: val(s, *var as Reg)?,
                            src: row.at,
                            t: row.t,
                            // Reading a row takes longer than reading a value, and what `map` and the like make is read
                            // more often than it is made
                            whole: self.fc.name.starts_with('<'),
                        };
                        s[*start as usize] = Kind::Unit;
                        op
                    }
                    Action::Set | Action::Arith(_) => {
                        let row = self.row(s, *var as Reg).filter(|row| !self.is_opt(row.t))?;
                        let [PathStep::Field(f)] = path[..] else {
                            return None;
                        };
                        let (dst, k) = word(row, f)?;
                        if *s.get(*start as usize)? != k {
                            return None;
                        }
                        let src = r(*start)?;
                        match action {
                            Action::Arith(op) => arith(*op, k, dst, dst, src)?,
                            _ => T::Copy { dst, src },
                        }
                    }
                    _ => return None,
                }
            }
            RegOp::MakeStruct {
                dst,
                start,
                ty,
                order,
            } => {
                let regs = (*start..).map(u32::from);
                return self.make(s, (*dst, *ty, *order), regs).map(|m| (m, FALL));
            }
            RegOp::MakeStructAt {
                dst,
                ty,
                order,
                regs,
            } => {
                let regs = paths[*regs].iter().copied();
                return self.make(s, (*dst, *ty, *order), regs).map(|m| (m, FALL));
            }
            RegOp::Index { dst, base, index } if is_var(*base) => {
                let t = elem(s, *base)?;
                T::RowItem {
                    list: val(s, *base)?,
                    index: int(s, *index)?,
                    dst: self.set_row(s, *dst, t)?,
                    t,
                }
            }
            RegOp::ForNext {
                list,
                idx,
                var,
                end: to,
            }
            | RegOp::ForNextBack {
                list,
                idx,
                var,
                body: to,
            }
            | RegOp::ForNextAt {
                list,
                idx,
                var,
                end: to,
                ..
            } => {
                let t = elem(s, *list)?;
                let key = match &self.fc.reg.ops[pc] {
                    RegOp::ForNextAt { key, .. } => key,
                    _ => idx,
                };
                let op = T::RowNext {
                    key: int(s, *key)?,
                    list: val(s, *list)?,
                    idx: int(s, *idx)?,
                    var: self.var_slot(*var).filter(|to| to.t == t)?.at,
                    t,
                    back: matches!(self.fc.reg.ops[pc], RegOp::ForNextBack { .. }),
                    to: *to,
                };
                let next = Next {
                    fall: true,
                    to: Some(*to),
                };
                return Some((Made::Op(op), next));
            }
            _ => return None,
        };
        Some((Made::Op(op), FALL))
    }

    fn make(
        &self,
        s: &mut State,
        (dst, ty, order): (Reg, u32, Idx<Vec<u32>>),
        regs: impl Iterator<Item = u32>,
    ) -> Option<Made> {
        let Kind::Row(t) = self.kind_of(&self.plain_struct(ty)?) else {
            return None;
        };
        let at = self.slot(dst, t)?.at;
        let words = (self.fc.reg.orders[order].iter().zip(regs))
            .map(|(f, r)| {
                let fits = self.row_field(t, *f)? == *s.get(r as usize)?;
                fits.then_some((at + 1 + *f as u8, u8::try_from(r).ok()?))
            })
            .collect::<Option<Box<[_]>>>()?;
        if words.len() != self.row_len(t) as usize {
            return None;
        }
        self.set_row(s, dst, t)?;
        Some(Made::RowMake(RowMake { dst: at, words }))
    }

    fn call(&self, s: &mut State, (dst, start, n, f): (Reg, Reg, u16, u32)) -> Option<Made> {
        let fc = &*self.program.fns[f as usize];
        self.args_fit(s, fc, start, n)?;
        let ret = self.ret_kind(fc);
        let mut args = Vec::new();
        // The values are moved into the frame of the `fn`
        for r in start..start + n {
            let k = s.get_mut(r as usize)?;
            if let Kind::Row(t) = *k {
                args.push(self.row_at(r, t)?);
            }
            if !k.is_word() {
                *k = Kind::Unit;
            }
        }
        let slot = s.get_mut(dst as usize)?;
        if ret.is_off_frame() && !slot.is_off_frame() {
            return None;
        }
        *slot = ret;
        let row = match ret {
            Kind::Row(t) => Some(self.slot(dst, t)?),
            _ => None,
        };
        Some(Made::Call {
            start: start.try_into().ok()?,
            f,
            dst: dst.try_into().ok()?,
            rows: CallRows {
                args: args.into(),
                ret: row,
            },
        })
    }
}

/// Arithmetic on two words of the kind.
fn arith(op: ArithOp, k: Kind, dst: u8, a: u8, b: u8) -> Option<TypedOp> {
    use TypedOp as T;
    Some(match (k, op) {
        (Kind::Int, ArithOp::Add) => T::Add { dst, a, b },
        (Kind::Int, ArithOp::Sub) => T::Sub { dst, a, b },
        (Kind::Int, ArithOp::Mul) => T::Mul { dst, a, b },
        (Kind::Int, ArithOp::Div) => T::Div { dst, a, b },
        (Kind::Int, ArithOp::Rem) => T::Rem { dst, a, b },
        (Kind::Float, _) => T::ArithF { op, dst, a, b },
        (Kind::Fixed, _) => T::ArithX { op, dst, a, b },
        _ => return None,
    })
}
