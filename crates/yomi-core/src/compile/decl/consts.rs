//! `const` declarations: registering their names, and computing their values at compile time.

use crate::compile::*;
use crate::syntax::ast::ConstDecl;
use crate::vm::VmErrorKind;

/// A `const` of a module: its declaration, and its value once computed.
#[derive(Clone)]
pub(in crate::compile) struct ConstEntry {
    pub(in crate::compile) decl: ConstDecl,
    pub(in crate::compile) state: ConstState,
    /// For the default of a field of a generic struct, the struct's type parameters (the value must fit any of them).
    pub(in crate::compile) type_params: Vec<crate::syntax::ast::TypeParamAst>,
    /// The module that declares it (an entry brought in with `use` is a copy).
    pub(in crate::compile) owner: usize,
    /// Whether the value was computed from one that is not known (`Compiler::const_unknown`).
    pub(in crate::compile) unknown: bool,
    /// What `Self` is in the value (of an associated constant of a trait).
    pub(in crate::compile) me: Option<Box<Ty>>,
}

/// An associated constant of a trait for a type: the trait, the module that writes the value, the declaration, the type, and
/// the type parameters of the `impl`.
#[derive(Clone)]
pub(in crate::compile) struct TraitConst {
    trait_idx: usize,
    module: usize,
    decl: ConstDecl,
    me: Ty,
    type_params: Vec<crate::syntax::ast::TypeParamAst>,
}

#[derive(Clone)]
pub(in crate::compile) enum ConstState {
    Pending,
    /// Being computed (meeting it again is a cycle).
    Evaluating,
    /// `None` when computing failed (a diagnostic was emitted; uses do not report again).
    Done(Option<(Value, Ty)>),
}

