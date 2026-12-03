//! Compilation: a chain of `list` methods written with lambda literals (`xs.map(f).filter(g).fold(0, h)`) becomes one hidden
//! `fn` with one loop. The lambdas of the stages are called per element through all stages, so no intermediate `list` is made.

use super::body::Lowered;
use super::lambda::{LAMBDA_NAME, inline_lambda};
use super::*;
use crate::syntax::ast::Lambda;

/// The receiver at the bottom of a chain.
pub(super) enum Root<'a> {
    Expr(&'a Expr),
    /// A variable (`xs.map(..)` is parsed as a call of a package member until the name is known to be a variable).
    Var(String, Pos),
}

/// One method call of a chain.
pub(super) struct Call<'a> {
    name: &'a str,
    args: &'a [Expr],
    pos: Pos,
}

/// The method calls from the receiver outward: stages (`map` and `filter` with a lambda literal) and the last call.
pub(super) struct Chain<'a> {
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
}

enum StageKind {
    Map,
    Filter,
}

fn stage_lambda<'a>(name: &str, args: &'a [Expr]) -> Option<(StageKind, &'a Lambda)> {
    let kind = match name {
        "map" => StageKind::Map,
        "filter" => StageKind::Filter,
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
        "map" | "filter" => {
            one(args)?;
            Term::Collect
        }
        "count" => Term::Count(one(args)?),
        "any" => Term::Any(one(args)?),
        "all" => Term::All(one(args)?),
        "find" => Term::Find(one(args)?),
        "sort_by" => Term::Keyed(Method::ListSortBy, one(args)?),
        "min_by" => Term::Keyed(Method::ListMinBy, one(args)?),
        "max_by" => Term::Keyed(Method::ListMaxBy, one(args)?),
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
}

impl Compiler<'_> {
    /// Finds a chain that can be fused: at least one stage before the last call, which must be a method that ends the chain.
    /// Whether the receiver is a `list` is known only after it is compiled (`chain_expr`).
    pub(super) fn peel_chain<'a>(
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
                Expr::Method(b, n, a, p) if stage_lambda(n, a).is_some() => {
                    calls.push(Call {
                        name: n,
                        args: a,
                        pos: *p,
                    });
                    cur = b;
                }
                Expr::QueryCall(pkg, n, a, p)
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
        let extreme = matches!(term, Term::Keyed(m, _) if m != Method::ListSortBy);
        if calls.len() < 2 && !extreme {
            return None;
        }
        calls.reverse();
        Some(Chain { root, calls })
    }

    /// Compiles a chain found by `peel_chain`.
    pub(super) fn chain_expr(&mut self, chain: Chain) -> Typed {
        let (rt, r) = match &chain.root {
            Root::Expr(e) => self.expr_ir(e, None),
            Root::Var(n, p) => self.expr_ir(&Expr::Name(n.clone(), *p), None),
        };
        let Some(Ty::List(elem)) = &rt else {
            // Not a `list` (or a failed receiver): the methods are checked one by one
            let mut cur = (rt, r);
            for c in &chain.calls {
                cur = self.method_on(cur, c.name, c.args, c.pos);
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
            stages.push(stage_lambda(last.name, last.args).expect("collect は map か filter"));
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
            Term::Count(l) | Term::Any(l) | Term::All(l) | Term::Find(l) | Term::Keyed(_, l) => {
                lambdas.push(l)
            }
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

        // Slots: xs, acc (fold), captured values, out, keys, $list, $idx, x, then the value of each `map`.
        let has_acc = matches!(term, Term::Fold(..));
        let cap0 = 1 + u32::from(has_acc);
        let params = cap0 + caps.len() as u32;
        let sorted = matches!(term, Term::Keyed(Method::ListSortBy, _));
        // `min_by` and `max_by` keep the best element and its key instead of collecting them
        let extreme = matches!(term, Term::Keyed(m, _) if *m != Method::ListSortBy);
        let has_out = matches!(term, Term::Collect | Term::Count(_) | Term::Sum) || sorted;
        let has_keys = sorted;
        let out = params;
        let keys = params + u32::from(has_out);
        let (best, best_key, have, key) = (params, params + 1, params + 2, params + 3);
        let list = if extreme {
            key + 1
        } else {
            keys + u32::from(has_keys)
        };
        let (idx, x) = (list + 1, list + 2);
        let mut locals = vec![LocalInfo {
            name: "xs".to_string(),
            ty: Ty::Unit,
        }];
        let hidden = |n: &str| LocalInfo {
            name: n.to_string(),
            ty: Ty::Unit,
        };
        if let Some(t) = &acc_ty {
            locals.push(LocalInfo {
                name: "acc".to_string(),
                ty: t.clone(),
            });
        }
        let mut base_scope: HashMap<String, (u32, Option<Ty>)> = HashMap::new();
        for (i, (name, _, ty)) in caps.iter().enumerate() {
            base_scope.insert(name.clone(), (cap0 + i as u32, ty.clone()));
            locals.push(LocalInfo {
                name: name.clone(),
                ty: ty.clone().unwrap_or(Ty::Int),
            });
        }
        if has_out {
            locals.push(hidden("out"));
        }
        if has_keys {
            locals.push(hidden("keys"));
        }
        if extreme {
            locals.extend(["best", "best_key", "have", "key"].map(hidden));
        }
        locals.extend(["$list", "$idx"].map(hidden));
        locals.push(LocalInfo {
            name: "x".to_string(),
            ty: elem.clone(),
        });
        let mut next = x + 1;
        for (kind, _) in stages {
            if matches!(kind, StageKind::Map) {
                locals.push(LocalInfo {
                    name: format!("$v{}", locals.len()),
                    ty: Ty::Unit,
                });
            }
        }
        let outer = self.cur.replace(LabelCtx {
            ir: Ir::default(),
            locals,
            scopes: vec![HashMap::new()],
            ids: HashSet::new(),
            refs: LabelRefs::default(),
            loop_depth: 0,
            name: LAMBDA_NAME.to_string(),
            ret: RetTy::None,
            in_fn: true,
            live: Default::default(),
            lets: Default::default(),
        });
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);

        // Compile the lambdas in the order written, each with its parameters bound to the slots of the values it receives.
        let mut cur_slot = x;
        let mut cur_ty = Some(elem.clone());
        let mut ok = true;
        let mut ir_stages = Vec::new();
        let run = |this: &mut Self,
                   l: &Lambda,
                   slots: &[u32],
                   hints: &[Ty],
                   ret: Option<&Ty>|
         -> (Option<Ty>, ExprId) {
            let mut scope = base_scope.clone();
            let mut seen: Vec<&str> = Vec::new();
            for ((p, slot), ty) in l.params.iter().zip(slots).zip(hints) {
                if seen.contains(&p.name.as_str()) {
                    this.name_error(p.pos, DiagCode::DuplicateName, &p.name);
                }
                seen.push(&p.name);
                this.warn_if_builtin(&p.name, p.pos);
                scope.insert(p.name.clone(), (*slot, Some(ty.clone())));
            }
            this.ctx().scopes = vec![scope];
            let (mut bt, body) = this.expr_ir(&l.body, ret);
            if let Some(want) = ret {
                this.expect_ty(&l.body, bt.clone(), want.clone());
                if bt.is_some() {
                    bt = Some(want.clone());
                }
            }
            (bt, body)
        };
        for (kind, l) in stages {
            let Some(t) = cur_ty.clone() else {
                ok = false;
                break;
            };
            match kind {
                StageKind::Map => {
                    let (r, body) = run(self, l, &[cur_slot], &[t], None);
                    let value = next;
                    next += 1;
                    self.ctx().locals[value as usize].ty = r.clone().unwrap_or(Ty::Unit);
                    ir_stages.push(StageIr::Map { value, body });
                    cur_slot = value;
                    cur_ty = r;
                }
                StageKind::Filter => {
                    let (_, cond) = run(self, l, &[cur_slot], &[t], Some(&Ty::Bool));
                    ir_stages.push(StageIr::Filter { cond });
                }
            }
        }
        let mut term_body = None;
        let mut result_ty = None;
        if let (true, Some(t)) = (ok, cur_ty.clone()) {
            match term {
                Term::Collect => result_ty = Some(Ty::List(Box::new(t))),
                Term::Sum => match t {
                    Ty::Int | Ty::Float => result_ty = Some(t),
                    _ => self.unsupported_element("sum", &t, pos),
                },
                Term::Count(l) => {
                    term_body = Some(run(self, l, &[cur_slot], &[t], Some(&Ty::Bool)).1);
                    result_ty = Some(Ty::Int);
                }
                Term::Any(l) | Term::All(l) => {
                    term_body = Some(run(self, l, &[cur_slot], &[t], Some(&Ty::Bool)).1);
                    result_ty = Some(Ty::Bool);
                }
                Term::Find(l) => {
                    term_body = Some(
                        run(
                            self,
                            l,
                            &[cur_slot],
                            std::slice::from_ref(&t),
                            Some(&Ty::Bool),
                        )
                        .1,
                    );
                    result_ty = Some(Ty::Option(Box::new(t)));
                }
                Term::Keyed(method, l) => {
                    let (k, body) = run(self, l, &[cur_slot], std::slice::from_ref(&t), None);
                    term_body = Some(body);
                    match k {
                        Some(k) if !self.meets(&k, &Constraint::Ord) => {
                            self.unsupported_element(last.name, &k, pos);
                        }
                        Some(_) => {
                            result_ty = Some(if *method == Method::ListSortBy {
                                Ty::List(Box::new(t))
                            } else {
                                Ty::Option(Box::new(t))
                            });
                        }
                        None => {}
                    }
                }
                Term::Fold(_, l) => {
                    let acc = acc_ty.clone().expect("fold は初期値を持つ");
                    let (_, body) = run(self, l, &[1, cur_slot], &[acc.clone(), t], Some(&acc));
                    term_body = Some(body);
                    result_ty = Some(acc);
                }
            }
        }
        let mut ctx = std::mem::replace(&mut self.cur, outer).expect("連鎖の途中");
        if !ok || result_ty.is_none() {
            // A diagnostic was already emitted. The reserved function is never called.
            let empty = Lowered::default();
            self.lambdas[(f - self.fn_total) as usize] = Some(FnCode {
                module: self.cur_mod as u32,
                name: ctx.name,
                reg: empty.reg,
                lines: empty.lines,
                locals: Vec::new(),
                params,
                captures: 0,
                ret: None,
            });
            return self.failed();
        }

        // The body of the hidden function.
        let ir = &mut ctx.ir;
        let var = |ir: &mut Ir, slot: u32| ir.expr(ExprKind::Var(PlaceRef::Local(slot)), line);
        let konst = |ir: &mut Ir, v: Value| ir.expr(ExprKind::Const(v), line);
        let when = |ir: &mut Ir, cond: ExprId, body: Vec<StmtId>| {
            ir.stmt(
                StmtKind::If {
                    arms: vec![IfArm { cond, body, line }],
                    else_body: Vec::new(),
                },
                line,
            )
        };
        let push = |ir: &mut Ir, slot: u32, v: ExprId| {
            ir.stmt(
                StmtKind::Mutate {
                    place: PlaceRef::Local(slot),
                    path: Vec::new(),
                    indices: Vec::new(),
                    operands: vec![v],
                    action: Action::Push,
                },
                line,
            )
        };
        let mut stmts = Vec::new();
        let init_value = match term {
            Term::Count(_) => Some(Value::Int(0)),
            Term::Sum if result_ty == Some(Ty::Float) => Some(Value::Float(0.0)),
            Term::Sum => Some(Value::Int(0)),
            Term::Collect => Some(Value::List(Vec::new().into())),
            Term::Keyed(..) if sorted => Some(Value::List(Vec::new().into())),
            _ => None,
        };
        if extreme {
            let value = konst(ir, Value::Bool(false));
            stmts.push(ir.stmt(
                StmtKind::Store {
                    place: PlaceRef::Local(have),
                    value,
                },
                line,
            ));
        }
        if let Some(v) = init_value {
            let value = konst(ir, v);
            stmts.push(ir.stmt(
                StmtKind::Store {
                    place: PlaceRef::Local(out),
                    value,
                },
                line,
            ));
        }
        if has_keys {
            let value = konst(ir, Value::List(Vec::new().into()));
            stmts.push(ir.stmt(
                StmtKind::Store {
                    place: PlaceRef::Local(keys),
                    value,
                },
                line,
            ));
        }
        let ret = |ir: &mut Ir, v: ExprId| ir.stmt(StmtKind::Return(Some(v)), line);
        let tb = term_body;
        let mut body: Vec<StmtId> = match term {
            Term::Collect => {
                let v = var(ir, cur_slot);
                vec![push(ir, out, v)]
            }
            Term::Count(_) => {
                let one = konst(ir, Value::Int(1));
                let add = ir.stmt(
                    StmtKind::Compound {
                        place: PlaceRef::Local(out),
                        op: ArithOp::Add,
                        ty: Operand::Int,
                        value: one,
                    },
                    line,
                );
                vec![when(ir, tb.expect("本体"), vec![add])]
            }
            Term::Sum => {
                let v = var(ir, cur_slot);
                let ty = if result_ty == Some(Ty::Float) {
                    Operand::Float
                } else {
                    Operand::Int
                };
                vec![ir.stmt(
                    StmtKind::Compound {
                        place: PlaceRef::Local(out),
                        op: ArithOp::Add,
                        ty,
                        value: v,
                    },
                    line,
                )]
            }
            Term::Any(_) | Term::All(_) | Term::Find(_) => {
                let mut c = tb.expect("本体");
                if matches!(term, Term::All(_)) {
                    c = ir.expr(
                        ExprKind::Unary {
                            op: UnOp::Not,
                            operand: c,
                        },
                        line,
                    );
                }
                let v = match term {
                    Term::Find(_) => {
                        let v = var(ir, cur_slot);
                        ir.expr(ExprKind::Some(v), line)
                    }
                    _ => konst(ir, Value::Bool(matches!(term, Term::Any(_)))),
                };
                let r = ret(ir, v);
                vec![when(ir, c, vec![r])]
            }
            Term::Fold(..) => vec![ir.stmt(
                StmtKind::Store {
                    place: PlaceRef::Local(1),
                    value: tb.expect("本体"),
                },
                line,
            )],
            Term::Keyed(method, _) if extreme => {
                let store = |ir: &mut Ir, place: u32, value: ExprId| {
                    ir.stmt(
                        StmtKind::Store {
                            place: PlaceRef::Local(place),
                            value,
                        },
                        line,
                    )
                };
                let k = store(ir, key, tb.expect("本体"));
                let better = {
                    let (base, other) = (var(ir, key), var(ir, best_key));
                    let m = if *method == Method::ListMaxBy {
                        Method::KeyGreater
                    } else {
                        Method::KeyLess
                    };
                    ir.expr(
                        ExprKind::Method {
                            method: m,
                            base,
                            args: vec![other],
                        },
                        line,
                    )
                };
                let (v, kv) = (var(ir, cur_slot), var(ir, key));
                let (u1, u2) = (store(ir, best, v), store(ir, best_key, kv));
                let replace = when(ir, better, vec![u1, u2]);
                let (v, kv) = (var(ir, cur_slot), var(ir, key));
                let (f1, f2) = (store(ir, best, v), store(ir, best_key, kv));
                let t = konst(ir, Value::Bool(true));
                let f3 = store(ir, have, t);
                let cond = var(ir, have);
                let branch = ir.stmt(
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
                let v = var(ir, cur_slot);
                let a = push(ir, out, v);
                let b = push(ir, keys, tb.expect("本体"));
                vec![a, b]
            }
        };
        for stage in ir_stages.into_iter().rev() {
            body = match stage {
                StageIr::Filter { cond } => vec![when(ir, cond, body)],
                StageIr::Map { value, body: e } => {
                    let store = ir.stmt(
                        StmtKind::Store {
                            place: PlaceRef::Local(value),
                            value: e,
                        },
                        line,
                    );
                    let mut v = vec![store];
                    v.extend(body);
                    v
                }
            };
        }
        let iter = var(ir, 0);
        stmts.push(ir.stmt(
            StmtKind::For {
                iter,
                list,
                idx,
                var: x,
                key: None,
                kind: ForKind::List,
                body,
            },
            line,
        ));
        let result = match term {
            Term::Collect | Term::Count(_) | Term::Sum => var(ir, out),
            Term::Fold(..) => var(ir, 1),
            Term::Find(_) => konst(ir, Value::Option(None)),
            Term::Any(_) | Term::All(_) => konst(ir, Value::Bool(matches!(term, Term::All(_)))),
            Term::Keyed(..) if extreme => {
                let c = var(ir, have);
                let b = var(ir, best);
                let some = ir.expr(ExprKind::Some(b), line);
                let r = ret(ir, some);
                stmts.push(when(ir, c, vec![r]));
                konst(ir, Value::Option(None))
            }
            Term::Keyed(method, _) => {
                let base = var(ir, out);
                let k = var(ir, keys);
                ir.expr(
                    ExprKind::Method {
                        method: *method,
                        base,
                        args: vec![k],
                    },
                    line,
                )
            }
        };
        stmts.push(ret(ir, result));

        let nlocals = ctx.locals.len() as u32;
        let code = Body {
            ir: std::mem::take(&mut ctx.ir),
            stmts,
            tail: Tail::Return,
            in_fn: true,
            locals: nlocals,
            line,
        };
        let lowered = self.lower_body(&code, pos);
        self.lambdas[(f - self.fn_total) as usize] = Some(FnCode {
            module: self.cur_mod as u32,
            name: ctx.name,
            reg: lowered.reg,
            lines: lowered.lines,
            locals: ctx.locals,
            params,
            captures: 0,
            ret: None,
        });
        let mut ids = vec![root];
        ids.extend(init);
        for (_, place, _) in &caps {
            ids.push(self.node(ExprKind::Var(*place), line));
        }
        let id = self.node(ExprKind::CallFn { f, args: ids }, line);
        (result_ty, id)
    }
}
