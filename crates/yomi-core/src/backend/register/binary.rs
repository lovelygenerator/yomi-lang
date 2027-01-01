//! Binary operators, with fused forms for operands read through fields.

use super::*;

pub(super) type PathIdx = crate::base::pool::Idx<Box<[u32]>>;

pub(super) fn int_op(op: ArithOp, dst: Reg, a: Reg, b: Reg) -> RegOp {
    match op {
        ArithOp::Add => RegOp::AddI { dst, a, b },
        ArithOp::Sub => RegOp::SubI { dst, a, b },
        ArithOp::Mul => RegOp::MulI { dst, a, b },
        ArithOp::Div => RegOp::DivI { dst, a, b },
        ArithOp::Rem => RegOp::RemI { dst, a, b },
    }
}

pub(super) fn int_k(op: ArithOp, dst: Reg, a: Reg, k: i64) -> RegOp {
    match op {
        ArithOp::Add => RegOp::AddIK { dst, a, k },
        ArithOp::Sub => RegOp::SubIK { dst, a, k },
        ArithOp::Mul => RegOp::MulIK { dst, a, k },
        ArithOp::Div => RegOp::DivIK { dst, a, k },
        ArithOp::Rem => RegOp::RemIK { dst, a, k },
    }
}

pub(super) fn arith_of(op: BinOp) -> ArithOp {
    match op {
        BinOp::Add => ArithOp::Add,
        BinOp::Sub => ArithOp::Sub,
        BinOp::Mul => ArithOp::Mul,
        BinOp::Div => ArithOp::Div,
        _ => ArithOp::Rem,
    }
}

pub(super) fn float_op(op: ArithOp, dst: Reg, a: Reg, b: Reg) -> RegOp {
    RegOp::ArithF { op, dst, a, b }
}

