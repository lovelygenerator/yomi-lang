//! Conditional jumps: jumping on a condition without materializing it, and patching jump targets.

use super::*;

impl RegGen<'_> {
    /// Takes `n` temporaries in a row and returns the first number.
    /// Places the instructions that jump if the condition `cond` is false, and returns their positions (the targets are
    /// patched later).
    pub(super) fn jump_unless(&mut self, cond: ExprId, line: u32) -> Vec<usize> {
        self.jumps_when(cond, false, line)
    }

    /// Places the instructions that jump when the condition `cond` is `when` (and fall through otherwise), and returns
    /// their positions.
    ///
    /// Short circuits (`&&`, `||`) and `!` are followed into their operands, so that each operand jumps straight to where
    /// the whole condition goes. An integer comparison becomes one instruction that compares and jumps.
    pub(super) fn jumps_when(&mut self, cond: ExprId, when: bool, line: u32) -> Vec<usize> {
        match self.ir.exprs[cond].kind {
            ExprKind::Binary {
                op: op @ (BinOp::And | BinOp::Or),
                lhs,
                rhs,
                ..
            } => {
                // `a && b` is false when either is false; `a || b` is true when either is true
                let either = op != BinOp::And;
                if when == either {
                    let mut js = self.jumps_when(lhs, when, line);
                    js.extend(self.jumps_when(rhs, when, line));
                    js
                } else {
                    let skip = self.jumps_when(lhs, either, line);
                    let js = self.jumps_when(rhs, when, line);
                    let here = self.here();
                    for j in skip {
                        self.patch(j, here);
                    }
                    js
                }
            }
            ExprKind::Unary {
                op: UnOp::Not,
                operand,
            } => self.jumps_when(operand, !when, line),
            _ => vec![self.jump_leaf(cond, when, line)],
        }
    }

    /// One instruction that jumps when the condition `cond` (not a short circuit) is `when`.
    pub(super) fn jump_leaf(&mut self, cond: ExprId, when: bool, line: u32) -> usize {
        let mark = self.next;
        let c = r(self.expr(cond, None));
        self.next = mark;
        let compare = matches!(self.ir.exprs[cond].kind, ExprKind::Binary { .. });
        // Jumping when a comparison is true is jumping unless its negation is true
        let fused = match self.out.code.ops.last() {
            Some(op) if compare => match (op, when) {
                (&RegOp::LtI { dst, a, b }, false) if dst == c => {
                    Some(RegOp::JumpUnlessLtI { a, b, to: 0 })
                }
                (&RegOp::LtI { dst, a, b }, true) if dst == c => {
                    Some(RegOp::JumpUnlessLeI { a: b, b: a, to: 0 })
                }
                (&RegOp::LeI { dst, a, b }, false) if dst == c => {
                    Some(RegOp::JumpUnlessLeI { a, b, to: 0 })
                }
                (&RegOp::LeI { dst, a, b }, true) if dst == c => {
                    Some(RegOp::JumpUnlessLtI { a: b, b: a, to: 0 })
                }
                (&RegOp::LtIK { dst, a, k }, false) | (&RegOp::GeIK { dst, a, k }, true)
                    if dst == c =>
                {
                    Some(RegOp::JumpUnlessLtIK { a, k, to: 0 })
                }
                (&RegOp::LeIK { dst, a, k }, false) | (&RegOp::GtIK { dst, a, k }, true)
                    if dst == c =>
                {
                    Some(RegOp::JumpUnlessLeIK { a, k, to: 0 })
                }
                (&RegOp::GtIK { dst, a, k }, false) | (&RegOp::LeIK { dst, a, k }, true)
                    if dst == c =>
                {
                    Some(RegOp::JumpUnlessGtIK { a, k, to: 0 })
                }
                (&RegOp::GeIK { dst, a, k }, false) | (&RegOp::LtIK { dst, a, k }, true)
                    if dst == c =>
                {
                    Some(RegOp::JumpUnlessGeIK { a, k, to: 0 })
                }
                (&RegOp::EqIK { dst, a, k }, false) | (&RegOp::NeIK { dst, a, k }, true)
                    if dst == c =>
                {
                    Some(RegOp::JumpUnlessEqIK { a, k, to: 0 })
                }
                (&RegOp::NeIK { dst, a, k }, false) | (&RegOp::EqIK { dst, a, k }, true)
                    if dst == c =>
                {
                    Some(RegOp::JumpUnlessNeIK { a, k, to: 0 })
                }
                _ => None,
            },
            _ => None,
        };
        match fused {
            Some(op) => {
                let at = self.out.code.ops.len() - 1;
                self.out.code.ops[at] = op;
                self.out.lines[at] = line;
                at
            }
            None if when => self.emit(RegOp::JumpIfTrue { cond: c, to: 0 }, line),
            None => self.emit(RegOp::JumpIfFalse { cond: c, to: 0 }, line),
        }
    }

    /// The value of an integer expression made only of literals (and `const`s, which are already literals here), if it
    /// does not overflow or divide by zero (those stay as runtime errors).
    pub(super) fn const_int(&self, id: ExprId) -> Option<i64> {
        match &self.ir.exprs[id].kind {
            ExprKind::Const(Value::Int(n)) => Some(*n),
            ExprKind::Unary {
                op: UnOp::Neg,
                operand,
            } => self.const_int(*operand)?.checked_neg(),
            ExprKind::Binary {
                op,
                ty: Operand::Int,
                lhs,
                rhs,
            } => {
                let op = match op {
                    BinOp::Add => ArithOp::Add,
                    BinOp::Sub => ArithOp::Sub,
                    BinOp::Mul => ArithOp::Mul,
                    BinOp::Div => ArithOp::Div,
                    BinOp::Rem => ArithOp::Rem,
                    _ => return None,
                };
                op.int(self.const_int(*lhs)?, self.const_int(*rhs)?)
            }
            _ => None,
        }
    }
}
