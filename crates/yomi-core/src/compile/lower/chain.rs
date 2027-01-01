//! Compilation: a chain of `list` methods written with lambda literals (`xs.map(f).filter(g).fold(0, h)`) becomes one hidden
//! `fn` with one loop. The lambdas of the stages are called per element through all stages, so no intermediate `list` is made.

use crate::value::OptionValue;

use crate::base::ops::ListOp;
use crate::compile::expr::lambda::inline_lambda;
use crate::compile::stmt::body::Lowered;
use crate::compile::*;
use crate::syntax::ast::Lambda;
use crate::syntax::visit::{Child, each_child};

/// The receiver at the bottom of a chain.
pub(in crate::compile) enum Root<'a> {
    Expr(&'a Expr),
    /// A variable (`xs.map(..)` is parsed as a call of a package member until the name is known to be a variable).
    Var(String, Pos),
}

/// One method call of a chain.
pub(in crate::compile) struct Call<'a> {
    name: &'a str,
    args: &'a [Expr],
    pos: Pos,
}

/// The method calls from the receiver outward: stages (`map` and `filter` with a lambda literal) and the last call.
pub(in crate::compile) struct Chain<'a> {
    root: Root<'a>,
    calls: Vec<Call<'a>>,
}

/// What the loop does with the elements that pass the stages.
enum Term<'a> {
    Collect,
    Count(&'a Lambda),
    Any(&'a Lambda),
    All(&'a Lambda),
    Find(&'a Lambda),
    Fold(&'a Expr, &'a Lambda),
    /// `sort_by`, `min_by` and `max_by`: the elements and their keys are collected, then one instruction picks.
    Keyed(Method, &'a Lambda),
    Sum,
    /// `position`: the index (counted among the values reaching it) of the first that passes.
    Position(&'a Lambda),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StageKind {
    Map,
    Filter,
    FilterMap,
    FlatMap,
    TakeWhile,
    SkipWhile,
}

impl StageKind {
    /// The hidden locals the stage uses (in slot order).
    fn locals(self) -> &'static [&'static str] {
        match self {
            StageKind::Map => &["$v"],
            StageKind::FilterMap => &["$v"],
            StageKind::FlatMap => &["$inner", "$ilist", "$iidx", "$v"],
            StageKind::SkipWhile => &["$skipped"],
            StageKind::Filter | StageKind::TakeWhile => &[],
        }
    }
}

fn stage_lambda<'a>(name: &str, args: &'a [Expr]) -> Option<(StageKind, &'a Lambda)> {
    let kind = match name {
        "map" => StageKind::Map,
        "filter" => StageKind::Filter,
        "filter_map" => StageKind::FilterMap,
        "flat_map" => StageKind::FlatMap,
        "take_while" => StageKind::TakeWhile,
        "skip_while" => StageKind::SkipWhile,
        _ => return None,
    };
    match args {
        [a] => inline_lambda(a, 1).map(|l| (kind, l)),
        _ => None,
    }
}

fn term_of<'a>(name: &str, args: &'a [Expr]) -> Option<Term<'a>> {
    let one = |args: &'a [Expr]| match args {
        [a] => inline_lambda(a, 1),
        _ => None,
    };
    Some(match name {
        "map" | "filter" | "filter_map" | "flat_map" | "take_while" | "skip_while" => {
            one(args)?;
            Term::Collect
        }
        "position" => Term::Position(one(args)?),
        "count" => Term::Count(one(args)?),
        "any" => Term::Any(one(args)?),
        "all" => Term::All(one(args)?),
        "find" => Term::Find(one(args)?),
        "sorted_by" | "sorted_by_key" => Term::Keyed(Method::ListSortBy, one(args)?),
        "min_by" | "min_by_key" => Term::Keyed(Method::ListMinBy, one(args)?),
        "max_by" | "max_by_key" => Term::Keyed(Method::ListMaxBy, one(args)?),
        "partition" => Term::Keyed(Method::List(ListOp::Partition), one(args)?),
        "group_by" => Term::Keyed(Method::List(ListOp::GroupBy), one(args)?),
        "fold" => match args {
            [init, f] if !matches!(init, Expr::Named(..)) => Term::Fold(init, inline_lambda(f, 2)?),
            _ => return None,
        },
        "sum" if args.is_empty() => Term::Sum,
        _ => return None,
    })
}