impl Compiler<'_> {
    /// Registers the `const` names of the current module (before other declarations, so that every module can refer to them).
    pub(in crate::compile) fn declare_consts(&mut self, ast: &Module) {
        for d in &ast.consts {
            if self.declared_here(&d.name) {
                self.name_error(d.pos, DiagCode::DuplicateName, &d.name);
                continue;
            }
            self.warn_if_builtin(&d.name, d.pos);
            let owner = self.cur_mod;
            self.md_mut().consts.insert(
                d.name.clone(),
                ConstEntry {
                    decl: d.clone(),
                    state: ConstState::Pending,
                    type_params: Vec::new(),
                    owner,
                    unknown: false,
                    me: None,
                },
            );
            self.note_attrs(
                crate::syntax::ast::AttrTarget::Item(d.name.clone()),
                crate::compile::attrs::DepKey::Const(owner, d.name.clone()),
            );
        }
        // A constant of `std::f64::consts` passed on with `pub use` is a constant of the module (`facade::PI`)
        for (local, vis, at) in self.md().std_reexports.clone() {
            if self.md().consts.contains_key(&local) {
                self.name_error(at, DiagCode::DuplicateName, &local);
                continue;
            }
            let decl = ConstDecl {
                name: local.clone(),
                ty: Some(crate::syntax::ast::TyName {
                    name: "float".to_string(),
                    args: Vec::new(),
                    pos: at,
                }),
                value: Expr::Name(local.clone(), at),
                pos: at,
            };
            let owner = self.cur_mod;
            let md = self.md_mut();
            md.consts.insert(
                local.clone(),
                ConstEntry {
                    decl,
                    state: ConstState::Pending,
                    type_params: Vec::new(),
                    owner,
                    unknown: false,
                    me: None,
                },
            );
            match vis {
                None => drop(md.private.entry(local).or_insert(at)),
                Some(None) => {}
                Some(Some(area)) => {
                    md.private.entry(local.clone()).or_insert(at);
                    md.scopes.insert(local, area);
                }
            }
        }
        // Field defaults are hidden `const`s of the declaring module (names no script can write)
        for t in &ast.types {
            match &t.kind {
                TypeDeclKind::Struct(fields) => {
                    for (field, value) in &t.field_defaults {
                        if let Some((_, _, ty)) = fields.iter().find(|(n, _, _)| n == field) {
                            self.hidden_default(&t.name, field, ty, value, &t.type_params);
                        }
                    }
                }
                TypeDeclKind::Enum(variants) => {
                    for v in variants {
                        let Some(names) = &v.fields else {
                            continue;
                        };
                        let owner = variant_owner(&t.name, &v.name);
                        for (field, value) in &v.defaults {
                            if let Some(i) = names.iter().position(|(n, _)| n == field) {
                                self.hidden_default(
                                    &owner,
                                    field,
                                    &v.args[i],
                                    value,
                                    &t.type_params,
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    fn hidden_default(
        &mut self,
        owner: &str,
        field: &str,
        ty: &crate::syntax::ast::TyName,
        value: &Expr,
        type_params: &[crate::syntax::ast::TypeParamAst],
    ) {
        let module = self.cur_mod;
        self.md_mut().consts.insert(
            field_default_name(owner, field),
            ConstEntry {
                decl: ConstDecl {
                    name: field_default_name(owner, field),
                    ty: Some(ty.clone()),
                    value: value.clone(),
                    pos: value.pos(),
                },
                state: ConstState::Pending,
                type_params: type_params.to_vec(),
                owner: module,
                unknown: false,
                me: None,
            },
        );
    }

    /// The default value of `field` of the variant `variant` of the enum `ty` (its full name), as [`Self::field_default`].
    pub(in crate::compile) fn variant_field_default(
        &mut self,
        ty: &str,
        variant: &str,
        field: &str,
    ) -> Option<Option<Value>> {
        let midx = *self.type_modules.get(ty)?;
        let name = last_segment(ty);
        self.const_get(
            midx,
            &field_default_name(&variant_owner(name, variant), field),
        )
        .map(|r| r.map(|(v, _)| v))
    }

    /// The default value of `field` of the struct `ty` (its full name), if the declaration gives one. `Some(None)` when
    /// computing it failed (already reported). For a type of the registry, the default it was registered with
    /// (`#[yomi(default)]`).
    pub(in crate::compile) fn field_default(
        &mut self,
        ty: &str,
        field: &str,
    ) -> Option<Option<Value>> {
        if let Some(d) = self.types[..self.registry_types]
            .iter()
            .find(|d| &*d.name == ty)
        {
            return d.field_default(field).cloned().map(Some);
        }
        let midx = *self.type_modules.get(ty)?;
        let name = last_segment(ty);
        self.const_get(midx, &field_default_name(name, field))
            .map(|r| r.map(|(v, _)| v))
    }

    /// Puts the default values of the fields of the scripts' `struct`s and `enum`s into their declarations, where loading
    /// reads them to fill fields that a save does not have.
    pub(in crate::compile) fn keep_field_defaults(&mut self) {
        self.keep_field_defaults_of(self.registry_types..self.types.len());
    }

    /// [`Self::keep_field_defaults`] for the declarations `range`.
    pub(in crate::compile) fn keep_field_defaults_of(&mut self, range: core::ops::Range<usize>) {
        use crate::value::evolution::Member;
        for i in range {
            let name = self.types[i].name.to_string();
            let mut found: Vec<(Member, Value)> = Vec::new();
            match self.types[i].kind.clone() {
                TypeKind::Struct { fields } => {
                    for (f, _) in &fields {
                        if let Some(Some(v)) = self.field_default(&name, f) {
                            found.push((Member::Field(f.clone()), v));
                        }
                    }
                }
                TypeKind::Enum { variants } => {
                    for v in &variants {
                        for f in v.fields.iter().flatten() {
                            if let Some(Some(x)) = self.variant_field_default(&name, &v.name, f) {
                                found.push((Member::VariantField(v.name.clone(), f.clone()), x));
                            }
                        }
                    }
                }
            }
            for (m, v) in found {
                self.types[i].set_default(m, v);
            }
        }
    }

    /// Computes every `const` (in the order written), so that each one reports its diagnostics even if unused.
    pub(in crate::compile) fn compute_consts(&mut self) {
        for m in 0..self.modules.len() {
            let mut names: Vec<(Pos, String)> = self.modules[m]
                .consts
                .iter()
                .map(|(n, e)| (e.decl.pos, n.clone()))
                .collect();
            names.sort_by_key(|(p, _)| (p.line, p.col));
            for (_, n) in names {
                self.const_get(m, &n);
            }
        }
    }

    /// The value and type of `const name` of module `midx`. The outer `None` means it is not a `const`; `Some(None)` means
    /// computing it failed.
    pub(in crate::compile) fn const_get(
        &mut self,
        midx: usize,
        name: &str,
    ) -> Option<Option<(Value, Ty)>> {
        let entry = self.modules[midx].consts.get(name)?;
        match &entry.state {
            ConstState::Done(r) => {
                self.const_unknown |= entry.unknown;
                return Some(r.clone());
            }
            ConstState::Evaluating => {
                self.const_cycle(midx, name);
                return Some(None);
            }
            ConstState::Pending => {}
        }
        let decl = entry.decl.clone();
        let tps = entry.type_params.clone();
        let me = entry.me.clone();
        // A `const` computed on first use is not part of what a traced computation used
        let trace = self.const_trace.take();
        self.set_const(midx, name, ConstState::Evaluating);
        self.const_stack.push((midx, name.to_string()));
        let saved = core::mem::replace(&mut self.cur_mod, midx);
        let outer_self = core::mem::replace(&mut self.body_self, me.map(|t| *t));
        let outer_unknown = core::mem::replace(&mut self.const_unknown, false);
        let result = if tps.is_empty() {
            self.const_compute(&decl)
        } else {
            let outer = self.enter_type_params(&tps, false);
            let r = self.const_compute(&decl);
            self.type_params = outer;
            r
        };
        self.cur_mod = saved;
        self.body_self = outer_self;
        self.const_stack.pop();
        if matches!(
            self.modules[midx].consts.get(name).map(|e| &e.state),
            Some(ConstState::Evaluating)
        ) {
            self.set_const(midx, name, ConstState::Done(result.clone()));
        }
        if let Some(e) = self.modules[midx].consts.get_mut(name) {
            e.unknown = self.const_unknown;
        }
        self.const_unknown |= outer_unknown;
        self.const_trace = trace;
        Some(result)
    }

    /// The warning for a use (at `pos`) of `const name` of module `midx` when it is `#[deprecated]`.
    pub(in crate::compile) fn const_deprecated_use(&mut self, midx: usize, name: &str, pos: Pos) {
        if self.deprecated.is_empty() {
            return;
        }
        if let Some(e) = self.modules[midx].consts.get(name) {
            let key = crate::compile::attrs::DepKey::Const(e.owner, e.decl.name.clone());
            self.deprecated_use(&key, pos);
        }
    }

    fn set_const(&mut self, midx: usize, name: &str, state: ConstState) {
        if let Some(e) = self.modules[midx].consts.get_mut(name) {
            e.state = state;
        }
    }

    /// Reports the cycle that ends at `name` (once, at the first `const` of the cycle) and marks its members as failed.
    fn const_cycle(&mut self, midx: usize, name: &str) {
        let Some(start) = self
            .const_stack
            .iter()
            .position(|(m, n)| *m == midx && n == name)
        else {
            return;
        };
        let members: Vec<(usize, String)> = self.const_stack[start..].to_vec();
        let names: Vec<String> = members
            .iter()
            .map(|(m, n)| {
                if *m == self.cur_mod {
                    n.clone()
                } else {
                    format!("{}::{n}", self.modules[*m].name)
                }
            })
            .collect();
        let pos = self.modules[midx].consts[name].decl.pos;
        let saved = core::mem::replace(&mut self.cur_mod, midx);
        self.error(
            pos,
            DiagCode::ConstCycle,
            vec![("names", DiagArg::List(names))],
        );
        self.cur_mod = saved;
        for (m, n) in members {
            self.set_const(m, &n, ConstState::Done(None));
        }
    }

    fn const_compute(&mut self, d: &ConstDecl) -> Option<(Value, Ty)> {
        let declared = match &d.ty {
            Some(t) => Some(self.ty_from_name(t)?),
            None => None,
        };
        if let Some(t) = &declared
            && t.holds_iter(&self.types)
        {
            self.type_mismatch(d.value.pos(), "const", &t.name());
            return None;
        }
        let before = self.diags.len();
        let v = self.const_value(&d.value, declared.as_ref())?;
        if !self.count_const(v.approx_bytes(), d.value.pos()) {
            return None;
        }
        let ty = match declared {
            Some(t) => t,
            None => {
                let mut t = v.ty();
                if !self.is_whole(&t, &v)
                    && let Some(known) = self.const_expr_ty(&d.value, &v)
                {
                    t = known;
                }
                // (a function value does not tell its type)
                if has_unknown(&t) || t.contains_fn() {
                    if self.diags.len() == before {
                        self.error(d.value.pos(), DiagCode::CannotInferType, vec![]);
                    }
                    return None;
                }
                if self.too_large(&t, d.value.pos()) {
                    return None;
                }
                t
            }
        };
        if !v.matches_in(&ty, &self.types) {
            self.type_mismatch(d.value.pos(), &ty.name(), &v.ty().name());
            return None;
        }
        Some((v, ty))
    }

    /// Whether `t`, read from the value `v`, is its whole type: an empty `list` does not tell its elements' type, a value of
    /// a type with type parameters does not tell them, and the elements of a `list<dyn Trait>` have types of their own.
    fn is_whole(&self, t: &Ty, v: &Value) -> bool {
        fn told(t: &Ty, types: &[TypeDecl]) -> bool {
            match t {
                Ty::Unit => false,
                Ty::List(t) | Ty::Option(t) => told(t, types),
                Ty::Map(k, v) | Ty::Result(k, v) => told(k, types) && told(v, types),
                Ty::Tuple(ts) => ts.iter().all(|t| told(t, types)),
                Ty::Struct(n, args) | Ty::Enum(n, args) => {
                    crate::value::find_type(types, n).is_none_or(|d| d.params.len() == args.len())
                }
                _ => true,
            }
        }
        told(t, &self.types) && v.matches_in(t, &self.types)
    }

    /// The type of the constant expression `e` with the value `v`, from what is written where the value does not tell it:
    /// the types of the `const`s, fields, `const fn`s and commands named in it.
    #[inline(never)]
    pub(super) fn const_expr_ty(&mut self, e: &Expr, v: &Value) -> Option<Ty> {
        let t = v.ty();
        if self.is_whole(&t, v) {
            return Some(t);
        }
        if let Some(Ok(alt)) = self.module_path_reading(e) {
            return self.const_expr_ty(&alt, v);
        }
        match (e, v) {
            (Expr::Some(x, _), Value::Option(o)) => self.const_expr_ty(x, o.get()?).map(Ty::option),
            (Expr::Tuple(xs, _), Value::Tuple(vs)) => {
                let ts = xs.iter().zip(vs.values());
                let ts: Option<Vec<Ty>> = ts.map(|(x, v)| self.const_expr_ty(x, v)).collect();
                Some(Ty::Tuple(ts?.into()))
            }
            (Expr::List(xs, _), Value::List(vs)) => {
                let mut parts = xs.iter().zip(vs.as_slice());
                parts
                    .find_map(|(x, v)| self.const_expr_ty(x, v))
                    .map(Ty::list)
            }
            (Expr::Map(kvs, _), Value::Map(m)) if kvs.len() == m.len() => {
                let mut keys = kvs.iter().zip(m.iter());
                let k = keys.find_map(|((x, _), (k, _))| self.const_expr_ty(x, k))?;
                let mut values = kvs.iter().zip(m.iter());
                let v = values.find_map(|((_, x), (_, v))| self.const_expr_ty(x, v))?;
                Some(Ty::map(k, v))
            }
            (Expr::If(_), _) => {
                let mut values = Vec::new();
                super::const_eval::branch_values(e, &mut values);
                values.into_iter().find_map(|x| {
                    let v = self.const_quietly(x)?;
                    self.const_expr_ty(x, &v)
                })
            }
            (Expr::Field(base, name, _, Sep::Dot), _) => {
                let b = self.const_quietly(base)?;
                let t = self.const_expr_ty(base, &b)?;
                match &t {
                    Ty::Tuple(ts) => ts.get(name.parse::<usize>().ok()?).cloned(),
                    Ty::Struct(n, args) => {
                        let decl = crate::value::find_type(&self.types, n)?;
                        let TypeKind::Struct { fields } = &*decl.kind_with(args) else {
                            return None;
                        };
                        let mut fields = fields.iter();
                        fields.find(|(f, _)| **f == **name).map(|(_, t)| t.clone())
                    }
                    _ => None,
                }
            }
            _ => {
                let before = self.diags.len();
                let t = match self.const_fn_ret(e) {
                    Some(t) => Some(t),
                    None => self.const_ref(e).flatten().map(|(_, t)| t),
                };
                self.diags.truncate(before);
                t.or_else(|| self.const_command_ret(e))
            }
        }
    }

    /// The value of a part of a constant expression that was computed before, without reporting anything again.
    pub(super) fn const_quietly(&mut self, e: &Expr) -> Option<Value> {
        let before = self.diags.len();
        let quiet = self.const_quiet;
        let v = self.const_rec(e, None);
        self.diags.truncate(before);
        self.const_quiet = quiet;
        v
    }

    /// Notes the associated constants that the `impl`s of the current module give (and those they leave to the trait), so
    /// that constant expressions can read them: the `fn`s that give their values are not there yet. `impls` has the index
    /// of each `impl`.
    pub(in crate::compile) fn note_trait_consts(
        &mut self,
        asts: &[&Module],
        impls: &[Option<usize>],
    ) {
        let module = self.cur_mod;
        for (d, &i) in asts[module].impls.iter().zip(impls) {
            let Some(i) = i else {
                continue;
            };
            let im = &self.impls[i];
            let (t, me, kind) = (im.trait_idx, im.target.clone(), im.key.clone());
            let home = self.traits[t].module;
            // (a built-in trait has no declaration)
            let base = self.traits[t].base.as_ref().map_or(t, |(b, _)| *b);
            let name = self.traits[base].name.clone();
            let decl = asts.get(home).and_then(|ast| {
                ast.traits
                    .iter()
                    .find(|x| name == crate::base::ident::join(&self.modules[home].name, &x.name))
            });
            for m in decl
                .into_iter()
                .flat_map(|x| &x.methods)
                .filter(|m| m.is_const)
            {
                let own = d.methods.iter().find(|x| x.is_const && x.name == m.name);
                let (module, ast, from) = match own {
                    Some(own) => (module, asts[module], own),
                    // (the default of a trait with type parameters is of each instance)
                    None if base == t => (home, asts[home], m),
                    None => continue,
                };
                let value = from.body.and_then(|b| match ast.fns[b].body.first() {
                    Some(Stmt::Return { value: Some(v), .. }) => Some(v.clone()),
                    _ => None,
                });
                let Some(value) = value else {
                    continue;
                };
                let key = (kind.clone(), m.name.clone());
                self.trait_consts.entry(key).or_default().push(TraitConst {
                    trait_idx: t,
                    module,
                    decl: ConstDecl {
                        name: format!("<{} as {}>::{}", me.name(), self.traits[t].name, m.name),
                        ty: from.ret.clone(),
                        value,
                        pos: from.pos,
                    },
                    me: me.clone(),
                    type_params: d.type_params.clone(),
                });
            }
        }
    }

    /// The associated constant of a trait that `e` (`Type::NAME`) names in a constant expression. `None` if it names none.
    pub(in crate::compile) fn trait_const_ref(&mut self, e: &Expr) -> Option<Option<(Value, Ty)>> {
        if self.trait_consts.is_empty() {
            return None;
        }
        let (ty, name, pos) = match e {
            Expr::Qualified(a, name, p) if !self.var_exists(a) => {
                let ty = self.assoc_head_ty(&Expr::Name(a.clone(), *p), None)?;
                (ty, name, *p)
            }
            Expr::Field(base, name, p, Sep::Path) => (self.assoc_head_ty(base, None)?, name, *p),
            _ => return None,
        };
        // A variant and an inherent `fn` of the name come first
        let own = match &ty {
            Ty::Struct(n, _) | Ty::Enum(n, _) => self.inherent_fn(n, name).is_some(),
            _ => false,
        };
        if own || self.has_variant(&ty, name) {
            return None;
        }
        let kind = crate::compile::decl::traits::type_key(&ty)?;
        let all = self.trait_consts.get(&(kind, name.clone()))?;
        let seen: HashSet<usize> = self.visible_traits().into_iter().map(|(_, t)| t).collect();
        let mut found = all.iter().filter(|c| seen.contains(&c.trait_idx));
        let c = found.next()?.clone();
        // (which one is meant is not decided: reported as in an expression)
        let candidates: Vec<String> = core::iter::once(&c)
            .chain(found)
            .map(|c| {
                format!(
                    "{}::{name}",
                    self.trait_shown(&self.traits[c.trait_idx].name)
                )
            })
            .collect();
        if candidates.len() > 1 {
            let written = crate::syntax::canon::expr(e);
            self.error(
                pos,
                DiagCode::AmbiguousMethod,
                vec![
                    ("name", s(&written)),
                    ("candidates", DiagArg::List(candidates)),
                ],
            );
            return Some(None);
        }
        self.mark_trait_import(c.trait_idx);
        self.trait_method_deprecated_use(c.trait_idx, name, pos);
        let hidden = c.decl.name.clone();
        if !self.modules[c.module].consts.contains_key(&hidden) {
            // A traced computation only follows what is computed already
            if self.const_trace.is_some() {
                return None;
            }
            self.modules[c.module].consts.insert(
                hidden.clone(),
                ConstEntry {
                    decl: c.decl,
                    state: ConstState::Pending,
                    type_params: c.type_params,
                    owner: c.module,
                    unknown: false,
                    me: Some(Box::new(c.me)),
                },
            );
        }
        self.const_get(c.module, &hidden)
    }

    /// An associated constant used in an expression (`None`: it was reported).
    pub(in crate::compile) fn assoc_const_expr(
        &mut self,
        c: Option<(usize, String)>,
        p: Pos,
    ) -> Typed {
        let Some((midx, name)) = c else {
            return self.failed();
        };
        let r = self.const_get(midx, &name).flatten();
        self.const_expr(r, p)
    }

    /// A `const` referred to by name in a constant expression (`NAME`, or `module.NAME`). `None` if the name is not a `const`.
    pub(in crate::compile) fn const_ref(&mut self, e: &Expr) -> Option<Option<(Value, Ty)>> {
        if let Some(c) = self.std_const(e) {
            return Some(Some(c));
        }
        let assoc = match e {
            Expr::Qualified(a, name, p) if !self.var_exists(a) => {
                self.assoc_const_path(&Expr::Name(a.clone(), *p), name, *p)
            }
            Expr::Field(base, name, p, Sep::Path) => self.assoc_const_path(base, name, *p),
            _ => None,
        };
        if let Some(c) = assoc {
            let (midx, name) = c?;
            self.const_deprecated_use(midx, &name, e.pos());
            return self.const_get(midx, &name);
        }
        match e {
            Expr::Name(name, _) => {
                if self.modules[self.cur_mod].consts.contains_key(name) {
                    self.const_deprecated_use(self.cur_mod, name, e.pos());
                    self.note_const_fn_read(self.cur_mod, name);
                    let r = self.const_get(self.cur_mod, name);
                    self.trace_const(self.cur_mod, name);
                    return r;
                }
                if let Some(r) = self.repl_const(name) {
                    return Some(Some(r));
                }
                None
            }
            Expr::Qualified(module, name, p) => {
                let midx = self.const_module(module, *p)?;
                if !self.modules[midx].consts.contains_key(name) {
                    return None;
                }
                self.const_deprecated_use(midx, name, *p);
                self.note_const_fn_read(midx, name);
                let r = self.const_get(midx, name);
                self.trace_const(midx, name);
                r
            }
            _ => None,
        }
    }

    /// Records a `const` used by a traced computation (`Program::command_calls`).
    fn trace_const(&mut self, midx: usize, name: &str) {
        let Some(trace) = self.const_trace.as_mut() else {
            return;
        };
        let decl = &self.modules[midx].consts[name].decl;
        trace.add_origin(crate::tooling::source_map::ValueOrigin {
            kind: crate::tooling::source_map::OriginKind::Const,
            module: self.modules[midx].name.clone(),
            name: name.to_string(),
            at: crate::compile::stmt::text::src_pos(decl.pos),
        });
    }

    /// The value of a `const` used in a constant expression (a failed one gives `None` without another diagnostic).
    pub(in crate::compile) fn const_use(&mut self, r: Option<(Value, Ty)>) -> Option<Value> {
        if r.is_none() {
            self.const_quiet = true;
        }
        r.map(|(v, _)| v)
    }

    /// Whether a name is a `const` of the current module (or of the REPL).
    pub(in crate::compile) fn is_const(&self, name: &str) -> bool {
        self.md().consts.contains_key(name) || self.repl_const(name).is_some()
    }

    /// A `const` used in an expression: its value as a constant node.
    pub(in crate::compile) fn const_expr(&mut self, r: Option<(Value, Ty)>, p: Pos) -> Typed {
        match r {
            Some((v, ty)) => {
                let id = self.node(ExprKind::Const(v), p.line);
                (Some(ty), id)
            }
            None => self.failed(),
        }
    }

    /// In REPL input, a `const` of the script's current module (the REPL cannot declare its own).
    /// Whether `name` is a `const` of the REPL module.
    pub(in crate::compile) fn repl_const_exists(&self, name: &str) -> bool {
        self.repl_const(name).is_some()
    }

    fn repl_const(&self, name: &str) -> Option<(Value, Ty)> {
        let r = self.repl.as_ref()?;
        if self.cur_mod != r.idx {
            return None;
        }
        match &self.modules[r.cur?].consts.get(name)?.state {
            ConstState::Done(Some(x)) => Some(x.clone()),
            _ => None,
        }
    }

    /// The module that `module` names, if it is an imported module with `const`s (no diagnostics).
    fn const_module(&self, module: &str, _p: Pos) -> Option<usize> {
        let midx = match self.import_or_path(module) {
            Some(m) => m,
            // The source of a `use`d package (`color::WHITE`)
            None if self.md().pkg_imports.contains(module) => {
                let m = *self.pkg_modules.get(module)?;
                self.mark_import(module);
                m
            }
            None => return None,
        };
        (!self.modules[midx].consts.is_empty()).then_some(midx)
    }

    /// A unary operator in a constant expression.
    pub(in crate::compile) fn const_unary(
        &mut self,
        op: UnOp,
        inner: &Expr,
        p: Pos,
        hint: Option<&Ty>,
    ) -> Option<Value> {
        let v = self.const_rec(inner, hint)?;
        match (op, v) {
            (UnOp::Neg, Value::Int(n)) => match n.checked_neg() {
                Some(n) => Some(Value::Int(n)),
                None => self.const_failed(inner.pos(), VmErrorKind::IntegerOverflow, Value::Int(0)),
            },
            (UnOp::Neg, Value::Float(x)) => Some(Value::Float(if x == 0.0 { 0.0 } else { -x })),
            (UnOp::Neg, Value::Fixed(x)) => match x.checked_neg() {
                Some(x) => Some(Value::Fixed(x)),
                None => self.const_failed(
                    inner.pos(),
                    VmErrorKind::FixedOverflow,
                    Value::Fixed(crate::value::Fixed::ZERO),
                ),
            },
            (UnOp::Not, Value::Bool(b)) => Some(Value::Bool(!b)),
            (UnOp::Pos, v @ (Value::Int(_) | Value::Float(_) | Value::Fixed(_))) => Some(v),
            (UnOp::Pos, v)
                if self
                    .find_op(crate::compile::expr::operators::OpTrait::Pos, &v.ty(), None)
                    .is_some() =>
            {
                let ty = v.ty();
                match self.const_op_fn(crate::compile::expr::operators::OpTrait::Pos, &ty, None) {
                    Some(flat) => self.const_op_call(flat, vec![v], inner.pos()),
                    None => {
                        self.error(inner.pos(), DiagCode::NotConstant, vec![]);
                        None
                    }
                }
            }
            (UnOp::Not, Value::Int(n)) => Some(Value::Int(!n)),
            (UnOp::Neg, v)
                if self
                    .find_op(crate::compile::expr::operators::OpTrait::Neg, &v.ty(), None)
                    .is_some() =>
            {
                let ty = v.ty();
                match self.const_op_fn(crate::compile::expr::operators::OpTrait::Neg, &ty, None) {
                    Some(flat) => self.const_op_call(flat, vec![v], inner.pos()),
                    None => {
                        self.error(inner.pos(), DiagCode::NotConstant, vec![]);
                        None
                    }
                }
            }
            (op, v) => {
                let op = match op {
                    UnOp::Not => "!",
                    UnOp::Pos => "+",
                    _ => "-",
                };
                self.error(
                    p,
                    DiagCode::InvalidOperation,
                    vec![("op", s(op)), ("type", s(&v.ty().name()))],
                );
                None
            }
        }
    }

    /// A binary operator in a constant expression (the same rules as at run time: `int` with `int`, `float` with `float`, an
    /// integer literal next to a `float` is a `float`).
    ///
    /// A chain that leans to the left (`a + b + c`) is not limited by the nesting limit, so it is followed in a loop.
    pub(in crate::compile) fn const_binary(
        &mut self,
        op: BinOp,
        a: &Expr,
        b: &Expr,
        p: Pos,
        hint: Option<&Ty>,
    ) -> Option<Value> {
        let mut first = a;
        let mut side = const_side_hint(op, a, b, hint);
        let mut chain = vec![(op, a, b, p, side)];
        while let Expr::Binary(op, a, b, p) = first {
            side = const_side_hint(*op, a, b, side);
            chain.push((*op, a, b, *p, side));
            first = a;
        }
        let mut l = self.const_rec(first, side)?;
        for (op, a, b, p, side) in chain.into_iter().rev() {
            // `&&` and `||` whose left side decides: the right side is not computed, only checked
            let decided = matches!(
                (op, &l),
                (BinOp::And, Value::Bool(false)) | (BinOp::Or, Value::Bool(true))
            );
            let r = if decided {
                match self.const_not_run(b, None) {
                    Some(r) => r,
                    None => continue,
                }
            } else {
                self.const_rec(b, side)?
            };
            l = self.const_binary_values(op, (a, l), (b, r), p)?;
        }
        Some(l)
    }

    #[inline(never)]
    fn const_binary_values(
        &mut self,
        op: BinOp,
        (a, mut l): (&Expr, Value),
        (b, mut r): (&Expr, Value),
        p: Pos,
    ) -> Option<Value> {
        let arith = is_arith(op);
        let numeric = arith || matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge);
        if numeric || matches!(op, BinOp::Eq | BinOp::Ne) {
            if matches!(r, Value::Float(_)) && is_int_lit(a) {
                l = self.const_rec(a, Some(&Ty::Float))?;
            }
            if matches!(l, Value::Float(_)) && is_int_lit(b) {
                r = self.const_rec(b, Some(&Ty::Float))?;
            }
            // A numeric literal next to a `fixed` is a `fixed`
            if matches!(r, Value::Fixed(_)) && is_num_lit(a) {
                l = self.const_rec(a, Some(&Ty::Fixed))?;
            }
            if matches!(l, Value::Fixed(_)) && is_num_lit(b) {
                r = self.const_rec(b, Some(&Ty::Fixed))?;
            }
        }
        if op.is_bit() {
            let shift = matches!(op, BinOp::Shl | BinOp::Shr);
            return match (l, r) {
                (Value::Int(x), Value::Int(y)) => match op {
                    BinOp::BitAnd => Some(Value::Int(x & y)),
                    BinOp::BitOr => Some(Value::Int(x | y)),
                    BinOp::BitXor => Some(Value::Int(x ^ y)),
                    _ => match crate::base::ops::shift_amount(y) {
                        Some(n) if op == BinOp::Shl => Some(Value::Int(x << n)),
                        Some(n) => Some(Value::Int(x >> n)),
                        None => self.const_failed(
                            p,
                            VmErrorKind::InvalidShift { amount: y },
                            Value::Int(0),
                        ),
                    },
                },
                (Value::Bool(x), Value::Bool(y)) if !shift => Some(Value::Bool(match op {
                    BinOp::BitAnd => x & y,
                    BinOp::BitOr => x | y,
                    _ => x ^ y,
                })),
                (x, y) if x.ty() != y.ty() && matches!(x, Value::Int(_) | Value::Bool(_)) => {
                    self.type_mismatch(b.pos(), &x.ty().name(), &y.ty().name());
                    None
                }
                (x, _) => {
                    self.invalid_op(p, op, &x.ty());
                    None
                }
            };
        }
        match op {
            BinOp::And | BinOp::Or => match (l, r) {
                (Value::Bool(x), Value::Bool(y)) => {
                    Some(Value::Bool(if op == BinOp::And { x && y } else { x || y }))
                }
                (Value::Bool(_), v) => {
                    self.type_mismatch(b.pos(), "bool", &v.ty().name());
                    None
                }
                (v, _) => {
                    self.type_mismatch(a.pos(), "bool", &v.ty().name());
                    None
                }
            },
            BinOp::Eq | BinOp::Ne => {
                let lt = l.ty();
                // The script's `eq` is not called here
                if self.has_custom_eq(&lt) || self.has_custom_eq(&r.ty()) {
                    self.error(p, DiagCode::NotConstant, vec![]);
                    return None;
                }
                if !r.matches_in(&lt, &self.types) && !l.matches_in(&r.ty(), &self.types) {
                    self.type_mismatch(b.pos(), &lt.name(), &r.ty().name());
                    return None;
                }
                if matches!(l, Value::Fn(_) | Value::Label(_)) {
                    self.invalid_op(p, op, &lt);
                    return None;
                }
                Some(Value::Bool((l == r) == (op == BinOp::Eq)))
            }
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                if matches!(
                    (&l, &r),
                    (Value::Str(_), Value::Str(_))
                        | (Value::Bool(_), Value::Bool(_))
                        | (Value::Char(_), Value::Char(_))
                ) =>
            {
                let o = match (&l, &r) {
                    (Value::Str(x), Value::Str(y)) => x.as_str().cmp(y.as_str()),
                    (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
                    (Value::Char(x), Value::Char(y)) => x.cmp(y),
                    _ => unreachable!(),
                };
                Some(Value::Bool(match op {
                    BinOp::Lt => o.is_lt(),
                    BinOp::Le => o.is_le(),
                    BinOp::Gt => o.is_gt(),
                    _ => o.is_ge(),
                }))
            }
            _ => match (l, r) {
                (Value::Int(x), Value::Int(y)) => self.const_int_op(op, x, y, p),
                (Value::Float(x), Value::Float(y)) => self.const_float_op(op, x, y, p),
                (Value::Fixed(x), Value::Fixed(y)) => self.const_fixed_op(op, x, y, p),
                (Value::Str(x), Value::Str(y)) if op == BinOp::Add => {
                    Some(Value::Str(format!("{x}{y}").into()))
                }
                (l, r) if self.uses_impl(op, &l.ty(), &r.ty()) => {
                    let by = crate::compile::expr::operators::OpTrait::of_binary(op)
                        .and_then(|ot| self.const_op_fn(ot, &l.ty(), Some(&r.ty())));
                    if let Some(flat) = by {
                        return self.const_op_call(flat, vec![l, r], p);
                    }
                    self.error(p, DiagCode::NotConstant, vec![]);
                    None
                }
                (l @ (Value::Int(_) | Value::Float(_) | Value::Fixed(_)), r)
                | (l @ Value::Str(_), r)
                    if op == BinOp::Add || !matches!(l, Value::Str(_)) =>
                {
                    self.type_mismatch(b.pos(), &l.ty().name(), &r.ty().name());
                    None
                }
                (l, _) => {
                    self.invalid_op(p, op, &l.ty());
                    None
                }
            },
        }
    }

    /// Whether the operation would call a script's or host's implementation (an operator trait, or `cmp` of `Ord`), which
    /// constant expressions cannot.
    fn uses_impl(&self, op: BinOp, l: &Ty, r: &Ty) -> bool {
        match crate::compile::expr::operators::OpTrait::of_binary(op) {
            Some(ot) => self.find_op(ot, l, Some(r)).is_some(),
            None => {
                matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
                    && matches!(l, Ty::Struct(..) | Ty::Enum(..))
                    && self.meets(l, &Constraint::Ord)
            }
        }
    }

    fn invalid_op(&mut self, p: Pos, op: BinOp, t: &Ty) {
        self.error(
            p,
            DiagCode::InvalidOperation,
            vec![("op", s(bin_op_name(op))), ("type", s(&t.name()))],
        );
    }

    fn const_int_op(&mut self, op: BinOp, x: i64, y: i64, p: Pos) -> Option<Value> {
        let r = match op {
            BinOp::Add => x.checked_add(y),
            BinOp::Sub => x.checked_sub(y),
            BinOp::Mul => x.checked_mul(y),
            BinOp::Div | BinOp::Rem if y == 0 => {
                return self.const_failed(p, VmErrorKind::DivisionByZero, Value::Int(0));
            }
            BinOp::Div => x.checked_div(y),
            BinOp::Rem => x.checked_rem(y),
            BinOp::Lt => return Some(Value::Bool(x < y)),
            BinOp::Le => return Some(Value::Bool(x <= y)),
            BinOp::Gt => return Some(Value::Bool(x > y)),
            BinOp::Ge => return Some(Value::Bool(x >= y)),
            _ => unreachable!("handled by the caller"),
        };
        match r {
            Some(n) => Some(Value::Int(n)),
            None => self.const_failed(p, VmErrorKind::IntegerOverflow, Value::Int(0)),
        }
    }

    fn const_float_op(&mut self, op: BinOp, x: f64, y: f64, p: Pos) -> Option<Value> {
        let r = match op {
            BinOp::Add => x + y,
            BinOp::Sub => x - y,
            BinOp::Mul => x * y,
            BinOp::Div | BinOp::Rem if y == 0.0 => {
                return self.const_failed(p, VmErrorKind::DivisionByZero, Value::Float(0.0));
            }
            BinOp::Div => x / y,
            BinOp::Rem => {
                return Some(Value::Float(crate::vm::float_rem(x, y)));
            }
            BinOp::Lt => return Some(Value::Bool(x < y)),
            BinOp::Le => return Some(Value::Bool(x <= y)),
            BinOp::Gt => return Some(Value::Bool(x > y)),
            BinOp::Ge => return Some(Value::Bool(x >= y)),
            _ => unreachable!("handled by the caller"),
        };
        match finite_float(r) {
            Some(x) => Some(Value::Float(x)),
            None => self.const_failed(p, VmErrorKind::NonFiniteFloat, Value::Float(0.0)),
        }
    }

    fn const_fixed_op(
        &mut self,
        op: BinOp,
        x: crate::value::Fixed,
        y: crate::value::Fixed,
        p: Pos,
    ) -> Option<Value> {
        let r = match op {
            BinOp::Add => x.checked_add(y),
            BinOp::Sub => x.checked_sub(y),
            BinOp::Mul => x.checked_mul(y),
            BinOp::Div | BinOp::Rem if y == crate::value::Fixed::ZERO => {
                return self.const_failed(
                    p,
                    VmErrorKind::DivisionByZero,
                    Value::Fixed(crate::value::Fixed::ZERO),
                );
            }
            BinOp::Div => x.checked_div(y),
            BinOp::Rem => x.checked_rem(y),
            BinOp::Lt => return Some(Value::Bool(x < y)),
            BinOp::Le => return Some(Value::Bool(x <= y)),
            BinOp::Gt => return Some(Value::Bool(x > y)),
            BinOp::Ge => return Some(Value::Bool(x >= y)),
            _ => unreachable!("handled by the caller"),
        };
        match r {
            Some(v) => Some(Value::Fixed(v)),
            None => self.const_failed(
                p,
                VmErrorKind::FixedOverflow,
                Value::Fixed(crate::value::Fixed::ZERO),
            ),
        }
    }

    /// Reports that computing a constant fails. With a value that is not known ([`Self::const_unknown`]), the constant goes
    /// on as any value of the type instead.
    pub(super) fn const_failed(&mut self, p: Pos, kind: VmErrorKind, any: Value) -> Option<Value> {
        if self.const_unknown {
            return Some(any);
        }
        self.error(p, DiagCode::ConstEvalFailed, const_failure_args(&kind));
        None
    }
}

/// The arguments of `const_eval_failed` for a runtime error: `error` is the error's code (`package.name` for a
/// command failure), and the error's own arguments follow, so the text can show the error's own text.
pub(in crate::compile) fn const_failure_args(kind: &VmErrorKind) -> Vec<(&'static str, DiagArg)> {
    match kind.command_error() {
        Some((code, args)) => {
            let mut out = vec![("error", s(code))];
            out.extend(args.iter().filter(|(n, _)| *n != "error").cloned());
            out
        }
        None => {
            let mut out = vec![("error", s(kind.code()))];
            out.extend(
                kind.message_args()
                    .into_iter()
                    .filter(|(n, _)| *n != "error"),
            );
            out
        }
    }
}

fn is_arith(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
    )
}

/// The type expected of both sides of `a op b` where `hint` is expected of the whole.
fn const_side_hint(op: BinOp, a: &Expr, b: &Expr, hint: Option<&Ty>) -> Option<&'static Ty> {
    match hint {
        Some(Ty::Float) if is_arith(op) && !(is_int_lit(a) && is_int_lit(b)) => Some(&Ty::Float),
        Some(Ty::Fixed) if is_arith(op) => Some(&Ty::Fixed),
        _ => None,
    }
}

/// Whether the expression is an integer literal (or a negated one).
pub(super) fn is_int_lit(e: &Expr) -> bool {
    match e {
        Expr::Int(..) => true,
        Expr::Unary(UnOp::Neg, inner, _) => matches!(**inner, Expr::Int(..)),
        _ => false,
    }
}

/// Whether a type made from a value has parts it could not decide (an empty `list` or `map`, or `None`).
fn has_unknown(t: &Ty) -> bool {
    match t {
        Ty::Unit => true,
        Ty::List(e) | Ty::Option(e) => has_unknown(e),
        Ty::Map(k, v) | Ty::Result(k, v) => has_unknown(k) || has_unknown(v),
        Ty::Tuple(ts) => ts.iter().any(has_unknown),
        _ => false,
    }
}

/// Whether the expression is a numeric literal (with a `-` in front, too).
fn is_num_lit(e: &Expr) -> bool {
    match e {
        Expr::Int(..) | Expr::Float(..) => true,
        Expr::Unary(UnOp::Neg, inner, _) => matches!(**inner, Expr::Int(..) | Expr::Float(..)),
        _ => false,
    }
}

/// What owns the fields of a variant, in the names of hidden `const`s.
fn variant_owner(ty: &str, variant: &str) -> String {
    format!("{ty}::{variant}")
}

/// The name of the hidden `const` that holds a field's default value.
pub(in crate::compile) fn field_default_name(ty: &str, field: &str) -> String {
    format!("{ty}.{field}")
}
