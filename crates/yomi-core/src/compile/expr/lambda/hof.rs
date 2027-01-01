//! Compilation: higher-order methods of lists (`map`, `filter`, ...): their types, their code and inlining a lambda argument.

use crate::value::OptionValue;

use super::*;

/// How a higher-order method calls its function argument.
#[derive(Clone, Copy)]
pub(super) enum Callee {
    /// Through the function value in the slot `f`.
    Value,
    /// The expression written in place (the body of a lambda).
    Inline(ExprId),
}

/// The local variable slots of the body of a higher-order method. Slot 0 is `xs`, followed by `acc` (`fold`), then the
/// function value or the captured values.
pub(super) struct HofSlots {
    acc: u32,
    f: u32,
    out: u32,
    has_out: bool,
    list: u32,
    idx: u32,
    x: u32,
    params: u32,
}

impl HofSlots {
    fn new(hof: Hof, extra: u32) -> Self {
        let acc = 1;
        let f = if hof == Hof::Fold { 2 } else { 1 };
        let out = f + extra;
        let has_out = !matches!(hof, Hof::Any | Hof::All | Hof::Find | Hof::Fold);
        let list = out + u32::from(has_out);
        HofSlots {
            acc,
            f,
            out,
            has_out,
            list,
            idx: list + 1,
            x: list + 2,
            params: out,
        }
    }
}

