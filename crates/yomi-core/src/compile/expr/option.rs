//! Compilation: the methods of `Option` (`o.is_some()`, `o.unwrap_or(d)`, `o.map(f)`, ...). Each method is a hidden `fn` made on
//! first use (one regardless of the element type) that takes the `Option` and the argument.

use crate::value::OptionValue;

use crate::compile::*;

pub(crate) use crate::base::ops::OptMethod;

impl OptMethod {
    pub(in crate::compile) const NAMES: &'static [&'static str] = &[
        "is_some",
        "is_none",
        "unwrap_or",
        "or",
        "map",
        "and_then",
        "filter",
        "ok_or",
        "unwrap_or_else",
        "or_else",
        "map_or",
        "is_some_and",
        "zip",
        "xor",
    ];

    pub(in crate::compile) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "is_some" => OptMethod::IsSome,
            "is_none" => OptMethod::IsNone,
            "unwrap_or" => OptMethod::UnwrapOr,
            "or" => OptMethod::Or,
            "map" => OptMethod::Map,
            "and_then" => OptMethod::AndThen,
            "filter" => OptMethod::Filter,
            "ok_or" => OptMethod::OkOr,
            "unwrap_or_else" => OptMethod::UnwrapOrElse,
            "or_else" => OptMethod::OrElse,
            "map_or" => OptMethod::MapOr,
            "is_some_and" => OptMethod::IsSomeAnd,
            "zip" => OptMethod::Zip,
            "xor" => OptMethod::Xor,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// The number of arguments after the receiver.
    fn arity(self) -> usize {
        match self {
            OptMethod::IsSome | OptMethod::IsNone => 0,
            OptMethod::MapOr => 2,
            _ => 1,
        }
    }
}

/// Whether the type is a number, an `Option` of one, or a function on such types.
fn of_numbers(ty: &Ty) -> bool {
    match ty {
        Ty::Int | Ty::Float | Ty::Fixed | Ty::Bool | Ty::Char => true,
        Ty::Option(t) => matches!(**t, Ty::Int | Ty::Float | Ty::Fixed | Ty::Bool | Ty::Char),
        Ty::Fn(params, ret) => params.iter().all(of_numbers) && of_numbers(ret),
        _ => false,
    }
}

