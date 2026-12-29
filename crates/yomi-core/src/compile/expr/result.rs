//! Compilation: `Result` (`Ok(x)`, `Err(e)`, its methods and `?`). Each method is a hidden `fn` made on first use, like those
//! of `Option`.

use crate::value::OptionValue;

use crate::compile::*;

pub(crate) use crate::base::ops::ResMethod;

impl ResMethod {
    pub(in crate::compile) const NAMES: &'static [&'static str] = &[
        "is_ok",
        "is_err",
        "unwrap_or",
        "map",
        "map_err",
        "and_then",
        "ok",
        "err",
        "unwrap_or_else",
        "is_ok_and",
    ];

    pub(in crate::compile) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "is_ok" => ResMethod::IsOk,
            "is_err" => ResMethod::IsErr,
            "unwrap_or" => ResMethod::UnwrapOr,
            "map" => ResMethod::Map,
            "map_err" => ResMethod::MapErr,
            "and_then" => ResMethod::AndThen,
            "ok" => ResMethod::Ok,
            "err" => ResMethod::Err,
            "unwrap_or_else" => ResMethod::UnwrapOrElse,
            "is_ok_and" => ResMethod::IsOkAnd,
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

/// The positions of the `Ok(x)` that give the value of a lambda without a written return type.
fn ok_tails(f: &Expr) -> Vec<Pos> {
    let mut out = Vec::new();
    match f {
        Expr::Lambda(l) if l.ret.is_none() => collect_ok_tails(&l.body, &mut out),
        Expr::Block(_) => collect_ok_tails(f, &mut out),
        _ => {}
    }
    out
}

fn collect_ok_tails(e: &Expr, out: &mut Vec<Pos>) {
    match e {
        Expr::Call(name, _, p, ..) if name == "Ok" => out.push(*p),
        Expr::If(i) => {
            for v in i.then.value.iter().chain(&i.otherwise.value) {
                collect_ok_tails(v, out);
            }
        }
        Expr::Match(m) => {
            for v in m.arms.iter().filter_map(|a| a.body.value.as_ref()) {
                collect_ok_tails(v, out);
            }
        }
        Expr::Block(b) => {
            if let Some(vb) = crate::compile::expr::block::value_block_of(&b.body, b.pos)
                && let Some(v) = &vb.value
            {
                collect_ok_tails(v, out);
            }
        }
        _ => {}
    }
}

