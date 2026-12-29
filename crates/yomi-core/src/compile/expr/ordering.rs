//! Compilation: `x.cmp(y)` and the methods of `Ordering`, and the methods of `list` and `Iter<T>` that take a comparing or
//! combining function (`sort_by`, `min_by`, `max_by`, `reduce`, `scan`). The one-parameter forms of `sort_by`, `min_by` and
//! `max_by` are the old names of `*_by_key`: they warn and go on as `*_by_key`.

use crate::base::ops::{IterOp, OrdOp};
use crate::compile::*;

/// The built-in `Ordering`.
pub(in crate::compile) fn ordering_ty() -> Ty {
    Ty::Enum(
        crate::compile::decl::traits::ORDERING.into(),
        Shared::default(),
    )
}

/// The methods that take a comparing or combining function (for a receiver that is a `list` or an `Iter`).
pub(in crate::compile) const BY_FN_METHODS: &[&str] =
    &["sorted_by", "min_by", "max_by", "reduce", "scan"];

/// The new name of an old one-parameter `*_by`.
fn key_name(name: &str) -> &'static str {
    match name {
        "sorted_by" => "sorted_by_key",
        "min_by" => "min_by_key",
        _ => "max_by_key",
    }
}

/// Whether `ty` is a built-in type with `cmp` (those that meet `Ord` without an `impl`).
fn has_builtin_cmp(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Unit | Ty::Int | Ty::Float | Ty::Fixed | Ty::Str | Ty::Bool | Ty::Char | Ty::Tuple(_)
    )
}

/// Whether `name` is a built-in method of `ty` handled here.
pub(in crate::compile) fn is_ord_method(ty: &Ty, name: &str) -> bool {
    (name == "cmp" && has_builtin_cmp(ty))
        || (*ty == ordering_ty() && OrdOp::ORDERING_METHODS.iter().any(|(n, _)| *n == name))
}

impl Compiler<'_> {
    /// `x.cmp(y)` of a built-in type, or a method of `Ordering` (see [`is_ord_method`]).
    pub(in crate::compile) fn ord_method(
        &mut self,
        (bt, b): (&Ty, ExprId),
        name: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        let (op, ret) = if name == "cmp" {
            if !self.meets(bt, &Constraint::Ord) {
                self.discard_exprs(args);
                self.constraint_error(pos, None, bt, &Constraint::Ord);
                return (Some(ordering_ty()), self.error_node());
            }
            (OrdOp::Cmp, ordering_ty())
        } else {
            let op = OrdOp::ORDERING_METHODS
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, op)| *op)
                .expect("is_ord_method で確かめた");
            let ret = if op == OrdOp::Reverse || op == OrdOp::Then {
                ordering_ty()
            } else {
                Ty::Bool
            };
            (op, ret)
        };
        let want = if op == OrdOp::Cmp {
            vec![bt.clone()]
        } else if op == OrdOp::Then {
            vec![ordering_ty()]
        } else {
            Vec::new()
        };
        if want.len() != args.len() {
            self.discard_exprs(args);
            self.arg_count_error(name, want.len(), args.len(), pos);
            return (Some(ret), self.error_node());
        }
        let mut ids = Vec::new();
        for (a, w) in args.iter().zip(&want) {
            let (got, id) = self.expr_ir(a, Some(w));
            self.expect_ty(a, got, w.clone());
            ids.push(id);
        }
        let kind = ExprKind::Method {
            method: Method::Ord(op),
            base: b,
            args: ids,
        };
        (Some(ret), self.node(kind, pos.line))
    }

    /// Warns that an old one-parameter `sort_by`, `min_by` or `max_by` was written.
    pub(in crate::compile) fn warn_old_by(&mut self, name: &str, pos: Pos) {
        self.warn(
            pos,
            DiagCode::DeprecatedBuiltin,
            vec![("name", s(name)), ("new", s(key_name(name)))],
        );
    }

    /// `sort_by`, `min_by`, `max_by` (with a comparing function), `reduce` and `scan` of a `list` or an `Iter<elem>`
    /// (`iter`). `None` for an old one-parameter `*_by` written as a lambda, which is warned and then compiled as
    /// `*_by_key` by the caller.
    pub(in crate::compile) fn by_fn_method(
        &mut self,
        (b, elem, iter): (ExprId, &Ty, bool),
        name: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Option<Typed> {
        let by = matches!(name, "sorted_by" | "min_by" | "max_by");
        let want = if name == "scan" { 2 } else { 1 };
        if args.len() != want {
            self.discard_exprs(args);
            self.arg_count_error(name, want, args.len(), pos);
            return Some(self.failed());
        }
        let pair = [elem.clone(), elem.clone()];
        let elem_list = |t: Ty| Ty::list(t);
        if by {
            if let Expr::Lambda(l) = &args[0]
                && l.params.len() == 1
            {
                self.warn_old_by(name, pos);
                return None;
            }
            let (f, key) = match &args[0] {
                Expr::Lambda(_) | Expr::Block(_) => {
                    let (_, f) = self.fn_arg(&args[0], &pair, Some(&ordering_ty()));
                    (f, None)
                }
                other => {
                    let (got, f) = self.expr_ir(other, None);
                    match got {
                        Some(Ty::Fn(ps, r)) if ps.len() == 1 => {
                            self.warn_old_by(name, pos);
                            self.expect_ty(other, Some(ps[0].clone()), elem.clone());
                            if !self.meets(&r, &Constraint::Ord) {
                                self.constraint_error(other.pos(), None, &r, &Constraint::Ord);
                            }
                            (f, Some(()))
                        }
                        got => {
                            let w = Ty::Fn(pair.into(), Shared::new(ordering_ty()));
                            self.expect_ty(other, got, w);
                            (f, None)
                        }
                    }
                }
            };
            let op = match (name, key.is_some()) {
                ("sorted_by", true) => IterOp::SortByKey,
                ("sorted_by", false) => IterOp::SortByCmp,
                ("min_by", true) => IterOp::MinBy,
                ("min_by", false) => IterOp::MinByCmp,
                (_, true) => IterOp::MaxBy,
                _ => IterOp::MaxByCmp,
            };
            let ty = if name == "sorted_by" {
                elem_list(elem.clone())
            } else {
                Ty::option(elem.clone())
            };
            return Some((Some(ty), self.iter_node(op, vec![b, f], pos)));
        }
        if name == "reduce" {
            let (_, f) = self.fn_arg(&args[0], &pair, Some(elem));
            let ty = Ty::option(elem.clone());
            return Some((Some(ty), self.iter_node(IterOp::Reduce, vec![b, f], pos)));
        }
        let (acc, init) = self.expr_ir(&args[0], None);
        let Some(acc) = acc else {
            self.discard_exprs(&args[1..]);
            return Some(self.failed());
        };
        let (_, f) = self.fn_arg(&args[1], &[acc.clone(), elem.clone()], Some(&acc));
        let it = self.iter_node(IterOp::Scan, vec![b, init, f], pos);
        if iter {
            return Some((Some(crate::compile::expr::iter::iter_ty(acc)), it));
        }
        let list = self.iter_node(IterOp::CollectList, vec![it], pos);
        Some((Some(elem_list(acc)), list))
    }
}
