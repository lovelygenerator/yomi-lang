//! Compilation: calls of `fn`s with type parameters. The parameters are decided from the arguments; the body is compiled
//! once (values carry their kind at run time, so one body works for every type).

use crate::compile::*;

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
        .map(|n| Ty::Param(format!("{FRESH}{n}").into()))
        .collect();
    let map: Vec<(&str, &Ty)> = names.iter().copied().zip(&tys).collect();
    t.put_params(&map)
}

/// Binds the renamed type parameters in `p` so that it becomes `t`. False if they disagree.
pub(in crate::compile) fn unify(p: &Ty, t: &Ty, s: &mut HashMap<String, Ty>) -> bool {
    match (p, t) {
        (Ty::Param(n), t) if n.starts_with(FRESH) => match s.get(&n[..]) {
            Some(bound) => bound == t,
            None => {
                s.insert(n.to_string(), t.clone());
                true
            }
        },
        (Ty::List(a), Ty::List(b))
        | (Ty::Option(a), Ty::Option(b))
        | (Ty::MutRef(a), Ty::MutRef(b)) => unify(a, b, s),
        (Ty::Map(a, b), Ty::Map(c, d)) | (Ty::Result(a, b), Ty::Result(c, d)) => {
            unify(a, c, s) && unify(b, d, s)
        }
        (Ty::Struct(a, xs), Ty::Struct(b, ys)) | (Ty::Enum(a, xs), Ty::Enum(b, ys)) => {
            a == b && xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| unify(x, y, s))
        }
        (Ty::Fn(ps, r), Ty::Fn(qs, q)) | (Ty::Label(ps, r), Ty::Label(qs, q)) => {
            ps.len() == qs.len()
                && ps.iter().zip(qs.iter()).all(|(a, b)| unify(a, b, s))
                && unify(r, q, s)
        }
        (Ty::Tuple(xs), Ty::Tuple(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(x, y)| unify(x, y, s))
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
        Ty::List(t) | Ty::Option(t) | Ty::MutRef(t) => has_fresh(t),
        Ty::Map(k, v) | Ty::Result(k, v) => has_fresh(k) || has_fresh(v),
        Ty::Struct(_, a) | Ty::Enum(_, a) | Ty::Tuple(a) => a.iter().any(has_fresh),
        Ty::Fn(ps, r) | Ty::Label(ps, r) => ps.iter().any(has_fresh) || has_fresh(r),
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
    let unknown = Ty::Param("_".into());
    let map: Vec<(&str, &Ty)> = names.iter().map(|n| (n.as_str(), &unknown)).collect();
    t.put_params(&map).name()
}

fn collect_fresh(t: &Ty, out: &mut Vec<String>) {
    match t {
        Ty::Param(n) if n.starts_with(FRESH) => out.push(n.to_string()),
        Ty::List(t) | Ty::Option(t) | Ty::MutRef(t) => collect_fresh(t, out),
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

/// Whether the types of the parameters of a lambda come from where it is.
fn has_untyped(l: &crate::syntax::ast::Lambda) -> bool {
    l.params.iter().any(|p| p.ty.is_none())
}

impl Compiler<'_> {
    /// Whether the type of `e`, or a part of it, comes only from the type expected where it is: `None`, an empty `[]`, a
    /// lambda whose parameters have no types, a call or a value that leaves a type parameter undecided (`wait(0.2)`,
    /// `Tree::Leaf`, `id(None)`), and what holds those. Such arguments, elements and branches are compiled after the others,
    /// whose types they can then use.
    pub(in crate::compile) fn position_only(&self, e: &Expr) -> bool {
        match e {
            Expr::None(_) | Expr::DefaultLiteral(..) => true,
            Expr::List(items, _) => items.iter().all(|i| self.position_only(i)),
            Expr::Map(entries, _) => {
                entries.iter().all(|(k, _)| self.position_only(k))
                    || entries.iter().all(|(_, v)| self.position_only(v))
            }
            Expr::Tuple(items, _) => items.iter().any(|i| self.position_only(i)),
            Expr::Some(inner, _) | Expr::Named(_, inner, _) => self.position_only(inner),
            Expr::Lambda(l) => l.ret.is_none() && self.position_only(&l.body) || has_untyped(l),
            Expr::If(i) => {
                let mut values = i.then.value.iter().chain(&i.otherwise.value);
                values.all(|v| self.position_only(v))
            }
            Expr::Match(m) => {
                let mut values = m.arms.iter().filter_map(|a| a.body.value.as_ref());
                values.all(|v| self.position_only(v))
            }
            Expr::StructLit(tr, fields, None, _) => self.leaves_open_literal(tr, fields),
            Expr::Call(name, args, ..) => self
                .variant_leaves_open(e)
                .unwrap_or_else(|| self.call_leaves_open(name, args)),
            Expr::QueryCall(m, member, args, ..) => self
                .variant_leaves_open(e)
                .unwrap_or_else(|| self.call_leaves_open(&format!("{m}::{member}"), args)),
            Expr::Name(..)
            | Expr::Qualified(..)
            | Expr::Field(_, _, _, Sep::Path)
            | Expr::Method(_, _, _, _, Sep::Path) => self.variant_leaves_open(e).unwrap_or(false),
            _ => false,
        }
    }

    /// The order to compile the parts of a value in: as written, but those that take their type from the others
    /// ([`Self::position_only`]) after them.
    pub(in crate::compile) fn typing_order<'e>(
        &self,
        parts: impl Iterator<Item = &'e Expr>,
    ) -> Vec<usize> {
        let last: Vec<bool> = parts.map(|e| self.position_only(e)).collect();
        let mut order: Vec<usize> = (0..last.len()).collect();
        order.sort_by_key(|&i| last[i]);
        order
    }

    /// Whether a type parameter in `params` is in none of `parts` (declared types, with what is written for each) whose type
    /// is decided by what is written.
    fn leaves_open<'t>(
        &self,
        params: &[TypeParam],
        parts: impl Iterator<Item = (&'t Ty, Option<&'t Expr>)>,
    ) -> bool {
        let mut open: Vec<&str> = params.iter().map(|p| p.name.as_ref()).collect();
        for (t, e) in parts {
            if open.is_empty() {
                return false;
            }
            if open.iter().any(|p| t.mentions_param(p)) && !e.is_some_and(|e| self.position_only(e))
            {
                open.retain(|p| !t.mentions_param(p));
            }
        }
        !open.is_empty()
    }

    /// Whether `e` is a variant of an `enum` whose type parameters its arguments leave undecided (`None` if it is not a
    /// variant).
    #[inline(never)]
    fn variant_leaves_open(&self, e: &Expr) -> Option<bool> {
        let vr = self.as_variant_ref(e)?;
        let decl = &self.types[vr.ty as usize];
        if decl.params.is_empty() {
            return Some(false);
        }
        let TypeKind::Enum { variants } = &decl.kind else {
            return Some(false);
        };
        let Some(v) = variants.iter().find(|v| *v.name == *vr.variant) else {
            return Some(false);
        };
        Some(self.leaves_open(
            &decl.params,
            v.args.iter().enumerate().map(|(i, t)| (t, vr.args.get(i))),
        ))
    }

    /// Whether the literal of a `struct` or of a variant with named fields leaves a type parameter undecided.
    #[inline(never)]
    fn leaves_open_literal(&self, tr: &TypeRef, fields: &[FieldInit]) -> bool {
        let ty = match (self.variant_lit_target(tr, None), &tr.module) {
            (Some(ty), _) => Some(ty),
            (None, None) => self.md().type_map.get(&tr.name).copied(),
            (None, Some((m, _))) => self
                .import_or_path(m)
                .and_then(|i| self.modules[i].type_map.get(&tr.name).copied()),
        };
        let Some(decl) = ty.map(|i| &self.types[i as usize]) else {
            return false;
        };
        if decl.params.is_empty() {
            return false;
        }
        let decls: Vec<(&str, &Ty)> = match &decl.kind {
            TypeKind::Struct { fields } => fields.iter().map(|(n, t)| (n.as_ref(), t)).collect(),
            TypeKind::Enum { variants } => {
                let Some(v) = variants.iter().find(|v| *v.name == *tr.name) else {
                    return false;
                };
                let names = v.fields.iter().flatten().map(|n| n.as_ref());
                names.zip(&v.args).collect()
            }
        };
        let parts = decls.into_iter().map(|(n, t)| {
            let written = fields.iter().find(|f| f.name == n);
            (t, written.map(|f| &f.value))
        });
        self.leaves_open(&decl.params, parts)
    }

    /// Whether a call of the `fn` named `written` leaves one of its type parameters undecided.
    #[inline(never)]
    fn call_leaves_open(&self, written: &str, args: &[Expr]) -> bool {
        if matches!(written, "Ok" | "Err") && self.is_builtin_generic(written) {
            return true;
        }
        let flat = match self.lookup_fn(written) {
            Some(f) => f,
            None => match crate::base::ident::split_last(written) {
                None => match self.omitted_fn(written) {
                    Some(m) => match self.lookup_fn(&format!("{m}::{written}")) {
                        Some(f) => f,
                        None => return false,
                    },
                    None => return false,
                },
                Some(_) => return false,
            },
        };
        let sig = &self.fn_sigs[flat as usize];
        if sig.type_params.is_empty() {
            return false;
        }
        let parts = sig.params.iter().enumerate().filter_map(|(i, t)| {
            let named = args.iter().find(
                |a| matches!(a, Expr::Named(n, ..) if sig.names.get(i).is_some_and(|m| m == n)),
            );
            let positional = args.get(i).filter(|a| !matches!(a, Expr::Named(..)));
            Some((t.as_ref()?, named.or(positional)))
        });
        self.leaves_open(&sig.type_params, parts)
    }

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
        (pos, want_value): (Pos, bool),
        seed: Bindings,
    ) -> (Option<Ty>, ExprId) {
        let sig = self.fn_sigs[flat as usize].clone();
        let seed = (seed, Some(flat));
        self.call_with_sig_seeded(sig, written, args, (pos, want_value), seed, &|_, _, ids| {
            ExprKind::CallFn { f: flat, args: ids }
        })
    }

    /// A call through the signature `sig` with type parameters (the arguments are already arranged). `make` builds the
    /// call node from the decided type parameters (by the name renamed with [`fresh`]) and the compiled arguments.
    pub(in crate::compile) fn call_with_sig(
        &mut self,
        sig: Sig,
        written: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
        make: &dyn Fn(&Self, &Bindings, Vec<ExprId>) -> ExprKind,
    ) -> (Option<Ty>, ExprId) {
        let seed = (HashMap::default(), None);
        self.call_with_sig_seeded(sig, written, args, (pos, want_value), seed, make)
    }

    /// [`Self::call_with_sig`] with some type parameters already decided (`seed`, by the name renamed with [`fresh`]), and
    /// the hidden arguments of the `fn` `dicts_of` after the written ones.
    pub(in crate::compile) fn call_with_sig_seeded(
        &mut self,
        mut sig: Sig,
        written: &str,
        args: &[Expr],
        (pos, want_value): (Pos, bool),
        (seed, dicts_of): (Bindings, Option<u32>),
        make: &dyn Fn(&Self, &Bindings, Vec<ExprId>) -> ExprKind,
    ) -> (Option<Ty>, ExprId) {
        let names: Vec<&str> = sig.type_params.iter().map(|p| p.name.as_ref()).collect();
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
        let mut s = seed;
        self.seed_explicit(&sig, (written, pos), dicts_of, &mut s);
        // The type expected where the call is decides the type parameters of the return type first
        // (`let x: float = id(1)`)
        if let (RetTy::Ty(t), Some(h)) = (
            &sig.ret,
            self.call_hints
                .iter()
                .rev()
                .find(|(q, _)| *q == pos)
                .map(|(_, h)| h.clone()),
        ) {
            let mut tried = s.clone();
            if unify(t, &h, &mut tried) {
                // An associated type (`T::Item`) is decided by its `T`, not by where the call is
                tried.retain(|k, _| !k.contains("::") || s.contains_key(k));
                s = tried;
            }
        }
        // The type arguments used only when nothing else decides them (see [`LATE`])
        let late: Vec<(String, Ty)> = s
            .iter()
            .filter_map(|(k, t)| Some((k.strip_prefix(LATE)?.to_string(), t.clone())))
            .collect();
        let mut ids: Vec<Option<ExprId>> = vec![None; args.len()];
        // The arguments are compiled in three rounds: those with a type of their own, then number literals (without
        // `fx`) for a parameter whose type is a type parameter of its own, then those whose type comes only from where
        // they are. A type parameter still undecided before the second round takes its default type, so that
        // `ease(e, 1)` with `T = float` passes a `float` and `or_else(None, 10)` decides `T` by the `10`.
        let own = |p: &Option<Ty>| matches!(p, Some(Ty::Param(n)) if names.iter().any(|m| *n.as_ref() == fresh_name(m)));
        let round: Vec<u8> = args
            .iter()
            .zip(&sig.params)
            .map(|(a, p)| {
                let lambda = matches!(a, Expr::Lambda(l) if l.params.iter().any(|q| q.ty.is_none()))
                    && matches!(p, Some(Ty::Fn(..)))
                    || matches!((a, p), (Expr::Block(_), Some(Ty::Fn(..))));
                if lambda || self.position_only(a) {
                    2
                } else if crate::compile::expr::is_number_literal(a) && own(p) {
                    1
                } else {
                    0
                }
            })
            .collect();
        let mut ok = true;
        let start = self.ref_log.len();
        let mut direct = Vec::new();
        for pass in 0..3u8 {
            if pass == 1 {
                for (tp, d) in sig.type_params.iter().zip(&sig.type_defaults) {
                    if let Some(d) = d {
                        s.entry(fresh_name(&tp.name)).or_insert_with(|| d.clone());
                    }
                }
            }
            for (i, (a, p)) in args.iter().zip(&sig.params).enumerate() {
                if round[i] != pass {
                    continue;
                }
                if !late.is_empty() && self.position_only(a) {
                    fill_late(&late, p.as_ref(), &mut s);
                }
                let (got, id) = match (a, p) {
                    (Expr::Lambda(l), Some(Ty::Fn(ps, r))) if pass == 2 => {
                        let ps: Option<Vec<Ty>> = ps.iter().map(|t| bound(t, &s)).collect();
                        self.lambda_expr(l, ps.as_deref(), bound(r, &s).as_ref())
                    }
                    (Expr::Block(b), Some(Ty::Fn(ps, r))) if pass == 2 => {
                        let ps: Option<Vec<Ty>> = ps.iter().map(|t| bound(t, &s)).collect();
                        self.fn_block(b, ps.as_deref(), bound(r, &s).as_ref())
                    }
                    (Expr::Block(b), Some(Ty::List(t))) => {
                        let elem = bound(t, &s);
                        self.collect_block(b, elem.as_ref(), Some(t))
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
                        if let Err((want, other)) = self.bind_assoc(&sig.type_params, &mut s) {
                            self.type_mismatch(a.pos(), &want.name(), &other.name());
                            ok = false;
                        }
                    }
                    _ => ok = false,
                }
            }
        }
        self.check_ref_conflicts(start, &direct, pos);
        let mut ids: Vec<ExprId> = ids
            .into_iter()
            .map(|i| i.expect("どの引数も読んだ"))
            .collect();
        for (k, t) in late {
            s.entry(k).or_insert(t);
        }
        ok &= self.bind_assoc(&sig.type_params, &mut s).is_ok();
        if let (true, Some(_)) = (ok, dicts_of) {
            self.open_call_params(&sig.type_params, &mut s, pos);
        }
        if let Some(f) = dicts_of {
            let hidden = self.dict_args(f, &s, pos);
            ids.extend(hidden);
        }
        let kind = make(self, &s, ids);
        let id = self.node(kind, pos.line);
        if ok {
            ok = self.inferred_args(&sig.type_params, &s, pos).is_some();
        }
        match sig.ret {
            RetTy::None => {
                if want_value {
                    return self.unit_of_call(pos, written, id);
                }
                (None, id)
            }
            RetTy::Ty(t) if ok => (bound(&t, &s), id),
            RetTy::Never => (Some(self.call_hint(pos).unwrap_or(Ty::Unit)), id),
            _ => (None, id),
        }
    }

    /// The start of deciding the type arguments of a value of the declaration `decl` being made: those given by the
    /// expected type `hint`. The type parameters in the fields of `decl` are renamed with [`fresh`].
    pub(in crate::compile) fn type_args_from_hint(
        decl: &TypeDecl,
        hint: Option<&Ty>,
    ) -> HashMap<String, Ty> {
        let mut s = HashMap::default();
        if let Some(Ty::Struct(n, args) | Ty::Enum(n, args)) = hint
            && **n == *decl.name
            && args.len() == decl.params.len()
        {
            for (p, a) in decl.params.iter().zip(args.iter()) {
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
        self.type_arg_typed(e, want, s).1
    }

    /// [`Self::type_arg_value`], also giving the type of the value.
    pub(in crate::compile) fn type_arg_typed(
        &mut self,
        e: &Expr,
        want: &Ty,
        s: &mut HashMap<String, Ty>,
    ) -> Typed {
        let hint = bound(want, s);
        let (got, id) = match (e, want, &hint) {
            // Its parameters can be decided when what it returns is not
            (Expr::Lambda(l), Ty::Fn(ps, r), None) => {
                let ps: Option<Vec<Ty>> = ps.iter().map(|t| bound(t, s)).collect();
                self.lambda_expr(l, ps.as_deref(), bound(r, s).as_ref())
            }
            _ => self.expr_ir(e, hint.as_ref()),
        };
        if let Some(got) = &got
            && !unify(want, got, s)
        {
            self.type_mismatch(e.pos(), &shown(want, s), &got.name());
        }
        (got, id)
    }

    /// The type of a value of the declaration `decl` once its fields are compiled: every type argument must be decided and
    /// meet the constraints. `None` after a diagnostic.
    pub(in crate::compile) fn made_type(
        &mut self,
        decl: &TypeDecl,
        s: &HashMap<String, Ty>,
        pos: Pos,
    ) -> Option<Ty> {
        let mut s = s.clone();
        if let Err((want, got)) = Self::project_bindings(decl, &mut s) {
            self.type_mismatch(pos, &want.name(), &got.name());
            return None;
        }
        let args = self.inferred_args(&decl.params, &s, pos)?;
        Some(decl.ty_with(args.into()))
    }

    /// Decides the associated types of the parameters of `decl` (`B::Item`, by the name renamed with [`fresh`]) whose
    /// parameters are decided. The types that disagree (the one `B` gives and the one decided by a field) if one was
    /// decided otherwise already.
    pub(in crate::compile) fn project_bindings(
        decl: &TypeDecl,
        s: &mut HashMap<String, Ty>,
    ) -> Result<(), (Ty, Ty)> {
        let n = decl.params.len();
        for p in &decl.projections {
            let o = p.owner as usize;
            let owner_name = match decl.params.get(o) {
                Some(tp) => tp.name.clone(),
                None => decl.projections[o - n].param.name.clone(),
            };
            let Some(owner) = bound(&Ty::Param(fresh_name(&owner_name).into()), s) else {
                continue;
            };
            let Some(ty) = p.resolve(&owner, &owner_name) else {
                continue;
            };
            let key = fresh_name(&p.param.name);
            match s.get(&key) {
                Some(old) if *old != ty => return Err((ty, old.clone())),
                Some(_) => {}
                None => {
                    s.insert(key, ty);
                }
            }
        }
        Ok(())
    }

    /// The types inferred for the type parameters `params` (in `s` under their [`fresh`] names), after checking that each
    /// meets its constraints. Reports the first one not inferred, or every constraint not met.
    fn inferred_args(
        &mut self,
        params: &[TypeParam],
        s: &HashMap<String, Ty>,
        pos: Pos,
    ) -> Option<Vec<Ty>> {
        let mut args = Vec::with_capacity(params.len());
        for p in params {
            let Some(t) = s.get(&format!("{FRESH}{}", p.name)) else {
                self.error(pos, DiagCode::CannotInferType, vec![]);
                return None;
            };
            args.push(t.clone());
        }
        let map: Vec<(String, Ty)> = params
            .iter()
            .zip(&args)
            .map(|(p, t)| (p.name.to_string(), t.clone()))
            .collect();
        let mut ok = true;
        for (p, t) in params.iter().zip(&args) {
            // An associated type (`T::Item`) met its bounds where the `impl` or the constraint gave it
            if !p.name.contains("::") {
                ok &= self.check_bounds(p, t, pos, &map);
            }
        }
        ok.then_some(args)
    }
}

/// Before the name (renamed with [`fresh`]) of a type parameter in a seed: the type it has only when neither the arguments
/// nor the expected type decide it (`Self::empty()` in `impl<T> Stack<T>`).
pub(in crate::compile) const LATE: &str = "$late:";

/// Decides the type parameters in `ty` that nothing has decided yet by `late`.
pub(in crate::compile) fn fill_late(late: &[(String, Ty)], ty: Option<&Ty>, s: &mut Bindings) {
    for (k, t) in late {
        if ty.is_some_and(|ty| ty.mentions_param(k)) {
            s.entry(k.clone()).or_insert_with(|| t.clone());
        }
    }
}

/// The field types of `decl` renamed with [`fresh`].
pub(in crate::compile) fn fresh_kind(decl: &TypeDecl) -> TypeKind {
    // The associated types (`B::Item`) are renamed too: they are decided with their parameters
    let names: Vec<&str> = decl
        .params
        .iter()
        .map(|p| p.name.as_ref())
        .chain(decl.projections.iter().map(|p| p.param.name.as_ref()))
        .collect();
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
                    fields: v.fields.clone(),
                })
                .collect(),
        },
    }
}