impl Compiler<'_> {
    /// The error type of the `Ok(x)` at `p`, when it is the value of a lambda passed to `Result::and_then`.
    fn open_result(&self, p: Pos) -> Option<Ty> {
        self.open_results
            .iter()
            .rev()
            .find(|(at, module, _)| *module == self.cur_mod && at.contains(&p))
            .map(|(.., e)| e.clone())
    }

    /// Whether `e` ends in an `Ok(x)` of [`Self::open_result`].
    pub(in crate::compile) fn decides_open_result(&self, e: &Expr) -> bool {
        if self.open_results.is_empty() {
            return false;
        }
        let mut at = Vec::new();
        collect_ok_tails(e, &mut at);
        at.into_iter().any(|p| self.open_result(p).is_some())
    }

    /// Whether `name(…)` is the constructor `Ok` / `Err` (not a `fn`, variable or command with that name).
    pub(in crate::compile) fn is_result_ctor(&self, name: &str) -> bool {
        matches!(name, "Ok" | "Err") && self.is_builtin_generic(name)
    }

    /// Whether `name(…)` refers to the generic built-in function `name` (not a `fn`, variable or command with that name).
    pub(in crate::compile) fn is_builtin_generic(&self, name: &str) -> bool {
        !self.md().fn_map.contains_key(name)
            && self.lookup(name).is_none()
            && self.registry.command_id(name).is_none()
    }

    /// `Ok(x)` / `Err(e)`. The other type comes from `hint`, as for `None`.
    pub(in crate::compile) fn result_ctor(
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
                (Some(Ty::result(t, e)), id)
            }
            (Some(t), ..) => {
                self.type_mismatch(p, &t.name(), "Result<_, _>");
                self.failed()
            }
            // The value of a lambda passed to `Result::and_then`: its error type is the receiver's
            (None, ..) if ok && self.open_result(p).is_some() => {
                let e = self.open_result(p);
                (got.zip(e).map(|(t, e)| Ty::result(t, e)), id)
            }
            (None, ..) => {
                self.error(p, DiagCode::CannotInferType, vec![]);
                self.failed()
            }
        }
    }

    /// A method of `Result<ok, err>`. `base` is the evaluated receiver.
    pub(in crate::compile) fn result_method(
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
        let result = |t: &Ty, e: &Ty| Ty::result(t.clone(), e.clone());
        let ty = match m {
            ResMethod::IsOk | ResMethod::IsErr => Some(Ty::Bool),
            ResMethod::Ok => Some(Ty::option(ok.clone())),
            ResMethod::Err => Some(Ty::option(err.clone())),
            ResMethod::UnwrapOr => {
                let (got, id) = self.expr_ir(&args[0], Some(ok));
                self.expect_ty(&args[0], got, ok.clone());
                ids.push(id);
                Some(ok.clone())
            }
            ResMethod::Map | ResMethod::AndThen => {
                if m == ResMethod::AndThen {
                    self.open_results
                        .push((ok_tails(&args[0]), self.cur_mod, err.clone()));
                }
                let (r, f) = self.fn_arg(&args[0], core::slice::from_ref(ok), None);
                if m == ResMethod::AndThen {
                    self.open_results.pop();
                }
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
                let (r, f) = self.fn_arg(&args[0], core::slice::from_ref(err), None);
                ids.push(f);
                r.map(|r| result(ok, &r))
            }
            ResMethod::UnwrapOrElse => {
                let (_, f) = self.fn_arg(&args[0], core::slice::from_ref(err), Some(ok));
                ids.push(f);
                Some(ok.clone())
            }
            ResMethod::IsOkAnd => {
                let (_, f) = self.fn_arg(&args[0], core::slice::from_ref(ok), Some(&Ty::Bool));
                ids.push(f);
                Some(Ty::Bool)
            }
        };
        let types = match (m, &ty) {
            (ResMethod::IsOk | ResMethod::IsErr, _) => {
                vec![result(&Ty::Unit, &Ty::Unit), Ty::Unit]
            }
            (ResMethod::UnwrapOr, Some(t)) => {
                vec![result(ok, err), t.clone(), t.clone(), err.clone()]
            }
            (ResMethod::Ok | ResMethod::Err, _) => vec![result(ok, err), ok.clone(), err.clone()],
            _ => Vec::new(),
        };
        let f = self.res_fn(m, types, ty.as_ref());
        let id = self.node(ExprKind::CallFn { f, args: ids }, pos.line);
        (ty, id)
    }

    /// The index into `Program::fns` of the `fn` that is the body of a method of `Result` (made on first use). `types` as
    /// for `opt_fn`.
    pub(in crate::compile) fn res_fn(
        &mut self,
        m: ResMethod,
        types: Vec<Ty>,
        ret: Option<&Ty>,
    ) -> u32 {
        let key = (m, types);
        if let Some(&f) = self.res_fns.get(&key) {
            return f;
        }
        let f = self.fn_total + self.lambdas.len() as u32;
        self.lambdas.push(None);
        let mut code = self.res_code(m);
        code.set_types(&key.1, ret);
        self.res_fns.insert(key, f);
        self.lambdas[(f - self.fn_total) as usize] = Some(code);
        f
    }

    /// `match r { Ok(v) => …, Err(e) => … }` for the receiver (slot 0), the argument (slot 1) and the contents `v` and
    /// `e`, which are two variables because their types differ.
    fn res_code(&mut self, m: ResMethod) -> FnCode {
        let line = 0;
        let params = 1 + m.arity() as u32;
        let (v, e) = (params, params + 1);
        let mut ir = Ir::default();
        let var = |ir: &mut Ir, slot: u32| ir.expr(ExprKind::Var(PlaceRef::Local(slot)), line);
        let konst = |ir: &mut Ir, k: Value| ir.expr(ExprKind::Const(k), line);
        let ret = |ir: &mut Ir, e: ExprId| ir.stmt(StmtKind::Return(Some(e)), line);
        let call = |ir: &mut Ir, content: u32| {
            let callee = var(ir, 1);
            let arg = var(ir, content);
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
                let content = var(&mut ir, if m == ResMethod::Ok { v } else { e });
                let some = ir.expr(ExprKind::Some(content), line);
                let none = konst(&mut ir, Value::Option(OptionValue(None)));
                let (a, b) = if m == ResMethod::Ok {
                    (some, none)
                } else {
                    (none, some)
                };
                (ret(&mut ir, a), ret(&mut ir, b))
            }
            ResMethod::Map | ResMethod::AndThen => {
                let c = call(&mut ir, v);
                let value = if m == ResMethod::Map {
                    ir.expr(ExprKind::Result { ok: true, value: c }, line)
                } else {
                    c
                };
                let whole = var(&mut ir, 0);
                (ret(&mut ir, value), ret(&mut ir, whole))
            }
            ResMethod::UnwrapOrElse => {
                let (a, b) = (var(&mut ir, v), call(&mut ir, e));
                (ret(&mut ir, a), ret(&mut ir, b))
            }
            ResMethod::IsOkAnd => {
                let (a, b) = (call(&mut ir, v), konst(&mut ir, Value::Bool(false)));
                (ret(&mut ir, a), ret(&mut ir, b))
            }
            ResMethod::MapErr => {
                let c = call(&mut ir, e);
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
                pat: Pat::Result(false, Box::new(Pat::Bind(e, line)), line),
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
            vec!["r", "v", "e"]
        } else {
            vec!["r", "arg", "v", "e"]
        };
        self.builtin_fn_code(
            format!("<Result.{}>", m.name()),
            (ir, stmts),
            &names,
            // It only reads the receiver and the arguments
            (params, crate::compile::stmt::body::all_params(params)),
            line,
        )
    }
}