/// A stage after its lambda was compiled.
enum StageIr {
    Map { value: u32, body: ExprId },
    Filter { cond: ExprId },
    FilterMap { value: u32, body: ExprId },
    FlatMap { first: u32, body: ExprId },
    TakeWhile { cond: ExprId },
    SkipWhile { flag: u32, cond: ExprId },
}

impl Compiler<'_> {
    /// Finds a chain that can be fused: at least one stage before the last call, which must be a method that ends the chain.
    /// Whether the receiver is a `list` is known only after it is compiled (`chain_expr`).
    pub(in crate::compile) fn peel_chain<'a>(
        &self,
        base: &'a Expr,
        name: &'a str,
        args: &'a [Expr],
        pos: Pos,
    ) -> Option<Chain<'a>> {
        let term = term_of(name, args)?;
        let mut calls = vec![Call { name, args, pos }];
        let mut cur = base;
        let root = loop {
            match cur {
                Expr::Method(b, n, a, p, Sep::Dot) if stage_lambda(n, a).is_some() => {
                    calls.push(Call {
                        name: n,
                        args: a,
                        pos: *p,
                    });
                    cur = b;
                }
                Expr::QueryCall(pkg, n, a, p, ..)
                    if stage_lambda(n, a).is_some() && self.var_exists(pkg) =>
                {
                    calls.push(Call {
                        name: n,
                        args: a,
                        pos: *p,
                    });
                    break Root::Var(pkg.clone(), *p);
                }
                _ => break Root::Expr(cur),
            }
        };
        // `min_by` and `max_by` gain from the loop even when nothing comes before them (no list of keys is made)
        let extreme = matches!(term, Term::Keyed(Method::ListMinBy | Method::ListMaxBy, _));
        if calls.len() < 2 && !extreme {
            return None;
        }
        // The hidden `fn` takes the first value of `fold` before the captured values, which the stages before it take first
        // as written
        if matches!(term, Term::Fold(init, _) if self.may_write(init)) {
            return None;
        }
        calls.reverse();
        Some(Chain { root, calls })
    }

    /// Whether evaluating `e` could change a local variable, by how it is written.
    fn may_write(&self, e: &Expr) -> bool {
        let mut found = match e {
            Expr::MutRef(..)
            | Expr::Method(_, _, _, _, Sep::Dot)
            | Expr::Command(_)
            | Expr::LabelCall(_) => true,
            Expr::QueryCall(head, ..) => self.var_exists(head),
            _ => false,
        };
        if !found {
            each_child(e, &mut |c| {
                found = found
                    || match c {
                        Child::Expr(x) => self.may_write(x),
                        Child::Held(body, _) => !body.is_empty(),
                    };
            });
        }
        found
    }

    /// Compiles a chain found by `peel_chain`.
    pub(in crate::compile) fn chain_expr(&mut self, chain: Chain) -> Typed {
        let (rt, r) = match &chain.root {
            Root::Expr(e) => self.expr_ir(e, None),
            Root::Var(n, p) => self.expr_ir(&Expr::Name(n.clone(), *p), None),
        };
        let Some(Ty::List(elem)) = &rt else {
            // Not a `list` (or a failed receiver): the methods are checked one by one
            let mut cur = (rt, r);
            for c in &chain.calls {
                cur = self.method_on(cur, c.name, c.args, c.pos, (None, true));
            }
            return cur;
        };
        let elem = (**elem).clone();
        let (last, inner) = chain.calls.split_last().expect("連鎖は 2 つ以上");
        let term = term_of(last.name, last.args).expect("peel_chain で確かめた");
        let mut stages: Vec<(StageKind, &Lambda)> = inner
            .iter()
            .map(|c| stage_lambda(c.name, c.args).expect("peel_chain で確かめた"))
            .collect();
        if matches!(term, Term::Collect) {
            stages.push(stage_lambda(last.name, last.args).expect("collect は段のメソッド"));
        }
        // `take_while` after `flat_map` stops the outer loop, which the inner loop's `break` cannot: checked one by one
        let flat = stages.iter().position(|(k, _)| *k == StageKind::FlatMap);
        if flat.is_some_and(|f| stages[f..].iter().any(|(k, _)| *k == StageKind::TakeWhile)) {
            let mut cur = (Some(Ty::list(elem)), r);
            for c in &chain.calls {
                cur = self.method_on(cur, c.name, c.args, c.pos, (None, true));
            }
            return cur;
        }
        if matches!(last.name, "sorted_by" | "min_by" | "max_by") {
            self.warn_old_by(last.name, last.pos);
        }
        self.fused_loop(r, elem, &stages, &term, last)
    }

    fn fused_loop(
        &mut self,
        root: ExprId,
        elem: Ty,
        stages: &[(StageKind, &Lambda)],
        term: &Term,
        last: &Call,
    ) -> Typed {
        let pos = last.pos;
        let line = pos.line;
        let mut lambdas: Vec<&Lambda> = stages.iter().map(|(_, l)| *l).collect();
        let mut init = None;
        let mut acc_ty = None;
        match term {
            Term::Count(l)
            | Term::Any(l)
            | Term::All(l)
            | Term::Find(l)
            | Term::Keyed(_, l)
            | Term::Position(l) => lambdas.push(l),
            Term::Fold(e, l) => {
                let (t, id) = self.expr_ir(e, None);
                let Some(t) = t else {
                    return self.failed();
                };
                init = Some(id);
                acc_ty = Some(t);
                lambdas.push(l);
            }
            Term::Collect | Term::Sum => {}
        }
        let mut caps: Vec<(String, PlaceRef, Option<Ty>)> = Vec::new();
        for l in &lambdas {
            for c in self.captures_of(l) {
                if !caps.iter().any(|k| k.0 == c.0) {
                    caps.push(c);
                }
            }
        }
        let slots = FusedSlots::new(term, caps.len() as u32);
        let (locals, base_scope) = fused_locals(&slots, &elem, acc_ty.as_ref(), &caps, stages);
        let outer = self
            .cur
            .replace(LabelCtx::lambda(locals, HashMap::default()));
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);
        let typed = self.type_fused(stages, term, last, &slots, &base_scope, (elem, acc_ty));
        self.warn_unused_mut();
        let mut ctx = core::mem::replace(&mut self.cur, outer).expect("連鎖の途中");
        let Some(mut typed) = typed else {
            // A diagnostic was already emitted. The reserved function is never called.
            let empty = Lowered::default();
            self.lambdas[(f - self.fn_total) as usize] = Some(FnCode {
                site: None,
                module: self.cur_mod as u32,
                name: ctx.name,
                reg: empty.reg,
                lines: empty.lines,
                locals: Vec::new(),
                params: slots.params,
                captures: 0,
                refs: Vec::new(),
                fixed: 0,
                ret: None,
            });
            return self.failed();
        };
        let result_ty = typed.result.clone();
        let mut types = core::mem::take(&mut typed.types);
        let xs = ctx.locals[slots.x as usize].ty.clone();
        types.extend([
            (0, Ty::list(xs.clone())),
            (slots.list, Ty::list(xs)),
            (slots.idx, Ty::Int),
        ]);
        let stmts = fused_stmts(&mut ctx.ir, term, &slots, typed, line);
        let nlocals = ctx.locals.len() as u32;
        let code = Body {
            ir: core::mem::take(&mut ctx.ir),
            stmts,
            tail: Tail::Return,
            in_fn: true,
            locals: nlocals,
            kinds: crate::ir::local_kinds(&ctx.locals),
            line,
        };
        let lowered = self.lower_body(&code, pos);
        for (slot, t) in types {
            ctx.locals[slot as usize].ty = t;
        }
        self.lambdas[(f - self.fn_total) as usize] = Some(FnCode {
            site: None,
            module: self.cur_mod as u32,
            name: ctx.name,
            reg: lowered.reg,
            lines: lowered.lines,
            locals: ctx.locals,
            params: slots.params,
            captures: 0,
            refs: Vec::new(),
            fixed: slots.fixed(),
            ret: Some(result_ty.clone()),
        });
        let mut ids = vec![root];
        ids.extend(init);
        for (_, place, _) in &caps {
            ids.push(self.node(ExprKind::Var(*place), line));
        }
        let id = self.node(ExprKind::CallFn { f, args: ids }, line);
        (Some(result_ty), id)
    }

    /// Type-checks the lambdas of a fused chain in the order written, each with its parameters bound to the slots of the
    /// values it receives. `None` when a diagnostic was emitted.
    fn type_fused(
        &mut self,
        stages: &[(StageKind, &Lambda)],
        term: &Term,
        last: &Call,
        slots: &FusedSlots,
        base_scope: &Scope,
        (elem, acc_ty): (Ty, Option<Ty>),
    ) -> Option<FusedTyped> {
        let pos = last.pos;
        let mut cur_slot = slots.x;
        let mut cur_ty = elem;
        let mut next = slots.x + 1;
        let mut ir_stages = Vec::new();
        let mut types = Vec::new();
        for (kind, l) in stages {
            let first = next;
            next += kind.locals().len() as u32;
            match kind {
                StageKind::Map | StageKind::FilterMap | StageKind::FlatMap => {
                    let (r, body) =
                        self.fused_lambda(base_scope, l, &[cur_slot], &[cur_ty], None, false);
                    let value = next - 1;
                    let item = match (kind, r) {
                        (StageKind::Map, r) => r,
                        (StageKind::FilterMap, Some(Ty::Option(u)))
                        | (StageKind::FlatMap, Some(Ty::List(u))) => {
                            Some(Shared::unwrap_or_clone(u))
                        }
                        (_, Some(r)) => {
                            let want = if *kind == StageKind::FlatMap {
                                "list<_>"
                            } else {
                                "Option<_>"
                            };
                            self.type_mismatch(l.body.pos(), want, &r.name());
                            None
                        }
                        (_, None) => None,
                    };
                    self.ctx().locals[value as usize].ty = item.clone().unwrap_or(Ty::Unit);
                    if let (StageKind::FlatMap, Some(t)) = (kind, &item) {
                        types.extend([
                            (first, Ty::list(t.clone())),
                            (first + 1, Ty::list(t.clone())),
                            (first + 2, Ty::Int),
                        ]);
                    }
                    ir_stages.push(match kind {
                        StageKind::Map => StageIr::Map { value, body },
                        StageKind::FilterMap => StageIr::FilterMap { value, body },
                        _ => StageIr::FlatMap { first, body },
                    });
                    cur_slot = value;
                    cur_ty = item?;
                }
                StageKind::Filter | StageKind::TakeWhile | StageKind::SkipWhile => {
                    let t = cur_ty.clone();
                    let (_, cond) =
                        self.fused_lambda(base_scope, l, &[cur_slot], &[t], Some(&Ty::Bool), true);
                    ir_stages.push(match kind {
                        StageKind::Filter => StageIr::Filter { cond },
                        StageKind::TakeWhile => StageIr::TakeWhile { cond },
                        _ => {
                            types.push((first, Ty::Bool));
                            StageIr::SkipWhile { flag: first, cond }
                        }
                    });
                }
            }
        }
        let t = cur_ty;
        let mut term_body = None;
        let mut pred = |this: &mut Self, l: &Lambda| {
            let r = this.fused_lambda(
                base_scope,
                l,
                &[cur_slot],
                core::slice::from_ref(&t),
                Some(&Ty::Bool),
                matches!(term, Term::Find(_)),
            );
            term_body = Some(r.1);
        };
        let result = match term {
            Term::Collect => Ty::list(t.clone()),
            Term::Sum => match t {
                Ty::Int | Ty::Float | Ty::Fixed => t.clone(),
                _ => {
                    self.unsupported_element("sum", &t, pos);
                    return None;
                }
            },
            Term::Count(l) => {
                pred(self, l);
                Ty::Int
            }
            Term::Any(l) | Term::All(l) => {
                pred(self, l);
                Ty::Bool
            }
            Term::Find(l) => {
                pred(self, l);
                Ty::option(t.clone())
            }
            Term::Position(l) => {
                pred(self, l);
                Ty::option(Ty::Int)
            }
            Term::Keyed(method, l) => {
                let partition = *method == Method::List(ListOp::Partition);
                let ret = partition.then_some(&Ty::Bool);
                let (k, body) = self.fused_lambda(
                    base_scope,
                    l,
                    &[cur_slot],
                    core::slice::from_ref(&t),
                    ret,
                    true,
                );
                term_body = Some(body);
                let k = k?;
                if slots.extreme {
                    types.extend([
                        (slots.best, t.clone()),
                        (slots.best_key, k.clone()),
                        (slots.have, Ty::Bool),
                        (slots.key, k.clone()),
                    ]);
                } else {
                    types.extend([
                        (slots.out, Ty::list(t.clone())),
                        (slots.keys, Ty::list(k.clone())),
                    ]);
                }
                let list = Ty::list(t.clone());
                match method {
                    _ if partition => Ty::Tuple(vec![list.clone(), list].into()),
                    Method::List(ListOp::GroupBy) => {
                        if !self.meets(&k, &Constraint::Key) {
                            self.error(pos, DiagCode::InvalidMapKey, vec![("type", s(&k.name()))]);
                            return None;
                        }
                        Ty::map(k, list)
                    }
                    _ if !self.meets(&k, &Constraint::Ord) => {
                        self.unsupported_element(last.name, &k, pos);
                        return None;
                    }
                    Method::ListSortBy => list,
                    _ => Ty::option(t.clone()),
                }
            }
            Term::Fold(_, l) => {
                let acc = acc_ty.expect("fold は初期値を持つ");
                let (_, body) = self.fused_lambda(
                    base_scope,
                    l,
                    &[1, cur_slot],
                    &[acc.clone(), t.clone()],
                    Some(&acc),
                    false,
                );
                term_body = Some(body);
                acc
            }
        };
        match term {
            Term::Collect | Term::Sum => types.push((slots.out, result.clone())),
            Term::Count(_) | Term::Position(_) => types.push((slots.out, Ty::Int)),
            _ => {}
        }
        Some(FusedTyped {
            types,
            stages: ir_stages,
            term_body,
            result,
            cur_slot,
        })
    }

    /// Compiles one lambda of a fused chain with its parameters bound to `slots` (with the types `hints`) on top of the
    /// captured variables (`ret` and `reread` as for `lambda_in_loop`).
    fn fused_lambda(
        &mut self,
        base_scope: &Scope,
        l: &Lambda,
        slots: &[u32],
        hints: &[Ty],
        ret: Option<&Ty>,
        reread: bool,
    ) -> (Option<Ty>, ExprId) {
        self.ctx().scopes = vec![base_scope.clone()];
        self.lambda_in_loop(l, slots, hints, ret, reread)
    }
}

