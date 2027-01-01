//! Compilation: function values (references to `fn` and lambdas), their calls, and higher-order methods of `list`.

pub(in crate::compile::expr) mod free;
mod hof;

use crate::base::ops::ListOp;
use crate::compile::*;
use free::free_names;

pub(crate) use crate::base::ops::Hof;
use crate::syntax::ast::{CondTerm, IfCond, Lambda, PathElem, Pattern};
use crate::value::FnValue;
use alloc::collections::{BTreeMap, BTreeSet};

/// The name of a lambda's `fn` (appears as the location of runtime errors).
pub(in crate::compile) use crate::program::LAMBDA_NAME;

impl Hof {
    pub(in crate::compile) const NAMES: &'static [&'static str] = &[
        "map",
        "filter",
        "any",
        "all",
        "find",
        "count",
        "fold",
        "sorted_by_key",
        "min_by_key",
        "max_by_key",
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
            "sorted_by" | "sorted_by_key" => Hof::SortBy,
            "min_by" | "min_by_key" => Hof::MinBy,
            "max_by" | "max_by_key" => Hof::MaxBy,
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
/// parameters and none is annotated (an annotation is checked against the expected type by the general path), and its body
/// has no `return` or `?` (which would leave the loop).
pub(in crate::compile) fn inline_lambda(e: &Expr, count: usize) -> Option<&Lambda> {
    match e {
        Expr::Lambda(l)
            if l.params.len() == count
                && l.params.iter().all(|p| p.ty.is_none())
                && !crate::syntax::visit::leaves_early(&l.body) =>
        {
            Some(l)
        }
        _ => None,
    }
}

/// Whether values of the type can be ordered (a key of `sort_by`, `min_by` and `max_by`; an element of `sort`).
pub(in crate::compile) fn is_orderable(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Unit | Ty::Int | Ty::Float | Ty::Fixed | Ty::Str | Ty::Bool | Ty::Char
    )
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
    /// The number when the current statement began (the arguments of a stop point are computed in its statement), and how
    /// many local variables were declared before it.
    stmt_start: (u32, u32),
    /// Where a local variable was rewritten (slot, number).
    writes: Vec<(u32, u32)>,
    /// The hidden `list` of each `for` currently entered (its `idx` is the next slot).
    pub(in crate::compile) fors: Vec<u32>,
    /// The variables in scope with a value at each stop point and `call`, by number.
    pub(in crate::compile) held: BTreeMap<u32, Vec<u32>>,
}

/// One stop point or `call`.
#[derive(Debug)]
struct FnStop {
    seq: u32,
    pos: Pos,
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

    /// Marks the start of a statement (see `FnLive::stmt_start`). Returns the mark of the statement around it, for
    /// [`Compiler::fn_stmt_end`].
    pub(in crate::compile) fn fn_stmt_start(&mut self) -> (u32, u32) {
        let Some(c) = &mut self.cur else {
            return (0, 0);
        };
        let start = (c.live.seq, c.locals.len() as u32);
        core::mem::replace(&mut c.live.stmt_start, start)
    }

    pub(in crate::compile) fn fn_stmt_end(&mut self, outer: (u32, u32)) {
        if let Some(c) = &mut self.cur {
            c.live.stmt_start = outer;
        }
    }

