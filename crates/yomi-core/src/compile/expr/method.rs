//! Compilation: method calls (built-in methods of lists, maps, strings and numbers, and methods of user types).

use super::*;

impl Compiler<'_> {
    /// Whether the name is visible as a variable (local or module variable).
    /// The `list` methods that take no function (`xs.sort()`, `xs.take(n)`, `xs.zip(ys)`, …). `base` is the evaluated `list`
    /// expression.
    pub(super) fn list_plain_method(
        &mut self,
        name: &str,
        (base, elem): (ExprId, &Ty),
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        let list_of = |t: &Ty| Ty::List(Box::new(t.clone()));
        let want: Vec<Ty> = match name {
            "get" | "take" | "skip" | "chunks" | "windows" => vec![Ty::Int],
            "zip" => vec![Ty::List(Box::new(Ty::Param("$zip".to_string())))],
            _ => Vec::new(),
        };
        if args.len() != want.len() {
            self.discard_exprs(args);
            self.arg_count_error(name, want.len(), args.len(), pos);
            return self.failed();
        }
        if name == "choose" && self.impure_use(pos, "random") {
            return self.failed();
        }
        let mut ids = Vec::new();
        let mut zipped = None;
        for (a, w) in args.iter().zip(&want) {
            if name == "zip" {
                let (got, id) = self.expr_ir(a, None);
                match got {
                    Some(Ty::List(u)) => zipped = Some(*u),
                    Some(other) => {
                        self.type_mismatch(a.pos(), "list<_>", &other.name());
                        return self.failed();
                    }
                    None => return self.failed(),
                }
                ids.push(id);
                continue;
            }
            let (got, id) = self.expr_ir(a, Some(w));
            self.expect_ty(a, got, w.clone());
            ids.push(id);
        }
        let num = |t: &Ty| match t {
            Ty::Int => Some(NumKind::Int),
            Ty::Float => Some(NumKind::Float),
            Ty::Fixed => Some(NumKind::Fixed),
            _ => None,
        };
        let (method, ret) = match (name, elem) {
            ("reverse", _) => (Method::ListReverse, list_of(elem)),
            ("choose", _) => (Method::ListChoose, Ty::Option(Box::new(elem.clone()))),
            ("sort", t) if self.meets(t, &Constraint::Ord) => (Method::ListSort, list_of(elem)),
            ("min" | "max", t) if self.meets(t, &Constraint::Ord) => (
                if name == "min" {
                    Method::ListMin
                } else {
                    Method::ListMax
                },
                Ty::Option(Box::new(elem.clone())),
            ),
            ("sum", Ty::Int) => (Method::ListSum, Ty::Int),
            ("sum", Ty::Float) => (Method::ListSumFloat, Ty::Float),
            ("sum", Ty::Fixed) => (Method::ListSumFixed, Ty::Fixed),
            ("product", t) if num(t).is_some() => (
                Method::List(ListOp::Product(num(t).unwrap_or(NumKind::Int))),
                t.clone(),
            ),
            ("first" | "last" | "get", _) => (
                Method::List(match name {
                    "first" => ListOp::First,
                    "last" => ListOp::Last,
                    _ => ListOp::Get,
                }),
                Ty::Option(Box::new(elem.clone())),
            ),
            ("enumerate", _) => (
                Method::List(ListOp::Enumerate),
                list_of(&Ty::Tuple(vec![Ty::Int, elem.clone()])),
            ),
            ("zip", _) => (
                Method::List(ListOp::Zip),
                list_of(&Ty::Tuple(vec![elem.clone(), zipped.unwrap_or(Ty::Unit)])),
            ),
            ("unzip", Ty::Tuple(ts)) if ts.len() == 2 => (
                Method::List(ListOp::Unzip),
                Ty::Tuple(vec![list_of(&ts[0]), list_of(&ts[1])]),
            ),
            ("take" | "skip", _) => (
                Method::List(if name == "take" {
                    ListOp::Take
                } else {
                    ListOp::Skip
                }),
                list_of(elem),
            ),
            ("chunks" | "windows", _) => (
                Method::List(if name == "chunks" {
                    ListOp::Chunks
                } else {
                    ListOp::Windows
                }),
                list_of(&list_of(elem)),
            ),
            ("flatten", Ty::List(t) | Ty::Option(t)) => (Method::List(ListOp::Flatten), list_of(t)),
            ("unique", t) if self.meets(t, &Constraint::Key) => {
                (Method::List(ListOp::Unique), list_of(elem))
            }
            ("dedup", t) if self.meets(t, &Constraint::Eq) => (Method::ListDedup, list_of(elem)),
            _ => {
                self.unsupported_element(name, elem, pos);
                return self.failed();
            }
        };
        let kind = ExprKind::Method {
            method,
            base,
            args: ids,
        };
        (Some(ret), self.node(kind, pos.line))
    }

    /// The arguments of a call that does not accept named arguments (a method). Named arguments become `unknown_argument`,
    /// keeping only the expression inside.
    pub(in crate::compile) fn reject_named(&mut self, callee: &str, args: &[Expr]) -> Vec<Expr> {
        args.iter()
            .map(|a| match a {
                Expr::Named(arg, inner, p) => {
                    self.error(
                        *p,
                        DiagCode::UnknownArgument,
                        vec![("name", s(callee)), ("arg", s(arg))],
                    );
                    (**inner).clone()
                }
                _ => a.clone(),
            })
            .collect()
    }

    /// Methods called inside expressions. For `list`: `len()`, `is_empty()`, `contains(x)`; for `map`: `len()`, `is_empty()`,
    /// `has(k)`, `get(k)`, `keys()`, `values()`.
    pub(in crate::compile) fn method_expr(
        &mut self,
        base: &Expr,
        name: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
    ) -> Typed {
        if let Some(r) = self.rewriting_method(base, name, args, pos, want_value) {
            return r;
        }
        if let Expr::Qualified(m, tr, _) = base
            && !self.var_exists(m)
            && let Some(r) = self.qualified_trait_call((Some(m), tr), name, args, pos)
        {
            return r;
        }
        if let Some(chain) = self.peel_chain(base, name, args, pos) {
            let t = self.chain_expr(chain);
            return self.depth_checked(t, 0);
        }
        let (bt, b) = self.expr_ir(base, None);
        self.method_on((bt, b), name, args, pos, (Some(base), want_value))
    }

    /// A method call whose receiver is already compiled to `(type, expression)`.
    pub(in crate::compile) fn method_on(
        &mut self,
        (bt, b): Typed,
        name: &str,
        args: &[Expr],
        pos: Pos,
        (recv, want_value): (Option<&Expr>, bool),
    ) -> Typed {
        if let Some(t) = &bt
            && !builtin_method(t, name)
            && let Some(r) = self.method_by_function((t, b), name, args, pos, (recv, want_value))
        {
            return r;
        }
        let unnamed = self.reject_named(name, args);
        let args = unnamed.as_slice();
        let Some(bt) = bt else {
            self.discard_exprs(args);
            return self.failed();
        };
        if let Ty::Option(inner) = &bt
            && let Some(m) = crate::compile::expr::option::OptMethod::from_name(name)
        {
            let t = self.option_method(m, (b, inner), args, pos);
            return self.depth_checked(t, 0);
        }
        if let Ty::Result(ok, err) = &bt
            && let Some(m) = crate::compile::expr::result::ResMethod::from_name(name)
        {
            let t = self.result_method(m, (b, ok, err), args, pos);
            return self.depth_checked(t, 0);
        }
        if let Ty::List(elem) = &bt
            && let Some(hof) = crate::compile::expr::lambda::Hof::from_name(name)
        {
            let t = self.list_hof(hof, (b, elem), args, pos);
            return self.depth_checked(t, 0);
        }
        if let Ty::List(elem) = &bt
            && LIST_PLAIN_METHODS.contains(&name)
        {
            return self.list_plain_method(name, (b, elem), args, pos);
        }
        if let Some(sig) = crate::value::numeric::NumMethod::lookup(&bt, name) {
            return self.num_method(sig, name, b, args, pos);
        }
        // (method name, parameter types, instruction, return type)
        let (methods, statement): (Vec<MethodSig>, &[&str]) = match &bt {
            Ty::List(elem) => (
                vec![
                    ("len", vec![], Method::Len, Ty::Int),
                    ("is_empty", vec![], Method::IsEmpty, Ty::Bool),
                    (
                        "contains",
                        vec![(**elem).clone()],
                        Method::ListContains,
                        Ty::Bool,
                    ),
                ],
                LIST_STATEMENT_METHODS,
            ),
            Ty::Map(k, v) => (
                vec![
                    ("len", vec![], Method::Len, Ty::Int),
                    ("is_empty", vec![], Method::IsEmpty, Ty::Bool),
                    ("has", vec![(**k).clone()], Method::MapHas, Ty::Bool),
                    (
                        "get",
                        vec![(**k).clone()],
                        Method::MapGet,
                        Ty::Option(v.clone()),
                    ),
                    ("keys", vec![], Method::MapKeys, Ty::List(k.clone())),
                    ("values", vec![], Method::MapValues, Ty::List(v.clone())),
                    (
                        "entries",
                        vec![],
                        Method::List(ListOp::Entries),
                        Ty::List(Box::new(Ty::Tuple(vec![(**k).clone(), (**v).clone()]))),
                    ),
                ],
                &["remove", "clear"],
            ),
            other => {
                self.discard_exprs(args);
                if matches!(other, Ty::Int | Ty::Float | Ty::Fixed)
                    && let Some(new) = crate::value::numeric::legacy_math(name, true)
                {
                    self.error(
                        pos,
                        DiagCode::LegacyMathFunction,
                        vec![
                            ("name", s(&format!("math::{name}"))),
                            ("suggestion", s(new)),
                        ],
                    );
                    return self.failed();
                }
                let mut dargs = vec![("name", s(name)), ("type", s(&other.name()))];
                let names: Vec<&str> = match other {
                    Ty::Option(_) => crate::compile::expr::option::OptMethod::NAMES.to_vec(),
                    Ty::Result(..) => crate::compile::expr::result::ResMethod::NAMES.to_vec(),
                    _ => crate::value::numeric::NumMethod::names(other),
                };
                let found = suggest(name, names.iter().copied());
                if !found.is_empty() {
                    dargs.push(("suggestions", DiagArg::List(found)));
                }
                self.error(pos, DiagCode::UnknownMethod, dargs);
                return self.failed();
            }
        };
        if let Some((_, want, method, ret)) = methods.iter().find(|(n, ..)| *n == name) {
            if want.len() != args.len() {
                self.discard_exprs(args);
                self.arg_count_error(name, want.len(), args.len(), pos);
                return (Some(ret.clone()), self.error_node());
            }
            let mut ids = Vec::new();
            for (a, w) in args.iter().zip(want) {
                let (got, id) = self.expr_ir(a, Some(w));
                self.expect_ty(a, got, w.clone());
                ids.push(id);
            }
            let kind = ExprKind::Method {
                method: *method,
                base: b,
                args: ids,
            };
            return (Some(ret.clone()), self.node(kind, pos.line));
        }
        self.discard_exprs(args);
        if statement.contains(&name) {
            self.name_error(pos, DiagCode::MutRefNotPlace, name);
            return self.failed();
        }
        let (hofs, plain): (&[&str], &[&str]) = if matches!(bt, Ty::List(_)) {
            (crate::compile::expr::lambda::Hof::NAMES, LIST_PLAIN_METHODS)
        } else {
            (&[], &[])
        };
        let found = suggest(
            name,
            methods
                .iter()
                .map(|(n, ..)| *n)
                .chain(hofs.iter().copied())
                .chain(plain.iter().copied()),
        );
        let mut dargs = vec![("name", s(name)), ("type", s(&bt.name()))];
        if !found.is_empty() {
            dargs.push(("suggestions", DiagArg::List(found)));
        }
        self.error(pos, DiagCode::UnknownMethod, dargs);
        self.failed()
    }

    /// A method of a number type: the arguments are checked against the receiver's type (a numeric literal in a `float` or
    /// `fixed` position is a literal of that type).
    pub(super) fn num_method(
        &mut self,
        sig: crate::value::numeric::NumSig,
        name: &str,
        b: ExprId,
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        if sig.params.len() != args.len() {
            self.discard_exprs(args);
            self.arg_count_error(name, sig.params.len(), args.len(), pos);
            return (Some(sig.ret), self.error_node());
        }
        let mut ids = Vec::new();
        for (a, w) in args.iter().zip(&sig.params) {
            let (got, id) = self.expr_ir(a, Some(w));
            self.expect_ty(a, got, w.clone());
            ids.push(id);
        }
        let kind = ExprKind::Method {
            method: Method::Num(sig.method),
            base: b,
            args: ids,
        };
        (Some(sig.ret), self.node(kind, pos.line))
    }
}
