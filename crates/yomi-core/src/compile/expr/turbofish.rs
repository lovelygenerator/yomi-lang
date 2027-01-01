//! Type arguments written with `::<…>` (`spec/language/04-types/04-generics.md`).

use super::*;
use crate::compile::decl::assoc_types::written_params;
use crate::compile::decl::generic::{Bindings, fresh_name};
use crate::syntax::ast::{Turbofish, TyName, TypeArgs};
use crate::value::{RECEIVER_TYPE, SENDER_TYPE};

/// The type arguments written for the call or path at `pos`, while it is compiled.
pub(in crate::compile) struct Explicit {
    pos: Pos,
    /// Those of a script's type: its full name, and the types (`None` for `_`).
    ty: Option<(String, Vec<Option<Ty>>)>,
    ty_used: bool,
    fn_args: Option<Vec<Option<Ty>>>,
    fn_used: bool,
    /// Where the `fn`'s own type parameters start, when the call's form tells it (`0` for `name::<…>(…)`).
    skip: Option<usize>,
}

/// The built-in methods whose type argument is the type of the result (`parse`'s is the `T` of `Result<T, ()>`).
const RESULT_TYPED_METHODS: &[&str] = &["parse", "collect", "sum", "product"];

impl Compiler<'_> {
    #[inline(never)]
    pub(in crate::compile) fn turbofish_expr(&mut self, t: &Turbofish, hint: Option<&Ty>) -> Typed {
        if let (Expr::Name(name, pos), Some(a)) = (&t.expr, &t.fn_args) {
            return self.generic_fn_value(name, a, *pos);
        }
        let begun = self.explicit_begin(t, hint);
        let (got, id) = self.expr_ir(&t.expr, begun.hint.as_ref());
        self.explicit_end(t, begun, got.as_ref());
        (got, id)
    }

    /// A line that is only a call with type arguments (`consume::<int>(x)`, `xs.push_all::<int>(ys)`): the call as a
    /// statement. `false` (nothing done) if `t` is not a call.
    #[inline(never)]
    pub(in crate::compile) fn turbofish_stmt(
        &mut self,
        t: &Turbofish,
        out: &mut Vec<StmtId>,
    ) -> bool {
        let call = match &t.expr {
            Expr::Call(name, args, pos, spans) => Some((name.clone(), args, *pos, spans)),
            Expr::QueryCall(m, name, args, pos, spans) => {
                Some((format!("{m}::{name}"), args, *pos, spans))
            }
            Expr::Method(..) => None,
            _ => return false,
        };
        let begun = self.explicit_begin(t, None);
        match call {
            Some((name, args, pos, spans)) => {
                let call = crate::syntax::ast::CommandCall {
                    name,
                    args: args.clone(),
                    id: None,
                    question: false,
                    pos,
                    spans: spans.clone(),
                };
                self.command(&call, out);
            }
            None => self.method_call_stmt(&t.expr, t.expr.pos(), out),
        }
        self.explicit_end(t, begun, None);
        true
    }

    /// Reads the type arguments of `t` and keeps them for the call or path while it is compiled.
    fn explicit_begin(&mut self, t: &Turbofish, hint: Option<&Ty>) -> Begun {
        let mut begun = Begun {
            errors: self.error_count(),
            hint: hint.cloned(),
            want: None,
            by_result: None,
        };
        let pos = t.expr.pos();
        let mut record = Explicit {
            pos,
            ty: None,
            ty_used: false,
            fn_args: None,
            fn_used: false,
            skip: None,
        };
        if let Some((word, a)) = &t.ty_args {
            let head = path_head(&t.expr, *word);
            match self.explicit_type(&head, a) {
                ExplicitType::Full(full) => {
                    if let Ty::Struct(n, args) | Ty::Enum(n, args) = &full {
                        record.ty = Some((n.to_string(), args.iter().cloned().map(Some).collect()));
                    }
                    begun.hint = Some(full.clone());
                    begun.want = Some(full);
                }
                ExplicitType::Partial(name, args) => record.ty = Some((name, args)),
                ExplicitType::None => {}
            }
        }
        if let Some(a) = &t.fn_args {
            let args = self.explicit_types(a);
            match &t.expr {
                Expr::Call(name, ..)
                    if self.is_builtin_generic(name) && builtin_type_params(name) > 0 =>
                {
                    let expected = builtin_type_params(name);
                    if args.len() != expected {
                        self.arg_count_error(name, expected, args.len(), pos);
                    } else if let Some(r) = builtin_result(name, &args) {
                        begun.hint = Some(r.clone());
                        begun.want = Some(r);
                    }
                }
                Expr::Method(_, name, _, _, Sep::Dot)
                    if RESULT_TYPED_METHODS.contains(&name.as_str()) =>
                {
                    if args.len() != 1 {
                        self.arg_count_error(name, 1, args.len(), pos);
                    } else if let [Some(t)] = args.as_slice() {
                        let r = if name == "parse" {
                            Ty::result(t.clone(), Ty::Unit)
                        } else {
                            t.clone()
                        };
                        begun.hint = Some(r.clone());
                        begun.by_result = Some(r);
                    }
                    record.fn_args = Some(args);
                }
                Expr::Call(..) => {
                    record.skip = Some(0);
                    record.fn_args = Some(args);
                }
                _ => record.fn_args = Some(args),
            }
        }
        self.explicit.push(record);
        begun
    }

    /// After the call or path of `t` is compiled (its type `got`): type arguments that no type parameter took, and a value
    /// of another type than written.
    fn explicit_end(&mut self, t: &Turbofish, mut begun: Begun, got: Option<&Ty>) {
        let record = self.explicit.pop().expect("積んだ");
        let pos = t.expr.pos();
        if let Some(args) = &record.fn_args
            && !record.fn_used
        {
            match begun.by_result {
                Some(r) => begun.want = Some(r),
                None if self.error_count() == begun.errors => {
                    let name = callee_name(&t.expr);
                    if !RESULT_TYPED_METHODS.contains(&name.as_str()) {
                        self.arg_count_error(&name, 0, args.len(), pos);
                    }
                }
                None => {}
            }
        }
        if let (Some(want), Some(got)) = (&begun.want, got)
            && same_head(want, got)
            && want != got
        {
            self.type_mismatch(pos, &want.name(), &got.name());
        }
    }

    /// The value of a constant expression with type arguments (`Ok::<int, str>(1)`, `Pair::<int, str> { … }`).
    #[inline(never)]
    pub(in crate::compile) fn const_turbofish(
        &mut self,
        t: &Turbofish,
        hint: Option<&Ty>,
    ) -> Option<Value> {
        let want = match (&t.ty_args, &t.fn_args, &t.expr) {
            (Some((word, a)), None, _) => match self.explicit_type(&path_head(&t.expr, *word), a) {
                ExplicitType::Full(full) => Some(full),
                _ => None,
            },
            (None, Some(a), Expr::Call(name, ..)) if matches!(name.as_str(), "Ok" | "Err") => {
                let args = self.explicit_types(a);
                if args.len() != 2 {
                    self.arg_count_error(name, 2, args.len(), t.expr.pos());
                }
                builtin_result(name, &args)
            }
            _ => None,
        };
        let v = self.const_rec(&t.expr, want.as_ref().or(hint))?;
        if let Some(want) = &want
            && !v.matches_in(want, &self.types)
        {
            self.type_mismatch(t.expr.pos(), &want.name(), &v.ty().name());
            return None;
        }
        Some(v)
    }

    /// The types written in `::<…>`; `None` for `_` and for a type that is not valid (reported).
    fn explicit_types(&mut self, a: &TypeArgs) -> Vec<Option<Ty>> {
        a.args
            .iter()
            .map(|t| t.as_ref().and_then(|t| self.ty_from_name(t)))
            .collect()
    }

    /// The type named by `head` (as written) with the type arguments `a`.
    fn explicit_type(&mut self, head: &str, a: &TypeArgs) -> ExplicitType {
        if a.args.iter().all(Option::is_some) {
            let written = TyName {
                name: head.to_string(),
                args: a.args.iter().flatten().cloned().collect(),
                pos: a.pos,
            };
            return match self.ty_from_name(&written) {
                Some(t) => ExplicitType::Full(t),
                None => ExplicitType::None,
            };
        }
        let at = a.pos;
        let expr = match head.rsplit_once("::") {
            Some((m, n)) => Expr::Qualified(m.to_string(), n.to_string(), at),
            None => Expr::Name(head.to_string(), at),
        };
        let expected = match self.type_index_of(&expr) {
            Some(idx) => self.types[idx as usize].params.len(),
            None => match head {
                "list" | "Vec" | "Option" => 1,
                "map" | "HashMap" | "Result" => 2,
                _ => 0,
            },
        };
        if a.args.len() != expected {
            self.arg_count_error(head, expected, a.args.len(), at);
            return ExplicitType::None;
        }
        let args = self.explicit_types(a);
        match self.type_index_of(&expr) {
            Some(idx) => ExplicitType::Partial(self.types[idx as usize].name.to_string(), args),
            None => ExplicitType::None,
        }
    }

    /// The type whose type arguments are all written in the path at `pos` (`Slot::<int>::MAX`).
    pub(in crate::compile) fn explicit_ty(&self, pos: Pos) -> Option<Ty> {
        let e = self.explicit.iter().rev().find(|e| e.pos == pos)?;
        let (name, args) = e.ty.as_ref()?;
        let args: Vec<Ty> = args.iter().cloned().collect::<Option<_>>()?;
        Some(find_type(&self.types, name)?.ty_with(args.into()))
    }

    /// Puts the type arguments written for the type of the literal `decl` (with `_`) into `s`.
    pub(in crate::compile) fn explicit_literal_args(&mut self, decl: &TypeDecl, s: &mut Bindings) {
        let Some(e) = self
            .explicit
            .iter_mut()
            .rev()
            .find(|e| !e.ty_used && e.ty.as_ref().is_some_and(|(n, _)| **n == *decl.name))
        else {
            return;
        };
        e.ty_used = true;
        let (_, args) = e.ty.as_ref().expect("型を確かめた");
        for (p, a) in decl.params.iter().zip(args) {
            if let Some(a) = a {
                s.insert(fresh_name(&p.name), a.clone());
            }
        }
    }

    /// Puts the type arguments written for the call at `pos` (of the `fn` `flat`, when known) into `s`.
    pub(in crate::compile) fn seed_explicit(
        &mut self,
        sig: &Sig,
        (written, pos): (&str, Pos),
        flat: Option<u32>,
        s: &mut Bindings,
    ) {
        // A record already taken belongs to the call written there, not to the hidden calls compiled for it at the same
        // position (the function of `T::size()` made for `slots::<Bag<Potion>>()`)
        let Some(i) = self
            .explicit
            .iter()
            .rposition(|e| e.pos == pos && !e.fn_used && !e.ty_used)
        else {
            return;
        };
        let params = written_params(&sig.type_params);
        // The type's arguments are the first type parameters of its inherent `fn`s
        if let (Some((ty, args)), Some(f)) = (&self.explicit[i].ty, flat)
            && self.inherent_self.get(&f).is_some_and(|n| *n == *ty)
            && args.len() <= params.len()
        {
            for (p, a) in params.iter().zip(args) {
                if let Some(a) = a {
                    s.insert(fresh_name(&p.name), a.clone());
                }
            }
            self.explicit[i].ty_used = true;
        }
        let Some(args) = self.explicit[i].fn_args.clone() else {
            return;
        };
        self.explicit[i].fn_used = true;
        let skip = self.explicit[i]
            .skip
            .or_else(|| flat.map(|f| self.own_params_start(f)))
            .unwrap_or(params.len().saturating_sub(args.len()))
            .min(params.len());
        let own = params.len() - skip;
        if args.len() != own {
            // Reported, then decided as if not written
            self.arg_count_error(written, own, args.len(), pos);
            return;
        }
        for (p, a) in params[skip..].iter().zip(&args) {
            if let Some(a) = a {
                s.insert(fresh_name(&p.name), a.clone());
            }
        }
    }

    /// Where the own type parameters of the `fn` `flat` start: after those of its `impl`, or of its trait and `Self`.
    fn own_params_start(&self, flat: u32) -> usize {
        // A call through a trait's method (its slot after `TRAIT_DICTS`)
        if let Some(slot) = flat.checked_sub(crate::compile::expr::assoc::TRAIT_DICTS) {
            for (t, tr) in self.traits.iter().enumerate() {
                if let Some(mi) = tr.methods.iter().position(|m| m.slot == slot) {
                    return self.method_own_params(t, mi);
                }
            }
        }
        if let Some(ty) = self.inherent_self.get(&flat) {
            return self
                .types
                .iter()
                .find(|d| *d.name == **ty)
                .map_or(0, |d| d.params.len());
        }
        if let Some(ii) = self
            .impls
            .iter()
            .find(|ii| ii.methods.values().any(|&m| m == flat))
        {
            return ii.type_params.len();
        }
        for (t, tr) in self.traits.iter().enumerate() {
            if let Some(mi) = tr.methods.iter().position(|m| m.default == Some(flat)) {
                return self.method_own_params(t, mi);
            }
        }
        0
    }
}

