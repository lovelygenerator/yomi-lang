//! Compilation: type checking and code generation of expressions.

use crate::value::OptionValue;
pub(in crate::compile) use assert::is_assert;

mod access;
pub(super) mod assert;
pub(super) mod assoc;
mod brace;
mod literal;
mod method;
mod names;
pub(super) mod std_names;
mod variant_lit;

pub(super) mod block;
pub(super) mod branch;
pub(super) mod call;
pub(super) mod exhaust;
pub(super) mod fiber;
pub(super) mod iter;
pub(super) mod lambda;
pub(super) mod mutref;
pub(super) mod open;
pub(super) mod operators;
pub(super) mod option;
pub(super) mod ordering;
pub(super) mod pattern;
pub(super) mod result;
pub(super) mod turbofish;
pub(super) mod ufcs;

use super::*;
use crate::base::ops::{ListOp, NumKind};
use crate::value::EnumValue;

impl Compiler<'_> {
    /// Type-checks an expression and makes an IR expression. `None` if the type could not be decided (a diagnostic was
    /// emitted).
    pub(super) fn expr(&mut self, e: &Expr) -> Typed {
        self.expr_ir(e, None)
    }

    /// Type-checks an expression and makes an IR expression. `hint` is the expected type (decides the type of `[]` and
    /// `None`).
    pub(super) fn expr_ir(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        if self.open.is_empty() {
            return self.expr_expected(e, hint);
        }
        let expected = hint.and_then(|h| self.settled_hint(h, e));
        let typed = self.expr_expected(e, expected.as_ref());
        self.settle_expr(typed, hint, e.pos())
    }

    fn expr_expected(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        // What such a literal holds decides its type; the trait does not
        let of_trait = matches!(hint, Some(Ty::Dyn(_)));
        let own = of_trait && (matches!(e, Expr::List(..) | Expr::Map(..)));
        let (mut ty, id) = self.expr_unchecked(e, hint.filter(|_| !own));
        if let Some(t) = &ty
            && self.too_large(t, e.pos())
        {
            ty = None;
        }
        if let Some(Ty::Dyn(_)) = hint {
            return self.dyn_expected((ty, id), hint, e.pos());
        }
        self.value_depth_checked((ty, id))
    }

    /// A value of a type that implements the trait is a `dyn` value where one is expected (the value stays as it is).
    #[inline(never)]
    fn dyn_expected(&mut self, (mut ty, id): Typed, hint: Option<&Ty>, pos: Pos) -> Typed {
        if let (Some(Ty::Dyn(t)), Some(got)) = (hint, &ty)
            && !matches!(got, Ty::Dyn(_))
            && self.implements(got, t)
        {
            let got = got.clone();
            ty = hint.cloned();
            if let Some(tr) = self.table_dyn(t) {
                return (ty, self.dyn_with_table(&got, tr, id, pos));
            }
        }
        self.value_depth_checked((ty, id))
    }

    fn value_depth_checked(&mut self, (ty, id): Typed) -> Typed {
        let makes = match &self.ctx().ir.exprs[id].kind {
            // An empty one nests nothing
            ExprKind::List(items) => !items.is_empty(),
            ExprKind::Map(entries) => !entries.is_empty(),
            kind => matches!(
                kind,
                ExprKind::Tuple(_)
                    | ExprKind::Some(_)
                    | ExprKind::Struct { .. }
                    | ExprKind::Enum { .. }
            ),
        };
        if makes {
            self.depth_checked((ty, id), 0)
        } else {
            (ty, id)
        }
    }

    /// What is decided from how an expression is written, before its kind is looked at. Apart from `expr_unchecked`,
    /// which is on the stack once per nesting level.
    #[inline(never)]
    fn expr_by_writing(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Typed> {
        if self.in_contract {
            let what = match e {
                Expr::Lambda(_) => Some("lambda"),
                Expr::Block(_) | Expr::Loop(_) => Some("block"),
                _ => None,
            };
            if let Some(what) = what {
                self.contract_impure(e.pos(), what, "");
                return Some(self.failed());
            }
            if let Expr::Call(name, args, p, _) = e
                && name == "old"
                && !self.md().fn_map.contains_key("old")
            {
                self.discard_exprs(args);
                self.error(*p, DiagCode::OldOutsideEnsures, vec![]);
                return Some(self.failed());
            }
        }
        match self.module_path_reading(e) {
            Some(Ok(alt)) => return Some(self.expr_unchecked(&alt, hint)),
            Some(Err(())) => return Some(self.failed()),
            None => {}
        }
        self.own_head_of_expr(e);
        if let Some(read) = self.brace_reading(e) {
            return Some(match read {
                brace::BraceReading::As(alt) => self.expr_unchecked(&alt, hint),
                brace::BraceReading::Mismatch => self.failed(),
            });
        }
        None
    }

    /// An argument of a call of a `fn`: in the condition of a contract, a lambda can be written only there.
    pub(in crate::compile) fn arg_expr(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        match e {
            Expr::Lambda(l) if self.in_contract => self.hinted_lambda(l, hint),
            _ => self.expr_ir(e, hint),
        }
    }

    fn hinted_lambda(&mut self, l: &crate::syntax::ast::Lambda, hint: Option<&Ty>) -> Typed {
        match hint {
            Some(Ty::Fn(ps, r)) => self.lambda_expr(l, Some(ps), Some(r)),
            _ => self.lambda_expr(l, None, None),
        }
    }

    fn expr_unchecked(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        if let Some(r) = self.expr_by_writing(e, hint) {
            return r;
        }
        let call_at = match e {
            Expr::Call(_, _, p, ..)
            | Expr::Method(_, _, _, p, _)
            | Expr::QueryCall(_, _, _, p, ..) => Some(*p),
            _ => None,
        };
        match (call_at, hint) {
            (Some(p), Some(h)) if !h.contains_dyn() => {
                self.call_hints.push((p, h.clone()));
                let r = self.expr_unhinted(e, hint);
                if let Some(i) = self.call_hints.iter().rposition(|(q, _)| *q == p) {
                    self.call_hints.remove(i);
                }
                r
            }
            _ => self.expr_unhinted(e, hint),
        }
    }

    /// A path that goes through two modules or more (`story::ch1::f()`, `facade::inner::K`, `story::ch1::Color::Red`),
    /// read with the modules joined as the path's module (`Qualified("story::ch1", "K")`). The parser reads the words
    /// after the second as fields or methods of a type (`m::Type::new()`), as it cannot tell modules from types. `None`
    /// if `e` is not such a path; `Err` if the modules could not be reached (reported).
    pub(in crate::compile) fn module_path_reading(&mut self, e: &Expr) -> Option<Result<Expr, ()>> {
        if !matches!(
            e,
            Expr::Field(_, _, _, Sep::Path) | Expr::Method(_, _, _, _, Sep::Path)
        ) {
            return None;
        }
        // The words after the first two, from the inside out, with their place and the arguments of a call
        let mut rest: Vec<(&String, Pos, Option<&Vec<Expr>>)> = Vec::new();
        let mut cur = e;
        let (head, second, at) = loop {
            match cur {
                Expr::Field(base, name, p, Sep::Path) => {
                    rest.push((name, *p, None));
                    cur = base;
                }
                Expr::Method(base, name, args, p, Sep::Path) => {
                    rest.push((name, *p, Some(args)));
                    cur = base;
                }
                Expr::Qualified(a, b, p) if !a.contains("::") => break (a, b, *p),
                _ => return None,
            }
        };
        rest.reverse();
        if self.var_exists(head) {
            return None;
        }
        let mut words: Vec<&str> = vec![head.as_str(), second.as_str()];
        words.extend(rest.iter().map(|(n, ..)| n.as_str()));
        // The longest run of modules that leaves a word after it
        let k = (2..words.len())
            .rev()
            .find(|&k| self.is_module_path(&words[..k].join("::")))?;
        let module = words[..k].join("::");
        let mut tail = rest[k - 2..].iter();
        let (first, _, args) = tail.next().expect("モジュールのあとに語がある");
        // A command of a package passed on (`facade::probe::get()`): `query_call` reads the path
        if args.is_some()
            && let Some((_, visible, decl, key)) = self.passed_package_at(&module)
        {
            let (prefix, _) = module.rsplit_once("::").expect("2 語以上");
            let first = !self.module_path_reports.contains(&(self.cur_mod, at));
            let reached = if prefix.contains("::") {
                self.resolve_module_path(prefix, at).is_some()
            } else {
                self.resolve_module(prefix, at).is_some()
            };
            if !reached {
                return Some(Err(()));
            }
            self.module_path_reports.insert((self.cur_mod, at));
            if !visible && first {
                self.private_item_error(at, &key, decl);
            }
        } else if self.resolve_module_path(&module, at).is_none() {
            // Reported here, once (`private_item`; `module_not_imported` for a package passed on)
            return Some(Err(()));
        }
        let mut out = match args {
            Some(args) => Expr::QueryCall(
                module,
                (*first).clone(),
                (*args).clone(),
                at,
                Box::new(crate::syntax::ast::CallSpans {
                    end: at,
                    ..Default::default()
                }),
            ),
            None => Expr::Qualified(module, (*first).clone(), at),
        };
        for (name, p, args) in tail {
            out = match args {
                Some(args) => Expr::Method(
                    Box::new(out),
                    (*name).clone(),
                    (*args).clone(),
                    *p,
                    Sep::Path,
                ),
                None => Expr::Field(Box::new(out), (*name).clone(), *p, Sep::Path),
            };
        }
        Some(Ok(out))
    }

    /// `own_module_path` for a path in `e` that starts with this module's own name (`main::score`, `main::f()`,
    /// `main::Item { … }`, `main::Mood::Happy`).
    #[inline(never)]
    pub(super) fn own_head_of_expr(&mut self, e: &Expr) {
        let (head, pos) = match e {
            Expr::Qualified(a, _, p) | Expr::QueryCall(a, _, _, p, ..) => (a.as_str(), *p),
            Expr::Call(n, _, p, ..) if n.contains("::") => (n.as_str(), *p),
            Expr::StructLit(t, ..) => match &t.module {
                Some((m, p)) => (m.as_str(), *p),
                None => return,
            },
            Expr::Field(base, _, _, Sep::Path) | Expr::Method(base, _, _, _, Sep::Path) => {
                return self.own_head_of_expr(base);
            }
            _ => return,
        };
        self.check_own_head(head, pos);
    }

    /// A path that names an associated constant, a built-in constant, an inherent `fn` as a value, or a call of an
    /// associated `fn` (`T::NAME`, `i64::MAX`, `T::f`, `T::f(…)`). Kept out of `expr_unhinted`, which is on the recursive
    /// path.
    #[inline(never)]
    fn path_expr(&mut self, e: &Expr) -> Option<Typed> {
        match e {
            Expr::Qualified(a, name, p) if !self.var_exists(a) => {
                if let Some(r) = self.std_const_expr(e) {
                    return Some(r);
                }
                let head = Expr::Name(a.clone(), *p);
                if let Some(c) = self.assoc_const_path(&head, name, *p) {
                    return Some(self.assoc_const_expr(c, *p));
                }
                if let Some(f) = self.inherent_path(&head, name) {
                    return Some(self.inherent_fn_value(f, *p));
                }
                // (a `const fn` runs when compiling: it reads the value, not the `fn` that gives it)
                if self.const_fn_body.is_some()
                    && let Some(r) = self.trait_const_ref(e)
                {
                    return Some(self.const_expr(r, *p));
                }
                if self.is_trait_const(name)
                    && let Some(r) = self.assoc_fn_call(&head, name, &[], *p, true)
                {
                    return Some(r);
                }
            }
            Expr::Field(base, name, p, Sep::Path) => {
                if let Some(r) = self.std_const_expr(e) {
                    return Some(r);
                }
                if let Some(c) = self.assoc_const_path(base, name, *p) {
                    return Some(self.assoc_const_expr(c, *p));
                }
                if let Some(f) = self.inherent_path(base, name) {
                    return Some(self.inherent_fn_value(f, *p));
                }
                // (a `const fn` runs when compiling: it reads the value, not the `fn` that gives it)
                if self.const_fn_body.is_some()
                    && let Some(r) = self.trait_const_ref(e)
                {
                    return Some(self.const_expr(r, *p));
                }
                if self.is_trait_const(name)
                    && let Some(r) = self.assoc_fn_call(base, name, &[], *p, true)
                {
                    return Some(r);
                }
            }
            Expr::Method(base, name, args, p, Sep::Path) => {
                if let Some(f) = self.inherent_path(base, name) {
                    return Some(self.inherent_path_call(f, args, *p, true));
                }
                if let Some(r) = self.assoc_fn_call(base, name, args, *p, true) {
                    return Some(r);
                }
            }
            _ => {}
        }
        None
    }

    /// In a `convert` expression a path is read as `module::name`. When its head is `module::Enum` (`main::Mood::Sad(1)`),
    /// this gives the path as a script reads it.
    #[inline(never)]
    fn schema_variant_path(&self, e: &Expr) -> Option<Expr> {
        let (head, p) = match e {
            Expr::Qualified(a, _, p) | Expr::QueryCall(a, _, _, p, ..) => (a, *p),
            _ => return None,
        };
        let (module, ty) = head.rsplit_once("::")?;
        if self.peek_module_path(head).is_some() {
            return None;
        }
        let midx = match self.md().imports.get(module) {
            Some(&i) => i,
            None if module.contains("::") => self.peek_module_path(module)?,
            None => *self.module_index.get(module)?,
        };
        if !self.modules[midx].type_map.contains_key(ty) {
            return None;
        }
        let base = Box::new(Expr::Qualified(module.to_string(), ty.to_string(), p));
        Some(match e {
            Expr::QueryCall(_, variant, args, ..) => {
                Expr::Method(base, variant.clone(), args.clone(), p, Sep::Path)
            }
            Expr::Qualified(_, variant, _) => Expr::Field(base, variant.clone(), p, Sep::Path),
            _ => return None,
        })
    }

    fn expr_unhinted(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        if let Some(r) = self.special_reading(e, hint) {
            return r;
        }
        match e {
            Expr::If(i) => self.if_expr(i, hint),
            Expr::Block(b) if b.value => self.block_value(b, hint),
            Expr::Block(b) => self.block_arg(b, hint),
            Expr::Match(m) => self.match_expr(m, hint),
            Expr::Loop(l) => self.loop_expr(l, hint),
            Expr::Binary(op, l, r, p) => self.binary(*op, l, r, *p),
            Expr::Range(l, r, inclusive, p) => self.range_expr(l, r, *inclusive, *p),
            Expr::Infix(name, l, r, p) => self.infix_call(name, l, r, *p),
            Expr::Unary(..) => self.unary_ir(e, hint),
            Expr::Name(..) => self.name_ir(e, hint),
            Expr::Qualified(..) => self.qualified_ir(e, hint),
            Expr::Call(..) | Expr::QueryCall(..) | Expr::LabelCall(..) | Expr::CallValue(..) => {
                self.call_ir(e, hint)
            }
            Expr::Method(base, name, args, p, sep) => {
                if self.misplaced_method(base, name, args, *sep, *p) {
                    return self.failed();
                }
                self.method_expr(base, name, args, *p, true)
            }
            Expr::Index(..) | Expr::Field(..) => self.postfix_ir(e),
            _ => self.misc_ir(e, hint),
        }
    }

    // The kinds of expression are compiled in separate functions so that `expr_unhinted`, which is on the stack once per
    // nesting level, keeps a small frame (a function's frame holds the locals of all its branches in a debug build).

    /// An expression read as something other than its kind: a path, a variant or a literal of the expected type.
    #[inline(never)]
    fn special_reading(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Typed> {
        if self.migrate_expr
            && let Some(path) = self.schema_variant_path(e)
        {
            return Some(self.expr_unhinted(&path, hint));
        }
        if let Some(r) = self.path_expr(e) {
            return Some(r);
        }
        self.special_literal(e, hint)
    }

    /// A variant written without its type, or a literal that the expected type reads differently (`-1` as a `float`, a
    /// `fixed` literal).
    #[inline(never)]
    fn special_literal(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Typed> {
        self.note_variant_hint(e, hint);
        if let Some(vr) = self
            .as_variant_ref(e)
            .or_else(|| self.hinted_variant(e, hint))
        {
            return Some(self.variant_expr(&vr, hint));
        }
        if hint == Some(&Ty::Float)
            && let Expr::Unary(UnOp::Neg, inner, p) = e
            && let Expr::Int(n, _, _) = &**inner
        {
            return Some(self.int_as_float(*n, true, *p));
        }
        if (hint == Some(&Ty::Fixed) || is_fx_literal(e))
            && let Some((v, p)) = self.fixed_literal(e)
        {
            return Some(match v {
                Some(x) => (
                    Some(Ty::Fixed),
                    self.node(ExprKind::Const(Value::Fixed(x)), p.line),
                ),
                None => self.failed(),
            });
        }
        None
    }

    /// `-x`, `+x` and `!x`.
    #[inline(never)]
    fn unary_ir(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        match e {
            // `+x` is `x` itself for numbers (a numeric literal keeps the type wanted here), and `Pos` for other types
            Expr::Unary(UnOp::Pos, inner, p) => {
                let (t, operand) = self.expr_ir(inner, hint);
                match t {
                    Some(t) if numeric_ok(&t, false) => (Some(t), operand),
                    Some(t) => {
                        match self.find_op(crate::compile::expr::operators::OpTrait::Pos, &t, None)
                        {
                            Some((out, target)) => {
                                let id = self.op_call(target, (&t, *p), vec![operand]);
                                (Some(out), id)
                            }
                            None => {
                                self.error(
                                    *p,
                                    DiagCode::InvalidOperation,
                                    vec![("op", s("+")), ("type", s(&t.name()))],
                                );
                                self.failed()
                            }
                        }
                    }
                    None => self.failed(),
                }
            }
            Expr::Unary(op, inner, p) => {
                let (t, operand) = self.expr_ir(inner, None);
                let trait_of = if *op == UnOp::Neg {
                    crate::compile::expr::operators::OpTrait::Neg
                } else {
                    crate::compile::expr::operators::OpTrait::Not
                };
                if let Some(t) = &t
                    && !numeric_ok(t, false)
                    && *t != Ty::Bool
                    && let Some((out, target)) = self.find_op(trait_of, t, None)
                {
                    if matches!(target, crate::compile::expr::operators::OpTarget::Fn(_))
                        && (self.impure_use(*p, "fn")
                            || self.const_violation(
                                *p,
                                "trait",
                                if *op == UnOp::Neg { "-" } else { "!" },
                            ))
                    {
                        return self.failed();
                    }
                    let id = self.op_call(target, (t, *p), vec![operand]);
                    return (Some(out), id);
                }
                let op = match (op, &t) {
                    (UnOp::Not, Some(Ty::Int)) => UnOp::BitNot,
                    (op, _) => *op,
                };
                let id = self.node(ExprKind::Unary { op, operand }, p.line);
                let t = match op {
                    UnOp::BitNot => Some(Ty::Int),
                    UnOp::Neg => match t {
                        Some(t) if numeric_ok(&t, false) => Some(t),
                        Some(t) => {
                            self.error(
                                *p,
                                DiagCode::InvalidOperation,
                                vec![("op", s("-")), ("type", s(&t.name()))],
                            );
                            None
                        }
                        None => None,
                    },
                    UnOp::Pos => unreachable!("上で扱った"),
                    UnOp::Not => {
                        if let Some(t) = t
                            && t != Ty::Bool
                        {
                            self.error(
                                *p,
                                DiagCode::InvalidOperation,
                                vec![("op", s("!")), ("type", s(&t.name()))],
                            );
                        }
                        Some(Ty::Bool)
                    }
                };
                (t, id)
            }
            _ => unreachable!("expr_unhinted が振り分ける"),
        }
    }

    /// A name: a variable, a constant, a `fn` value, a fieldless `struct` or an identity.
    #[inline(never)]
    fn name_ir(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        match e {
            Expr::Name(name, p) => {
                let Some((local, slot, ty)) = self.lookup(name) else {
                    if let Some(r) = self.const_ref(e) {
                        return self.const_expr(r, *p);
                    }
                    // The name of a `fn` is a function value
                    if let Some(&flat) = self.md().fn_map.get(name) {
                        return self.fn_ref(flat, name, *p);
                    }
                    if let Some(&flat) = self.md().label_map.get(name) {
                        return self.label_value(flat, name, *p);
                    }
                    if let Some(lit) = self.fieldless_struct(self.cur_mod, None, name, *p) {
                        return self.expr_ir(&lit, hint);
                    }
                    // If not a variable, the name of an identity declaration (a constant of type `Identity`)
                    let before = self.diags.len();
                    let r = IdentRef {
                        module: None,
                        name: name.clone(),
                        pos: *p,
                    };
                    if let Some(i) = self.resolve_identity_const(&r) {
                        let id = self.node(ExprKind::Const(Value::Identity(i.into())), p.line);
                        return (Some(Ty::Identity), id);
                    }
                    if self.diags.len() == before
                        && let Some(m) = self.omitted_const(name)
                    {
                        if self.omitted_clash(&m, name, *p) {
                            return self.failed();
                        }
                        return self.expr_ir(&Expr::Qualified(m, name.clone(), *p), hint);
                    }
                    // A diagnostic was emitted for the ambiguous identity
                    if self.diags.len() == before {
                        self.unknown_name_hinted(name, *p, hint);
                    }
                    return self.failed();
                };
                let place = if local {
                    self.mark_read(slot);
                    if ty.as_ref().is_some_and(|t| self.holds_iter(t)) {
                        self.fn_use(slot);
                    }
                    PlaceRef::Local(slot)
                } else {
                    if self.impure_use(*p, "variable") || self.const_violation(*p, "variable", name)
                    {
                        return self.failed();
                    }
                    self.deprecated_use(&crate::compile::attrs::DepKey::Global(slot), *p);
                    PlaceRef::Global(slot)
                };
                let id = self.node(ExprKind::Var(place), p.line);
                if local
                    && ty.as_ref().is_some_and(|t| {
                        !matches!(
                            t,
                            Ty::Unit | Ty::Int | Ty::Float | Ty::Fixed | Ty::Bool | Ty::Char
                        )
                    })
                {
                    self.ctx().ir.movable.insert(id);
                }
                (ty, id)
            }
            _ => unreachable!("expr_unhinted が振り分ける"),
        }
    }

    /// `module::name`.
    #[inline(never)]
    fn qualified_ir(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        match e {
            Expr::Qualified(module, name, p) => {
                let midx = match self.resolve_target(module, *p) {
                    None => return self.failed(),
                    Some(Target::Module(midx)) => midx,
                    Some(Target::Package) if self.pkg_source_has_const(module, name) => {
                        self.pkg_source(module).expect("ソースがある")
                    }
                    Some(Target::Package) => {
                        if self.impure_use(*p, "host_variable")
                            || self.const_violation_qualified(*p, module, name)
                        {
                            return self.failed();
                        }
                        let Some((idx, ty, _)) = self.host_var(module, name, *p) else {
                            return self.failed();
                        };
                        let id = self.node(ExprKind::Var(PlaceRef::Host(idx)), p.line);
                        return (Some(ty), id);
                    }
                };
                if self.private_use(midx, name, *p) {
                    return self.failed();
                }
                if let Some(r) = self.const_get(midx, name) {
                    self.const_deprecated_use(midx, name, *p);
                    return self.const_expr(r, *p);
                }
                let Some((slot, ty)) = self.modules[midx].global_map.get(name).cloned() else {
                    // An identity constant of another module (`module.案内人`)
                    if let Some(display) = self.modules[midx].early_identities.get(name) {
                        let v = Identity {
                            id: name.clone(),
                            name: display.clone(),
                        };
                        let id = self.node(ExprKind::Const(Value::Identity(v.into())), p.line);
                        return (Some(Ty::Identity), id);
                    }
                    if let Some(&flat) = self.modules[midx].fn_map.get(name) {
                        return self.fn_ref(flat, &format!("{module}::{name}"), *p);
                    }
                    if let Some(&flat) = self.modules[midx].label_map.get(name) {
                        return self.label_value(flat, &format!("{module}::{name}"), *p);
                    }
                    let m = (module.clone(), *p);
                    if let Some(lit) = self.fieldless_struct(midx, Some(&m), name, *p) {
                        return self.expr_ir(&lit, hint);
                    }
                    self.unknown_qualified(midx, module, name, *p);
                    return self.failed();
                };
                self.deprecated_use(&crate::compile::attrs::DepKey::Global(slot), *p);
                if self.impure_use(*p, "variable")
                    || self.const_violation_qualified(*p, module, name)
                {
                    return self.failed();
                }
                (
                    Some(ty),
                    self.node(ExprKind::Var(PlaceRef::Global(slot)), p.line),
                )
            }
            _ => unreachable!("expr_unhinted が振り分ける"),
        }
    }

    /// A call of a `fn`, a command, a label or a function value.
    #[inline(never)]
    fn call_ir(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        match e {
            Expr::CallValue(f, args, p) => {
                let callee = self.expr(f);
                match &callee.0 {
                    Some(Ty::Fn(..)) => self.call_value(callee, "", args, *p),
                    Some(t) => {
                        let t = t.name();
                        self.discard_exprs(args);
                        self.error(*p, DiagCode::NotCallable, vec![("type", s(&t))]);
                        self.failed()
                    }
                    None => {
                        self.discard_exprs(args);
                        self.failed()
                    }
                }
            }
            Expr::QueryCall(package, member, args, p, ..) if self.var_exists(package) => {
                // A method of a variable, `variable.method(...)`
                let base = Expr::Name(package.clone(), *p);
                self.method_expr(&base, member, args, *p, true)
            }
            Expr::QueryCall(package, member, args, p, spans) => {
                if let Some(midx) = self.import_or_path(package)
                    && let Some(lit) =
                        self.tuple_struct_lit(midx, Some(&(package.clone(), *p)), member, args, *p)
                {
                    return match lit {
                        Some(lit) => self.expr_ir(&lit, hint),
                        None => self.failed(),
                    };
                }
                self.query_call(package, member, args, *p, (Some(spans), true))
            }
            Expr::LabelCall(call) => {
                let (t, id) = self.label_call(call, true);
                (t, id)
            }
            Expr::Call(name, args, p, ..)
                if name.starts_with(crate::compile::expr::assoc::ASSOC_CALL) =>
            {
                self.hidden_assoc_call(name, args, *p)
            }
            Expr::Call(name, args, p, ..) if self.is_result_ctor(name) => {
                self.result_ctor(name == "Ok", args, hint, *p)
            }
            Expr::Call(name, args, p, ..) if name == "collect" && self.is_builtin_generic(name) => {
                self.collect_call(args, hint, *p)
            }
            Expr::Call(name, args, p, ..)
                if matches!(name.as_str(), "channel" | "broadcast")
                    && self.is_builtin_generic(name) =>
            {
                self.channel_call(args, hint, *p, name == "broadcast")
            }
            Expr::Call(name, args, p, ..) if name == "todo" && self.is_builtin_generic(name) => {
                self.todo_call(args, hint, *p)
            }
            Expr::Call(name, args, p, spans)
                if is_assert(name) && self.is_builtin_generic(name) =>
            {
                self.assert_call(name, args, spans, *p)
            }
            Expr::Call(name, args, p, ..)
                if name == "variant_name" && self.is_builtin_generic(name) =>
            {
                self.variant_name_call(args, *p)
            }
            Expr::Call(name, args, p, spans) => {
                if !self.md().fn_map.contains_key(name)
                    && self.lookup(name).is_none()
                    && let Some(lit) = self.tuple_struct_lit(self.cur_mod, None, name, args, *p)
                {
                    return match lit {
                        Some(lit) => self.expr_ir(&lit, hint),
                        None => self.failed(),
                    };
                }
                self.call(name, args, *p, Some(spans))
            }
            _ => unreachable!("expr_unhinted が振り分ける"),
        }
    }

    /// Reports a method written with the wrong separator or on `self` outside a method.
    #[inline(never)]
    fn misplaced_method(
        &mut self,
        base: &Expr,
        name: &str,
        args: &[Expr],
        sep: Sep,
        p: Pos,
    ) -> bool {
        let misplaced =
            self.misused_sep(base, name, sep, p) || self.self_outside_method(base, name);
        if misplaced {
            self.discard_exprs(args);
        }
        misplaced
    }

    /// `base[i]` and `base.name`, which are written one after another in long chains.
    #[inline(never)]
    fn postfix_ir(&mut self, e: &Expr) -> Typed {
        match e {
            Expr::Index(base, idx, p) => self.index_expr(base, idx, *p),
            Expr::Field(base, name, p, sep) => {
                if self.misused_sep(base, name, *sep, *p) {
                    return self.failed();
                }
                if self.self_outside_method(base, name) {
                    return self.failed();
                }
                if name == "await"
                    && let Some(t) = self.awaited_expr(base, *sep == Sep::Prefix, *p)
                {
                    return t;
                }
                self.field_expr(base, name, *p)
            }
            _ => unreachable!("expr_unhinted が振り分ける"),
        }
    }

    /// The other kinds of expression.
    #[inline(never)]
    fn misc_ir(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        match e {
            Expr::Turbofish(t) => self.turbofish_expr(t, hint),
            // A default value filled in when arranging arguments (its type is the parameter's type)
            Expr::Compiled(t, id, _) => (t.clone(), ExprId::from_raw(id.0)),
            Expr::Default(v, p) => (hint.cloned(), self.node(ExprKind::Const(v.clone()), p.line)),
            Expr::DefaultLiteral(lit, p) => self.expr_ir(&literal_at(lit, *p), hint),
            // Written in a call that does not accept named arguments (such as a method)
            Expr::Named(arg, inner, p) => {
                self.error(
                    *p,
                    DiagCode::UnknownArgument,
                    vec![("name", s("")), ("arg", s(arg))],
                );
                self.expr_ir(inner, hint)
            }
            // Written where no parameter rewrites a place (arguments of `&mut` parameters are handled by the call)
            Expr::MutRef(inner, p) => {
                self.error(
                    *p,
                    DiagCode::UnexpectedMutRef,
                    vec![("name", s("")), ("arg", s("value"))],
                );
                self.expr_ir(inner, hint)
            }
            Expr::Ref(inner, _) => self.expr_ir(inner, hint),
            Expr::List(items, p) => self.list_literal(items, *p, hint),
            Expr::Tuple(items, p) => self.tuple_literal(items, *p, hint),
            Expr::Map(entries, p) => self.map_literal(entries, *p, hint),
            Expr::Some(inner, _) => {
                let inner_hint = match hint {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                let (t, i) = self.expr_ir(inner, inner_hint.as_ref());
                let id = self.node(ExprKind::Some(i), e.pos().line);
                (t.map(Ty::option), id)
            }
            Expr::Try(inner, p) => self.try_expr(inner, *p, hint),
            Expr::None(p) => match hint {
                Some(t @ Ty::Option(_)) => (
                    Some(t.clone()),
                    self.node(ExprKind::Const(Value::Option(OptionValue(None))), p.line),
                ),
                Some(t) => {
                    self.type_mismatch(*p, &t.name(), "Option<_>");
                    self.failed()
                }
                None => {
                    self.error(*p, DiagCode::CannotInferType, vec![]);
                    self.failed()
                }
            },
            Expr::StructLit(tr, fields, base, p) => match self.variant_lit_target(tr, hint) {
                Some(ty) => self.variant_literal(ty, tr, fields, base.as_deref(), *p, hint),
                None => self.struct_literal(tr, fields, base.as_deref(), *p, hint),
            },
            Expr::Int(n, p, _) if hint == Some(&Ty::Float) => self.int_as_float(*n, false, *p),
            Expr::Int(n, p, _) => (
                Some(Ty::Int),
                self.node(ExprKind::Const(Value::Int(*n)), p.line),
            ),
            // Read by `fixed_literal` above
            Expr::Fixed(..) => self.failed(),
            Expr::Float(x, _, p, _) => (
                Some(Ty::Float),
                self.node(ExprKind::Const(Value::Float(*x)), p.line),
            ),
            Expr::Bool(b, p) => (
                Some(Ty::Bool),
                self.node(ExprKind::Const(Value::Bool(*b)), p.line),
            ),
            Expr::Char(c, p) => (
                Some(Ty::Char),
                self.node(ExprKind::Const(Value::Char(*c)), p.line),
            ),
            Expr::Str(parts, p) => {
                self.note_string(parts, *p);
                (Some(Ty::Str), self.text_parts(parts, p.line, false))
            }
            Expr::Lambda(l) => self.hinted_lambda(l, hint),
            Expr::Command(call) | Expr::MisplacedCommand(call) => {
                self.misplaced_command(call, "mid_expr");
                self.failed()
            }
            // Read only as the index of a `list` (`index_expr`)
            Expr::OpenRange(.., p) => {
                self.error(*p, DiagCode::OpenRangeNotAllowed, vec![]);
                self.failed()
            }
            _ => unreachable!("expr_unhinted が振り分ける"),
        }
    }

    /// Compiles a binary operation (including the short circuits of `&&` and `||`) and returns the result type. `None` if the
    /// type cannot be decided.
    /// A range `a..b` / `a..=b`: the built-in `struct` `Range { start, end }` (`end` excluded; `a..=b` ends at `b + 1`).
    fn range_expr(&mut self, l: &Expr, r: &Expr, inclusive: bool, p: Pos) -> Typed {
        let end = if inclusive {
            Expr::Binary(
                BinOp::Add,
                Box::new(r.clone()),
                Box::new(Expr::Int(1, p, crate::syntax::ast::IntText(None))),
                p,
            )
        } else {
            r.clone()
        };
        let field = |name: &str, value: Expr, pos: Pos| crate::syntax::ast::FieldInit {
            name: name.to_string(),
            pos,
            value,
            short: false,
        };
        let lit = Expr::StructLit(
            crate::syntax::ast::TypeRef {
                module: None,
                name: crate::compile::decl::traits::BUILTIN_RANGE_REF.to_string(),
                pos: p,
            },
            vec![
                field("start", l.clone(), l.pos()),
                field("end", end, r.pos()),
            ],
            None,
            p,
        );
        self.expr(&lit)
    }

    /// A binary operation. A chain that leans to the left (`a + b + c`) is not limited by the nesting limit, so it is
    /// followed in a loop.
    pub(super) fn binary(&mut self, op: BinOp, l: &Expr, r: &Expr, p: Pos) -> Typed {
        let settle = !self.open.is_empty();
        let mut chain = Vec::new();
        let mut at = (op, l, r, p);
        while let Expr::Binary(op, l, r, p) = at.1 {
            chain.push(at);
            at = (*op, l, r, *p);
        }
        let mut typed = self.binary_step(at, None);
        while let Some(at) = chain.pop() {
            if settle {
                typed = self.settle_expr(typed, None, at.1.pos());
            }
            typed = self.binary_step(at, Some(typed));
        }
        typed
    }

    /// One operation of a chain; `left` is its left side when it is compiled already.
    #[inline(never)]
    fn binary_step(
        &mut self,
        (op, l, r, p): (BinOp, &Expr, &Expr, Pos),
        left: Option<Typed>,
    ) -> Typed {
        if matches!(op, BinOp::And | BinOp::Or) {
            return self.logic_binary(op, l, r, p, left);
        }
        let operands = self.binary_operands(op, l, r, left);
        self.binary_typed(op, l, r, p, operands)
    }

    // `binary_step` is on the stack once per nesting level: the operands are compiled in small functions, and the checks
    // after them in `binary_typed`, so that its frame stays small.

    /// `&&` and `||`.
    #[inline(never)]
    fn logic_binary(
        &mut self,
        op: BinOp,
        l: &Expr,
        r: &Expr,
        p: Pos,
        left: Option<Typed>,
    ) -> Typed {
        let (lt, lhs) = match left {
            Some(left) => left,
            None => self.expr_ir(l, None),
        };
        self.expect_ty(l, lt, Ty::Bool);
        let (rt, rhs) = self.expr_ir(r, None);
        self.expect_ty(r, rt, Ty::Bool);
        let ty = Operand::Other;
        (
            Some(Ty::Bool),
            self.node(ExprKind::Binary { op, ty, lhs, rhs }, p.line),
        )
    }

    /// Compiles the two operands of a binary operation, in the order that lets one side take its type from the other.
    #[inline(never)]
    fn binary_operands(
        &mut self,
        op: BinOp,
        l: &Expr,
        r: &Expr,
        left: Option<Typed>,
    ) -> BinOperands {
        // `Left == b`: a bare name that means nothing here takes its type from the right-hand side. So does a left-hand side
        // whose type comes only from where it is (`None == x`, `rand::unit() < 0.5fx`), as the right-hand side would from
        // the left
        let eq = matches!(op, BinOp::Eq | BinOp::Ne);
        let from_right = self.position_only(l) && !self.position_only(r) && !is_number_literal(r);
        let (mut lt, mut lhs, rt, rhs) = if eq && self.unresolved_name(l) {
            let (rt, rhs) = self.expr_ir(r, None);
            let (lt, lhs) = self.expr_ir(l, rt.as_ref());
            (lt, lhs, rt, rhs)
        } else if from_right {
            let (rt, rhs) = self.expr_ir(r, None);
            let hint = rt
                .as_ref()
                .filter(|t| eq || matches!(t, Ty::Float | Ty::Fixed));
            let (lt, lhs) = self.expr_ir(l, hint);
            (lt, lhs, rt, rhs)
        } else {
            let (lt, lhs) = match left {
                Some(left) => left,
                None => self.expr_ir(l, None),
            };
            // The right-hand side of `==` / `!=` has the same type as the left (decides the type of `xs == []` and
            // `x == None`). An integer literal on the right of a `float` is a `float`
            let (rt, rhs) = if eq || matches!(lt, Some(Ty::Float | Ty::Fixed)) {
                self.expr_ir(r, lt.as_ref())
            } else {
                self.expr_ir(r, None)
            };
            (lt, lhs, rt, rhs)
        };
        // An integer literal on the left of a `float` is a `float` (typed again with the right side's type); a numeric
        // literal on the left of a `fixed` is a `fixed`
        if lt == Some(Ty::Int) && rt == Some(Ty::Float) && is_int_literal(l) {
            (lt, lhs) = self.expr_ir(l, Some(&Ty::Float));
        } else if rt == Some(Ty::Fixed)
            && matches!(lt, Some(Ty::Int | Ty::Float))
            && is_number_literal(l)
        {
            (lt, lhs) = self.expr_ir(l, Some(&Ty::Fixed));
        }
        // The other side may have decided a type that was open
        let (lt, rt) = (self.settled_opt(lt), self.settled_opt(rt));
        BinOperands { lt, lhs, rt, rhs }
    }

    /// Checks the types of a binary operation whose operands are compiled, and makes it (or the call of the operator's
    /// trait).
    #[inline(never)]
    fn binary_typed(
        &mut self,
        op: BinOp,
        l: &Expr,
        r: &Expr,
        p: Pos,
        operands: BinOperands,
    ) -> Typed {
        let BinOperands { lt, lhs, rt, rhs } = operands;
        if op == BinOp::Add && lt == Some(Ty::Str) {
            return self.str_concat((lhs, rhs), rt, r, p);
        }
        if let Some(ot) = crate::compile::expr::operators::OpTrait::of_binary(op)
            && let (Some(a), Some(b)) = (&lt, &rt)
            && !(numeric_ok(a, false) && numeric_ok(b, false))
            && self.has_op_for(ot, a, b)
        {
            let (mut a, mut b) = (a.clone(), b.clone());
            let (mut lhs, mut rhs) = (lhs, rhs);
            if self.find_op(ot, &a, Some(&b)).is_none() {
                // A numeric literal on one side takes the type the implementation wants (`v * 2`, `2 * v`)
                if is_number_literal(r)
                    && let Some(want) = self.op_literal_side(ot, &a, true, !is_int_literal(r))
                {
                    let (t, id) = self.expr_ir(r, Some(&want));
                    (b, rhs) = (t.unwrap_or(b), id);
                } else if is_number_literal(l)
                    && let Some(want) = self.op_literal_side(ot, &b, false, !is_int_literal(l))
                {
                    let (t, id) = self.expr_ir(l, Some(&want));
                    (a, lhs) = (t.unwrap_or(a), id);
                }
            }
            match self.find_op(ot, &a, Some(&b)) {
                Some((out, target)) => {
                    if matches!(target, crate::compile::expr::operators::OpTarget::Fn(_))
                        && (self.impure_use(p, "fn")
                            || self.const_violation(p, "trait", bin_op_name(op)))
                    {
                        return self.failed();
                    }
                    let id = self.op_call(target, (&a, p), vec![lhs, rhs]);
                    return (Some(out), id);
                }
                None => {
                    let shown = if numeric_ok(&a, false) { &b } else { &a };
                    self.error(
                        p,
                        DiagCode::InvalidOperation,
                        vec![("op", s(bin_op_name(op))), ("type", s(&shown.name()))],
                    );
                    return self.failed();
                }
            }
        }
        let ty = Operand::of(lt.as_ref());
        let id = self.node(ExprKind::Binary { op, ty, lhs, rhs }, p.line);
        if op.is_bit() {
            let shift = matches!(op, BinOp::Shl | BinOp::Shr);
            return match (lt, rt) {
                (Some(a), Some(b)) if a == b && (a == Ty::Int || (a == Ty::Bool && !shift)) => {
                    (Some(a), id)
                }
                (Some(a), Some(b))
                    if a == b || !matches!(a, Ty::Int | Ty::Bool) || (shift && a == Ty::Bool) =>
                {
                    self.error(
                        p,
                        DiagCode::InvalidOperation,
                        vec![("op", s(bin_op_name(op))), ("type", s(&a.name()))],
                    );
                    self.failed()
                }
                (Some(a), Some(b)) => {
                    self.type_mismatch(r.pos(), &a.name(), &b.name());
                    self.failed()
                }
                _ => self.failed(),
            };
        }
        let comparison = matches!(
            op,
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne
        );
        if comparison && self.const_fn_body.is_some() {
            self.const_fn_comparison(op, lt.as_ref(), p);
        }
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            if let Some(a) = &lt
                && !self.meets(a, &Constraint::Eq)
                && !self.compare_later(op, a, p)
            {
                self.error(
                    p,
                    DiagCode::InvalidOperation,
                    vec![("op", s(bin_op_name(op))), ("type", s(&a.name()))],
                );
            } else if let (Some(a), Some(b)) = (&lt, rt)
                && *a != b
            {
                self.type_mismatch(r.pos(), &a.name(), &b.name());
            }
            return (Some(Ty::Bool), id);
        }
        // `<` and the like on the other types that have an order (`str`, `bool`, `impl Ord`, a parameter `T: Ord`)
        if comparison
            && let Some(a) = &lt
            && !numeric_ok(a, false)
        {
            if !self.meets(a, &Constraint::Ord) {
                self.error(
                    p,
                    DiagCode::InvalidOperation,
                    vec![("op", s(bin_op_name(op))), ("type", s(&a.name()))],
                );
            } else if let Some(b) = &rt
                && a != b
            {
                self.type_mismatch(r.pos(), &a.name(), &b.name());
            }
            return (Some(Ty::Bool), id);
        }
        let operand = self.numeric_operands(bin_op_name(op), (lt, rt), r, p, false);
        (if comparison { Some(Ty::Bool) } else { operand }, id)
    }

    /// `a + b` of `str`s: the two joined (`"${a}${b}"`).
    #[inline(never)]
    fn str_concat(
        &mut self,
        (lhs, rhs): (ExprId, ExprId),
        rt: Option<Ty>,
        r: &Expr,
        p: Pos,
    ) -> Typed {
        if let Some(t) = rt
            && t != Ty::Str
        {
            self.type_mismatch(r.pos(), "str", &t.name());
            return self.failed();
        }
        let parts = [lhs, rhs]
            .into_iter()
            .map(|expr| crate::ir::TextPiece::Interp { expr, to_str: true })
            .collect();
        let id = self.node(
            ExprKind::Text {
                parts,
                record: false,
            },
            p.line,
        );
        (Some(Ty::Str), id)
    }

    /// An expression whose type could not be decided (a diagnostic was emitted).
    pub(super) fn failed(&mut self) -> Typed {
        (None, self.error_node())
    }

    /// Checks an expression only for diagnostics (not turned into code).
    pub(super) fn discard_exprs(&mut self, es: &[Expr]) {
        for e in es {
            let before = self.diags.len();
            self.expr_ir(e, None);
            if matches!(e, Expr::Block(_)) || self.position_only(e) {
                // That nothing decides its type follows from what was reported already
                let mut i = 0;
                self.diags.retain(|d| {
                    i += 1;
                    i <= before || d.code != DiagCode::CannotInferType
                });
            }
        }
    }

    /// Checks the operand types of arithmetic and ordering comparisons. Returns the result type (`None` if it cannot be
    /// decided).
    ///
    /// `invalid_operation` if the left side has a type that cannot be used with this operation, `type_mismatch` if the left
    /// and right types differ. `int_only` is for operations like `%` that can only be used on `int`.
    pub(super) fn numeric_operands(
        &mut self,
        op: &str,
        (lt, rt): (Option<Ty>, Option<Ty>),
        r: &Expr,
        p: Pos,
        int_only: bool,
    ) -> Option<Ty> {
        let invalid = |this: &mut Self, t: Ty| {
            this.error(
                p,
                DiagCode::InvalidOperation,
                vec![("op", s(op)), ("type", s(&t.name()))],
            );
        };
        match (lt, rt) {
            (Some(a), _) if !numeric_ok(&a, int_only) => {
                invalid(self, a);
                None
            }
            (Some(a), Some(b)) if a != b => {
                self.type_mismatch(r.pos(), &a.name(), &b.name());
                Some(a)
            }
            (Some(a), _) => Some(a),
            (None, Some(b)) if !numeric_ok(&b, int_only) => {
                invalid(self, b);
                None
            }
            (None, _) => None,
        }
    }

    /// If the type `found` of expression `e` differs from `want`, emits a type mismatch error (if `found` is `None`, a
    /// diagnostic was already emitted, so it does nothing).
    pub(super) fn expect_ty(&mut self, e: &Expr, found: Option<Ty>, want: Ty) {
        if let Some(f) = found
            && f != want
        {
            self.type_mismatch(e.pos(), &want.name(), &f.name());
        }
    }
}

/// Whether `name` is a method that the type has by itself (it wins over a function called with the method syntax).
/// The `list` methods that take no function and make a new value.
pub(super) const LIST_PLAIN_METHODS: &[&str] = &[
    "sorted",
    "reversed",
    "sum",
    "product",
    "min",
    "max",
    "choose",
    "first",
    "last",
    "get",
    "enumerate",
    "zip",
    "unzip",
    "take",
    "skip",
    "chunks",
    "windows",
    "flatten",
    "unique",
    "$dedup",
    "$concat_chars",
    "join",
    "rotate_left",
    "rotate_right",
    "concat",
    "split_at",
    "binary_search",
];

/// The `list` methods that change the list in place (statements; `pop` and `remove` also give a value).
pub(super) const LIST_STATEMENT_METHODS: &[&str] = &[
    "push",
    "insert",
    "remove",
    "clear",
    "shuffle",
    "extend",
    "retain",
    "truncate",
    "swap",
    "pop",
    "sort",
    "sort_unstable",
    "sort_by",
    "sort_by_key",
    "reverse",
    "dedup",
    "swap_remove",
    "drain",
    "split_off",
];

pub(in crate::compile) fn builtin_method(ty: &Ty, name: &str) -> bool {
    if crate::compile::expr::iter::is_iter_method(ty, name)
        || crate::compile::expr::ordering::is_ord_method(ty, name)
    {
        return true;
    }
    if let Some(known) = crate::compile::expr::fiber::handle_method(ty, name) {
        return known;
    }
    match ty {
        Ty::List(_) => {
            matches!(name, "len" | "is_empty" | "contains")
                || crate::compile::expr::ordering::BY_FN_METHODS.contains(&name)
                || LIST_PLAIN_METHODS.contains(&name)
                || LIST_STATEMENT_METHODS.contains(&name)
                || crate::compile::expr::lambda::Hof::from_name(name).is_some()
        }
        Ty::Map(..) => matches!(
            name,
            "len"
                | "is_empty"
                | "contains_key"
                | "has"
                | "get"
                | "keys"
                | "values"
                | "entries"
                | "insert"
                | "remove"
                | "clear"
                | "retain"
        ),
        Ty::Option(_) => {
            name == "unwrap_or_default"
                || crate::compile::expr::option::OptMethod::from_name(name).is_some()
        }
        Ty::Result(..) => {
            name == "unwrap_or_default"
                || crate::compile::expr::result::ResMethod::from_name(name).is_some()
        }
        Ty::Int | Ty::Float | Ty::Fixed | Ty::Char => {
            crate::value::numeric::NumMethod::lookup(ty, name).is_some()
        }
        Ty::Str => {
            matches!(name, "push_str" | "push" | "parse")
                || crate::value::strops::STR_METHODS
                    .iter()
                    .any(|(n, ..)| *n == name)
        }
        Ty::Struct(n, _) if &n[..] == crate::compile::decl::traits::RANGE => {
            matches!(name, "len" | "is_empty" | "contains")
        }
        _ => false,
    }
}

/// An integer literal, optionally with a unary `-` (`5`, `-5`).
fn is_int_literal(e: &Expr) -> bool {
    match e {
        Expr::Int(..) => true,
        Expr::Unary(UnOp::Neg, inner, _) => matches!(&**inner, Expr::Int(..)),
        _ => false,
    }
}

/// Whether the expression is a literal with the suffix `fx` (with a `-` in front, too), which is a `fixed` wherever it is.
pub(in crate::compile) fn is_fx_literal(e: &Expr) -> bool {
    match e {
        Expr::Fixed(..) => true,
        Expr::Unary(UnOp::Neg, inner, _) => matches!(**inner, Expr::Fixed(..)),
        _ => false,
    }
}

/// Whether the expression is a numeric literal (with a `-` in front, too).
/// The number literal `e` as if written at `pos` (a default value read where the call is).
pub(in crate::compile) fn literal_at(e: &Expr, pos: Pos) -> Expr {
    match e {
        Expr::Int(n, _, t) => Expr::Int(*n, pos, t.clone()),
        Expr::Float(f, b, _, t) => Expr::Float(*f, *b, pos, t.clone()),
        Expr::Fixed(b, _, t) => Expr::Fixed(*b, pos, t.clone()),
        Expr::Unary(op, inner, _) => Expr::Unary(*op, Box::new(literal_at(inner, pos)), pos),
        other => other.clone(),
    }
}

pub(in crate::compile) fn is_number_literal(e: &Expr) -> bool {
    match e {
        Expr::Int(..) | Expr::Float(..) => true,
        Expr::Unary(UnOp::Neg, inner, _) => matches!(**inner, Expr::Int(..) | Expr::Float(..)),
        _ => false,
    }
}

/// The written form of the head of a member (for diagnostics).
fn canon_head(base: &Expr) -> String {
    crate::syntax::canon::expr(base)
}

/// Whether a field name is a tuple element number (`0`, or digits not starting with `0`).
pub(super) fn is_tuple_index(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_digit())
        && (name == "0" || !name.starts_with('0'))
}

/// The compiled operands of a binary operation: the type and expression of each side.
struct BinOperands {
    lt: Option<Ty>,
    lhs: ExprId,
    rt: Option<Ty>,
    rhs: ExprId,
}