/// The local slots of the hidden function of a fused chain: `xs`, `acc` (fold), the captured values, `out`, `keys` (or
/// `best`, `best_key`, `have`, `key` for `min_by`/`max_by`), `$list`, `$idx`, `x`, then the value of each `map`.
struct FusedSlots {
    cap0: u32,
    params: u32,
    out: u32,
    keys: u32,
    best: u32,
    best_key: u32,
    have: u32,
    key: u32,
    list: u32,
    idx: u32,
    x: u32,
    has_out: bool,
    has_keys: bool,
    /// `min_by` and `max_by` keep the best element and its key instead of collecting them.
    extreme: bool,
}

impl FusedSlots {
    /// [`FnCode::fixed`]: the list and the captured values are only read (lambda bodies cannot assign them); the
    /// accumulator of `fold` is rewritten, so it is counted.
    fn fixed(&self) -> u64 {
        let all = crate::compile::stmt::body::all_params(self.params);
        if self.cap0 == 2 { all & !0b10 } else { all }
    }

    fn new(term: &Term, captures: u32) -> Self {
        let cap0 = 1 + u32::from(matches!(term, Term::Fold(..)));
        let params = cap0 + captures;
        let extreme = matches!(term, Term::Keyed(Method::ListMinBy | Method::ListMaxBy, _));
        let sorted = matches!(term, Term::Keyed(..)) && !extreme;
        let has_out = matches!(
            term,
            Term::Collect | Term::Count(_) | Term::Sum | Term::Position(_)
        ) || sorted;
        let has_keys = sorted;
        let keys = params + u32::from(has_out);
        let key = params + 3;
        let list = if extreme {
            key + 1
        } else {
            keys + u32::from(has_keys)
        };
        Self {
            cap0,
            params,
            out: params,
            keys,
            best: params,
            best_key: params + 1,
            have: params + 2,
            key,
            list,
            idx: list + 1,
            x: list + 2,
            has_out,
            has_keys,
            extreme,
        }
    }
}