struct Begun {
    errors: usize,
    /// The type expected of the call or path: the type written, or the one expected where it is.
    hint: Option<Ty>,
    /// The type the value must have, from the type arguments written.
    want: Option<Ty>,
    /// For a built-in method whose type argument is its value's type (`parse`): that type, unless the method is a
    /// script's.
    by_result: Option<Ty>,
}

enum ExplicitType {
    /// Every type argument written.
    Full(Ty),
    /// A script's type (its full name) with some `_`.
    Partial(String, Vec<Option<Ty>>),
    /// Not a type, or reported.
    None,
}

/// The number of type parameters of the generic built-in function `name` (`0` for the others).
fn builtin_type_params(name: &str) -> usize {
    match name {
        "channel" | "broadcast" | "todo" | "collect" => 1,
        "Ok" | "Err" => 2,
        _ => 0,
    }
}

/// The type of the value of the generic built-in function `name` with the type arguments `args`.
fn builtin_result(name: &str, args: &[Option<Ty>]) -> Option<Ty> {
    match (name, args) {
        ("channel" | "broadcast", [Some(t)]) => Some(Ty::Tuple(
            vec![
                Ty::Struct(SENDER_TYPE.into(), vec![t.clone()].into()),
                Ty::Struct(RECEIVER_TYPE.into(), vec![t.clone()].into()),
            ]
            .into(),
        )),
        ("todo", [Some(t)]) => Some(t.clone()),
        ("collect", [Some(t)]) => Some(Ty::list(t.clone())),
        ("Ok" | "Err", [Some(t), Some(e)]) => Some(Ty::result(t.clone(), e.clone())),
        _ => None,
    }
}

