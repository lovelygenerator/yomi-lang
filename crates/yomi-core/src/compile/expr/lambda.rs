//! Compilation: function values (references to `fn` and lambdas), their calls, and higher-order methods of `list`.

mod free;
mod hof;

use crate::base::ops::ListOp;
use crate::compile::*;
use free::free_names;

pub(crate) use crate::base::ops::Hof;
use crate::syntax::ast::{CondTerm, IfCond, Lambda, PathElem, Pattern};
use crate::value::FnValue;
use std::sync::Arc;

/// The name of a lambda's `fn` (appears as the location of runtime errors).
pub(in crate::compile) const LAMBDA_NAME: &str = "<lambda>";

impl Hof {
    pub(in crate::compile) const NAMES: &'static [&'static str] = &[
        "map",
        "filter",
        "any",
        "all",
        "find",
        "count",
        "fold",
        "sort_by",
        "min_by",
        "max_by",
        "position",
        "partition",
        "group_by",
        "flat_map",
        "filter_map",
        "take_while",
        "skip_while",
    ];

    pub(in crate::compile) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "map" => Hof::Map,
            "filter" => Hof::Filter,
            "any" => Hof::Any,
            "all" => Hof::All,
            "find" => Hof::Find,
            "count" => Hof::Count,
            "fold" => Hof::Fold,
            "sort_by" => Hof::SortBy,
            "min_by" => Hof::MinBy,
            "max_by" => Hof::MaxBy,
            "position" => Hof::Position,
            "partition" => Hof::Partition,
            "group_by" => Hof::GroupBy,
            "flat_map" => Hof::FlatMap,
            "filter_map" => Hof::FilterMap,
            "take_while" => Hof::TakeWhile,
            "skip_while" => Hof::SkipWhile,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

/// The lambda literal of a function argument that can be written in the loop of the higher-order method: it has `count`
/// parameters and none is annotated (an annotation is checked against the expected type by the general path).
pub(in crate::compile) fn inline_lambda(e: &Expr, count: usize) -> Option<&Lambda> {
    match e {
        Expr::Lambda(l) if l.params.len() == count && l.params.iter().all(|p| p.ty.is_none()) => {
            Some(l)
        }
        _ => None,
    }
}

/// Whether values of the type can be ordered (a key of `sort_by`, `min_by` and `max_by`; an element of `sort`).
pub(in crate::compile) fn is_orderable(ty: &Ty) -> bool {
    matches!(ty, Ty::Int | Ty::Float | Ty::Fixed | Ty::Str | Ty::Bool)
}

/// A record for checking whether local variables of function types are used across stop points (for one label). `seq` is a
/// sequential number in the order written, given to reads, stop points, and entering and leaving loops.
#[derive(Debug, Default)]
pub(in crate::compile) struct FnLive {
    seq: u32,
    /// Where a local variable of a function type was read (slot, number, block).
    uses: Vec<(u32, u32, u32)>,
    /// Where a local variable of a function type was assigned a whole value (slot, number, block).
    defs: Vec<(u32, u32, u32)>,
    /// Block parents (`blocks[b]` is the parent of block `b + 1`; 0 is outside the label).
    blocks: Vec<u32>,
    /// The current block.
    block: u32,
    stops: Vec<FnStop>,
    /// Loops (start number, end number, variables of function types in scope when entered).
    loops: Vec<(u32, u32, Vec<u32>)>,
    /// The loops currently entered (indices into `loops`).
    open: Vec<usize>,
    /// The slot and type name of the hidden `list` of each `for` currently entered that iterates a `list` containing function
    /// types.
    pub(in crate::compile) hidden: Vec<(u32, String)>,
}

/// One stop point or `call`.
#[derive(Debug)]
struct FnStop {
    seq: u32,
    pos: Pos,
    what: &'static str,
    /// The variables of function types in scope at that point (slot, type name).
    cands: Vec<(u32, String)>,
    /// The loops it was in (indices into `FnLive::loops`).
    loops: Vec<usize>,
}