impl RegGen<'_> {
    pub(super) fn binary(
        &mut self,
        op: BinOp,
        ty: Operand,
        (lhs, rhs): (ExprId, ExprId),
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        if matches!(op, BinOp::And | BinOp::Or) {
            // Place the left value, and if it short-circuits, finish there
            let d = self.dst(want);
            self.expr(lhs, Some(d));
            let cond = r(d);
            let j = self.emit(
                if op == BinOp::And {
                    RegOp::JumpIfFalse { cond, to: 0 }
                } else {
                    RegOp::JumpIfTrue { cond, to: 0 }
                },
                line,
            );
            self.expr(rhs, Some(d));
            let end = self.here();
            self.patch(j, end);
            return d;
        }
        let d = self.dst(want);
        // A constant on the left of an operation that can be turned around goes to the right (constants do not affect
        // evaluation order)
        let (op, lhs, rhs) = match op {
            _ if ty != Operand::Int || self.const_int(lhs).is_none() => (op, lhs, rhs),
            BinOp::Add | BinOp::Mul | BinOp::Eq | BinOp::Ne => (op, rhs, lhs),
            BinOp::Lt => (BinOp::Gt, rhs, lhs),
            BinOp::Le => (BinOp::Ge, rhs, lhs),
            BinOp::Gt => (BinOp::Lt, rhs, lhs),
            BinOp::Ge => (BinOp::Le, rhs, lhs),
            _ => (op, lhs, rhs),
        };
        let a = r(self.operand(lhs, &[rhs]));
        // If the right-hand side is an integer constant, use an immediate instruction (constants do not affect evaluation order)
        if ty == Operand::Int
            && let Some(k) = self.const_int(rhs)
        {
            let dst = r(d);
            let code = match op {
                BinOp::Add => Some(int_k(ArithOp::Add, dst, a, k)),
                BinOp::Sub => Some(int_k(ArithOp::Sub, dst, a, k)),
                BinOp::Mul => Some(int_k(ArithOp::Mul, dst, a, k)),
                BinOp::Div => Some(int_k(ArithOp::Div, dst, a, k)),
                BinOp::Rem => Some(int_k(ArithOp::Rem, dst, a, k)),
                BinOp::Lt => Some(RegOp::LtIK { dst, a, k }),
                BinOp::Le => Some(RegOp::LeIK { dst, a, k }),
                BinOp::Gt => Some(RegOp::GtIK { dst, a, k }),
                BinOp::Ge => Some(RegOp::GeIK { dst, a, k }),
                BinOp::Eq => Some(RegOp::EqIK { dst, a, k }),
                BinOp::Ne => Some(RegOp::NeIK { dst, a, k }),
                _ => None,
            };
            if let Some(code) = code {
                self.emit(code, line);
                return d;
            }
        }
        let b = r(self.expr(rhs, None));
        self.binary_op(op, ty, (d, a, b), line);
        d
    }

    /// Emits the operation itself. Apart from `binary`, which is on the stack once per nesting level.
    #[inline(never)]
    fn binary_op(&mut self, op: BinOp, ty: Operand, (d, a, b): (u32, Reg, Reg), line: u32) {
        let dst = r(d);
        // The order of the other types (`str`, `bool`, `impl Ord`) is that of sort keys; `a <= b` is `!(a > b)`
        if ty == Operand::Other && matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge) {
            let greater = matches!(op, BinOp::Gt | BinOp::Le);
            self.emit(
                RegOp::KeyBetter {
                    dst,
                    key: a,
                    best: b,
                    greater,
                },
                line,
            );
            if matches!(op, BinOp::Le | BinOp::Ge) {
                self.emit(RegOp::Not { dst, a: dst }, line);
            }
            return;
        }
        let code = match (op, ty) {
            (BinOp::Eq, _) => RegOp::Eq { dst, a, b },
            (BinOp::Ne, _) => RegOp::Ne { dst, a, b },
            (BinOp::Add, Operand::Int) => int_op(ArithOp::Add, dst, a, b),
            (BinOp::Sub, Operand::Int) => int_op(ArithOp::Sub, dst, a, b),
            (BinOp::Mul, Operand::Int) => int_op(ArithOp::Mul, dst, a, b),
            (BinOp::Div, Operand::Int) => int_op(ArithOp::Div, dst, a, b),
            (BinOp::Rem, Operand::Int) => int_op(ArithOp::Rem, dst, a, b),
            (BinOp::Lt, Operand::Int) => RegOp::LtI { dst, a, b },
            (BinOp::Le, Operand::Int) => RegOp::LeI { dst, a, b },
            (BinOp::Gt, Operand::Int) => RegOp::LtI { dst, a: b, b: a },
            (BinOp::Ge, Operand::Int) => RegOp::LeI { dst, a: b, b: a },
            (
                op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem),
                Operand::Fixed,
            ) => RegOp::ArithX {
                op: arith_of(op),
                dst,
                a,
                b,
            },
            (BinOp::Lt, Operand::Fixed) => RegOp::LtX { dst, a, b },
            (BinOp::Le, Operand::Fixed) => RegOp::LeX { dst, a, b },
            (BinOp::Gt, Operand::Fixed) => RegOp::LtX { dst, a: b, b: a },
            (BinOp::Ge, Operand::Fixed) => RegOp::LeX { dst, a: b, b: a },
            (BinOp::Add, _) => float_op(ArithOp::Add, dst, a, b),
            (BinOp::Sub, _) => float_op(ArithOp::Sub, dst, a, b),
            (BinOp::Mul, _) => float_op(ArithOp::Mul, dst, a, b),
            (BinOp::Div, _) => float_op(ArithOp::Div, dst, a, b),
            (BinOp::Rem, _) => float_op(ArithOp::Rem, dst, a, b),
            (BinOp::Lt, _) => RegOp::LtF { dst, a, b },
            (BinOp::Le, _) => RegOp::LeF { dst, a, b },
            (BinOp::Gt, _) => RegOp::LtF { dst, a: b, b: a },
            (BinOp::Ge, _) => RegOp::LeF { dst, a: b, b: a },
            (op, _) if op.is_bit() => RegOp::Bits { op, dst, a, b },
            (BinOp::And | BinOp::Or, _) => unreachable!("短絡は、先に扱った"),
            (op, ty) => unreachable!("扱わない組: {op:?} {ty:?}"),
        };
        let code = match (code, self.fields_of(a, b)) {
            (
                RegOp::AddI { dst, .. }
                | RegOp::SubI { dst, .. }
                | RegOp::MulI { dst, .. }
                | RegOp::DivI { dst, .. }
                | RegOp::RemI { dst, .. },
                Some((src, pa, pb)),
            ) => {
                // The two reads become part of the operation
                self.out.code.ops.truncate(self.out.code.ops.len() - 2);
                self.out.lines.truncate(self.out.lines.len() - 2);
                RegOp::ArithFieldsI {
                    op: arith_of(op),
                    dst,
                    src,
                    a: pa,
                    b: pb,
                }
            }
            (code, _) => match (code, self.index_fields_of(a, b)) {
                (
                    RegOp::AddI { dst, .. }
                    | RegOp::SubI { dst, .. }
                    | RegOp::MulI { dst, .. }
                    | RegOp::DivI { dst, .. }
                    | RegOp::RemI { dst, .. },
                    Some((checked, list, i, j, fa, fb)),
                ) => {
                    self.out.code.ops.truncate(self.out.code.ops.len() - 2);
                    self.out.lines.truncate(self.out.lines.len() - 2);
                    if checked {
                        RegOp::CheckedArithIndexFieldsI {
                            op: arith_of(op),
                            dst,
                            list,
                            i,
                            j,
                            a: fa,
                            b: fb,
                        }
                    } else {
                        RegOp::ArithIndexFieldsI {
                            op: arith_of(op),
                            dst,
                            list,
                            i,
                            j,
                            a: fa,
                            b: fb,
                        }
                    }
                }
                (code, _) => code,
            },
        };
        self.emit(code, line);
    }

    /// The last two instructions, unless a jump goes between or after them.
    fn last_two(&self) -> Option<(&RegOp, &RegOp)> {
        match self.out.code.ops.as_slice() {
            [first @ .., x, y] if self.landed as usize <= first.len() => Some((x, y)),
            _ => None,
        }
    }

    /// If the last two instructions read the operands `a` and `b` (temporaries) through fields of the same local
    /// variable, that variable and the two paths.
    pub(super) fn fields_of(&self, a: Reg, b: Reg) -> Option<(Reg, PathIdx, PathIdx)> {
        match self.last_two()? {
            (
                &RegOp::LoadField {
                    dst: da,
                    place: PlaceRef::Local(sa),
                    path: pa,
                },
                &RegOp::LoadField {
                    dst: db,
                    place: PlaceRef::Local(sb),
                    path: pb,
                },
            ) if da == a
                && db == b
                && a != b
                && sa == sb
                && u32::from(a) >= self.locals
                && u32::from(b) >= self.locals =>
            {
                Some((Reg::try_from(sa).ok()?, pa, pb))
            }
            _ => None,
        }
    }

    /// If the last two instructions read the operands `a` and `b` (temporaries) through one field of elements of the same
    /// list, the list, the two positions and the two fields.
    pub(super) fn index_fields_of(
        &self,
        a: Reg,
        b: Reg,
    ) -> Option<(bool, Reg, Reg, Reg, u16, u16)> {
        let (x, y) = self.last_two()?;
        let read = |op: &RegOp| match *op {
            RegOp::LoadIndexField {
                dst,
                list,
                index,
                path,
            } => Some((false, dst, list, index, path)),
            RegOp::IndexField {
                dst,
                list,
                index,
                path,
            } => Some((true, dst, list, index, path)),
            _ => None,
        };
        let (ca, da, la, i, pa) = read(x)?;
        let (cb, db, lb, j, pb) = read(y)?;
        if ca != cb
            || da != a
            || db != b
            || a == b
            || la != lb
            || u32::from(a) < self.locals
            || u32::from(b) < self.locals
        {
            return None;
        }
        let one = |p: PathIdx| match *self.out.code.paths[p] {
            [f] => u16::try_from(f).ok(),
            _ => None,
        };
        Some((ca, la, i, j, one(pa)?, one(pb)?))
    }
}
