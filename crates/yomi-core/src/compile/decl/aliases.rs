//! Compilation: type aliases (`type name<params> = type`).

use crate::compile::*;
use crate::syntax::ast::TypeAliasDecl;

/// A type alias of a module.
#[derive(Debug, Clone)]
pub(in crate::compile) struct Alias {
    params: Vec<String>,
    pos: Pos,
    state: State,
    /// The module that declares it and the name there (an entry brought in with `use` is a copy).
    owner: (usize, String),
}

/// Aliases are resolved on first use, so that one can name another declared after it; `Resolving` finds cycles.
#[derive(Debug, Clone)]
enum State {
    Pending(TyName),
    Resolving,
    Done(Option<Ty>),
}

impl Compiler<'_> {
    /// Registers the aliases of the module (their types are decided by [`Self::resolve_aliases`]).
    pub(in crate::compile) fn declare_aliases(&mut self, ast: &Module) {
        for a in &ast.aliases {
            if self.declared_here(&a.name) {
                self.name_error(a.pos, DiagCode::DuplicateName, &a.name);
                continue;
            }
            let alias = Alias {
                params: a.params.iter().map(|p| p.name.clone()).collect(),
                pos: a.pos,
                state: State::Pending(a.ty.clone()),
                owner: (self.cur_mod, a.name.clone()),
            };
            self.md_mut().aliases.insert(a.name.clone(), alias);
            let m = self.cur_mod;
            self.note_attrs(
                crate::syntax::ast::AttrTarget::Item(a.name.clone()),
                crate::compile::attrs::DepKey::Alias(m, a.name.clone()),
            );
            self.check_alias_params(a);
        }
    }

    /// Type parameters of an alias cannot have constraints (they are not checked where the alias is used).
    fn check_alias_params(&mut self, a: &TypeAliasDecl) {
        for p in &a.params {
            if let Some((_, pos)) = p.constraints.first() {
                self.error(*pos, DiagCode::UnexpectedToken, vec![("found", s(":"))]);
            }
        }
    }

    /// Decides the types of the aliases of the current module. An alias of a `struct` or `enum` without type arguments
    /// also names that type (in literals, patterns and `impl`).
    pub(in crate::compile) fn resolve_aliases(&mut self) {
        let mut names: Vec<String> = self.md().aliases.keys().cloned().collect();
        names.sort_unstable();
        for name in names {
            let ty = self.alias_resolved(self.cur_mod, &name);
            let plain = self.md().aliases[&name].params.is_empty();
            if let (true, Some(Ty::Struct(full, args) | Ty::Enum(full, args))) = (plain, ty)
                && args.is_empty()
                && let Some(idx) = crate::value::type_index(&self.types, &full[..])
            {
                self.md_mut().type_map.insert(name, idx as u32);
            }
        }
    }

    /// The module and name of the alias that `name` (`A` or `module::A`) refers to, if it is one.
    pub(in crate::compile) fn alias_of(&mut self, name: &str) -> Option<(usize, String)> {
        match name.rsplit_once("::") {
            None => {
                if self.type_params.iter().any(|p| *p.name == *name) {
                    return None;
                }
                self.md()
                    .aliases
                    .contains_key(name)
                    .then(|| (self.cur_mod, name.to_string()))
            }
            Some((m, a)) => {
                let midx = self.peek_module(m)?;
                let visible = !self.item_hidden(midx, a);
                (visible && self.modules[midx].aliases.contains_key(a))
                    .then(|| (midx, a.to_string()))
            }
        }
    }

    /// The type an alias stands for, with its type arguments put in.
    pub(in crate::compile) fn alias_ty(&mut self, t: &TyName) -> Option<Ty> {
        let (midx, name) = self.alias_of(&t.name)?;
        if !self.deprecated.is_empty() {
            let (owner, orig) = self.modules[midx].aliases[&name].owner.clone();
            self.deprecated_use(&crate::compile::attrs::DepKey::Alias(owner, orig), t.pos);
        }
        let ty = self.alias_resolved(midx, &name)?;
        let params = self.modules[midx].aliases[&name].params.clone();
        if t.args.len() != params.len() {
            self.error(
                t.pos,
                DiagCode::ArgCount,
                vec![
                    ("name", s(&t.name)),
                    ("expected", DiagArg::Int(params.len() as i64)),
                    ("found", DiagArg::Int(t.args.len() as i64)),
                ],
            );
            return None;
        }
        let args: Vec<Option<Ty>> = t.args.iter().map(|a| self.ty_rec(a)).collect();
        let args: Vec<Ty> = args.into_iter().collect::<Option<_>>()?;
        let map: Vec<(&str, &Ty)> = params.iter().map(String::as_str).zip(&args).collect();
        let ty = ty.put_params(&map);
        (!self.too_large(&ty, t.pos)).then_some(ty)
    }

    /// Resolves an alias of module `midx` in that module (with its own type parameters).
    fn alias_resolved(&mut self, midx: usize, name: &str) -> Option<Ty> {
        let alias = self.modules[midx].aliases.get(name)?;
        let written = match &alias.state {
            State::Done(t) => return t.clone(),
            State::Pending(t) => t.clone(),
            State::Resolving => {
                let pos = alias.pos;
                let outer = core::mem::replace(&mut self.cur_mod, midx);
                self.name_error(pos, DiagCode::CyclicTypeAlias, name);
                self.cur_mod = outer;
                self.set_alias(midx, name, State::Done(None));
                return None;
            }
        };
        let params: Vec<TypeParam> = alias
            .params
            .iter()
            .map(|p| TypeParam {
                name: p.as_str().into(),
                constraints: Vec::new(),
            })
            .collect();
        self.set_alias(midx, name, State::Resolving);
        let outer_mod = core::mem::replace(&mut self.cur_mod, midx);
        let outer_params = core::mem::replace(&mut self.type_params, params);
        let ty = self.ty_from_name(&written);
        self.type_params = outer_params;
        self.cur_mod = outer_mod;
        let ty = match self.modules[midx].aliases[name].state {
            State::Done(None) => None,
            _ => ty,
        };
        self.set_alias(midx, name, State::Done(ty.clone()));
        ty
    }

    fn set_alias(&mut self, midx: usize, name: &str, state: State) {
        if let Some(a) = self.modules[midx].aliases.get_mut(name) {
            a.state = state;
        }
    }
}