/// The statements of the body of a higher-order method, at `line`.
pub(super) fn hof_stmts(
    ir: &mut Ir,
    hof: Hof,
    s: &HofSlots,
    callee: Callee,
    line: u32,
) -> Vec<StmtId> {
    let (out, list, idx, x, f) = (s.out, s.list, s.idx, s.x, s.f);
    let var = |ir: &mut Ir, slot: u32| ir.expr(ExprKind::Var(PlaceRef::Local(slot)), line);
    let konst = |ir: &mut Ir, v: Value| ir.expr(ExprKind::Const(v), line);
    let ret = |ir: &mut Ir, v: ExprId| ir.stmt(StmtKind::Return(Some(v)), line);
    let call = |ir: &mut Ir, args: Vec<u32>| match callee {
        Callee::Inline(e) => e,
        Callee::Value => {
            let callee = var(ir, f);
            let args = args.into_iter().map(|a| var(ir, a)).collect();
            ir.expr(ExprKind::CallValue { callee, args }, line)
        }
    };
    let when = |ir: &mut Ir, cond: ExprId, body: Vec<StmtId>| {
        ir.stmt(
            StmtKind::If {
                arms: vec![IfArm { cond, body, line }],
                else_body: Vec::new(),
            },
            line,
        )
    };
    let push = |ir: &mut Ir, v: ExprId| {
        ir.stmt(
            StmtKind::Mutate {
                place: PlaceRef::Local(out),
                path: Vec::new(),
                indices: Vec::new(),
                operands: vec![v],
                action: Action::Push,
            },
            line,
        )
    };
    let mut stmts = Vec::new();
    let init = match hof {
        Hof::Count | Hof::Position | Hof::TakeWhile | Hof::SkipWhile => Some(Value::Int(0)),
        _ if s.has_out => Some(Value::List(Vec::new().into())),
        _ => None,
    };
    if let Some(v) = init {
        let value = konst(ir, v);
        stmts.push(ir.stmt(
            StmtKind::Store {
                place: PlaceRef::Local(out),
                value,
            },
            line,
        ));
    }
    let count_up = |ir: &mut Ir| {
        let one = konst(ir, Value::Int(1));
        ir.stmt(
            StmtKind::Compound {
                place: PlaceRef::Local(out),
                op: ArithOp::Add,
                ty: Operand::Int,
                value: one,
            },
            line,
        )
    };
    let list_op = |ir: &mut Ir, op: ListOp, base: u32, arg: Option<u32>| {
        let base = var(ir, base);
        let args = arg.map(|a| vec![var(ir, a)]).unwrap_or_default();
        ir.expr(
            ExprKind::Method {
                method: Method::List(op),
                base,
                args,
            },
            line,
        )
    };
    let body = match hof {
        Hof::Map
        | Hof::SortBy
        | Hof::MinBy
        | Hof::MaxBy
        | Hof::Partition
        | Hof::GroupBy
        | Hof::FlatMap
        | Hof::FilterMap => {
            let c = call(ir, vec![x]);
            vec![push(ir, c)]
        }
        Hof::Position => {
            let c = call(ir, vec![x]);
            let at = var(ir, out);
            let some = ir.expr(ExprKind::Some(at), line);
            let r = ret(ir, some);
            let found = when(ir, c, vec![r]);
            vec![found, count_up(ir)]
        }
        Hof::TakeWhile | Hof::SkipWhile => {
            let c = call(ir, vec![x]);
            let not = ir.expr(
                ExprKind::Unary {
                    op: UnOp::Not,
                    operand: c,
                },
                line,
            );
            let op = if hof == Hof::TakeWhile {
                ListOp::Take
            } else {
                ListOp::Skip
            };
            let cut = list_op(ir, op, 0, Some(out));
            let r = ret(ir, cut);
            let stop = when(ir, not, vec![r]);
            vec![stop, count_up(ir)]
        }
        Hof::Filter => {
            let c = call(ir, vec![x]);
            let v = var(ir, x);
            let p = push(ir, v);
            vec![when(ir, c, vec![p])]
        }
        Hof::Count => {
            let c = call(ir, vec![x]);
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
            vec![when(ir, c, vec![add])]
        }
        Hof::Any | Hof::All | Hof::Find => {
            let mut c = call(ir, vec![x]);
            if hof == Hof::All {
                c = ir.expr(
                    ExprKind::Unary {
                        op: UnOp::Not,
                        operand: c,
                    },
                    line,
                );
            }
            let v = match hof {
                Hof::Find => {
                    let v = var(ir, x);
                    ir.expr(ExprKind::Some(v), line)
                }
                _ => konst(ir, Value::Bool(hof == Hof::Any)),
            };
            let r = ret(ir, v);
            vec![when(ir, c, vec![r])]
        }
        Hof::Fold => {
            let value = call(ir, vec![s.acc, x]);
            vec![ir.stmt(
                StmtKind::Store {
                    place: PlaceRef::Local(s.acc),
                    value,
                },
                line,
            )]
        }
    };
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
    let result = match hof {
        Hof::Map | Hof::Filter | Hof::Count => var(ir, out),
        Hof::Position => konst(ir, Value::Option(OptionValue(None))),
        Hof::TakeWhile => var(ir, 0),
        Hof::SkipWhile => konst(ir, Value::List(Vec::new().into())),
        Hof::Partition => list_op(ir, ListOp::Partition, 0, Some(out)),
        Hof::GroupBy => list_op(ir, ListOp::GroupBy, 0, Some(out)),
        Hof::FlatMap | Hof::FilterMap => list_op(ir, ListOp::Flatten, out, None),
        Hof::Fold => var(ir, s.acc),
        Hof::Find => konst(ir, Value::Option(OptionValue(None))),
        Hof::Any | Hof::All => konst(ir, Value::Bool(hof == Hof::All)),
        Hof::SortBy | Hof::MinBy | Hof::MaxBy => {
            let method = match hof {
                Hof::SortBy => Method::ListSortBy,
                Hof::MinBy => Method::ListMinBy,
                _ => Method::ListMaxBy,
            };
            let base = var(ir, 0);
            let keys = var(ir, out);
            ir.expr(
                ExprKind::Method {
                    method,
                    base,
                    args: vec![keys],
                },
                line,
            )
        }
    };
    stmts.push(ret(ir, result));
    stmts
}

/// The type of the result of a higher-order method on a list of `elem`, whose function returns `body`. `None` if there was
/// an error.
fn hof_result(hof: Hof, elem: &Ty, hints: &[Ty], body: Option<&Ty>) -> Option<Ty> {
    let body = body?;
    let list = || Ty::list(elem.clone());
    Some(match hof {
        Hof::Map => Ty::list(body.clone()),
        Hof::Filter | Hof::SortBy | Hof::TakeWhile | Hof::SkipWhile => list(),
        Hof::Any | Hof::All => Ty::Bool,
        Hof::Count => Ty::Int,
        Hof::Position => Ty::option(Ty::Int),
        Hof::Find | Hof::MinBy | Hof::MaxBy => Ty::option(elem.clone()),
        Hof::Partition => Ty::Tuple(vec![list(), list()].into()),
        Hof::GroupBy => Ty::map(body.clone(), list()),
        Hof::FlatMap if let Ty::List(_) = body => body.clone(),
        Hof::FilterMap if let Ty::Option(t) = body => Ty::List(t.clone()),
        Hof::Fold => hints[0].clone(),
        Hof::FlatMap | Hof::FilterMap => return None,
    })
}

