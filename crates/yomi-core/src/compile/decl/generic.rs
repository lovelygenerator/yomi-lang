//! Compilation: calls of `fn`s with type parameters. The parameters are decided from the arguments; the body is compiled
//! once (values carry their kind at run time, so one body works for every type).

use crate::compile::*;

use crate::compile::model::s as s_arg;

/// The prefix of the type parameters of the callee (or of the declaration of a value being made) while they are decided.
/// It is not part of identifiers, so they never clash with the type parameters of the code being compiled.
const FRESH: char = '?';

/// `t` with the type parameters `names` renamed apart (see [`FRESH`]).
/// The decided type parameters (by the name renamed with [`fresh`]).
pub(in crate::compile) type Bindings = HashMap<String, Ty>;

/// The name of the type parameter `name` while it is decided (the key in the bindings).
pub(in crate::compile) fn fresh_name(name: &str) -> String {
    format!("{FRESH}{name}")
}

pub(in crate::compile) fn fresh(t: &Ty, names: &[&str]) -> Ty {
    let tys: Vec<Ty> = names
        .iter()
        .map(|n| Ty::Param(format!("{FRESH}{n}")))
        .collect();
    let map: Vec<(&str, &Ty)> = names.iter().copied().zip(&tys).collect();
    t.put_params(&map)
}

/// Binds the renamed type parameters in `p` so that it becomes `t`. False if they disagree.
pub(in crate::compile) fn unify(p: &Ty, t: &Ty, s: &mut HashMap<String, Ty>) -> bool {
    match (p, t) {
        (Ty::Param(n), t) if n.starts_with(FRESH) => match s.get(n) {
            Some(bound) => bound == t,
            None => {
                s.insert(n.clone(), t.clone());
                true
            }
        },
        (Ty::List(a), Ty::List(b)) | (Ty::Option(a), Ty::Option(b)) => unify(a, b, s),
        (Ty::Map(a, b), Ty::Map(c, d)) | (Ty::Result(a, b), Ty::Result(c, d)) => {
            unify(a, c, s) && unify(b, d, s)
        }
        (Ty::Struct(a, xs), Ty::Struct(b, ys)) | (Ty::Enum(a, xs), Ty::Enum(b, ys)) => {
            a == b && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| unify(x, y, s))
        }
        (Ty::Fn(ps, r), Ty::Fn(qs, q)) => {
            ps.len() == qs.len() && ps.iter().zip(qs).all(|(a, b)| unify(a, b, s)) && unify(r, q, s)
        }
        (Ty::Tuple(xs), Ty::Tuple(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| unify(x, y, s))
        }
        _ => p == t,
    }
}

/// `p` with the bound type parameters put in (the unbound ones are left as they are).
fn put_in(p: &Ty, s: &HashMap<String, Ty>) -> Ty {
    let map: Vec<(&str, &Ty)> = s.iter().map(|(n, t)| (n.as_str(), t)).collect();
    p.put_params(&map)
}

fn has_fresh(t: &Ty) -> bool {
    match t {
        Ty::Param(n) => n.starts_with(FRESH),
        Ty::List(t) | Ty::Option(t) => has_fresh(t),
        Ty::Map(k, v) | Ty::Result(k, v) => has_fresh(k) || has_fresh(v),
        Ty::Struct(_, a) | Ty::Enum(_, a) | Ty::Tuple(a) => a.iter().any(has_fresh),
        Ty::Fn(ps, r) => ps.iter().any(has_fresh) || has_fresh(r),
        _ => false,
    }
}

/// `p` with every renamed type parameter bound (`None` if one is not bound yet).
pub(in crate::compile) fn bound(p: &Ty, s: &HashMap<String, Ty>) -> Option<Ty> {
    let t = put_in(p, s);
    (!has_fresh(&t)).then_some(t)
}

/// The name of `p` for diagnostics, with `_` for the type parameters not decided yet.
pub(in crate::compile) fn shown(p: &Ty, s: &HashMap<String, Ty>) -> String {
    let t = put_in(p, s);
    let mut names = Vec::new();
    collect_fresh(&t, &mut names);
    let unknown = Ty::Param("_".to_string());
    let map: Vec<(&str, &Ty)> = names.iter().map(|n| (n.as_str(), &unknown)).collect();
    t.put_params(&map).name()
}