/// The name of the `fn`, command or method called, as written.
fn callee_name(e: &Expr) -> String {
    match e {
        Expr::Call(n, ..) | Expr::Method(_, n, ..) => n.clone(),
        Expr::QueryCall(m, n, ..) => format!("{m}::{n}"),
        _ => crate::syntax::canon::expr(e),
    }
}

/// The words of the path of `e` up to the word `word` (`Vec` of `Vec::new()`, `m::Pair` of `m::Pair { … }`).
fn path_head(e: &Expr, word: usize) -> String {
    let text = match e {
        Expr::StructLit(tr, ..) => tr.written(),
        _ => crate::syntax::canon::expr(e),
    };
    text.split("::")
        .take(word + 1)
        .map(|w| {
            w.split(|c: char| !(c == '_' || c == '#' || c.is_alphanumeric()))
                .next()
                .unwrap_or(w)
        })
        .collect::<Vec<_>>()
        .join("::")
}

/// Whether the two types are made the same way (the same kind, and the same type for a script's type).
fn same_head(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        (Ty::Struct(x, _), Ty::Struct(y, _)) | (Ty::Enum(x, _), Ty::Enum(y, _)) => x == y,
        _ => core::mem::discriminant(a) == core::mem::discriminant(b),
    }
}

impl Compiler<'_> {
    /// `name::<A, B>` without a call: the `fn` `name` with its type arguments, as a function value (a lambda that calls
    /// it). Every type argument must be written.
    #[inline(never)]
    fn generic_fn_value(&mut self, name: &str, a: &TypeArgs, pos: Pos) -> Typed {
        let Some(&flat) = self.md().fn_map.get(name) else {
            return self.expr_ir(&Expr::Name(name.to_string(), pos), None);
        };
        let sig = self.fn_sigs[flat as usize].clone();
        if sig.type_params.len() != a.args.len() {
            self.arg_count_error(name, sig.type_params.len(), a.args.len(), a.pos);
            return self.failed();
        }
        let mut tys = Vec::with_capacity(a.args.len());
        for arg in &a.args {
            let Some(t) = arg else {
                return unexpected_type_arg(self, a.pos);
            };
            let Some(ty) = self.ty_from_name(t) else {
                return self.failed();
            };
            tys.push(ty);
        }
        let map: Vec<(&str, &Ty)> = sig
            .type_params
            .iter()
            .map(|p| p.name.as_ref())
            .zip(&tys)
            .collect();
        let Some(ps) = sig
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let t = p.as_ref()?.put_params(&map);
                Some(if sig.is_mut(i) {
                    Ty::MutRef(Shared::new(t))
                } else {
                    t
                })
            })
            .collect::<Option<Vec<Ty>>>()
        else {
            return self.failed();
        };
        let ret = match &sig.ret {
            RetTy::Ty(t) => t.put_params(&map),
            RetTy::None | RetTy::Never => Ty::Unit,
            RetTy::Bad => return self.failed(),
        };
        let params: Vec<crate::syntax::ast::LambdaParam> = (0..ps.len())
            .map(|i| crate::syntax::ast::LambdaParam {
                name: format!("$a{i}"),
                pos,
                mutable: None,
                ty: None,
                pat: None,
            })
            .collect();
        let args = (0..ps.len())
            .map(|i| {
                let a = Expr::Name(format!("$a{i}"), pos);
                if sig.is_mut(i) {
                    Expr::MutRef(Box::new(a), pos)
                } else {
                    a
                }
            })
            .collect();
        let call = Expr::Call(name.to_string(), args, pos, Box::default());
        let body = Expr::Turbofish(Box::new(Turbofish {
            expr: call,
            ty_args: None,
            fn_args: Some(a.clone()),
        }));
        let lam = crate::syntax::ast::Lambda {
            params,
            ret: None,
            body,
            pos,
        };
        self.lambda_expr(&lam, Some(&ps), Some(&ret))
    }
}

/// `_` in the type arguments of a function value: every type argument must be written.
#[cold]
fn unexpected_type_arg(c: &mut Compiler<'_>, pos: Pos) -> Typed {
    c.error(pos, DiagCode::UnexpectedToken, vec![("found", s("_"))]);
    c.failed()
}
