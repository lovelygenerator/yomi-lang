//! Compilation: `Result` (`Ok(x)`, `Err(e)`, its methods and `?`). Each method is a hidden `fn` made on first use, like those
//! of `Option`.

use super::*;

pub(crate) use crate::ops::ResMethod;

impl ResMethod {
    pub(super) const NAMES: &'static [&'static str] = &[
        "is_ok",
        "is_err",
        "unwrap_or",
        "map",
        "map_err",
        "and_then",
        "ok",
        "err",
    ];

    pub(super) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "is_ok" => ResMethod::IsOk,
            "is_err" => ResMethod::IsErr,
            "unwrap_or" => ResMethod::UnwrapOr,
            "map" => ResMethod::Map,
            "map_err" => ResMethod::MapErr,
            "and_then" => ResMethod::AndThen,
            "ok" => ResMethod::Ok,
            "err" => ResMethod::Err,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// The number of arguments after the receiver.
    fn arity(self) -> usize {
        match self {
            ResMethod::IsOk | ResMethod::IsErr | ResMethod::Ok | ResMethod::Err => 0,
            _ => 1,
        }
    }
}

impl Compiler<'_> {
    /// Whether `name(…)` is the constructor `Ok` / `Err` (not a `fn`, variable or command with that name).
    pub(super) fn is_result_ctor(&self, name: &str) -> bool {
        matches!(name, "Ok" | "Err")
            && !self.md().fn_map.contains_key(name)
            && self.lookup(name).is_none()
            && self.registry.command_id(name).is_none()
    }

    /// `Ok(x)` / `Err(e)`. The other type comes from `hint`, as for `None`.
    pub(super) fn result_ctor(
        &mut self,
        ok: bool,
        args: &[Expr],
        hint: Option<&Ty>,
        p: Pos,
    ) -> Typed {
        let name = if ok { "Ok" } else { "Err" };
        if args.len() != 1 || matches!(args[0], Expr::Named(..)) {
            self.discard_exprs(args);
            self.arg_count_error(name, 1, args.len(), p);
            return self.failed();
        }
        let (want, other) = match hint {
            Some(Ty::Result(t, e)) => {
                let (w, o) = if ok { (t, e) } else { (e, t) };
                (Some((**w).clone()), Some((**o).clone()))
            }
            _ => (None, None),
        };
        let (got, value) = self.expr_ir(&args[0], want.as_ref());
        let id = self.node(ExprKind::Result { ok, value }, p.line);
        match (hint, want, other) {
            (Some(Ty::Result(..)), Some(w), Some(o)) => {
                self.expect_ty(&args[0], got, w.clone());
                let (t, e) = if ok { (w, o) } else { (o, w) };
                (Some(Ty::Result(Box::new(t), Box::new(e))), id)
            }
            (Some(t), ..) => {
                self.type_mismatch(p, &t.name(), "Result<_, _>");
                self.failed()
            }
            (None, ..) => {
                self.error(p, DiagCode::CannotInferType, vec![]);
                self.failed()
            }
        }
    }

    /// A method of `Result<ok, err>`. `base` is the evaluated receiver.
    pub(super) fn result_method(
        &mut self,
        m: ResMethod,
        (base, ok, err): (ExprId, &Ty, &Ty),
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        if args.len() != m.arity() {
            self.discard_exprs(args);
            self.arg_count_error(m.name(), m.arity(), args.len(), pos);
            return self.failed();
        }
        let mut ids = vec![base];
        let result = |t: &Ty, e: &Ty| Ty::Result(Box::new(t.clone()), Box::new(e.clone()));
        let ty = match m {
            ResMethod::IsOk | ResMethod::IsErr => Some(Ty::Bool),
            ResMethod::Ok => Some(Ty::Option(Box::new(ok.clone()))),
            ResMethod::Err => Some(Ty::Option(Box::new(err.clone()))),
            ResMethod::UnwrapOr => {
                let (got, id) = self.expr_ir(&args[0], Some(ok));
                self.expect_ty(&args[0], got, ok.clone());
                ids.push(id);
                Some(ok.clone())
            }
            ResMethod::Map | ResMethod::AndThen => {
                let (r, f) = self.fn_arg(&args[0], std::slice::from_ref(ok), None);
                ids.push(f);
                match (m, r) {
                    (ResMethod::Map, Some(r)) => Some(result(&r, err)),
                    (ResMethod::AndThen, Some(Ty::Result(u, e2))) if *e2 == *err => {
                        Some(Ty::Result(u, e2))
                    }
                    (ResMethod::AndThen, Some(other)) => {
                        self.type_mismatch(
                            args[0].pos(),
                            &result(&Ty::Unit, err).name().replace("()", "_"),
                            &other.name(),
                        );
                        None
                    }
                    _ => None,
                }
            }
            ResMethod::MapErr => {
                let (r, f) = self.fn_arg(&args[0], std::slice::from_ref(err), None);
                ids.push(f);
                r.map(|r| result(ok, &r))
            }
        };
        let f = self.res_fn(m);
        let id = self.node(ExprKind::CallFn { f, args: ids }, pos.line);
        (ty, id)
    }

    /// The index into `Program::fns` of the `fn` that is the body of a method of `Result` (made on first use).
    fn res_fn(&mut self, m: ResMethod) -> u32 {
        if let Some(&f) = self.res_fns.get(&m) {
            return f;
        }
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);
        self.res_fns.insert(m, f);
        let code = self.res_code(m);
        self.lambdas[(f - self.fn_total) as usize] = Some(code);
        f
    }

    /// `match r { Ok(v) => …, Err(v) => … }` for the receiver (slot 0), the argument (slot 1) and the content `v`.
    fn res_code(&mut self, m: ResMethod) -> FnCode {
        let line = 0;
        let params = 1 + m.arity() as u32;
        let v = params;
        let mut ir = Ir::default();
        let var = |ir: &mut Ir, slot: u32| ir.expr(ExprKind::Var(PlaceRef::Local(slot)), line);
        let konst = |ir: &mut Ir, k: Value| ir.expr(ExprKind::Const(k), line);
        let ret = |ir: &mut Ir, e: ExprId| ir.stmt(StmtKind::Return(Some(e)), line);
        let call = |ir: &mut Ir| {
            let callee = var(ir, 1);
            let arg = var(ir, v);
            ir.expr(
                ExprKind::CallValue {
                    callee,
                    args: vec![arg],
                },
                line,
            )
        };
        // (the body for `Ok`, the body for `Err`)
        let (ok_body, err_body) = match m {
            ResMethod::IsOk | ResMethod::IsErr => {
                let (a, b) = (
                    konst(&mut ir, Value::Bool(m == ResMethod::IsOk)),
                    konst(&mut ir, Value::Bool(m == ResMethod::IsErr)),
                );
                (ret(&mut ir, a), ret(&mut ir, b))
            }
            ResMethod::UnwrapOr => {
                let (a, b) = (var(&mut ir, v), var(&mut ir, 1));
                (ret(&mut ir, a), ret(&mut ir, b))
            }
            ResMethod::Ok | ResMethod::Err => {
                let content = var(&mut ir, v);
                let some = ir.expr(ExprKind::Some(content), line);
                let none = konst(&mut ir, Value::Option(None));
                let (a, b) = if m == ResMethod::Ok {
                    (some, none)
                } else {
                    (none, some)
                };
                (ret(&mut ir, a), ret(&mut ir, b))
            }
            ResMethod::Map | ResMethod::AndThen => {
                let c = call(&mut ir);
                let value = if m == ResMethod::Map {
                    ir.expr(ExprKind::Result { ok: true, value: c }, line)
                } else {
                    c
                };
                let whole = var(&mut ir, 0);
                (ret(&mut ir, value), ret(&mut ir, whole))
            }
            ResMethod::MapErr => {
                let c = call(&mut ir);
                let value = ir.expr(
                    ExprKind::Result {
                        ok: false,
                        value: c,
                    },
                    line,
                );
                let whole = var(&mut ir, 0);
                (ret(&mut ir, whole), ret(&mut ir, value))
            }
        };
        let arms = vec![
            IrArm {
                pat: Pat::Result(true, Box::new(Pat::Bind(v, line)), line),
                guard: None,
                body: vec![ok_body],
                line,
            },
            IrArm {
                pat: Pat::Result(false, Box::new(Pat::Bind(v, line)), line),
                guard: None,
                body: vec![err_body],
                line,
            },
        ];
        let scrutinee = var(&mut ir, 0);
        let mut stmts = vec![ir.stmt(StmtKind::Match { scrutinee, arms }, line)];
        let unit = konst(&mut ir, Value::Unit);
        stmts.push(ret(&mut ir, unit));
        let names: Vec<&str> = if m.arity() == 0 {
            vec!["r", "v"]
        } else {
            vec!["r", "arg", "v"]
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
            name: format!("<Result.{}>", m.name()),
            reg: code.reg,
            lines: code.lines,
            locals,
            params,
            captures: 0,
            ret: None,
        }
    }
}