/// The fields read by an expression `x.f.g` (`[f, g]`) where `x` is the local variable `slot`.
pub(super) fn field_path(ir: &Ir, mut e: ExprId, slot: u32) -> Option<Box<[u32]>> {
    let mut path = Vec::new();
    loop {
        match ir.exprs[e].kind {
            ExprKind::Field { base, field } => {
                path.push(field);
                e = base;
            }
            ExprKind::Var(PlaceRef::Local(x)) if x == slot && !path.is_empty() => {
                path.reverse();
                return Some(path.into_boxed_slice());
            }
            _ => return None,
        }
    }
}

impl Compiler<'_> {
    /// The error for a type that a `list` method cannot order or add up.
    pub(in crate::compile) fn unsupported_element(&mut self, method: &str, ty: &Ty, pos: Pos) {
        // The hidden value forms (`$dedup`) are written with their own names
        let method = method.trim_start_matches('$');
        self.error(
            pos,
            DiagCode::UnsupportedElementType,
            vec![("method", s(method)), ("type", s(&ty.name()))],
        );
    }

    /// The type of `map`, `sort_by`, `min_by` and `max_by` from the type `r` their function returns.
    pub(super) fn keyed_ty(&mut self, hof: Hof, r: Option<Ty>, elem: Ty, pos: Pos) -> Option<Ty> {
        match r {
            Some(r) if hof == Hof::Map => Some(Ty::list(r)),
            Some(k) if !self.meets(&k, &Constraint::Ord) => {
                self.unsupported_element(hof.name(), &k, pos);
                None
            }
            Some(_) if hof == Hof::SortBy => Some(Ty::list(elem)),
            Some(_) => Some(Ty::option(elem)),
            None => None,
        }
    }

    /// Higher-order methods of `list` such as `xs.map(f)`. `base` is the evaluated `list` expression.
    pub(in crate::compile) fn list_hof(
        &mut self,
        hof: Hof,
        (base, elem): (ExprId, &Ty),
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        let want = if hof == Hof::Fold { 2 } else { 1 };
        if args.len() != want {
            self.discard_exprs(args);
            self.arg_count_error(hof.name(), want, args.len(), pos);
            return self.failed();
        }
        let elem = elem.clone();
        let mut ids = vec![base];
        let mut inlined = None;
        let ty = match hof {
            Hof::Map
            | Hof::SortBy
            | Hof::MinBy
            | Hof::MaxBy
            | Hof::GroupBy
            | Hof::FlatMap
            | Hof::FilterMap => {
                let (r, f) = match inline_lambda(&args[0], 1) {
                    Some(l) => {
                        let (r, id) = self.inline_hof(
                            hof,
                            l,
                            ids.clone(),
                            core::slice::from_ref(&elem),
                            None,
                        );
                        inlined = Some(id);
                        (r, id)
                    }
                    None => self.fn_arg(&args[0], core::slice::from_ref(&elem), None),
                };
                if inlined.is_none() {
                    ids.push(f);
                }
                match (hof, r) {
                    (Hof::GroupBy, Some(k)) if self.meets(&k, &Constraint::Key) => {
                        Some(Ty::map(k, Ty::list(elem)))
                    }
                    (Hof::FlatMap, Some(Ty::List(u))) | (Hof::FilterMap, Some(Ty::Option(u))) => {
                        Some(Ty::List(u))
                    }
                    (Hof::GroupBy, Some(k)) => {
                        self.error(pos, DiagCode::InvalidMapKey, vec![("type", s(&k.name()))]);
                        None
                    }
                    (Hof::FlatMap | Hof::FilterMap, Some(r)) => {
                        let want = if hof == Hof::FlatMap {
                            "list<_>"
                        } else {
                            "Option<_>"
                        };
                        self.type_mismatch(args[0].pos(), want, &r.name());
                        None
                    }
                    (_, r) => self.keyed_ty(hof, r, elem, pos),
                }
            }
            Hof::Filter
            | Hof::Any
            | Hof::All
            | Hof::Find
            | Hof::Count
            | Hof::Position
            | Hof::Partition
            | Hof::TakeWhile
            | Hof::SkipWhile => {
                let hint = core::slice::from_ref(&elem);
                match inline_lambda(&args[0], 1) {
                    Some(l) => {
                        let (_, id) = self.inline_hof(hof, l, ids.clone(), hint, Some(&Ty::Bool));
                        inlined = Some(id);
                    }
                    None => {
                        let (_, f) = self.fn_arg(&args[0], hint, Some(&Ty::Bool));
                        ids.push(f);
                    }
                }
                Some(match hof {
                    Hof::Filter | Hof::TakeWhile | Hof::SkipWhile => Ty::list(elem),
                    Hof::Find => Ty::option(elem),
                    Hof::Count => Ty::Int,
                    Hof::Position => Ty::option(Ty::Int),
                    Hof::Partition => {
                        let l = Ty::list(elem);
                        Ty::Tuple(vec![l.clone(), l].into())
                    }
                    _ => Ty::Bool,
                })
            }
            Hof::Fold => {
                let (acc, init) = self.expr_ir(&args[0], None);
                ids.push(init);
                match acc {
                    Some(acc) => {
                        let hints = [acc.clone(), elem];
                        match inline_lambda(&args[1], 2) {
                            Some(l) => {
                                let (_, id) =
                                    self.inline_hof(hof, l, ids.clone(), &hints, Some(&acc));
                                inlined = Some(id);
                            }
                            None => {
                                let (_, f) = self.fn_arg(&args[1], &hints, Some(&acc));
                                ids.push(f);
                            }
                        }
                        Some(acc)
                    }
                    None => {
                        self.discard_exprs(&args[1..]);
                        None
                    }
                }
            }
        };
        if let Some(id) = inlined {
            return (ty, id);
        }
        let f = self.hof_fn(hof);
        let id = self.node(ExprKind::CallFn { f, args: ids }, pos.line);
        (ty, id)
    }

    /// The index into `Program::fns` of the `fn` that is the body of a higher-order method (one per program; made on first
    /// use).
    pub(super) fn hof_fn(&mut self, hof: Hof) -> u32 {
        if let Some(&f) = self.hofs.get(&hof) {
            return f;
        }
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);
        self.hofs.insert(hof, f);
        let code = self.hof_code(hof);
        self.lambdas[(f - self.fn_total) as usize] = Some(code);
        f
    }

    /// The body of `sort_by`, `min_by` and `max_by`: computes the keys with the body of `map`, then picks with one instruction.
    pub(super) fn keyed_hof_code(&mut self, hof: Hof) -> FnCode {
        let map = self.hof_fn(Hof::Map);
        let mut ir = Ir::default();
        let line = 0;
        let var = |ir: &mut Ir, slot: u32| ir.expr(ExprKind::Var(PlaceRef::Local(slot)), line);
        let (xs, f, xs2) = (var(&mut ir, 0), var(&mut ir, 1), var(&mut ir, 0));
        let keys = ir.expr(
            ExprKind::CallFn {
                f: map,
                args: vec![xs2, f],
            },
            line,
        );
        let method = match hof {
            Hof::SortBy => Method::ListSortBy,
            Hof::MinBy => Method::ListMinBy,
            _ => Method::ListMaxBy,
        };
        let value = ir.expr(
            ExprKind::Method {
                method,
                base: xs,
                args: vec![keys],
            },
            line,
        );
        let stmts = vec![ir.stmt(StmtKind::Return(Some(value)), line)];
        self.builtin_fn_code(
            format!("<{}>", hof.name()),
            (ir, stmts),
            &["xs", "f"],
            // It only reads `xs` and `f`
            (2, crate::compile::stmt::body::all_params(2)),
            line,
        )
    }

    /// The code of a function the compiler makes for a built-in method (`<name>`). Its locals have no types (all are given
    /// values before use; [`FnCode::set_types`] gives them); the first `params` are the parameters, and `fixed` those the body never rewrites
    /// ([`FnCode::fixed`]).
    pub(in crate::compile) fn builtin_fn_code(
        &mut self,
        name: String,
        (ir, stmts): (Ir, Vec<StmtId>),
        names: &[&str],
        (params, fixed): (u32, u64),
        line: u32,
    ) -> FnCode {
        let locals: Vec<LocalInfo> = names
            .iter()
            .map(|n| LocalInfo {
                name: (*n).to_string(),
                ty: Ty::Unit,
            })
            .collect();
        let body = Body {
            ir,
            stmts,
            tail: Tail::Return,
            in_fn: true,
            locals: locals.len() as u32,
            kinds: crate::ir::local_kinds(&locals),
            line,
        };
        let code = self.lower_body(&body, Pos { line, col: 0 });
        let mut code = FnCode {
            site: None,
            module: 0,
            name,
            reg: code.reg,
            lines: code.lines,
            locals,
            params,
            captures: 0,
            refs: Vec::new(),
            fixed,
            ret: None,
        };
        code.uncount_fixed_takes();
        code
    }

    /// The body of a higher-order method. The parameters are `xs` and `f` (`xs`, `init` and `f` for `fold`). It does not
    /// depend on the value types, so local variables have no types (all are given values before use).
    pub(super) fn hof_code(&mut self, hof: Hof) -> FnCode {
        if matches!(hof, Hof::SortBy | Hof::MinBy | Hof::MaxBy) {
            return self.keyed_hof_code(hof);
        }
        let s = HofSlots::new(hof, 1);
        let mut ir = Ir::default();
        let stmts = hof_stmts(&mut ir, hof, &s, Callee::Value, 0);
        let mut names: Vec<&str> = vec!["xs"];
        if hof == Hof::Fold {
            names.push("acc");
        }
        names.push("f");
        if s.has_out {
            names.push("out");
        }
        names.extend(["$list", "$idx", "x"]);
        let line = 0;
        // It rewrites only the accumulator of `fold` among the parameters
        let mut fixed = crate::compile::stmt::body::all_params(s.params);
        if hof == Hof::Fold {
            fixed &= !(1 << s.acc);
        }
        self.builtin_fn_code(
            format!("<{}>", hof.name()),
            (ir, stmts),
            &names,
            (s.params, fixed),
            line,
        )
    }

    /// Compiles the body of a lambda written in the loop of a hidden `fn` (the current body, whose outermost scope has the
    /// captured values). The values of its parameters are in `slots` and have the types `hints`; `ret` is the type the body
    /// must have. `reread` says that the loop reads the last of `slots` again after the body: a `mut` parameter is then a
    /// variable of its own. Returns the type of the body and its value.
    pub(in crate::compile) fn lambda_in_loop(
        &mut self,
        l: &Lambda,
        slots: &[u32],
        hints: &[Ty],
        ret: Option<&Ty>,
        reread: bool,
    ) -> (Option<Ty>, ExprId) {
        let written = self.lambda_ret(l, ret);
        let ret = written.as_ref().or(ret);
        let mut copied = None;
        for (i, (p, (&from, ty))) in l.params.iter().zip(slots.iter().zip(hints)).enumerate() {
            if l.params[..i].iter().any(|q| q.name == p.name) {
                self.name_error(p.pos, DiagCode::DuplicateName, &p.name);
            }
            self.warn_if_builtin(&p.name, p.pos);
            let c = self.ctx();
            let mut slot = from;
            if p.mutable.is_some() {
                if reread && i + 1 == slots.len() {
                    slot = c.locals.len() as u32;
                    c.locals.push(LocalInfo {
                        name: p.name.clone(),
                        ty: ty.clone(),
                    });
                    copied = Some((slot, from));
                }
                c.locals[slot as usize].name.clone_from(&p.name);
                c.muts.insert(slot, p.mutable);
            }
            c.decl_at.insert(slot, p.pos);
            c.scopes[0].insert(p.name.clone(), (slot, Some(ty.clone())));
        }
        // Places the body passes with `&mut` are in the hidden `fn`: they never overlap those of the call around it
        let ref_mark = self.ref_log.len();
        let diag_mark = self.diags.len();
        let (mut bt, mut body) = self.expr_ir(&l.body, ret);
        self.keep_unit_tails(diag_mark, &l.body);
        self.ref_log.truncate(ref_mark);
        if let Some(want) = ret {
            self.expect_ty(&l.body, bt.clone(), want.clone());
            if bt.is_some() {
                bt = Some(want.clone());
            }
        }
        self.settle_places(&[], Some(body));
        if let Some((slot, from)) = copied {
            let line = l.pos.line;
            let value = self.node(ExprKind::Var(PlaceRef::Local(from)), line);
            let mut stmts = Vec::new();
            let place = PlaceRef::Local(slot);
            self.push_stmt(&mut stmts, StmtKind::Store { place, value }, line);
            body = self.node(ExprKind::Block { stmts, value: body }, line);
        }
        (bt, body)
    }

    /// A higher-order method whose function argument is the lambda literal `l`: one hidden `fn` per call site with the body
    /// of the lambda written in the loop (no function value is made and no call through one is done). The captured values
    /// are passed as extra arguments after `ids` (the arguments before the function). `hints` are the types of the lambda's
    /// parameters and `ret` the type the body must have. Returns the type of the body and the call.
    pub(super) fn inline_hof(
        &mut self,
        hof: Hof,
        l: &Lambda,
        mut ids: Vec<ExprId>,
        hints: &[Ty],
        ret: Option<&Ty>,
    ) -> (Option<Ty>, ExprId) {
        let caps = self.captures_of(l);
        let s = HofSlots::new(hof, caps.len() as u32);
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);
        let mut locals = vec![LocalInfo {
            name: "xs".to_string(),
            ty: Ty::Unit,
        }];
        if hof == Hof::Fold {
            locals.push(LocalInfo {
                name: "acc".to_string(),
                ty: hints[0].clone(),
            });
        }
        let mut scope: Scope = HashMap::default();
        for (i, (name, _, ty)) in caps.iter().enumerate() {
            scope.insert(name.clone(), (s.f + i as u32, ty.clone()));
            locals.push(LocalInfo {
                name: name.clone(),
                ty: ty.clone().unwrap_or(Ty::Int),
            });
        }
        let hidden = |n: &str| LocalInfo {
            name: n.to_string(),
            ty: Ty::Unit,
        };
        if s.has_out {
            locals.push(hidden("out"));
        }
        locals.extend(["$list", "$idx"].map(hidden));
        locals.push(LocalInfo {
            name: "x".to_string(),
            ty: hints[hints.len() - 1].clone(),
        });
        // The parameters of the lambda: the accumulator (`fold`) and the element.
        let slots: Vec<u32> = if hof == Hof::Fold {
            vec![s.acc, s.x]
        } else {
            vec![s.x]
        };
        let outer = self.cur.replace(LabelCtx::lambda(locals, scope));
        // `filter` and `find` read the element again after the lambda
        let reread = matches!(hof, Hof::Filter | Hof::Find);
        let (bt, body) = self.lambda_in_loop(l, &slots, hints, ret, reread);
        self.warn_unused_mut();
        let mut ctx = core::mem::replace(&mut self.cur, outer).expect("ラムダ式の途中");
        let line = l.pos.line;
        // `xs.map(|b| b.f.g)`: one instruction gathers the fields, without a loop of instructions
        if hof == Hof::Map
            && caps.is_empty()
            && let Some(path) = field_path(&ctx.ir, body, s.x)
        {
            self.lambdas.pop();
            let id = self.node(ExprKind::MapField { list: ids[0], path }, line);
            return (bt, id);
        }
        let stmts = hof_stmts(&mut ctx.ir, hof, &s, Callee::Inline(body), line);
        let elem = &hints[hints.len() - 1];
        let result = hof_result(hof, elem, hints, bt.as_ref());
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
        let pos = l.body.pos();
        let lowered = self.lower_body(&code, pos);
        let mut code = FnCode {
            site: None,
            module: self.cur_mod as u32,
            name: ctx.name,
            reg: lowered.reg,
            lines: lowered.lines,
            locals: ctx.locals,
            params: s.params,
            captures: 0,
            refs: Vec::new(),
            // Only the list (`xs`) is surely never rewritten (the body of the lambda is written in the loop)
            fixed: 1,
            ret: None,
        };
        code.uncount_fixed_takes();
        if let (Some(result), Some(body)) = (result, &bt) {
            let xs = Ty::list(elem.clone());
            let mut types = vec![(0, xs.clone()), (s.list, xs.clone()), (s.idx, Ty::Int)];
            if s.has_out {
                let out = match hof {
                    Hof::Count | Hof::Position | Hof::TakeWhile | Hof::SkipWhile => Ty::Int,
                    Hof::Filter => xs,
                    _ => Ty::list(body.clone()),
                };
                types.push((s.out, out));
            }
            for (slot, t) in types {
                code.locals[slot as usize].ty = t;
            }
            code.ret = Some(result);
        }
        self.lambdas[(f - self.fn_total) as usize] = Some(code);
        for (_, place, _) in &caps {
            ids.push(self.node(ExprKind::Var(*place), line));
        }
        let id = self.node(ExprKind::CallFn { f, args: ids }, line);
        (bt, id)
    }
}