fn collect_fresh(t: &Ty, out: &mut Vec<String>) {
    match t {
        Ty::Param(n) if n.starts_with(FRESH) => out.push(n.clone()),
        Ty::List(t) | Ty::Option(t) => collect_fresh(t, out),
        Ty::Map(k, v) | Ty::Result(k, v) => {
            collect_fresh(k, out);
            collect_fresh(v, out);
        }
        Ty::Struct(_, a) | Ty::Enum(_, a) | Ty::Tuple(a) => {
            a.iter().for_each(|t| collect_fresh(t, out))
        }
        Ty::Fn(ps, r) => {
            ps.iter().for_each(|t| collect_fresh(t, out));
            collect_fresh(r, out);
        }
        _ => {}
    }
}

impl Compiler<'_> {
    /// Whether the `fn` has type parameters.
    pub(in crate::compile) fn is_generic(&self, flat: u32) -> bool {
        !self.fn_sigs[flat as usize].type_params.is_empty()
    }

    /// A call of a `fn` with type parameters (the arguments are already arranged). Lambda arguments without parameter types
    /// are compiled after the others, so that they can use the types those decided.
    pub(in crate::compile) fn generic_call(
        &mut self,
        flat: u32,
        written: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
    ) -> (Option<Ty>, ExprId) {
        let sig = self.fn_sigs[flat as usize].clone();
        self.call_with_sig(sig, written, args, pos, want_value, &|_, _, ids| {
            ExprKind::CallFn { f: flat, args: ids }
        })
    }

    /// A call through the signature `sig` with type parameters (the arguments are already arranged). `make` builds the
    /// call node from the decided type parameters (by the name renamed with [`fresh`]) and the compiled arguments.
    pub(in crate::compile) fn call_with_sig(
        &mut self,
        mut sig: Sig,
        written: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
        make: &dyn Fn(&Self, &Bindings, Vec<ExprId>) -> ExprKind,
    ) -> (Option<Ty>, ExprId) {
        let names: Vec<&str> = sig.type_params.iter().map(|p| p.name.as_str()).collect();
        for p in sig.params.iter_mut().flatten() {
            *p = fresh(p, &names);
        }
        if let RetTy::Ty(t) = &mut sig.ret {
            *t = fresh(t, &names);
        }
        if sig.params.len() != args.len() {
            self.discard_exprs(args);
            self.arg_count_error(written, sig.params.len(), args.len(), pos);
            return self.failed();
        }
        let mut s = HashMap::new();
        let mut ids: Vec<Option<ExprId>> = vec![None; args.len()];
        let later = |a: &Expr, p: &Option<Ty>| {
            matches!(a, Expr::Lambda(l) if l.params.iter().any(|q| q.ty.is_none()))
                && matches!(p, Some(Ty::Fn(..)))
                || matches!((a, p), (Expr::Block(_), Some(Ty::Fn(..))))
        };
        let mut ok = true;
        let start = self.ref_log.len();
        let mut direct = Vec::new();
        for pass in [false, true] {
            for (i, (a, p)) in args.iter().zip(&sig.params).enumerate() {
                if later(a, p) != pass {
                    continue;
                }
                let (got, id) = match (a, p) {
                    (Expr::Lambda(l), Some(Ty::Fn(ps, r))) if pass => {
                        let ps: Option<Vec<Ty>> = ps.iter().map(|t| bound(t, &s)).collect();
                        self.lambda_expr(l, ps.as_deref(), bound(r, &s).as_ref())
                    }
                    (Expr::Block(b), Some(Ty::Fn(ps, r))) if pass => {
                        let ps: Option<Vec<Ty>> = ps.iter().map(|t| bound(t, &s)).collect();
                        self.fn_block(b, ps.as_deref(), bound(r, &s).as_ref())
                    }
                    (Expr::Block(b), Some(Ty::List(t))) => {
                        let elem = bound(t, &s);
                        self.collect_block(b, elem.as_ref())
                    }
                    _ => {
                        let hint = p.as_ref().and_then(|p| bound(p, &s));
                        let name = sig.names.get(i).map(String::as_str);
                        self.arg_ir(
                            (written, i, name),
                            a,
                            hint.as_ref(),
                            sig.is_mut(i),
                            &mut direct,
                        )
                    }
                };
                let id = if sig.is_mut(i) {
                    id
                } else {
                    self.hoist_arg(args, i, got.as_ref(), id)
                };
                ids[i] = Some(id);
                match (p, got) {
                    (Some(p), Some(got)) => {
                        if !unify(p, &got, &mut s) {
                            self.type_mismatch(a.pos(), &shown(p, &s), &got.name());
                            ok = false;
                        }
                    }
                    _ => ok = false,
                }
            }
        }
        self.check_ref_conflicts(start, &direct, pos);
        let ids = ids
            .into_iter()
            .map(|i| i.expect("どの引数も読んだ"))
            .collect();
        let kind = make(self, &s, ids);
        let id = self.node(kind, pos.line);
        if ok {
            for tp in &sig.type_params {
                match s.get(&format!("{FRESH}{}", tp.name)).cloned() {
                    Some(t) => ok &= self.check_bounds(tp, &t, pos),
                    None => {
                        self.error(pos, DiagCode::CannotInferType, vec![]);
                        ok = false;
                        break;
                    }
                }
            }
        }
        match sig.ret {
            RetTy::None => {
                if want_value {
                    self.name_error(pos, DiagCode::CallWithoutValue, written);
                }
                (None, id)
            }
            RetTy::Ty(t) if ok => (bound(&t, &s), id),
            _ => (None, id),
        }
    }

    /// The start of deciding the type arguments of a value of the declaration `decl` being made: those given by the
    /// expected type `hint`. The type parameters in the fields of `decl` are renamed with [`fresh`].
    pub(in crate::compile) fn type_args_from_hint(
        decl: &TypeDecl,
        hint: Option<&Ty>,
    ) -> HashMap<String, Ty> {
        let mut s = HashMap::new();
        if let Some(Ty::Struct(n, args) | Ty::Enum(n, args)) = hint
            && *n == decl.name
            && args.len() == decl.params.len()
        {
            for (p, a) in decl.params.iter().zip(args) {
                s.insert(format!("{FRESH}{}", p.name), a.clone());
            }
        }
        s
    }

    /// Compiles a value given to a field (or variant argument) of type `want` (renamed with [`fresh`]), deciding the type
    /// arguments in `s` from its type.
    pub(in crate::compile) fn type_arg_value(
        &mut self,
        e: &Expr,
        want: &Ty,
        s: &mut HashMap<String, Ty>,
    ) -> ExprId {
        let hint = bound(want, s);
        let (got, id) = self.expr_ir(e, hint.as_ref());
        if let Some(got) = got
            && !unify(want, &got, s)
        {
            self.type_mismatch(e.pos(), &shown(want, s), &got.name());
        }
        id
    }

    /// The type of a value of the declaration `decl` once its fields are compiled: every type argument must be decided and
    /// meet the constraints. `None` after a diagnostic.
    pub(in crate::compile) fn made_type(
        &mut self,
        decl: &TypeDecl,
        s: &HashMap<String, Ty>,
        pos: Pos,
    ) -> Option<Ty> {
        let mut args = Vec::new();
        for p in &decl.params {
            let Some(t) = s.get(&format!("{FRESH}{}", p.name)).cloned() else {
                self.error(pos, DiagCode::CannotInferType, vec![]);
                return None;
            };
            if t.contains_fn() {
                self.error(
                    pos,
                    DiagCode::FnNotSaveable,
                    vec![("type", s_arg(&t.name())), ("what", s_arg("field"))],
                );
                return None;
            }
            if !self.check_bounds(p, &t, pos) {
                return None;
            }
            args.push(t);
        }
        Some(match decl.kind {
            TypeKind::Struct { .. } => Ty::Struct(decl.name.clone(), args),
            TypeKind::Enum { .. } => Ty::Enum(decl.name.clone(), args),
        })
    }
}

/// The field types of `decl` renamed with [`fresh`].
pub(in crate::compile) fn fresh_kind(decl: &TypeDecl) -> TypeKind {
    let names: Vec<&str> = decl.params.iter().map(|p| p.name.as_str()).collect();
    match &decl.kind {
        TypeKind::Struct { fields } => TypeKind::Struct {
            fields: fields
                .iter()
                .map(|(n, t)| (n.clone(), fresh(t, &names)))
                .collect(),
        },
        TypeKind::Enum { variants } => TypeKind::Enum {
            variants: variants
                .iter()
                .map(|v| VariantDecl {
                    name: v.name.clone(),
                    args: v.args.iter().map(|t| fresh(t, &names)).collect(),
                })
                .collect(),
        },
    }
}
