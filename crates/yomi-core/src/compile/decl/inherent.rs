//! Compilation: inherent `impl`s (the methods and associated functions of a type).

use crate::compile::decl::assoc_types::written_params;
use crate::compile::decl::generic::{Bindings, LATE, fresh, unify};
use crate::compile::*;
use crate::syntax::ast::{ConstDecl, InherentImplDecl};

/// A `fn` of an inherent `impl`.
#[derive(Debug, Clone)]
pub(in crate::compile) struct InherentFn {
    pub(in crate::compile) name: String,
    pub(in crate::compile) flat: u32,
    pub(in crate::compile) has_self: bool,
    /// Where `pub` would go, when the `fn` is private.
    pub(in crate::compile) private: Option<Pos>,
    /// Where it can be used, when written with `pub(…)`.
    pub(in crate::compile) scope: Option<VisArea>,
    pub(in crate::compile) module: usize,
}

impl Compiler<'_> {
    /// Registers the `fn`s of the inherent `impl`s of a module. `fn_base` is the index of the module's first `fn`.
    pub(in crate::compile) fn declare_inherent(&mut self, ast: &Module, fn_base: usize) {
        for d in &ast.inherent_impls {
            let Some((ty, target)) = self.inherent_target(d) else {
                continue;
            };
            let variants: Vec<String> = match crate::value::find_type(&self.types, &ty) {
                Some(TypeDecl {
                    kind: TypeKind::Enum { variants },
                    ..
                }) => variants.iter().map(|v| v.name.to_string()).collect(),
                _ => Vec::new(),
            };
            for f in &d.fns {
                let flat = (fn_base + f.body) as u32;
                let taken = variants.contains(&f.name)
                    || self
                        .inherent
                        .get(&ty)
                        .is_some_and(|l| l.iter().any(|x| x.name == f.name));
                if taken {
                    self.name_error(f.pos, DiagCode::DuplicateName, &f.name);
                    continue;
                }
                let scope = f
                    .scope
                    .as_ref()
                    .zip(f.private)
                    .map(|(scope, at)| self.resolve_scope(scope, at));
                let entry = InherentFn {
                    name: f.name.clone(),
                    flat,
                    has_self: f.has_self,
                    private: f.private,
                    scope,
                    module: self.cur_mod,
                };
                self.inherent.entry(ty.clone()).or_default().push(entry);
                self.inherent_self.insert(flat, ty.clone());
                self.impl_targets.insert(flat, target.clone());
                self.contract_targets.insert(
                    flat,
                    (
                        self.cur_mod,
                        crate::syntax::ast::AttrTarget::Member(
                            d.target.name.clone(),
                            f.name.clone(),
                        ),
                    ),
                );
                self.note_attrs(
                    crate::syntax::ast::AttrTarget::Member(d.target.name.clone(), f.name.clone()),
                    crate::compile::attrs::DepKey::Fn(flat),
                );
            }
            self.declare_assoc_consts(d, &ty, &variants);
        }
    }

    /// Registers the associated constants of an inherent `impl` as hidden `const`s of the module.
    fn declare_assoc_consts(&mut self, d: &InherentImplDecl, ty: &str, variants: &[String]) {
        for (c, private, scope) in &d.consts {
            if !d.type_params.is_empty() {
                self.error(
                    c.pos,
                    DiagCode::DeclarationNotAllowed,
                    vec![("what", s("impl_const"))],
                );
                continue;
            }
            let key = (ty.to_string(), c.name.clone());
            if variants.contains(&c.name)
                || self.inherent_fn(ty, &c.name).is_some()
                || self.assoc_consts.contains_key(&key)
            {
                self.name_error(c.pos, DiagCode::DuplicateName, &c.name);
                continue;
            }
            let hidden = assoc_const_name(ty, &c.name);
            let owner = self.cur_mod;
            self.md_mut().consts.insert(
                hidden.clone(),
                crate::compile::decl::consts::ConstEntry {
                    decl: ConstDecl {
                        name: hidden.clone(),
                        ..c.clone()
                    },
                    state: crate::compile::decl::consts::ConstState::Pending,
                    type_params: Vec::new(),
                    owner,
                    unknown: false,
                    me: None,
                },
            );
            self.note_attrs(
                crate::syntax::ast::AttrTarget::Member(d.target.name.clone(), c.name.clone()),
                crate::compile::attrs::DepKey::Const(owner, hidden),
            );
            let scope = scope
                .as_ref()
                .zip(*private)
                .map(|(scope, at)| self.resolve_scope(scope, at));
            self.assoc_consts
                .insert(key, (self.cur_mod, *private, scope));
        }
    }

    /// The associated constant named by `Type::NAME` (`head` is the type): its module and hidden `const` name. Reports
    /// using a `private` one from another module (then `Some(None)`).
    pub(in crate::compile) fn assoc_const_path(
        &mut self,
        head: &Expr,
        name: &str,
        pos: Pos,
    ) -> Option<Option<(usize, String)>> {
        let idx = self.type_index_of(head)?;
        let ty = self.types[idx as usize].name.to_string();
        let (midx, private, scope) = self.assoc_consts.get(&(ty.clone(), name.to_string()))?;
        let (midx, private) = (*midx, *private);
        let seen = self.sees_scope(midx, scope.as_ref());
        if let Some(at) = private
            && !seen
            && !self.sees_every_item()
        {
            let written = format!("{}::{name}", crate::syntax::canon::expr(head));
            self.private_item_error(pos, &written, Some((midx, at)));
            return Some(None);
        }
        Some(Some((midx, assoc_const_name(&ty, name))))
    }

    /// The name of the type that an inherent `impl` is for, and the type. `None` (reported) if it cannot have one.
    fn inherent_target(&mut self, d: &InherentImplDecl) -> Option<(String, Ty)> {
        let target_text = crate::syntax::canon::ty(&d.target);
        let outer = self.enter_type_params(&d.type_params, true);
        let target = self.ty_from_name(&d.target);
        let type_params = core::mem::replace(&mut self.type_params, outer);
        let target = target?;
        let invalid = |this: &mut Self, reason: &str| {
            this.error(
                d.target.pos,
                DiagCode::InvalidImplTarget,
                vec![("type", s(&target_text)), ("reason", s(reason))],
            );
        };
        let (Ty::Struct(name, args) | Ty::Enum(name, args)) = &target else {
            invalid(self, "inherent");
            return None;
        };
        let own: Vec<Ty> = written_params(&type_params)
            .iter()
            .map(|p| Ty::Param(p.name.clone()))
            .collect();
        if args.is_empty() && !own.is_empty() {
            for p in &d.type_params {
                self.name_error(p.pos, DiagCode::UnusedTypeParam, &p.name);
            }
            return None;
        }
        let script_type = name.contains("::")
            && self
                .types
                .iter()
                .skip(self.registry_types)
                .any(|t| *t.name == name[..]);
        let declared_here = self.own_type(name) || self.own_package_type(name);
        // The REPL can write one for any type of the script (`spec/host/07-repl/`)
        if **args != *own {
            invalid(self, "type_args");
            return None;
        }
        if !(declared_here || (self.repl.is_some() && script_type)) {
            invalid(self, "inherent");
            return None;
        }
        Some((name.to_string(), target.clone()))
    }

    /// The type arguments that `Self::name(…)` gives the `fn` `flat` of the inherent `impl`s of `Self` when nothing else
    /// decides them: those of the `impl` it is written in.
    fn self_args(&self, flat: u32) -> Bindings {
        let (Some(me), Some(target)) = (&self.body_self, self.impl_targets.get(&flat)) else {
            return Bindings::default();
        };
        let sig = &self.fn_sigs[flat as usize];
        let names: Vec<&str> = sig.type_params.iter().map(|p| p.name.as_ref()).collect();
        let mut s = Bindings::default();
        if !unify(&fresh(target, &names), me, &mut s) {
            s.clear();
        }
        s.into_iter()
            .map(|(k, t)| (format!("{LATE}{k}"), t))
            .collect()
    }

    /// The `fn` `name` of the inherent `impl`s of the type `ty` (its full name).
    pub(in crate::compile) fn inherent_fn(&self, ty: &str, name: &str) -> Option<InherentFn> {
        self.inherent
            .get(ty)?
            .iter()
            .find(|f| f.name == name)
            .cloned()
    }

    /// The inherent `fn` named by `Type::name` (`head` is the type, `Self` inside an inherent `impl`), with the name as
    /// written. No diagnostics.
    pub(in crate::compile) fn inherent_path(
        &self,
        head: &Expr,
        name: &str,
    ) -> Option<(InherentFn, String)> {
        let idx = self.type_index_of(head)?;
        let f = self.inherent_fn(&self.types[idx as usize].name, name)?;
        Some((f, format!("{}::{name}", crate::syntax::canon::expr(head))))
    }

    /// Reports using a `private` inherent `fn` from another module. Returns whether it reported.
    pub(in crate::compile) fn private_inherent_use(
        &mut self,
        f: &InherentFn,
        written: &str,
        pos: Pos,
    ) -> bool {
        let Some(at) = f.private else {
            return false;
        };
        if self.sees_every_item() || self.sees_scope(f.module, f.scope.as_ref()) {
            return false;
        }
        self.private_item_error(pos, written, Some((f.module, at)));
        true
    }

    /// A call `Type::name(args)` of an inherent `fn`.
    pub(in crate::compile) fn inherent_path_call(
        &mut self,
        (f, written): (InherentFn, String),
        args: &[Expr],
        pos: Pos,
        want_value: bool,
    ) -> Typed {
        if self.private_inherent_use(&f, &written, pos) {
            self.discard_exprs(args);
            return self.failed();
        }
        if written.starts_with("Self::") {
            self.deprecated_use(&crate::compile::attrs::DepKey::Fn(f.flat), pos);
            let seed = self.self_args(f.flat);
            return self.fn_call_checked(f.flat, &written, args, (pos, want_value), seed);
        }
        self.fn_call(f.flat, &written, args, (pos, want_value), None)
    }

    /// `Type::name` as a function value.
    pub(in crate::compile) fn inherent_fn_value(
        &mut self,
        (f, written): (InherentFn, String),
        pos: Pos,
    ) -> Typed {
        if self.private_inherent_use(&f, &written, pos) {
            return self.failed();
        }
        self.fn_ref(f.flat, &written, pos)
    }

    /// Kept out of the recursive path of nested expressions, whose frames must stay small.
    #[inline(never)]
    fn record_inherent_call(&mut self, ty: &str, name: &str, pos: Pos, owner: usize) {
        let short = ty.rsplit("::").next().unwrap_or(ty).to_string();
        self.inherent_calls
            .push((self.cur_mod, pos, owner, short, name.to_string()));
    }

    /// `recv.name(args)` as a call of an inherent method of the receiver's type. `None` if the type has no such method.
    pub(in crate::compile) fn inherent_method_call(
        &mut self,
        (ty, id): (&Ty, ExprId),
        name: &str,
        args: &[Expr],
        pos: Pos,
        (recv, want_value): (Option<&Expr>, bool),
    ) -> Option<Typed> {
        let (Ty::Struct(tn, _) | Ty::Enum(tn, _)) = ty else {
            return None;
        };
        let f = self.inherent_fn(tn, name).filter(|f| f.has_self)?;
        self.record_inherent_call(tn, name, pos, f.module);
        let written = format!("{}::{name}", ty.name());
        if self.private_inherent_use(&f, &written, pos) {
            self.discard_exprs(args);
            return Some(self.failed());
        }
        let compiled = Expr::Compiled(
            Some(ty.clone()),
            crate::base::ops::PreparedExpr(id.raw()),
            pos,
        );
        let first = if self.fn_sigs[f.flat as usize].is_mut(0) {
            Expr::MutRef(Box::new(recv.cloned().unwrap_or(compiled)), pos)
        } else {
            compiled
        };
        let mut full = vec![first];
        full.extend(args.iter().cloned());
        Some(self.fn_call(f.flat, &written, &full, (pos, want_value), None))
    }
}

/// The hidden `const` that holds an associated constant (a name no script can write).
pub(in crate::compile) fn assoc_const_name(ty: &str, name: &str) -> String {
    format!("{ty}::{name}")
}