impl Compiler<'_> {
    /// Records that a local variable of a function type was read (or, if `def`, assigned a whole value) (used for the liveness
    /// check).
    pub(in crate::compile) fn fn_access(&mut self, slot: u32, def: bool) {
        if let Some(c) = &mut self.cur {
            let l = &mut c.live;
            l.seq += 1;
            let at = (slot, l.seq, l.block);
            if def {
                l.defs.push(at);
            } else {
                l.uses.push(at);
            }
        }
    }

    pub(in crate::compile) fn fn_use(&mut self, slot: u32) {
        self.fn_access(slot, false);
    }

    /// Enters a block (the return value, the outer block, is passed when leaving).
    pub(in crate::compile) fn fn_block_enter(&mut self) -> u32 {
        let Some(c) = &mut self.cur else {
            return 0;
        };
        let l = &mut c.live;
        let outer = l.block;
        l.blocks.push(outer);
        l.block = l.blocks.len() as u32;
        outer
    }

    pub(in crate::compile) fn fn_block_exit(&mut self, outer: u32) {
        if let Some(c) = &mut self.cur {
            c.live.block = outer;
        }
    }

    /// The slots and type names of local variables of function types now in scope (including hidden `list`s of `for`).
    fn fn_locals_in_scope(&self) -> Vec<(u32, String)> {
        let Some(c) = &self.cur else {
            return Vec::new();
        };
        let mut out: Vec<(u32, String)> = c
            .scopes
            .iter()
            .flat_map(|sc| sc.values())
            .filter_map(|(slot, t)| {
                t.as_ref()
                    .filter(|t| t.contains_fn())
                    .map(|t| (*slot, t.name()))
            })
            .chain(c.live.hidden.iter().cloned())
            .collect();
        out.sort();
        out
    }

    /// Records a stop point or `call` (`what`). Local variables go into saves, but function values cannot, so if variables
    /// of function types in scope at that point are used later, it becomes an error when the body has been read
    /// ([`Compiler::fn_live_check`]).
    pub(in crate::compile) fn fn_stop(&mut self, pos: Pos, what: &'static str) {
        let cands = self.fn_locals_in_scope();
        if cands.is_empty() {
            return;
        }
        let c = self.ctx();
        let l = &mut c.live;
        l.seq += 1;
        l.stops.push(FnStop {
            seq: l.seq,
            pos,
            what,
            cands,
            loops: l.open.clone(),
        });
    }

    /// Enters a loop (`while` including its condition; `for` its body).
    pub(in crate::compile) fn fn_loop_enter(&mut self) {
        let in_scope: Vec<u32> = self
            .fn_locals_in_scope()
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        if let Some(c) = &mut self.cur {
            let l = &mut c.live;
            l.seq += 1;
            l.open.push(l.loops.len());
            l.loops.push((l.seq, u32::MAX, in_scope));
        }
    }

    /// Leaves a loop.
    pub(in crate::compile) fn fn_loop_exit(&mut self) {
        if let Some(c) = &mut self.cur {
            let l = &mut c.live;
            l.seq += 1;
            let k = l.open.pop().expect("ループの中");
            l.loops[k].1 = l.seq;
        }
    }

    /// Makes errors of local variables of function types that are used after a stop point or `call` (read later, or, inside a
    /// loop containing a stop point, a variable declared outside the loop is read).
    pub(in crate::compile) fn fn_live_check(&mut self) {
        let Some(c) = &mut self.cur else {
            return;
        };
        let live = std::mem::take(&mut c.live);
        // Whether block `a` is block `b` (or outside it)
        let encloses = |a: u32, mut b: u32| loop {
            if a == b {
                return true;
            }
            if b == 0 {
                return false;
            }
            b = live.blocks[b as usize - 1];
        };
        // Whether, after `from` and before `u`, there is a whole-value assignment in a block enclosing `u`'s block (`u` cannot be
        // reached without going through it)
        let redefined = |slot: u32, from: u32, u: u32, ub: u32| {
            live.defs
                .iter()
                .any(|&(s, d, db)| s == slot && from < d && d < u && encloses(db, ub))
        };
        // Whether it is read without being reassigned after `from` up to and including `to`
        let used_in = |slot: u32, from: u32, to: u32| {
            live.uses.iter().any(|&(s, u, ub)| {
                s == slot && from < u && u <= to && !redefined(slot, from, u, ub)
            })
        };
        for st in &live.stops {
            let found = st.cands.iter().find(|(slot, _)| {
                used_in(*slot, st.seq, u32::MAX)
                    || st.loops.iter().any(|&k| {
                        let (from, to, outer) = &live.loops[k];
                        outer.contains(slot) && used_in(*slot, *from, *to)
                    })
            });
            if let Some((_, ty)) = found {
                self.error(
                    st.pos,
                    DiagCode::FnNotSaveable,
                    vec![("type", s(ty)), ("what", s(st.what))],
                );
            }
        }
    }

    /// Turns the name of a `fn` into a function value (without captures). A `fn` without a return value cannot be a value.
    pub(in crate::compile) fn fn_ref(&mut self, flat: u32, written: &str, pos: Pos) -> Typed {
        if self.impure_use(pos, "fn") || self.private_fn_use(written, pos) {
            return self.failed();
        }
        if self.is_generic(flat) {
            self.name_error(pos, DiagCode::GenericFnValue, written);
            return self.failed();
        }
        let sig = self.fn_sigs[flat as usize].clone();
        if sig.has_mut() {
            self.name_error(pos, DiagCode::MutRefFnValue, written);
            return self.failed();
        }
        let ret = match sig.ret {
            RetTy::Ty(t) => t,
            RetTy::None => {
                self.name_error(pos, DiagCode::CallWithoutValue, written);
                return self.failed();
            }
            RetTy::Bad => return self.failed(),
        };
        let v = Value::Fn(Arc::new(FnValue {
            f: flat,
            captures: Box::new([]),
        }));
        let id = self.node(ExprKind::Const(v), pos.line);
        let params: Option<Vec<Ty>> = sig.params.into_iter().collect();
        (params.map(|p| Ty::Fn(p, Box::new(ret))), id)
    }

    /// Calls a local variable of a function type with `name(args, ...)`. Named arguments and defaults cannot be used.
    pub(in crate::compile) fn call_value(
        &mut self,
        callee: Typed,
        written: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        let unnamed = self.reject_named(written, args);
        let args = unnamed.as_slice();
        let (Some(Ty::Fn(params, ret)), callee) = callee else {
            self.discard_exprs(args);
            return self.failed();
        };
        if params.len() != args.len() {
            self.discard_exprs(args);
            self.arg_count_error(written, params.len(), args.len(), pos);
            return (Some(*ret), self.error_node());
        }
        let mut ids = Vec::new();
        for (i, (a, w)) in args.iter().zip(&params).enumerate() {
            let (got, id) = self.expr_ir(a, Some(w));
            let id = self.hoist_arg(args, i, got.as_ref(), id);
            self.expect_ty(a, got, w.clone());
            ids.push(id);
        }
        let id = self.node(ExprKind::CallValue { callee, args: ids }, pos.line);
        (Some(*ret), id)
    }

    /// A lambda. Parameter types are decided by annotations or by the expected function type (`hint_params`). The body becomes
    /// a hidden `fn`. Outer local variables used by the body (and REPL variables) are captured with their values at creation
    /// (by value).
    pub(in crate::compile) fn lambda_expr(
        &mut self,
        l: &Lambda,
        hint_params: Option<&[Ty]>,
        hint_ret: Option<&Ty>,
    ) -> Typed {
        let count_ok = hint_params.is_none_or(|h| h.len() == l.params.len());
        if let Some(h) = hint_params
            && !count_ok
        {
            self.arg_count_error("|…|", h.len(), l.params.len(), l.pos);
        }
        let mut ptys: Vec<Option<Ty>> = Vec::new();
        for (i, p) in l.params.iter().enumerate() {
            let hinted = hint_params.and_then(|h| h.get(i));
            let t = match (&p.ty, hinted) {
                (Some(tn), _) => {
                    let t = self.ty_from_name(tn);
                    if let (Some(t), Some(h)) = (&t, hinted)
                        && t != h
                    {
                        self.type_mismatch(p.pos, &h.name(), &t.name());
                    }
                    t
                }
                (None, Some(h)) => Some(h.clone()),
                (None, None) => {
                    self.error(p.pos, DiagCode::CannotInferType, vec![]);
                    None
                }
            };
            ptys.push(t);
        }
        let caps = self.captures_of(l);
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);
        let outer = self
            .cur
            .replace(LabelCtx::lambda(Vec::new(), HashMap::new()));
        let named = l
            .params
            .iter()
            .map(|p| (p.name.as_str(), Some(p.pos)))
            .zip(ptys.iter().cloned())
            .chain(caps.iter().map(|(n, _, t)| ((n.as_str(), None), t.clone())));
        for ((name, pos), ty) in named {
            if let Some(pos) = pos {
                if self.ctx().scopes[0].contains_key(name) {
                    self.name_error(pos, DiagCode::DuplicateName, name);
                }
                self.warn_if_builtin(name, pos);
            }
            let c = self.ctx();
            let slot = c.locals.len() as u32;
            c.locals.push(LocalInfo {
                name: name.to_string(),
                ty: ty.clone().unwrap_or(Ty::Int),
            });
            c.scopes[0].insert(name.to_string(), (slot, ty));
        }
        let (mut bt, body) = self.expr_ir(&l.body, hint_ret);
        if let Some(want) = hint_ret {
            self.expect_ty(&l.body, bt.clone(), want.clone());
            // Type errors in the body were reported here (do not also report a type mismatch of the whole expression)
            if bt.is_some() {
                bt = Some(want.clone());
            }
        }
        let ctx = std::mem::replace(&mut self.cur, outer).expect("ラムダ式の途中");
        let code = self.lambda_code(
            ctx,
            body,
            l.body.pos(),
            l.params.len() as u32,
            caps.len() as u32,
            bt.clone(),
        );
        self.lambdas[(f - self.fn_total) as usize] = Some(code);
        let line = l.pos.line;
        let id = if caps.is_empty() {
            let v = Value::Fn(Arc::new(FnValue {
                f,
                captures: Box::new([]),
            }));
            self.node(ExprKind::Const(v), line)
        } else {
            let captures = caps
                .iter()
                .map(|(_, place, ty)| {
                    let var = self.node(ExprKind::Var(*place), line);
                    self.depth_checked((ty.clone(), var), 1).1
                })
                .collect();
            self.node(ExprKind::MakeFn { f, captures }, line)
        };
        let ty = match (ptys.into_iter().collect::<Option<Vec<_>>>(), bt) {
            (Some(ps), Some(r)) if count_ok => Some(Ty::Fn(ps, Box::new(r))),
            _ => None,
        };
        (ty, id)
    }

    /// The names a lambda captures (name, source, type). Only those not visible from a `fn` body (outer local variables and
    /// REPL variables). Module variables are read with their values at the time of the call, the same as for `fn`.
    pub(in crate::compile) fn captures_of(
        &mut self,
        l: &Lambda,
    ) -> Vec<(String, PlaceRef, Option<Ty>)> {
        let mut bound: Vec<String> = l.params.iter().map(|p| p.name.clone()).collect();
        let mut free = Vec::new();
        free_names(&l.body, &mut bound, &mut free);
        let caps: Vec<_> = free
            .into_iter()
            .filter_map(|n| match self.lookup(&n)? {
                (true, slot, ty) => Some((n, PlaceRef::Local(slot), ty)),
                (false, _, _) if self.md().global_map.contains_key(&n) => None,
                (false, slot, ty) => Some((n, PlaceRef::Global(slot), ty)),
            })
            .collect();
        for (_, place, ty) in &caps {
            if let PlaceRef::Local(slot) = place {
                self.mark_read(*slot);
            }
            if let (PlaceRef::Local(slot), Some(t)) = (place, ty)
                && t.contains_fn()
            {
                self.fn_use(*slot);
            }
        }
        caps
    }

    /// A parameter that receives a function value. For a lambda, the parameter types are decided from `params` (if `ret` is
    /// given, the type of the body is also checked). If the type is not `fn(params) -> ret`, emits a diagnostic. Returns the
    /// return type (`None` if it cannot be decided) and the expression.
    pub(in crate::compile) fn fn_arg(
        &mut self,
        e: &Expr,
        params: &[Ty],
        ret: Option<&Ty>,
    ) -> (Option<Ty>, ExprId) {
        let (got, id) = match e {
            Expr::Lambda(l) => self.lambda_expr(l, Some(params), ret),
            Expr::Block(b) => self.fn_block(b, Some(params), ret),
            _ => {
                let hint = ret.map(|r| Ty::Fn(params.to_vec(), Box::new(r.clone())));
                self.expr_ir(e, hint.as_ref())
            }
        };
        let Some(got) = got else {
            return (None, id);
        };
        let got_ret = match &got {
            Ty::Fn(ps, r) if ps.as_slice() == params && ret.is_none_or(|w| **r == *w) => {
                return (Some((**r).clone()), id);
            }
            Ty::Fn(_, r) => (**r).clone(),
            _ => ret.cloned().unwrap_or(Ty::Unit),
        };
        let want = Ty::Fn(params.to_vec(), Box::new(ret.cloned().unwrap_or(got_ret)));
        self.type_mismatch(e.pos(), &want.name(), &got.name());
        (None, id)
    }
}