impl Compiler<'_> {
    /// A method of `Option<inner>`. `base` is the evaluated receiver.
    pub(in crate::compile) fn option_method(
        &mut self,
        m: OptMethod,
        (base, inner): (ExprId, &Ty),
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        if args.len() != m.arity() {
            self.discard_exprs(args);
            self.arg_count_error(m.name(), m.arity(), args.len(), pos);
            return self.failed();
        }
        let mut ids = vec![base];
        let option = Ty::option(inner.clone());
        let option_ty = option.clone();
        let ty = match m {
            OptMethod::IsSome | OptMethod::IsNone => Some(Ty::Bool),
            // The error type is that of the argument
            OptMethod::OkOr => {
                let (got, id) = self.expr_ir(&args[0], None);
                ids.push(id);
                got.map(|e| Ty::result(inner.clone(), e))
            }
            OptMethod::UnwrapOr | OptMethod::Or => {
                let want = if m == OptMethod::Or {
                    option.clone()
                } else {
                    inner.clone()
                };
                let (got, id) = self.expr_ir(&args[0], Some(&want));
                self.expect_ty(&args[0], got, want.clone());
                ids.push(id);
                Some(want)
            }
            OptMethod::UnwrapOrElse | OptMethod::OrElse => {
                let want = if m == OptMethod::OrElse {
                    option
                } else {
                    inner.clone()
                };
                let (_, f) = self.fn_arg(&args[0], &[], Some(&want));
                ids.push(f);
                Some(want)
            }
            // `f` first, so that its return type is the position type of `d` (`map_or(None, |v| Some(v))`); `d` is still
            // evaluated first, by the order of `ids`.
            OptMethod::MapOr => {
                let (r, f) = self.fn_arg(&args[1], core::slice::from_ref(inner), None);
                let (got, d) = self.expr_ir(&args[0], r.as_ref());
                if let Some(r) = &r {
                    self.expect_ty(&args[0], got, r.clone());
                }
                ids.extend([d, f]);
                r
            }
            OptMethod::IsSomeAnd => {
                let (_, f) = self.fn_arg(&args[0], core::slice::from_ref(inner), Some(&Ty::Bool));
                ids.push(f);
                Some(Ty::Bool)
            }
            OptMethod::Xor => {
                let (got, id) = self.expr_ir(&args[0], Some(&option));
                self.expect_ty(&args[0], got, option.clone());
                ids.push(id);
                Some(option)
            }
            OptMethod::Zip => {
                let (got, id) = self.expr_ir(&args[0], None);
                ids.push(id);
                match got {
                    Some(Ty::Option(u)) => Some(Ty::option(Ty::Tuple(
                        vec![inner.clone(), Shared::unwrap_or_clone(u)].into(),
                    ))),
                    Some(other) => {
                        self.type_mismatch(args[0].pos(), "Option<_>", &other.name());
                        None
                    }
                    None => None,
                }
            }
            OptMethod::Map | OptMethod::AndThen | OptMethod::Filter => {
                let ret = (m == OptMethod::Filter).then_some(Ty::Bool);
                let (r, f) = self.fn_arg(&args[0], core::slice::from_ref(inner), ret.as_ref());
                ids.push(f);
                match (m, r) {
                    (OptMethod::Filter, _) => Some(option),
                    (OptMethod::Map, Some(r)) => Some(Ty::option(r)),
                    (OptMethod::AndThen, Some(Ty::Option(u))) => Some(Ty::Option(u)),
                    (OptMethod::AndThen, Some(other)) => {
                        self.type_mismatch(args[0].pos(), "Option<_>", &other.name());
                        None
                    }
                    _ => None,
                }
            }
        };
        let types = match (m, &ty) {
            (OptMethod::IsSome | OptMethod::IsNone, _) => vec![Ty::option(Ty::Unit), Ty::Unit],
            (OptMethod::UnwrapOr, Some(t)) => vec![option_ty, t.clone(), t.clone()],
            (OptMethod::Or | OptMethod::Xor, Some(t)) => vec![option_ty, t.clone(), Ty::Unit],
            (OptMethod::OkOr, Some(Ty::Result(t, e))) => {
                vec![option_ty, (**e).clone(), (**t).clone()]
            }
            (OptMethod::Zip, Some(Ty::Option(pair))) if let Ty::Tuple(ts) = &**pair => {
                let [t, u] = &ts[..] else {
                    unreachable!("zip は 2 つの組を返す")
                };
                vec![option_ty, Ty::option(u.clone()), t.clone(), u.clone()]
            }
            (
                OptMethod::Map | OptMethod::AndThen | OptMethod::Filter | OptMethod::IsSomeAnd,
                Some(t),
            ) => {
                let ret = match (m, t) {
                    (OptMethod::Map, Ty::Option(r)) => (**r).clone(),
                    (OptMethod::Filter, _) => Ty::Bool,
                    _ => t.clone(),
                };
                let f = Ty::Fn(vec![inner.clone()].into(), Shared::new(ret));
                vec![option_ty, f, inner.clone()]
            }
            (OptMethod::UnwrapOrElse | OptMethod::OrElse, Some(t)) => {
                let f = Ty::Fn(Vec::new().into(), Shared::new(t.clone()));
                vec![option_ty, f, inner.clone()]
            }
            (OptMethod::MapOr, Some(t)) => {
                let f = Ty::Fn(vec![inner.clone()].into(), Shared::new(t.clone()));
                vec![option_ty, t.clone(), f, inner.clone()]
            }
            _ => Vec::new(),
        };
        // Those that call a function value: only where all are numbers. With other values, the typed form of the `fn`
        // gains nothing over the ordinary one
        let types = if m.arity() > 0 && types.iter().any(|t| matches!(t, Ty::Fn(..))) {
            let all = types.iter().all(of_numbers);
            if all { types } else { Vec::new() }
        } else {
            types
        };
        let f = self.opt_fn(m, types, ty.as_ref());
        let id = self.node(ExprKind::CallFn { f, args: ids }, pos.line);
        (ty, id)
    }

    /// The index into `Program::fns` of the `fn` that is the body of a method of `Option` (made on first use). `types` are
    /// those of its locals (none for a method that calls a function value, which has one `fn` for all types).
    fn opt_fn(&mut self, m: OptMethod, types: Vec<Ty>, ret: Option<&Ty>) -> u32 {
        let key = (m, types);
        if let Some(&f) = self.opt_fns.get(&key) {
            return f;
        }
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);
        let mut code = self.opt_code(m);
        code.set_types(&key.1, ret);
        self.opt_fns.insert(key, f);
        self.lambdas[(f - self.fn_total) as usize] = Some(code);
        f
    }

    /// `match o { Some(v) => …, None => … }` for the receiver (slot 0), the argument (slot 1) and the content `v` (slot 2 or 1).
    fn opt_code(&mut self, m: OptMethod) -> FnCode {
        let line = 0;
        let params = 1 + m.arity() as u32;
        let v = params;
        let mut ir = Ir::default();
        let var = |ir: &mut Ir, slot: u32| ir.expr(ExprKind::Var(PlaceRef::Local(slot)), line);
        let konst = |ir: &mut Ir, k: Value| ir.expr(ExprKind::Const(k), line);
        let ret = |ir: &mut Ir, e: ExprId| ir.stmt(StmtKind::Return(Some(e)), line);
        let (some_body, none_body, binds): (Vec<StmtId>, Vec<StmtId>, bool) = match m {
            OptMethod::IsSome | OptMethod::IsNone => {
                let (a, b) = (m == OptMethod::IsSome, m == OptMethod::IsNone);
                let (x, y) = (
                    konst(&mut ir, Value::Bool(a)),
                    konst(&mut ir, Value::Bool(b)),
                );
                (vec![ret(&mut ir, x)], vec![ret(&mut ir, y)], false)
            }
            OptMethod::UnwrapOr => {
                let (x, y) = (var(&mut ir, v), var(&mut ir, 1));
                (vec![ret(&mut ir, x)], vec![ret(&mut ir, y)], true)
            }
            OptMethod::Or => {
                let (x, y) = (var(&mut ir, 0), var(&mut ir, 1));
                (vec![ret(&mut ir, x)], vec![ret(&mut ir, y)], false)
            }
            OptMethod::OkOr => {
                let (x, y) = (var(&mut ir, v), var(&mut ir, 1));
                let ok = ir.expr(ExprKind::Result { ok: true, value: x }, line);
                let err = ir.expr(
                    ExprKind::Result {
                        ok: false,
                        value: y,
                    },
                    line,
                );
                (vec![ret(&mut ir, ok)], vec![ret(&mut ir, err)], true)
            }
            OptMethod::Map | OptMethod::AndThen => {
                let callee = var(&mut ir, 1);
                let arg = var(&mut ir, v);
                let call = ir.expr(
                    ExprKind::CallValue {
                        callee,
                        args: vec![arg],
                    },
                    line,
                );
                let value = if m == OptMethod::Map {
                    ir.expr(ExprKind::Some(call), line)
                } else {
                    call
                };
                let none = konst(&mut ir, Value::Option(OptionValue(None)));
                (vec![ret(&mut ir, value)], vec![ret(&mut ir, none)], true)
            }
            OptMethod::UnwrapOrElse | OptMethod::OrElse => {
                let callee = var(&mut ir, 1);
                let call = ir.expr(
                    ExprKind::CallValue {
                        callee,
                        args: Vec::new(),
                    },
                    line,
                );
                let some = var(&mut ir, if m == OptMethod::OrElse { 0 } else { v });
                (vec![ret(&mut ir, some)], vec![ret(&mut ir, call)], true)
            }
            OptMethod::MapOr | OptMethod::IsSomeAnd => {
                let (f, d) = if m == OptMethod::MapOr {
                    (var(&mut ir, 2), var(&mut ir, 1))
                } else {
                    (var(&mut ir, 1), konst(&mut ir, Value::Bool(false)))
                };
                let arg = var(&mut ir, v);
                let call = ir.expr(
                    ExprKind::CallValue {
                        callee: f,
                        args: vec![arg],
                    },
                    line,
                );
                (vec![ret(&mut ir, call)], vec![ret(&mut ir, d)], true)
            }
            // `match arg { Some(w) => return Some((v, w)), None => {} }`; `w` is slot 3
            OptMethod::Zip => {
                let (x, w) = (var(&mut ir, v), var(&mut ir, v + 1));
                let pair = ir.expr(ExprKind::Tuple(vec![x, w]), line);
                let some = ir.expr(ExprKind::Some(pair), line);
                let r = ret(&mut ir, some);
                let arg = var(&mut ir, 1);
                let inner = ir.stmt(
                    StmtKind::Match {
                        scrutinee: arg,
                        arms: vec![
                            IrArm {
                                pat: Pat::Some(Box::new(Pat::Bind(v + 1, line)), line),
                                guard: None,
                                body: vec![r],
                                line,
                            },
                            IrArm {
                                pat: Pat::None(line),
                                guard: None,
                                body: Vec::new(),
                                line,
                            },
                        ],
                    },
                    line,
                );
                (vec![inner], Vec::new(), true)
            }
            // `Some(_)`: `o` when `arg` is `None`; `None`: `arg`
            OptMethod::Xor => {
                let whole = var(&mut ir, 0);
                let r = ret(&mut ir, whole);
                let arg = var(&mut ir, 1);
                let keep = ir.stmt(
                    StmtKind::Match {
                        scrutinee: arg,
                        arms: vec![IrArm {
                            pat: Pat::None(line),
                            guard: None,
                            body: vec![r],
                            line,
                        }],
                    },
                    line,
                );
                let other = var(&mut ir, 1);
                (vec![keep], vec![ret(&mut ir, other)], false)
            }
            OptMethod::Filter => {
                let callee = var(&mut ir, 1);
                let arg = var(&mut ir, v);
                let cond = ir.expr(
                    ExprKind::CallValue {
                        callee,
                        args: vec![arg],
                    },
                    line,
                );
                let whole = var(&mut ir, 0);
                let r = ret(&mut ir, whole);
                let keep = ir.stmt(
                    StmtKind::If {
                        arms: vec![IfArm {
                            cond,
                            body: vec![r],
                            line,
                        }],
                        else_body: Vec::new(),
                    },
                    line,
                );
                (vec![keep], Vec::new(), true)
            }
        };
        let arms = vec![
            IrArm {
                pat: Pat::Some(
                    Box::new(if binds { Pat::Bind(v, line) } else { Pat::Wild }),
                    line,
                ),
                guard: None,
                body: some_body,
                line,
            },
            IrArm {
                pat: Pat::None(line),
                guard: None,
                body: none_body,
                line,
            },
        ];
        let scrutinee = var(&mut ir, 0);
        let mut stmts = vec![ir.stmt(StmtKind::Match { scrutinee, arms }, line)];
        let none = konst(&mut ir, Value::Option(OptionValue(None)));
        stmts.push(ret(&mut ir, none));
        let names: Vec<&str> = match m.arity() {
            0 => vec!["o", "v"],
            1 if m == OptMethod::Zip => vec!["o", "arg", "v", "w"],
            1 => vec!["o", "arg", "v"],
            _ => vec!["o", "d", "f", "v"],
        };
        self.builtin_fn_code(
            format!("<Option.{}>", m.name()),
            (ir, stmts),
            &names,
            // It only reads the receiver and the arguments
            (params, crate::compile::stmt::body::all_params(params)),
            line,
        )
    }
}

