//! The built-in checks `assert`, `assert_eq` and `assert_ne` (`spec/language/12-builtins/08-functions.md`).

use super::*;

/// Whether `name` is one of the built-in checks.
pub(in crate::compile) fn is_assert(name: &str) -> bool {
    matches!(name, "assert" | "assert_eq" | "assert_ne")
}

impl Compiler<'_> {
    /// `assert(cond[, message])`, `assert_eq(left, right[, message])`, `assert_ne(left, right[, message])`: an `if` whose
    /// other branch is the runtime error, so that the message is evaluated only when the check fails. The two values of
    /// `assert_eq` and `assert_ne` are kept in hidden local variables to be shown.
    #[inline(never)]
    pub(in crate::compile) fn assert_call(
        &mut self,
        name: &str,
        args: &[Expr],
        spans: &crate::syntax::ast::CallSpans,
        p: Pos,
    ) -> Typed {
        let unnamed = self.reject_named(name, args);
        let args = unnamed.as_slice();
        let compared = name != "assert";
        let want = if compared { 2 } else { 1 };
        if args.len() < want || args.len() > want + 1 {
            self.discard_exprs(args);
            self.arg_count_error(name, want + 1, args.len(), p);
            return self.failed();
        }
        let text = |c: &Self, i: usize| {
            spans
                .args
                .get(i)
                .map(|&(a, b)| c.source_between(a, b))
                .unwrap_or_default()
        };
        let line = p.line;
        let mut stmts = Vec::new();
        let (cond, values, condition) = if compared {
            let op = if name == "assert_eq" {
                BinOp::Eq
            } else {
                BinOp::Ne
            };
            let BinOperands { lt, lhs, rt, rhs } =
                self.binary_operands(op, &args[0], &args[1], None);
            let mut side = |t: &Option<Ty>| {
                let name = self.ctx().hidden_name("$assert");
                self.contract_local(name, t.clone().unwrap_or(Ty::Unit))
            };
            let (left, right) = (side(&lt), side(&rt));
            for (slot, value) in [(left, lhs), (right, rhs)] {
                self.push_stmt(
                    &mut stmts,
                    StmtKind::Store {
                        place: PlaceRef::Local(slot),
                        value,
                    },
                    line,
                );
            }
            let var = |c: &mut Self, slot| c.node(ExprKind::Var(PlaceRef::Local(slot)), line);
            let (lhs, rhs) = (var(self, left), var(self, right));
            let operands = BinOperands { lt, lhs, rt, rhs };
            let (t, cmp) = self.binary_typed(op, &args[0], &args[1], p, operands);
            if t.is_none() {
                return self.failed();
            }
            let shown = vec![var(self, left), var(self, right)];
            let values = self.node(ExprKind::Tuple(shown), line);
            let sign = if op == BinOp::Eq { "==" } else { "!=" };
            let condition = format!("{} {sign} {}", text(self, 0), text(self, 1));
            (cmp, Some(values), condition)
        } else {
            let (t, cond) = self.expr_ir(&args[0], Some(&Ty::Bool));
            self.check_arg_type((name, 0, None), &args[0], Some(&Ty::Bool), t.as_ref());
            (cond, None, text(self, 0))
        };
        let message = args.get(want).map(|a| {
            let (t, id) = self.expr_ir(a, Some(&Ty::Str));
            self.check_arg_type((name, want, None), a, Some(&Ty::Str), t.as_ref());
            id
        });
        let fail = self.node(
            ExprKind::AssertFail {
                condition: condition.into(),
                values,
                message,
            },
            line,
        );
        let then = self.node(ExprKind::Const(Value::Unit), line);
        let check = self.node(
            ExprKind::If {
                cond,
                then,
                otherwise: fail,
            },
            line,
        );
        if stmts.is_empty() {
            return (Some(Ty::Unit), check);
        }
        let block = self.node(
            ExprKind::Block {
                stmts,
                value: check,
            },
            line,
        );
        (Some(Ty::Unit), block)
    }

    /// The source of the current module from `start` to `end` (exclusive; lines from 1, columns in characters from 1),
    /// with each line break and the indent after it written as one space.
    fn source_between(&self, start: Pos, end: Pos) -> String {
        let Some(src) = self.sources.get(self.cur_mod) else {
            return String::new();
        };
        let mut out = String::new();
        for (i, l) in src.lines().enumerate() {
            let no = i as u32 + 1;
            if no < start.line || no > end.line {
                continue;
            }
            let from = if no == start.line {
                start.col.saturating_sub(1) as usize
            } else {
                0
            };
            let to = if no == end.line {
                end.col.saturating_sub(1) as usize
            } else {
                usize::MAX
            };
            let part: String = l.chars().skip(from).take(to.saturating_sub(from)).collect();
            if no == start.line {
                out.push_str(&part);
            } else {
                out.push(' ');
                out.push_str(part.trim_start());
            }
        }
        out.trim().to_string()
    }
}