/// What type-checking a fused chain gives: the stages, the body of the terminal's lambda, the result type and the slot of
/// the value reaching the terminal.
struct FusedTyped {
    /// The types of the hidden locals. They are given to the locals after the body is made, which does not depend on them.
    types: Vec<(u32, Ty)>,
    stages: Vec<StageIr>,
    term_body: Option<ExprId>,
    result: Ty,
    cur_slot: u32,
}

/// The locals of the hidden function (in the order of [`FusedSlots`]) and the scope of the captured values.
fn fused_locals(
    slots: &FusedSlots,
    elem: &Ty,
    acc_ty: Option<&Ty>,
    caps: &[(String, PlaceRef, Option<Ty>)],
    stages: &[(StageKind, &Lambda)],
) -> (Vec<LocalInfo>, Scope) {
    let local = |n: &str, ty: Ty| LocalInfo {
        name: n.to_string(),
        ty,
    };
    let hidden = |n: &str| local(n, Ty::Unit);
    let mut locals = vec![hidden("xs")];
    if let Some(t) = acc_ty {
        locals.push(local("acc", t.clone()));
    }
    let mut base_scope = HashMap::default();
    for (i, (name, _, ty)) in caps.iter().enumerate() {
        base_scope.insert(name.clone(), (slots.cap0 + i as u32, ty.clone()));
        locals.push(local(name, ty.clone().unwrap_or(Ty::Int)));
    }
    if slots.has_out {
        locals.push(hidden("out"));
    }
    if slots.has_keys {
        locals.push(hidden("keys"));
    }
    if slots.extreme {
        locals.extend(["best", "best_key", "have", "key"].map(hidden));
    }
    locals.extend(["$list", "$idx"].map(hidden));
    locals.push(local("x", elem.clone()));
    for (kind, _) in stages {
        for n in kind.locals() {
            let name = format!("{n}{}", locals.len());
            locals.push(hidden(&name));
        }
    }
    (locals, base_scope)
}

