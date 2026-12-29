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
        let list_of = |t: &Ty| Ty::list(t.clone());
        let want: Vec<Ty> = match name {
            "get" | "take" | "skip" | "chunks" | "windows" | "rotate_left" | "rotate_right"
            | "split_at" => vec![Ty::Int],
            "binary_search" => vec![elem.clone()],
            "join" => vec![Ty::Str],
            "zip" => vec![Ty::list(Ty::Param(Shared::from("$zip".to_string())))],
            _ => Vec::new(),
        };
        if args.len() != want.len() {
            self.discard_exprs(args);
            self.arg_count_error(name, want.len(), args.len(), pos);
            return self.failed();
        }
        if name == "choose"
            && (self.impure_use(pos, "random")
                || self.const_violation(pos, "builtin", name)
                || self.contract_impure(pos, "random", name))
        {
            return self.failed();
        }
        let mut ids = Vec::new();
        let mut zipped = None;
        for (a, w) in args.iter().zip(&want) {
            if name == "zip" {
                let (got, id) = self.expr_ir(a, None);
                match got {
                    Some(Ty::List(u)) => zipped = Some(Shared::unwrap_or_clone(u)),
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
            ("reversed", _) => (Method::ListReverse, list_of(elem)),
            ("choose", _) => (Method::ListChoose, Ty::option(elem.clone())),
            ("sorted", t) if self.meets(t, &Constraint::Ord) => (Method::ListSort, list_of(elem)),
            ("min" | "max", t) if self.meets(t, &Constraint::Ord) => (
                if name == "min" {
                    Method::ListMin
                } else {
                    Method::ListMax
                },
                Ty::option(elem.clone()),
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
                Ty::option(elem.clone()),
            ),
            ("enumerate", _) => (
                Method::List(ListOp::Enumerate),
                list_of(&Ty::Tuple(vec![Ty::Int, elem.clone()].into())),
            ),
            ("zip", _) => (
                Method::List(ListOp::Zip),
                list_of(&Ty::Tuple(
                    vec![elem.clone(), zipped.unwrap_or(Ty::Unit)].into(),
                )),
            ),
            ("unzip", Ty::Tuple(ts)) if ts.len() == 2 => (
                Method::List(ListOp::Unzip),
                Ty::Tuple(vec![list_of(&ts[0]), list_of(&ts[1])].into()),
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
            ("$dedup", t) if self.meets(t, &Constraint::Eq) => (Method::ListDedup, list_of(elem)),
            ("join", Ty::Str) => (Method::List(ListOp::Join), Ty::Str),
            ("concat", Ty::List(t)) => (Method::List(ListOp::Flatten), list_of(t)),
            ("concat", Ty::Str) | ("$concat_chars", Ty::Char) => {
                let (_, sep) = self.expr_ir(&Expr::Str(Vec::new(), pos), Some(&Ty::Str));
                ids.push(sep);
                (Method::List(ListOp::Join), Ty::Str)
            }
            ("split_at", _) => (
                Method::List(ListOp::SplitAt),
                Ty::Tuple(vec![list_of(elem), list_of(elem)].into()),
            ),
            ("binary_search", t) if self.meets(t, &Constraint::Ord) => (
                Method::List(ListOp::BinarySearch),
                Ty::result(Ty::Int, Ty::Int),
            ),
            ("rotate_left" | "rotate_right", _) => (
                Method::List(if name == "rotate_left" {
                    ListOp::RotateLeft
                } else {
                    ListOp::RotateRight
                }),
                list_of(elem),
            ),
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
        if let Some(r) = self.method_by_name(base, name, args, pos, want_value) {
            return r;
        }
        let recv_hint = self.receiver_hint(base, name, pos);
        let (bt, b) = self.expr_ir(base, recv_hint.as_ref());
        self.method_on((bt, b), name, args, pos, (Some(base), want_value))
    }

    /// The methods that are read from how the receiver is written, before it is compiled. Apart from `method_expr`, which
    /// is on the stack once per method of a chain.
    #[inline(never)]
    fn method_by_name(
        &mut self,
        base: &Expr,
        name: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
    ) -> Option<Typed> {
        if name == "replace" {
            self.note_templates(core::iter::once(base).chain(args));
        }
        if want_value && let Some(value_name) = crate::compile::stmt::in_place_value_method(name) {
            // `let ys = xs.sort()`: the in-place form gives no value
            let (bt, b) = self.expr_ir(base, None);
            if matches!(bt, Some(Ty::List(_))) {
                let new = if name == "dedup" { name } else { value_name };
                self.error(
                    pos,
                    DiagCode::LegacySortValue,
                    vec![("method", s(name)), ("new", s(new))],
                );
                return Some(self.method_on((bt, b), value_name, args, pos, (Some(base), true)));
            }
            return Some(self.method_on((bt, b), name, args, pos, (Some(base), want_value)));
        }
        if name == "get"
            && let [arg @ (Expr::Range(..) | Expr::OpenRange(..))] = args
        {
            let (bt, b) = self.expr_ir(base, None);
            if let Some(t @ (Ty::Str | Ty::List(_))) = bt {
                return Some(self.get_slice((t, b), arg, pos));
            }
            return Some(self.method_on((bt, b), name, args, pos, (Some(base), want_value)));
        }
        if let Some(r) = self.rewriting_method(base, name, args, pos, want_value) {
            return Some(r);
        }
        if name == "collect" && args.is_empty() && self.call_hint(pos) == Some(Ty::Str) {
            return Some(self.collect_str(base, pos));
        }
        if matches!(name, "take" | "replace")
            && let Some(r) = self.option_swap(base, name, args, pos)
        {
            return Some(r);
        }
        if let Some(r) = self.iter_step(base, name, args, pos) {
            return Some(r);
        }
        if let Expr::Qualified(m, tr, _) = base
            && !self.var_exists(m)
            && let Some(r) = self.qualified_trait_call((Some(m), tr), name, args, pos)
        {
            return Some(r);
        }
        if let Some(chain) = self.peel_chain(base, name, args, pos) {
            let t = self.chain_expr(chain);
            return Some(self.depth_checked(t, 0));
        }
        None
    }

    /// `xs.collect()` of a `list`, read like `Iter`'s: the same list, or a `map` of its pairs.
    #[inline(never)]
    fn collect_list(&mut self, (bt, b): (Ty, ExprId), pos: Pos, want_value: bool) -> Typed {
        let it = self.method_on((Some(bt), b), "iter", &[], pos, (None, true));
        self.method_on(it, "collect", &[], pos, (None, want_value))
    }

    /// `base.collect()` where a `str` is expected: the elements (`str`s or `char`s) joined.
    #[inline(never)]
    fn collect_str(&mut self, base: &Expr, pos: Pos) -> Typed {
        let list_of_str = Ty::list(Ty::Str);
        self.call_hints.push((pos, list_of_str.clone()));
        let list = self.method_expr(base, "collect", &[], pos, true);
        self.call_hints.pop();
        // The `char`s of an `Iter<char>` are joined too (`s.chars().rev().collect()`)
        if list.0 == Some(Ty::list(Ty::Char)) {
            return self.method_on(list, "$concat_chars", &[], pos, (None, true));
        }
        if list.0.as_ref() != Some(&list_of_str) {
            return list;
        }
        let sep = Expr::Str(Vec::new(), pos);
        self.method_on(list, "join", core::slice::from_ref(&sep), pos, (None, true))
    }

    /// The type expected of the receiver of `base.name(…)` from the type expected of the whole call: when `base` is a call
    /// whose return type is a type with type parameters, the method `name` of that type is looked up, and its return type
    /// is matched with the expected type (`column { text("a").center() }`: `center` returns `Node<M>`, so `text("a")` is
    /// a `Node<Msg>`). `None` when nothing is expected or nothing is decided.
    fn receiver_hint(&self, base: &Expr, name: &str, pos: Pos) -> Option<Ty> {
        let want = self
            .call_hints
            .iter()
            .rev()
            .find(|(q, _)| *q == pos)?
            .1
            .clone();
        if let Expr::Method(_, inner, ..) = base
            && inner == "parse"
        {
            return parse_receiver_hint(name, want);
        }
        let tn = self.head_type(base, 0)?;
        let f = self.inherent_fn(&tn, name).filter(|f| f.has_self)?;
        let sig = &self.fn_sigs[f.flat as usize];
        if sig.type_params.is_empty() {
            return None;
        }
        let names: Vec<&str> = sig.type_params.iter().map(|p| p.name.as_ref()).collect();
        let RetTy::Ty(ret) = &sig.ret else {
            return None;
        };
        let recv = crate::compile::decl::generic::fresh(sig.params.first()?.as_ref()?, &names);
        let mut s = HashMap::default();
        if !crate::compile::decl::generic::unify(
            &crate::compile::decl::generic::fresh(ret, &names),
            &want,
            &mut s,
        ) {
            return None;
        }
        crate::compile::decl::generic::bound(&recv, &s)
    }

    /// The name of the type (with type parameters) that `e` gives, read from the declared return types of the `fn`s and
    /// inherent methods it calls, without compiling it. `None` for other expressions.
    fn head_type(&self, e: &Expr, depth: usize) -> Option<String> {
        if depth > 64 {
            return None;
        }
        let ret = match e {
            Expr::Call(written, ..) => {
                let flat = self.lookup_fn(written).or_else(|| {
                    let m = self
                        .omitted_fn(written)
                        .filter(|_| !written.contains("::"))?;
                    self.lookup_fn(&format!("{m}::{written}"))
                })?;
                &self.fn_sigs[flat as usize].ret
            }
            // `module::name(…)`
            Expr::QueryCall(module, m, ..) => {
                let flat = self.lookup_fn(&format!("{module}::{m}"))?;
                &self.fn_sigs[flat as usize].ret
            }
            Expr::Method(b, m, ..) => {
                let tn = self.head_type(b, depth + 1)?;
                let f = self.inherent_fn(&tn, m).filter(|f| f.has_self)?;
                &self.fn_sigs[f.flat as usize].ret
            }
            _ => return None,
        };
        match ret {
            RetTy::Ty(Ty::Struct(n, args) | Ty::Enum(n, args)) if !args.is_empty() => {
                Some(n.to_string())
            }
            _ => None,
        }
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
        if name == "join_next"
            && let Some(Ty::List(t)) = &bt
            && let Some(result) = crate::compile::expr::fiber::fiber_result(t)
        {
            if !args.is_empty() {
                self.discard_exprs(args);
                self.arg_count_error(name, 0, args.len(), pos);
                return self.failed();
            }
            return self.join_next((result, b), pos, recv);
        }
        if name == "into"
            && args.is_empty()
            && let Some(t) = &bt
            && let Some(r) = self.call_into_by_from((t, b), pos, want_value)
        {
            return r;
        }
        if let Some(t) = &bt
            && !builtin_method(t, name)
            && let Some(r) = self.inherent_method_call((t, b), name, args, pos, (recv, want_value))
        {
            return r;
        }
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
        // Every value has `to_string`: its text in `${}` (with `Display`)
        if name == "to_string" && !matches!(bt, Ty::Fn(..) | Ty::Label(..)) {
            if !args.is_empty() {
                self.discard_exprs(args);
                self.arg_count_error("to_string", 0, args.len(), pos);
                return self.failed();
            }
            let parts = vec![crate::ir::TextPiece::Interp {
                expr: b,
                to_str: true,
            }];
            let id = self.node(
                ExprKind::Text {
                    parts,
                    record: false,
                },
                pos.line,
            );
            return (Some(Ty::Str), id);
        }
        // Every value has `clone`: the same value (values are copied anyway)
        if name == "clone" && args.is_empty() {
            return (Some(bt), b);
        }
        if name == "collect" && args.is_empty() && matches!(bt, Ty::List(_)) {
            return self.collect_list((bt, b), pos, want_value);
        }
        if let Some(result) = crate::compile::expr::fiber::fiber_result(&bt) {
            return self.fiber_method((result, b), name, args, pos, recv);
        }
        if let Some((send, elem)) = crate::compile::expr::fiber::channel_end(&bt) {
            let elem = elem.clone();
            return self.channel_method((send, &elem, b), name, args, pos, recv);
        }
        if crate::compile::expr::ordering::BY_FN_METHODS.contains(&name) {
            let iter_elem = crate::compile::expr::iter::iter_elem(&bt).cloned();
            let range =
                matches!(&bt, Ty::Struct(n, _) if &n[..] == crate::compile::decl::traits::RANGE);
            let elem = match &bt {
                Ty::List(e) => Some(((**e).clone(), false)),
                _ if range => (name != "sorted_by").then_some((Ty::Int, true)),
                _ => iter_elem.filter(|_| name != "sorted_by").map(|e| (e, true)),
            };
            if let Some((elem, iter)) = elem {
                let recv = if range {
                    self.iter_node(crate::base::ops::IterOp::FromRange, vec![b], pos)
                } else {
                    b
                };
                if let Some(t) = self.by_fn_method((recv, &elem, iter), name, args, pos) {
                    return self.depth_checked(t, 0);
                }
            }
        }
        if crate::compile::expr::ordering::is_ord_method(&bt, name) {
            return self.ord_method((&bt, b), name, args, pos);
        }
        if crate::compile::expr::iter::is_iter_method(&bt, name) {
            let t = self.iter_method((&bt, b), name, args, pos);
            return self.depth_checked(t, 0);
        }
        // A script's type that implements `Iterator` has the methods of `Iter` (its own `next` was found above)
        if name != "next"
            && crate::compile::expr::iter::ITER_METHODS.contains(&name)
            && let Some((slot, item)) = self.user_iter(&bt)
        {
            let it = self.user_iter_node(b, slot, pos);
            let ity = crate::compile::expr::iter::iter_ty(item);
            let t = self.iter_method((&ity, it), name, args, pos);
            return self.depth_checked(t, 0);
        }
        if name == "unwrap_or_default"
            && let Ty::Option(inner) | Ty::Result(inner, _) = &bt
        {
            let t = self.unwrap_or_default((b, &bt, inner), args, pos);
            return self.depth_checked(t, 0);
        }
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
        if let Some(mut sig) = crate::value::numeric::NumMethod::lookup(&bt, name) {
            // `a.lerp(b, x)` of `int` and `fixed` implements both `Lerp` and `Lerp<fixed>`: the ratio's type chooses
            if name == "lerp" && matches!(bt, Ty::Int | Ty::Fixed) {
                let (by_fixed, compiled) = self.lerp_ratio(args);
                if by_fixed {
                    sig.method = crate::value::numeric::NumMethod::LerpFx;
                    sig.params[1] = Ty::Fixed;
                }
                if let Some(compiled) = compiled {
                    return self.num_method(sig, name, b, &compiled, pos);
                }
            }
            return self.num_method(sig, name, b, args, pos);
        }
        if bt == Ty::Str
            && matches!(name, "find" | "rfind")
            && let [arg] = args
            && self.is_char_predicate(arg)
        {
            return self.str_find_by(b, name, arg, pos);
        }
        if bt == Ty::Str && name == "parse" {
            return self.str_parse(b, args, pos);
        }
        if bt == Ty::Str
            && let Some(&(_, op, params, ret)) = crate::value::strops::STR_METHODS
                .iter()
                .find(|(n, ..)| *n == name)
        {
            return self.str_method(op, (name, params, ret()), b, args, pos);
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
            Ty::Struct(n, _) if &n[..] == crate::compile::decl::traits::RANGE => (
                vec![
                    ("len", vec![], Method::List(ListOp::RangeLen), Ty::Int),
                    (
                        "is_empty",
                        vec![],
                        Method::List(ListOp::RangeIsEmpty),
                        Ty::Bool,
                    ),
                    (
                        "contains",
                        vec![Ty::Int],
                        Method::List(ListOp::RangeContains),
                        Ty::Bool,
                    ),
                ],
                &[],
            ),
            Ty::Map(k, v) => (
                vec![
                    ("len", vec![], Method::Len, Ty::Int),
                    ("is_empty", vec![], Method::IsEmpty, Ty::Bool),
                    (
                        "contains_key",
                        vec![(**k).clone()],
                        Method::MapHas,
                        Ty::Bool,
                    ),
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
                        Ty::list(Ty::Tuple(vec![(**k).clone(), (**v).clone()].into())),
                    ),
                ],
                &["insert", "remove", "clear", "retain"],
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
        if matches!(bt, Ty::Map(..)) && name == "has" {
            self.warn(
                pos,
                DiagCode::DeprecatedBuiltin,
                vec![("name", s("has")), ("new", s("contains_key"))],
            );
        }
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

    /// `x.unwrap_or_default()` of an `Option<T>` or `Result<T, E>`: `x.unwrap_or(T::default())`.
    fn unwrap_or_default(
        &mut self,
        (b, bt, inner): (ExprId, &Ty, &Ty),
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        if !args.is_empty() {
            self.discard_exprs(args);
            self.arg_count_error("unwrap_or_default", 0, args.len(), pos);
            return self.failed();
        }
        let default = crate::compile::decl::traits::DEFAULT;
        if !self.implements(inner, default) {
            let c = Constraint::Trait(default.to_string());
            self.constraint_error(pos, None, inner, &c);
            return self.failed();
        }
        let (t, id) = self.default_value(inner, pos);
        let value = Expr::Compiled(t, crate::base::ops::PreparedExpr(id.raw()), pos);
        let args = [value];
        match bt {
            Ty::Result(ok, err) => self.result_method(
                crate::compile::expr::result::ResMethod::UnwrapOr,
                (b, ok, err),
                &args,
                pos,
            ),
            _ => self.option_method(
                crate::compile::expr::option::OptMethod::UnwrapOr,
                (b, inner),
                &args,
                pos,
            ),
        }
    }

    /// `s.parse()`: the type to read is the `T` of the `Result<T, _>` expected at the call.
    fn str_parse(&mut self, b: ExprId, args: &[Expr], pos: Pos) -> Typed {
        if !args.is_empty() {
            self.discard_exprs(args);
            self.arg_count_error("parse", 0, args.len(), pos);
            return (None, self.error_node());
        }
        let want = self
            .call_hints
            .iter()
            .rev()
            .find(|(q, _)| *q == pos)
            .map(|(_, h)| h.clone());
        let Some((t, op)) = (match &want {
            Some(Ty::Result(t, _)) => {
                crate::value::strops::parse_method(t).map(|op| ((**t).clone(), op))
            }
            _ => None,
        }) else {
            self.error(pos, DiagCode::CannotInferType, vec![]);
            return (None, self.error_node());
        };
        let kind = ExprKind::Method {
            method: Method::Str(op),
            base: b,
            args: Vec::new(),
        };
        let id = self.node(kind, pos.line);
        (Some(Ty::result(t, Ty::Unit)), id)
    }

    /// A method of `str`. `chars` gives its `char`s as an `Iter<char>`, and `graphemes` its characters as an `Iter<str>`.
    fn str_method(
        &mut self,
        op: crate::value::strops::StrMethod,
        (name, params, ret): (&str, &[Ty], Ty),
        b: ExprId,
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        if params.len() != args.len() {
            self.discard_exprs(args);
            self.arg_count_error(name, params.len(), args.len(), pos);
            return (Some(ret), self.error_node());
        }
        let mut ids = Vec::new();
        for (i, (a, w)) in args.iter().zip(params).enumerate() {
            let (got, id) = self.expr_ir(a, Some(w));
            // A pattern can be a `char` (`s.split(',')`)
            if !(got == Some(Ty::Char) && crate::value::strops::pattern_arg(op, i)) {
                self.expect_ty(a, got, w.clone());
            }
            ids.push(id);
        }
        if self.migrate {
            self.str_unit_changed(op, name, pos);
        }
        let kind = ExprKind::Method {
            method: Method::Str(op),
            base: b,
            args: ids,
        };
        let id = self.node(kind, pos.line);
        if let Ty::List(elem) = &ret
            && matches!(
                op,
                crate::value::strops::StrMethod::Chars
                    | crate::value::strops::StrMethod::Graphemes
                    | crate::value::strops::StrMethod::CharIndices
            )
        {
            let it = self.iter_node(crate::base::ops::IterOp::FromList, vec![id], pos);
            return (
                Some(crate::compile::expr::iter::iter_ty((**elem).clone())),
                it,
            );
        }
        (Some(ret), id)
    }

    /// `xs.get(a..b)` and `s.get(a..b)` (also with an end not written): the part, or `None` when the range is outside the
    /// value or (for a `str`) a position is inside a `char` (as in Rust).
    #[inline(never)]
    fn get_slice(&mut self, (bt, b): (Ty, ExprId), arg: &Expr, pos: Pos) -> Typed {
        let (op, idx) = match arg {
            Expr::OpenRange(start, None, _, at) => {
                let zero = Expr::Int(0, *at, crate::syntax::ast::IntText(None));
                let start = start.as_deref().unwrap_or(&zero);
                let (st, id) = self.expr_ir(start, Some(&Ty::Int));
                self.expect_ty(start, st, Ty::Int);
                (ListOp::GetSliceFrom, id)
            }
            Expr::OpenRange(start, Some(end), inclusive, at) => {
                let zero = Box::new(Expr::Int(0, *at, crate::syntax::ast::IntText(None)));
                let start = start.clone().unwrap_or(zero);
                let range = Expr::Range(start, end.clone(), *inclusive, *at);
                let (_, id) = self.expr_ir(&range, None);
                (ListOp::GetSlice, id)
            }
            _ => {
                let (_, id) = self.expr_ir(arg, None);
                (ListOp::GetSlice, id)
            }
        };
        let node = ExprKind::Method {
            method: Method::List(op),
            base: b,
            args: vec![idx],
        };
        (Some(Ty::option(bt)), self.node(node, pos.line))
    }

    /// Whether `arg` of `s.find(arg)` is a function rather than a pattern: a lambda, or a name of a function value.
    fn is_char_predicate(&self, arg: &Expr) -> bool {
        match arg {
            Expr::Lambda(_) => true,
            Expr::Name(n, _) => self
                .lookup(n)
                .is_some_and(|(_, _, t)| matches!(t, Some(Ty::Fn(..)))),
            _ => false,
        }
    }

    /// `s.find(f)` and `s.rfind(f)` with a function of a `char` (as in Rust): the byte position of the first (last) `char`
    /// for which `f` is true. The same as `s.char_indices()[.rev()].find(|p| f(p.1)).map(|p| p.0)`.
    #[inline(never)]
    fn str_find_by(&mut self, b: ExprId, name: &str, f: &Expr, pos: Pos) -> Typed {
        use crate::syntax::ast::{Lambda, LambdaParam, Sep};
        let recv = Expr::Compiled(Some(Ty::Str), crate::base::ops::PreparedExpr(b.raw()), pos);
        let mut it = Expr::Method(Box::new(recv), "char_indices".into(), vec![], pos, Sep::Dot);
        if name == "rfind" {
            it = Expr::Method(Box::new(it), "rev".into(), vec![], pos, Sep::Dot);
        }
        let pair = || Expr::Name("$pair".into(), pos);
        let elem = |i: &str| Expr::Field(Box::new(pair()), i.into(), pos, Sep::Dot);
        let lambda = |body: Expr| {
            Expr::Lambda(Box::new(Lambda {
                params: vec![LambdaParam {
                    name: "$pair".into(),
                    pos,
                    mutable: None,
                    ty: None,
                    pat: None,
                }],
                ret: None,
                body,
                pos,
            }))
        };
        let mut f = f.clone();
        if let Expr::Lambda(l) = &mut f
            && let [p] = l.params.as_mut_slice()
            && p.ty.is_none()
        {
            p.ty = Some(crate::syntax::ast::TyName {
                name: "char".into(),
                args: Vec::new(),
                pos: p.pos,
            });
        }
        let test = Expr::CallValue(Box::new(f), vec![elem("1")], pos);
        let found = Expr::Method(
            Box::new(it),
            "find".into(),
            vec![lambda(test)],
            pos,
            Sep::Dot,
        );
        let at = Expr::Method(
            Box::new(found),
            "map".into(),
            vec![lambda(elem("0"))],
            pos,
            Sep::Dot,
        );
        self.expr_ir(&at, Some(&Ty::option(Ty::Int)))
    }

    /// `str_unit_changed` (for `yomi fix --migrate`) at a call of a `str` method whose unit changed.
    #[inline(never)]
    fn str_unit_changed(&mut self, op: crate::value::strops::StrMethod, name: &str, pos: Pos) {
        use crate::value::strops::StrMethod as M;
        let new = match op {
            M::Len => "graphemes().count()",
            M::Chars => "graphemes()",
            M::Find => "text::find",
            M::RFind => "text::rfind",
            _ => return,
        };
        self.warn(
            pos,
            DiagCode::StrUnitChanged,
            vec![("method", s(name)), ("new", s(new))],
        );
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
        let id = self.node(kind, pos.line);
        // `c.to_uppercase()` of a `char` gives its `char`s as an `Iter<char>` (as in Rust)
        if let Ty::List(elem) = &sig.ret {
            let it = self.iter_node(crate::base::ops::IterOp::FromList, vec![id], pos);
            return (
                Some(crate::compile::expr::iter::iter_ty((**elem).clone())),
                it,
            );
        }
        (Some(sig.ret), id)
    }
}

/// The type expected of `s.parse()` in `s.parse().name(…)` when the whole call is expected to be `want`
/// (`let n: int = s.parse().unwrap_or(0)`).
fn parse_receiver_hint(name: &str, want: Ty) -> Option<Ty> {
    let t = match (name, want) {
        ("unwrap_or" | "unwrap_or_else" | "unwrap_or_default", t) => t,
        ("ok", Ty::Option(t)) => Shared::unwrap_or_clone(t),
        _ => return None,
    };
    Some(Ty::result(t, Ty::Unit))
}

impl Compiler<'_> {
    /// `x.into()` where the type expected there implements `From` of the type of `x` (and that type does not implement
    /// `Into` of it itself): `Expected::from(x)`, or `x` when the two types are the same.
    fn call_into_by_from(
        &mut self,
        (t, b): (&Ty, ExprId),
        pos: Pos,
        want_value: bool,
    ) -> Option<Typed> {
        use crate::compile::decl::traits::{FROM, INTO};
        if self.hides_builtin_trait(INTO) || self.hides_builtin_trait(FROM) {
            return None;
        }
        let want = self.call_hint(pos)?;
        if want == *t {
            return Some((Some(want), b));
        }
        if self.implements(t, &format!("{INTO}<{}>", want.name())) {
            return None;
        }
        let inst = self.trait_index(&format!("{FROM}<{}>", t.name()))?;
        if !self.implements(&want, &self.traits[inst].name.clone()) {
            return None;
        }
        let compiled = Expr::Compiled(
            Some(t.clone()),
            crate::base::ops::PreparedExpr(b.raw()),
            pos,
        );
        Some(self.assoc_call_of(
            &want,
            (inst, 0),
            "From::from",
            core::slice::from_ref(&compiled),
            (pos, want_value),
        ))
    }
}