    /// Records that the local variable `slot` was rewritten.
    pub(in crate::compile) fn fn_write(&mut self, slot: u32) {
        if let Some(c) = &mut self.cur {
            c.live.seq += 1;
            c.live.writes.push((slot, c.live.seq));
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
                    .filter(|t| self.holds_iter(t))
                    .map(|t| (*slot, t.name()))
            })
            .chain(c.live.hidden.iter().cloned())
            .collect();
        out.sort();
        out
    }

    /// Records a stop point or `call`. Local variables go into saves, but iterators cannot, so a load reaches a stop
    /// point where variables holding iterators in scope are used later by replaying the inputs from an earlier stop point
    /// ([`Compiler::fn_live_check`] finds those).
    ///
    /// Returns whether the statement of the stop point read local variables holding iterators before it (the arguments
    /// computed again on load would need them), and the number to look up in the result of `fn_live_check` and in
    /// `FnLive::held`.
    pub(in crate::compile) fn fn_stop(&mut self, pos: Pos) -> (bool, u32) {
        let read = self
            .cur
            .as_ref()
            .is_some_and(|c| c.live.uses.iter().any(|&(_, u, _)| u > c.live.stmt_start.0));
        let cands = self.fn_locals_in_scope();
        let c = self.ctx();
        let in_scope = c.scopes.iter().flat_map(|s| s.values());
        let mut held: Vec<u32> = in_scope.map(|(x, _)| *x).collect();
        held.extend(c.live.fors.iter().flat_map(|&x| [x, x + 1]));
        // A variable declared in the statement of the stop point (`let x = @f()`) has no value yet
        let before = c.live.stmt_start.1;
        held.retain(|x| *x < before);
        let l = &mut c.live;
        l.seq += 1;
        l.stops.push(FnStop {
            seq: l.seq,
            pos,
            cands,
            loops: l.open.clone(),
        });
        l.held.insert(l.seq, held);
        (read, l.seq)
    }

    /// Whether the current statement rewrote a local variable declared before it (as `xs.pop()` in the arguments of a stop
    /// point): computing the arguments again would rewrite it again.
    pub(in crate::compile) fn stmt_rewrites(&self) -> bool {
        self.cur.as_ref().is_some_and(|c| {
            let (start, locals) = c.live.stmt_start;
            let after = c.live.writes.iter().rev();
            after
                .take_while(|(_, n)| *n > start)
                .any(|(slot, _)| *slot < locals)
        })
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

    /// The numbers (from [`Compiler::fn_stop`]) of the stop points and `call`s after which local variables of function types
    /// are used (read later, or, inside a loop containing the stop point, a variable declared outside the loop is read).
    pub(in crate::compile) fn fn_live_check(&mut self) -> BTreeSet<u32> {
        let Some(c) = &mut self.cur else {
            return BTreeSet::new();
        };
        let live = core::mem::take(&mut c.live);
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
        let mut out = BTreeSet::new();
        for st in &live.stops {
            let after = st
                .cands
                .iter()
                .find(|(slot, _)| used_in(*slot, st.seq, u32::MAX));
            let in_loop = st.cands.iter().find(|(slot, _)| {
                st.loops.iter().any(|&k| {
                    let (from, to, outer) = &live.loops[k];
                    outer.contains(slot) && used_in(*slot, *from, *to)
                })
            });
            if after.is_some() || in_loop.is_some() {
                out.insert(st.seq);
            }
            // Each time round the loop, a save there keeps one more input
            if let Some((_, ty)) = in_loop {
                self.warn(st.pos, DiagCode::IterHeldInLoop, vec![("type", s(ty))]);
            }
        }
        out
    }

    /// Turns the name of a `fn` into a function value (without captures). A `fn` without a return value cannot be a value.
    pub(in crate::compile) fn fn_ref(&mut self, flat: u32, written: &str, pos: Pos) -> Typed {
        if self.impure_use(pos, "fn") || self.const_violation(pos, "fn_value", written) {
            return self.failed();
        }
        let errors = self.error_count();
        let ty = self.fn_value_type(flat, written, pos);
        if self.error_count() > errors {
            return self.failed();
        }
        let v = Value::Fn(Shared::new(FnValue {
            f: flat,
            captures: Box::new([]),
        }));
        (ty, self.node(ExprKind::Const(v), pos.line))
    }

    /// The function type of the `fn` named as a value (`None` if it cannot be a value or its declaration is wrong).
    pub(in crate::compile) fn fn_value_type(
        &mut self,
        flat: u32,
        written: &str,
        pos: Pos,
    ) -> Option<Ty> {
        self.deprecated_use(&crate::compile::attrs::DepKey::Fn(flat), pos);
        if self.private_fn_use(written, pos) {
            return None;
        }
        if self.is_generic(flat) {
            self.name_error(pos, DiagCode::GenericFnValue, written);
            return None;
        }
        let sig = self.fn_sigs[flat as usize].clone();
        let ret = match &sig.ret {
            RetTy::Ty(t) => t.clone(),
            // As a value, a `fn` that does not return is a `fn` returning `()`
            RetTy::None | RetTy::Never => Ty::Unit,
            RetTy::Bad => return None,
        };
        let params: Option<Vec<Ty>> = sig
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let p = p.clone()?;
                Some(if sig.is_mut(i) {
                    Ty::MutRef(Shared::new(p))
                } else {
                    p
                })
            })
            .collect();
        params.map(|p| Ty::Fn(p.into(), Shared::new(ret)))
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
            return (Some(Shared::unwrap_or_clone(ret)), self.error_node());
        }
        let mut ids = Vec::new();
        let start = self.ref_log.len();
        let mut direct = Vec::new();
        for (i, (a, w)) in args.iter().zip(params.iter()).enumerate() {
            // A `&mut` parameter takes `&mut place`, as for a `fn`
            let (w, is_mut) = match w {
                Ty::MutRef(inner) => (&**inner, true),
                w => (w, false),
            };
            let (got, id) = self.arg_ir((written, i, None), a, Some(w), is_mut, &mut direct);
            let id = if is_mut {
                id
            } else {
                self.hoist_arg(args, i, got.as_ref(), id)
            };
            self.expect_ty(a, got, w.clone());
            ids.push(id);
        }
        self.check_ref_conflicts(start, &direct, pos);
        let id = self.node(ExprKind::CallValue { callee, args: ids }, pos.line);
        (Some(Shared::unwrap_or_clone(ret)), id)
    }

    /// The type annotated on a lambda's parameter (`&mut T` is kept as [`Ty::MutRef`]).
    fn lambda_param_ty(&mut self, tn: &TyName) -> Option<Ty> {
        match (tn.name.as_str(), tn.args.as_slice()) {
            (crate::syntax::expr::MUT_REF_TYPE, [inner]) => {
                Some(Ty::MutRef(Shared::new(self.ty_from_name(inner)?)))
            }
            _ => self.ty_from_name(tn),
        }
    }

    /// The return type written as `-> T` (checked against the expected one).
    #[inline(never)]
    pub(in crate::compile::expr) fn lambda_ret(
        &mut self,
        l: &Lambda,
        hint_ret: Option<&Ty>,
    ) -> Option<Ty> {
        let written = self.ty_from_name(l.ret.as_ref()?)?;
        if let Some(h) = hint_ret
            && written != *h
        {
            self.type_mismatch(l.pos, &h.name(), &written.name());
        }
        Some(written)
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
        if self.const_violation(l.pos, "fn_value", "|…|") {
            return self.failed();
        }
        let written_ret = self.lambda_ret(l, hint_ret);
        let hint_ret = written_ret.as_ref().or(hint_ret);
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
                    let t = self.lambda_param_ty(tn);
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
            .replace(LabelCtx::lambda(Vec::new(), HashMap::default()));
        let named = l
            .params
            .iter()
            .map(|p| ((p.name.as_str(), Some(p.pos)), p.mutable))
            .zip(ptys.iter().cloned())
            .chain(
                caps.iter()
                    .map(|(n, _, t)| (((n.as_str(), None), None), t.clone())),
            );
        let mut refs = Vec::new();
        for (((name, pos), mutable), ty) in named {
            if let Some(pos) = pos {
                if self.ctx().scopes[0].contains_key(name) {
                    self.name_error(pos, DiagCode::DuplicateName, name);
                }
                self.warn_if_builtin(name, pos);
            }
            // A `&mut` parameter is read and written as a value of its type, in the caller's place
            let (ty, is_ref) = match ty {
                Some(Ty::MutRef(inner)) if pos.is_some() => (Some((*inner).clone()), true),
                other => (other, false),
            };
            let c = self.ctx();
            let slot = c.locals.len() as u32;
            c.locals.push(LocalInfo {
                name: name.to_string(),
                ty: ty.clone().unwrap_or(Ty::Int),
            });
            c.scopes[0].insert(name.to_string(), (slot, ty));
            if is_ref {
                c.muts.insert(slot, None);
                refs.push(slot);
            } else if mutable.is_some() {
                c.muts.insert(slot, mutable);
            }
            if let Some(pos) = pos {
                c.decl_at.insert(slot, pos);
            }
        }
        // A block body can `return` from the lambda, and any body can leave it with `?`
        {
            match hint_ret {
                Some(t) => self.ctx().ret = RetTy::Ty(t.clone()),
                None => {
                    self.ctx().ret = RetTy::Bad;
                    self.ctx().lambda_returns = Some(Vec::new());
                }
            }
        }
        // Places the body passes with `&mut` are in its own frame: they never overlap those of the call around it
        let ref_mark = self.ref_log.len();
        let diag_mark = self.diags.len();
        let (mut bt, body) = self.expr_ir(&l.body, hint_ret);
        self.keep_unit_tails(diag_mark, &l.body);
        self.ref_log.truncate(ref_mark);
        let tries = core::mem::take(&mut self.ctx().lambda_tries);
        if let (Some(rs), Some(b)) = (self.ctx().lambda_returns.take(), &bt) {
            for (p, t) in rs {
                if let Some(t) = t
                    && t != *b
                {
                    self.type_mismatch(p, &b.name(), &t.name());
                }
            }
            for (p, t) in tries {
                match (b, &t) {
                    (Ty::Option(_), Ty::Option(_)) => {}
                    (Ty::Result(_, want), Ty::Result(_, got)) => {
                        // The return type is decided by the body afterwards, so `?` does not convert here
                        if want != got {
                            self.error(
                                p,
                                DiagCode::QuestionNoFrom,
                                vec![("from", s(&got.name())), ("to", s(&want.name()))],
                            );
                        }
                    }
                    _ => self.error(
                        p,
                        DiagCode::QuestionReturnType,
                        vec![("name", s(LAMBDA_NAME)), ("reason", s("lambda"))],
                    ),
                }
            }
        }
        if let Some(want) = hint_ret {
            self.expect_ty(&l.body, bt.clone(), want.clone());
            // Type errors in the body were reported here (do not also report a type mismatch of the whole expression)
            if bt.is_some() {
                bt = Some(want.clone());
            }
        }
        self.warn_unused_mut();
        self.settle_places(&[], Some(body));
        let ctx = core::mem::replace(&mut self.cur, outer).expect("ラムダ式の途中");
        let fixed = crate::compile::stmt::body::fixed_params(&ctx, l.params.len());
        let mut code = self.lambda_code(
            ctx,
            body,
            l.body.pos(),
            (l.params.len() as u32, caps.len() as u32, refs),
            bt.clone(),
        );
        code.fixed = fixed;
        code.uncount_fixed_takes();
        let holds_iter = caps
            .iter()
            .any(|(_, _, t)| t.as_ref().is_none_or(|t| self.holds_iter(t)));
        if !holds_iter {
            code.site = Some(self.lambda_site(l));
        }
        self.lambdas[(f - self.fn_total) as usize] = Some(code);
        let line = l.pos.line;
        let id = if caps.is_empty() {
            let v = Value::Fn(Shared::new(FnValue {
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
            (Some(ps), Some(r)) if count_ok => Some(Ty::Fn(ps.into(), Shared::new(r))),
            _ => None,
        };
        (ty, id)
    }

    /// Takes back the `call_without_value` warnings (from `mark` on) of the calls that end the body of a lambda: they are what
    /// the lambda does, not a value it receives.
    fn keep_unit_tails(&mut self, mark: usize, body: &Expr) {
        if self.diags[mark..]
            .iter()
            .all(|d| d.code != DiagCode::CallWithoutValue)
        {
            return;
        }
        let mut tails = Vec::new();
        tail_calls(body, &mut tails);
        let mut i = 0;
        self.diags.retain(|d| {
            i += 1;
            i <= mark
                || d.code != DiagCode::CallWithoutValue
                || !tails.iter().any(|p| (p.line, p.col) == (d.line, d.col))
        });
    }

    /// Where a lambda is written, to name it in saves (see `FnCode::site`): the label or `fn` around it, the hash of its
    /// canonical text, and how many lambdas with the same text came before it there.
    fn lambda_site(&mut self, l: &Lambda) -> String {
        let params: Vec<String> = l
            .params
            .iter()
            .map(|p| match &p.ty {
                Some(t) => format!("{}: {}", p.name, crate::syntax::canon::ty(t)),
                None => p.name.clone(),
            })
            .collect();
        let text = format!(
            "|{}| {}",
            params.join(", "),
            crate::syntax::canon::expr(&l.body)
        );
        let hash = fnv1a(&[b"lambda", text.as_bytes()]);
        let unit = self.unit.as_ref().map_or("", |(n, _)| n.as_str());
        let module = &self.modules[self.cur_mod].name;
        let base = format!("{}#{hash:016x}", crate::base::ident::join(module, unit));
        let n = self.lambda_sites.entry(base.clone()).or_insert(0);
        let site = format!("{base}:{n}");
        *n += 1;
        site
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
        // The hidden function values of `T::name(…)` (the body names them only through the type parameter)
        let no_dicts = core::mem::take(&mut self.lambda_no_dicts);
        let mut dicts: Vec<String> = self
            .ctx()
            .scopes
            .iter()
            .flat_map(|sc| sc.keys())
            .filter(|n| {
                !no_dicts
                    && n.starts_with(crate::compile::expr::assoc::DICT_PREFIX)
                    && !free.contains(*n)
            })
            .cloned()
            .collect();
        dicts.sort();
        dicts.dedup();
        free.extend(dicts);
        // Methods of an outer receiver called without it use the receiver
        if let Some((recv, _)) = self.receivers.last()
            && !l.params.iter().any(|p| p.name == *recv)
            && !free.contains(recv)
            && free.iter().any(|n| self.receiver_for(n).is_some())
        {
            free.push(recv.clone());
        }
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
                && self.holds_iter(t)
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
                let hint = ret.map(|r| Ty::Fn(params.into(), Shared::new(r.clone())));
                self.expr_ir(e, hint.as_ref())
            }
        };
        let Some(got) = got else {
            return (None, id);
        };
        let got_ret = match &got {
            Ty::Fn(ps, r) if &ps[..] == params && ret.is_none_or(|w| **r == *w) => {
                return (Some((**r).clone()), id);
            }
            Ty::Fn(_, r) => (**r).clone(),
            _ => ret.cloned().unwrap_or(Ty::Unit),
        };
        let want = Ty::Fn(params.into(), Shared::new(ret.cloned().unwrap_or(got_ret)));
        self.type_mismatch(e.pos(), &want.name(), &got.name());
        (None, id)
    }
}

/// The positions of the calls that give the value of `e` (through the branches of `if` and `match`).
fn tail_calls(e: &Expr, out: &mut Vec<Pos>) {
    match e {
        Expr::If(i) => {
            for v in i.then.value.iter().chain(&i.otherwise.value) {
                tail_calls(v, out);
            }
        }
        Expr::Block(b) => {
            if let Some(Stmt::Collect(e, _)) = b.body.last() {
                tail_calls(e, out);
            }
        }
        Expr::Match(m) => m
            .arms
            .iter()
            .filter_map(|a| a.body.value.as_ref())
            .for_each(|v| tail_calls(v, out)),
        _ => out.push(e.pos()),
    }
}