/// Small builders of IR nodes for the hidden function of a fused chain (all on one line).
struct FusedIr<'a> {
    ir: &'a mut Ir,
    line: u32,
}

impl FusedIr<'_> {
    fn var(&mut self, slot: u32) -> ExprId {
        self.ir
            .expr(ExprKind::Var(PlaceRef::Local(slot)), self.line)
    }

    fn konst(&mut self, v: Value) -> ExprId {
        self.ir.expr(ExprKind::Const(v), self.line)
    }

    fn when(&mut self, cond: ExprId, body: Vec<StmtId>) -> StmtId {
        let line = self.line;
        self.ir.stmt(
            StmtKind::If {
                arms: vec![IfArm { cond, body, line }],
                else_body: Vec::new(),
            },
            line,
        )
    }

    fn push(&mut self, slot: u32, v: ExprId) -> StmtId {
        self.ir.stmt(
            StmtKind::Mutate {
                place: PlaceRef::Local(slot),
                path: Vec::new(),
                indices: Vec::new(),
                operands: vec![v],
                action: Action::Push,
            },
            self.line,
        )
    }

    fn store(&mut self, slot: u32, value: ExprId) -> StmtId {
        self.ir.stmt(
            StmtKind::Store {
                place: PlaceRef::Local(slot),
                value,
            },
            self.line,
        )
    }

    fn store_const(&mut self, slot: u32, v: Value) -> StmtId {
        let value = self.konst(v);
        self.store(slot, value)
    }

    fn ret(&mut self, v: ExprId) -> StmtId {
        self.ir.stmt(StmtKind::Return(Some(v)), self.line)
    }

    fn add_to(&mut self, slot: u32, ty: Operand, value: ExprId) -> StmtId {
        self.ir.stmt(
            StmtKind::Compound {
                place: PlaceRef::Local(slot),
                op: ArithOp::Add,
                ty,
                value,
            },
            self.line,
        )
    }

    fn method(&mut self, method: Method, base: ExprId, arg: ExprId) -> ExprId {
        self.ir.expr(
            ExprKind::Method {
                method,
                base,
                args: vec![arg],
            },
            self.line,
        )
    }
}

