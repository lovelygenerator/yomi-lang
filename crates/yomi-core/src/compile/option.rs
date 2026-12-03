//! Compilation: the methods of `Option` (`o.is_some()`, `o.unwrap_or(d)`, `o.map(f)`, ...). Each method is a hidden `fn` made on
//! first use (one regardless of the element type) that takes the `Option` and the argument.

use super::*;

pub(crate) use crate::ops::OptMethod;

impl OptMethod {
    pub(super) const NAMES: &'static [&'static str] = &[
        "is_some",
        "is_none",
        "unwrap_or",
        "or",
        "map",
        "and_then",
        "filter",
        "ok_or",
    ];

    pub(super) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "is_some" => OptMethod::IsSome,
            "is_none" => OptMethod::IsNone,
            "unwrap_or" => OptMethod::UnwrapOr,
            "or" => OptMethod::Or,
            "map" => OptMethod::Map,
            "and_then" => OptMethod::AndThen,
            "filter" => OptMethod::Filter,
            "ok_or" => OptMethod::OkOr,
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
            _ => 1,
        }
    }
}

impl Compiler<'_> {
    /// A method of `Option<inner>`. `base` is the evaluated receiver.
    pub(super) fn option_method(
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
        let option = Ty::Option(Box::new(inner.clone()));
        let ty = match m {
            OptMethod::IsSome | OptMethod::IsNone => Some(Ty::Bool),
            // The error type is that of the argument
            OptMethod::OkOr => {
                let (got, id) = self.expr_ir(&args[0], None);
                ids.push(id);
                got.map(|e| Ty::Result(Box::new(inner.clone()), Box::new(e)))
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
            OptMethod::Map | OptMethod::AndThen | OptMethod::Filter => {
                let ret = (m == OptMethod::Filter).then_some(Ty::Bool);
                let (r, f) = self.fn_arg(&args[0], std::slice::from_ref(inner), ret.as_ref());
                ids.push(f);
                match (m, r) {
                    (OptMethod::Filter, _) => Some(option),
                    (OptMethod::Map, Some(r)) => Some(Ty::Option(Box::new(r))),
                    (OptMethod::AndThen, Some(Ty::Option(u))) => Some(Ty::Option(u)),
                    (OptMethod::AndThen, Some(other)) => {
                        self.type_mismatch(args[0].pos(), "Option<_>", &other.name());
                        None
                    }
                    _ => None,
                }
            }
        };
        let f = self.opt_fn(m);
        let id = self.node(ExprKind::CallFn { f, args: ids }, pos.line);
        (ty, id)
    }

    /// The index into `Program::fns` of the `fn` that is the body of a method of `Option` (made on first use).
    fn opt_fn(&mut self, m: OptMethod) -> u32 {
        if let Some(&f) = self.opt_fns.get(&m) {
            return f;
        }
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);
        self.opt_fns.insert(m, f);
        let code = self.opt_code(m);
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
                let none = konst(&mut ir, Value::Option(None));
                (vec![ret(&mut ir, value)], vec![ret(&mut ir, none)], true)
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
        let none = konst(&mut ir, Value::Option(None));
        stmts.push(ret(&mut ir, none));
        let names: Vec<&str> = if m.arity() == 0 {
            vec!["o", "v"]
        } else {
            vec!["o", "arg", "v"]
        };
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
            line,
        };
        let code = self.lower_body(&body, Pos { line, col: 0 });
        FnCode {
            module: 0,
            name: format!("<Option.{}>", m.name()),
            reg: code.reg,
            lines: code.lines,
            locals,
            params,
            captures: 0,
            ret: None,
        }
    }
}

impl Compiler<'_> {
    /// `e?`: the content of an `Option`, or an early return of `None` from the enclosing `fn`.
    pub(super) fn try_expr(&mut self, inner: &Expr, pos: Pos) -> Typed {
        let (t, id) = self.expr_ir(inner, None);
        let context = self.cur.as_ref().map(|c| {
            (
                c.in_fn && c.name != lambda::LAMBDA_NAME,
                c.name.clone(),
                c.ret.clone(),
            )
        });
        let is_result = matches!(t, Some(Ty::Result(..)));
        let ok = match context {
            Some((true, name, ret)) => match (ret, &t) {
                (RetTy::Bad, _) => true,
                (RetTy::Ty(Ty::Option(_)), Some(Ty::Option(_)) | None) => true,
                (RetTy::Ty(Ty::Result(_, want)), Some(Ty::Result(_, got))) => {
                    if want != *got {
                        self.type_mismatch(inner.pos(), &want.name(), &got.name());
                    }
                    want == *got
                }
                (RetTy::Ty(Ty::Result(..)), None) => true,
                (_, Some(Ty::Option(_) | Ty::Result(..))) => {
                    self.name_error(pos, DiagCode::QuestionReturnType, &name);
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
                    (Some(*content), self.node(ExprKind::TryResult(id), pos.line))
                }
                _ => self.failed(),
            };
        }
        match t {
            Some(Ty::Option(content)) if ok => {
                (Some(*content), self.node(ExprKind::Try(id), pos.line))
            }
            Some(Ty::Option(_)) | None => self.failed(),
            Some(other) => {
                self.type_mismatch(inner.pos(), "Option<_>", &other.name());
                self.failed()
            }
        }
    }
}
