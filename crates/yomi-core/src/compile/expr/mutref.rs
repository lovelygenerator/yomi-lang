//! Compilation: parameters that rewrite the caller's place (`&mut`).

use crate::compile::heads::{PlaceKey, overlap};
use crate::compile::*;
use crate::ir::Ir;

/// A place passed with `&mut` (or updated as the receiver of a method that rewrites it), for the overlap check.
#[derive(Debug, Clone)]
pub(crate) struct RefDesc {
    root: PlaceRef,
    keys: Vec<PlaceKey>,
    /// The variable the place starts from, as written.
    name: String,
}

impl RefDesc {
    fn overlaps(&self, other: &RefDesc) -> bool {
        self.root == other.root && overlap(&self.keys, &other.keys)
    }
}

impl Compiler<'_> {
    /// Compiles an argument of a call. `is_mut` tells whether the parameter rewrites the caller's place; `callee` and `i` name it
    /// in diagnostics. A `&mut` argument is recorded in `direct` (its entry in `ref_log`).
    pub(in crate::compile) fn arg_ir(
        &mut self,
        (callee, i, name): (&str, usize, Option<&str>),
        a: &Expr,
        hint: Option<&Ty>,
        is_mut: bool,
        direct: &mut Vec<usize>,
    ) -> Typed {
        let arg = || name.map_or_else(|| (i + 1).to_string(), str::to_string);
        match (a, is_mut) {
            (Expr::MutRef(inner, at), true) => {
                if self.contract_impure(*at, "mut_ref", callee) {
                    self.discard_exprs(core::slice::from_ref(&**inner));
                    return self.failed();
                }
                let r = self.ref_arg(inner, callee, *at);
                if r.0.is_some() {
                    direct.push(self.ref_log.len() - 1);
                }
                if self.open.is_empty() {
                    return r;
                }
                self.settle_expr(r, hint, inner.pos())
            }
            (Expr::MutRef(inner, at), false) => {
                self.error(
                    *at,
                    DiagCode::UnexpectedMutRef,
                    vec![("name", s(callee)), ("arg", s(&arg()))],
                );
                self.expr_ir(inner, hint)
            }
            (other, true) if !matches!(other, Expr::Default(..)) => {
                self.error(
                    other.pos(),
                    DiagCode::MutRefRequired,
                    vec![("name", s(callee)), ("arg", s(&arg()))],
                );
                self.expr_ir(other, hint)
            }
            (other, _) => self.arg_expr(other, hint),
        }
    }

    /// `&mut place`: the place and its type (no value is read).
    pub(in crate::compile) fn ref_arg(&mut self, inner: &Expr, callee: &str, at: Pos) -> Typed {
        let Some((module, name, path)) = stmt::place_of(inner) else {
            self.name_error(inner.pos(), DiagCode::MutRefNotPlace, callee);
            self.expr(inner);
            return self.failed();
        };
        let keys_written: Vec<Option<i64>> = path
            .iter()
            .map(|p| match p {
                PathElem::Index(Expr::Int(n, ..), _) => Some(*n),
                _ => None,
            })
            .collect();
        let Some(t) = self.target(module.as_ref(), &name, &path, inner.pos()) else {
            return self.failed();
        };
        self.log_place(&t, &keys_written, &name);
        let ty = t.ty.clone();
        let id = self.node(
            ExprKind::RefArg {
                place: t.place,
                path: t.steps,
                indices: t.indices,
            },
            at.line,
        );
        (ty, id)
    }

    /// Records a place that is rewritten through a call (or by a method that rewrites its receiver).
    pub(in crate::compile) fn log_place(
        &mut self,
        t: &TargetInfo,
        written: &[Option<i64>],
        name: &str,
    ) {
        if let PlaceRef::Local(slot) = t.place {
            self.mark_read(slot);
            self.ctx().lets.assigned.insert(slot);
        }
        let keys = t
            .steps
            .iter()
            .zip(written.iter().copied().chain(core::iter::repeat(None)))
            .map(|(st, lit)| match (st, lit) {
                (PathStep::Field(f) | PathStep::Payload(f), _) => PlaceKey::Field(*f),
                (_, Some(n)) => PlaceKey::Lit(n),
                _ => PlaceKey::Any,
            })
            .collect();
        let (root, keys, _) = self.ctx().places.resolve(t.place, keys);
        self.ref_log.push(RefDesc {
            root,
            keys,
            name: name.to_string(),
        });
    }

    /// Reports places passed with `&mut` to one call that overlap each other, or that overlap a place rewritten while its
    /// other arguments are evaluated (the entries of `ref_log` from `start`; `direct` are the call's own).
    pub(in crate::compile) fn check_ref_conflicts(
        &mut self,
        start: usize,
        direct: &[usize],
        pos: Pos,
    ) {
        let mut bad: Option<String> = None;
        for (n, &d) in direct.iter().enumerate() {
            for e in start..self.ref_log.len() {
                if e == d || (direct.contains(&e) && direct[..n].contains(&e)) {
                    continue;
                }
                if direct.contains(&e) && e < d {
                    continue;
                }
                if self.ref_log[d].overlaps(&self.ref_log[e]) {
                    bad.get_or_insert_with(|| self.ref_log[d].name.clone());
                }
            }
        }
        if let Some(name) = bad {
            self.error(
                pos,
                DiagCode::MutRefConflict,
                vec![("name", s(&name)), ("what", s("call"))],
            );
        }
    }
}

/// Makes the `&mut` parameters of a `fn` (`slots`, in order) refer to the caller's places in the IR of its body.
pub(in crate::compile) fn remap_refs(ir: &mut Ir, slots: &[u32]) {
    let map = |p: &mut PlaceRef| {
        if let PlaceRef::Local(x) = *p
            && let Some(k) = slots.iter().position(|s| *s == x)
        {
            *p = PlaceRef::Ref(k as u32);
        }
    };
    for e in ir.exprs.iter_mut() {
        match &mut e.kind {
            ExprKind::Var(p) | ExprKind::RefArg { place: p, .. } => map(p),
            _ => {}
        }
    }
    for st in ir.stmts.iter_mut() {
        match &mut st.kind {
            StmtKind::Store { place, .. }
            | StmtKind::Compound { place, .. }
            | StmtKind::Mutate { place, .. } => map(place),
            _ => {}
        }
    }
}