/// The statements of the hidden function of a fused chain: setting up the results, one loop over the list running the
/// stages and the terminal, and returning the result.
fn fused_stmts(
    ir: &mut Ir,
    term: &Term,
    s: &FusedSlots,
    typed: FusedTyped,
    line: u32,
) -> Vec<StmtId> {
    let mut b = FusedIr { ir, line };
    let sum_operand = Operand::of(Some(&typed.result));
    let mut stmts = Vec::new();
    if s.extreme {
        stmts.push(b.store_const(s.have, Value::Bool(false)));
    }
    let init_value = match term {
        Term::Count(_) | Term::Position(_) => Some(Value::Int(0)),
        Term::Sum => Some(match sum_operand {
            Operand::Float => Value::Float(0.0),
            Operand::Fixed => Value::Fixed(crate::value::Fixed::ZERO),
            _ => Value::Int(0),
        }),
        Term::Collect => Some(Value::List(Vec::new().into())),
        Term::Keyed(..) if s.has_keys => Some(Value::List(Vec::new().into())),
        _ => None,
    };
    if let Some(v) = init_value {
        stmts.push(b.store_const(s.out, v));
    }
    if s.has_keys {
        stmts.push(b.store_const(s.keys, Value::List(Vec::new().into())));
    }
    let mut body = term_step(&mut b, term, s, &typed, sum_operand);
    for stage in typed.stages.iter().filter_map(|st| match st {
        StageIr::SkipWhile { flag, .. } => Some(*flag),
        _ => None,
    }) {
        stmts.push(b.store_const(stage, Value::Bool(false)));
    }
    for stage in typed.stages.into_iter().rev() {
        body = match stage {
            StageIr::Filter { cond } => vec![b.when(cond, body)],
            StageIr::Map { value, body: e } => {
                let mut v = vec![b.store(value, e)];
                v.extend(body);
                v
            }
            StageIr::FilterMap { value, body: e } => {
                let line = b.line;
                let pat = Pat::Some(Box::new(Pat::Bind(value, line)), line);
                vec![b.ir.stmt(
                    StmtKind::Match {
                        scrutinee: e,
                        arms: vec![IrArm {
                            pat,
                            guard: None,
                            body,
                            line,
                        }],
                    },
                    line,
                )]
            }
            StageIr::FlatMap { first, body: e } => {
                let store = b.store(first, e);
                let iter = b.var(first);
                let each = b.ir.stmt(
                    StmtKind::For {
                        iter,
                        list: first + 1,
                        idx: first + 2,
                        var: first + 3,
                        key: None,
                        kind: ForKind::List,
                        body,
                    },
                    b.line,
                );
                vec![store, each]
            }
            StageIr::TakeWhile { cond } => {
                let not = b.ir.expr(
                    ExprKind::Unary {
                        op: UnOp::Not,
                        operand: cond,
                    },
                    b.line,
                );
                let stop = b.ir.stmt(StmtKind::Break(0), b.line);
                let mut v = vec![b.when(not, vec![stop])];
                v.extend(body);
                v
            }
            StageIr::SkipWhile { flag, cond } => {
                // Once an element fails, the rest pass without calling the function
                let not = b.ir.expr(
                    ExprKind::Unary {
                        op: UnOp::Not,
                        operand: cond,
                    },
                    b.line,
                );
                let skipped = b.var(flag);
                let pass = b.ir.expr(
                    ExprKind::Binary {
                        op: BinOp::Or,
                        ty: Operand::Other,
                        lhs: skipped,
                        rhs: not,
                    },
                    b.line,
                );
                let mut v = vec![b.store_const(flag, Value::Bool(true))];
                v.extend(body);
                vec![b.when(pass, v)]
            }
        };
    }
    let iter = b.var(0);
    stmts.push(b.ir.stmt(
        StmtKind::For {
            iter,
            list: s.list,
            idx: s.idx,
            var: s.x,
            key: None,
            kind: ForKind::List,
            body,
        },
        line,
    ));
    let result = match term {
        Term::Collect | Term::Count(_) | Term::Sum => b.var(s.out),
        Term::Fold(..) => b.var(1),
        Term::Find(_) | Term::Position(_) => b.konst(Value::Option(OptionValue(None))),
        Term::Any(_) | Term::All(_) => b.konst(Value::Bool(matches!(term, Term::All(_)))),
        Term::Keyed(..) if s.extreme => {
            let c = b.var(s.have);
            let best = b.var(s.best);
            let some = b.ir.expr(ExprKind::Some(best), line);
            let r = b.ret(some);
            stmts.push(b.when(c, vec![r]));
            b.konst(Value::Option(OptionValue(None)))
        }
        Term::Keyed(method, _) => {
            let base = b.var(s.out);
            let k = b.var(s.keys);
            b.method(*method, base, k)
        }
    };
    stmts.push(b.ret(result));
    stmts
}