impl Compiler<'_> {
    /// `e?`: the content of an `Option`, or an early return of `None` from the enclosing `fn`.
    pub(in crate::compile) fn try_expr(
        &mut self,
        inner: &Expr,
        pos: Pos,
        hint: Option<&Ty>,
    ) -> Typed {
        // In the condition itself it would leave the `fn` (in a lambda there, only the lambda)
        let in_lambda = self
            .cur
            .as_ref()
            .is_some_and(|c| c.name == crate::compile::expr::lambda::LAMBDA_NAME);
        if !in_lambda && self.contract_impure(pos, "question", "") {
            return self.failed();
        }
        // The type expected for `f(x)?` gives the call `Result<that, E>` (`Option<that>`) by the return type of the `fn`,
        // which decides type parameters only the result has (`let c: Config = json::from_str(s)?`)
        let call = matches!(
            inner,
            Expr::Call(..) | Expr::Method(..) | Expr::QueryCall(..)
        );
        let wrapped = self.try_hint(hint, call);
        let typed = self.expr_ir(inner, wrapped.as_ref());
        self.try_typed(typed, inner.pos(), pos)
    }

    /// The type expected of `e` in `e?` when `e?` is expected to be `hint` and `e` is a call.
    pub(in crate::compile) fn try_hint(&self, hint: Option<&Ty>, call: bool) -> Option<Ty> {
        match (hint, self.cur.as_ref().map(|c| &c.ret)) {
            (Some(h), Some(RetTy::Ty(Ty::Result(_, e)))) if call => {
                Some(Ty::Result(Shared::new(h.clone()), e.clone()))
            }
            (Some(h), Some(RetTy::Ty(Ty::Option(_)))) if call => Some(Ty::option(h.clone())),
            _ => None,
        }
    }

    /// `?` (at `pos`) applied to the compiled `e` (at `inner_pos`): in a `fn`, or a label with a return type, whose
    /// return type is `Option` or `Result` as `e`.
    pub(in crate::compile) fn try_typed(
        &mut self,
        (t, id): Typed,
        inner_pos: Pos,
        pos: Pos,
    ) -> Typed {
        let context = self.cur.as_ref().map(|c| {
            let in_fn = c.in_fn;
            let returning_label =
                !c.in_fn && matches!(c.ret, RetTy::Ty(Ty::Option(_) | Ty::Result(..)));
            (
                in_fn || returning_label,
                (c.name.clone(), in_fn),
                c.ret.clone(),
            )
        });
        let is_result = matches!(t, Some(Ty::Result(..)));
        // In a lambda whose return type is decided by its body, the `?` is checked against it afterwards
        if let Some(c) = self.cur.as_mut()
            && c.lambda_returns.is_some()
            && matches!(c.ret, RetTy::Bad)
            && let Some(ty @ (Ty::Option(_) | Ty::Result(..))) = &t
        {
            c.lambda_tries.push((pos, ty.clone()));
        }
        // `?` turns the error into the return type's by its `From` (the `fn` of the `impl`)
        let mut convert: Option<(u32, Shared<Ty>)> = None;
        let ok = match context {
            Some((true, (name, in_fn), ret)) => match (ret, &t) {
                (RetTy::Bad, _) => true,
                (RetTy::Ty(Ty::Option(_)), Some(Ty::Option(_)) | None) => true,
                (RetTy::Ty(Ty::Result(_, want)), Some(Ty::Result(_, got))) if want != *got => {
                    match self.question_from(got, &want) {
                        Some(f) => convert = Some((f, want.clone())),
                        None => self.error(
                            inner_pos,
                            DiagCode::QuestionNoFrom,
                            vec![("from", s(&got.name())), ("to", s(&want.name()))],
                        ),
                    }
                    convert.is_some()
                }
                (RetTy::Ty(Ty::Result(..)), Some(Ty::Result(..))) => true,
                (RetTy::Ty(Ty::Result(..)), None) => true,
                (_, Some(Ty::Option(_) | Ty::Result(..))) => {
                    let reason = match (in_fn, name == crate::compile::expr::lambda::LAMBDA_NAME) {
                        (false, _) => "label",
                        (true, true) => "lambda",
                        (true, false) => "fn",
                    };
                    self.error(
                        pos,
                        DiagCode::QuestionReturnType,
                        vec![("name", s(&name)), ("reason", s(reason))],
                    );
                    false
                }
                _ => true,
            },
            _ => {
                self.error(pos, DiagCode::QuestionOutsideFn, vec![]);
                false
            }
        };
        if is_result {
            return match t {
                Some(Ty::Result(content, _)) if ok => {
                    let id = match convert {
                        Some((f, _)) => {
                            let v = Value::Fn(Shared::new(crate::FnValue {
                                f,
                                captures: Box::new([]),
                            }));
                            let conv = self.node(ExprKind::Const(v), pos.line);
                            let map_err =
                                self.res_fn(crate::base::ops::ResMethod::MapErr, Vec::new(), None);
                            self.node(
                                ExprKind::CallFn {
                                    f: map_err,
                                    args: vec![id, conv],
                                },
                                pos.line,
                            )
                        }
                        None => id,
                    };
                    if self.ctx().contract.is_some() {
                        return self.checked_try(id, Shared::unwrap_or_clone(content), true, pos);
                    }
                    let node = self.node(ExprKind::TryResult(id), pos.line);
                    if !self.defer_try(node, pos) {
                        return self.failed();
                    }
                    (Some(Shared::unwrap_or_clone(content)), node)
                }
                _ => self.failed(),
            };
        }
        match t {
            Some(Ty::Option(content)) if ok => {
                if self.ctx().contract.is_some() {
                    return self.checked_try(id, Shared::unwrap_or_clone(content), false, pos);
                }
                let node = self.node(ExprKind::Try(id), pos.line);
                if !self.defer_try(node, pos) {
                    return self.failed();
                }
                (Some(Shared::unwrap_or_clone(content)), node)
            }
            Some(Ty::Option(_)) | None => self.failed(),
            Some(other) => {
                self.type_mismatch(inner_pos, "Option<_>", &other.name());
                self.failed()
            }
        }
    }

    /// `?` in a body with `#[ensures]`, which checks the conditions as `return` does: `match id { Some(v) => v, None =>
    /// { return None } }`, or with `Ok(v)` and `Err(e)`.
    #[inline(never)]
    fn checked_try(&mut self, id: ExprId, content: Ty, is_result: bool, pos: Pos) -> Typed {
        if self.ctx().defer_at.is_some() {
            self.error(pos, DiagCode::NotAllowedInDefer, vec![("what", s("?"))]);
            return self.failed();
        }
        let line = pos.line;
        let bound = |c: &mut Self, ty: Ty| {
            let name = c.ctx().hidden_name("$try");
            let slot = c.contract_local(name, ty);
            let read = c.node(ExprKind::Var(PlaceRef::Local(slot)), line);
            c.ctx().ir.movable.insert(read);
            (Box::new(Pat::Bind(slot, line)), read)
        };
        let (inner, value) = bound(self, content.clone());
        let (passes, leaves, returned) = match (&self.ctx().ret, is_result) {
            (RetTy::Ty(Ty::Result(_, e)), true) => {
                let e = (**e).clone();
                let (err, read) = bound(self, e);
                let returned = self.node(
                    ExprKind::Result {
                        ok: false,
                        value: read,
                    },
                    line,
                );
                (
                    Pat::Result(true, inner, line),
                    Pat::Result(false, err, line),
                    returned,
                )
            }
            _ => (
                Pat::Some(inner, line),
                Pat::None(line),
                self.node(ExprKind::Const(Value::none()), line),
            ),
        };
        let mut stmts = Vec::new();
        let returned = self.contract_exit(Some(returned), line, &mut stmts);
        let returned = self.before_return(returned, pos, &mut stmts);
        self.push_stmt(&mut stmts, StmtKind::Return(returned), line);
        let never = self.node(ExprKind::Const(Value::Unit), line);
        let left = self.node(
            ExprKind::Block {
                stmts,
                value: never,
            },
            line,
        );
        let arm = |pat, value| crate::ir::ValueArm {
            pat,
            guard: None,
            value,
            line,
        };
        let arms = vec![arm(passes, value), arm(leaves, left)];
        let node = self.node(
            ExprKind::Match {
                scrutinee: id,
                arms,
            },
            line,
        );
        (Some(content), node)
    }

    /// The `fn` that turns an error of type `from` into `to` for `?`: the `from` of `impl From<from> for to` (one without
    /// type parameters of its own).
    fn question_from(&mut self, from: &Ty, to: &Ty) -> Option<u32> {
        use crate::compile::decl::traits::FROM;
        if self.hides_builtin_trait(FROM) {
            return None;
        }
        let inst = self.trait_index(&format!("{FROM}<{}>", from.name()))?;
        let key = crate::compile::decl::traits::type_key(to)?;
        let imp = self.impl_for(inst, &key)?;
        if !self.impls[imp].type_params.is_empty() {
            return None;
        }
        self.impls[imp].methods.get("from").copied()
    }
}