/// What the terminal does with each value that reaches it.
fn term_step(
    b: &mut FusedIr<'_>,
    term: &Term,
    s: &FusedSlots,
    typed: &FusedTyped,
    sum_operand: Operand,
) -> Vec<StmtId> {
    let cur = typed.cur_slot;
    let tb = || typed.term_body.expect("本体");
    match term {
        Term::Collect => {
            let v = b.var(cur);
            vec![b.push(s.out, v)]
        }
        Term::Count(_) => {
            let one = b.konst(Value::Int(1));
            let add = b.add_to(s.out, Operand::Int, one);
            vec![b.when(tb(), vec![add])]
        }
        Term::Sum => {
            let v = b.var(cur);
            vec![b.add_to(s.out, sum_operand, v)]
        }
        Term::Any(_) | Term::All(_) | Term::Find(_) => {
            let mut c = tb();
            if matches!(term, Term::All(_)) {
                c = b.ir.expr(
                    ExprKind::Unary {
                        op: UnOp::Not,
                        operand: c,
                    },
                    b.line,
                );
            }
            let v = match term {
                Term::Find(_) => {
                    let v = b.var(cur);
                    b.ir.expr(ExprKind::Some(v), b.line)
                }
                _ => b.konst(Value::Bool(matches!(term, Term::Any(_)))),
            };
            let r = b.ret(v);
            vec![b.when(c, vec![r])]
        }
        Term::Position(_) => {
            let at = b.var(s.out);
            let some = b.ir.expr(ExprKind::Some(at), b.line);
            let r = b.ret(some);
            let found = b.when(tb(), vec![r]);
            let one = b.konst(Value::Int(1));
            vec![found, b.add_to(s.out, Operand::Int, one)]
        }
        Term::Fold(..) => vec![b.store(1, tb())],
        Term::Keyed(method, _) if s.extreme => {
            let k = b.store(s.key, tb());
            // The least key keeps the first of equal keys (`key < best`), the greatest the last (`!(key < best)`)
            let better = {
                let (base, other) = (b.var(s.key), b.var(s.best_key));
                let less = b.method(Method::KeyLess, base, other);
                if *method == Method::ListMaxBy {
                    b.ir.expr(
                        ExprKind::Unary {
                            op: UnOp::Not,
                            operand: less,
                        },
                        b.line,
                    )
                } else {
                    less
                }
            };
            let (v, kv) = (b.var(cur), b.var(s.key));
            let (u1, u2) = (b.store(s.best, v), b.store(s.best_key, kv));
            let replace = b.when(better, vec![u1, u2]);
            let (v, kv) = (b.var(cur), b.var(s.key));
            let (f1, f2) = (b.store(s.best, v), b.store(s.best_key, kv));
            let f3 = b.store_const(s.have, Value::Bool(true));
            let cond = b.var(s.have);
            let line = b.line;
            let branch = b.ir.stmt(
                StmtKind::If {
                    arms: vec![IfArm {
                        cond,
                        body: vec![replace],
                        line,
                    }],
                    else_body: vec![f1, f2, f3],
                },
                line,
            );
            vec![k, branch]
        }
        Term::Keyed(..) => {
            let v = b.var(cur);
            let a = b.push(s.out, v);
            let k = b.push(s.keys, tb());
            vec![a, k]
        }
    }
}
