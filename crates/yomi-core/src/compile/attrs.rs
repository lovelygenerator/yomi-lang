//! `#[deprecated]` and `#[non_exhaustive]` (`spec/language/03-items/README.md`): which declarations have them, the warning
//! for using a deprecated one, and the checks of `non_exhaustive` types outside their crate.

use crate::prelude::*;

use super::model::{Compiler, RetTy};
use crate::diag::{DiagArg, DiagCode};
use crate::syntax::ast::{AttrTarget, Deprecation, ItemAttrs, Pos};

/// The variant that [`Compiler::exhaust_types`] adds (no pattern can name it).
pub(super) const HIDDEN_VARIANT: &str = "$non_exhaustive";

/// A missing pattern as written for `non_exhaustive_match`: the variant no pattern can name is `_`.
pub(super) fn hide_variant(p: String) -> String {
    if !p.contains(HIDDEN_VARIANT) {
        return p;
    }
    let mut out = String::new();
    let mut rest = p.as_str();
    while let Some(i) = rest.find(HIDDEN_VARIANT) {
        // Drop the path before it (`game::Mood::`)
        let head = &rest[..i];
        let keep = head
            .rfind(|c: char| !(crate::base::ident::is_ident_continue(c) || c == ':'))
            .map_or(0, |j| {
                j + head[j..].chars().next().map_or(1, char::len_utf8)
            });
        out.push_str(&head[..keep]);
        out.push('_');
        rest = &rest[i + HIDDEN_VARIANT.len()..];
    }
    out.push_str(rest);
    out
}

/// What a use of a declaration resolves to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum DepKey {
    Fn(u32),
    Label(u32),
    Type(u32),
    Trait(usize),
    Global(u32),
    /// A `const` (or an associated one) by its module and name (`Type::NAME` for an associated one).
    Const(usize, String),
    Alias(usize, String),
    /// A method of a trait (the trait without its type arguments, and the method's name).
    TraitMethod(usize, String),
}

/// A declaration written with `#[deprecated]`: its path and what the attribute wrote.
#[derive(Debug, Clone)]
pub(super) struct DepInfo {
    pub(super) path: String,
    pub(super) d: Deprecation,
}

/// A `#[test]` `fn` or label.
#[derive(Debug, Clone, Copy)]
pub(super) struct TestDecl {
    pub module: usize,
    pub pos: Pos,
    /// The index of the `fn` or label in the program.
    pub flat: u32,
    pub label: bool,
    pub seed: u64,
}

impl Compiler<'_> {
    /// Keeps the attributes written in module `m` (before its declarations are registered).
    pub(super) fn keep_attrs(&mut self, m: usize, attrs: &[ItemAttrs]) {
        for a in attrs {
            self.dep_spans
                .entry(m)
                .or_default()
                .push((a.span.0.line, a.span.1.line));
            self.item_attrs.insert((m, a.target.clone()), a.clone());
        }
    }

    /// Notes that the declaration `target` of the current module is what `key` resolves to (when it has attributes).
    pub(super) fn note_attrs(&mut self, target: AttrTarget, key: DepKey) {
        let m = self.cur_mod;
        self.note_attrs_of(m, target, key);
    }

    pub(super) fn note_attrs_of(&mut self, m: usize, target: AttrTarget, key: DepKey) {
        let Some(a) = self.item_attrs.get(&(m, target.clone())) else {
            return;
        };
        if a.non_exhaustive
            && let DepKey::Type(idx) = key
        {
            self.non_exhaustive.insert(idx, m);
        }
        if let Some(d) = a.deprecated.clone() {
            let item = match &target {
                AttrTarget::Item(n) => n.clone(),
                AttrTarget::Member(owner, n) => format!("{owner}::{n}"),
            };
            let path = format!("{}::{item}", self.modules[m].name);
            self.deprecated.insert(key, DepInfo { path, d });
        }
    }

    /// Records `f` (the `fn`, or the label when `label`, `flat` of the current module) as a test when it has `#[test]`,
    /// after checking its form (`invalid_test_fn`).
    pub(super) fn note_test(&mut self, f: &crate::syntax::ast::LabelDecl, flat: u32, label: bool) {
        let m = self.cur_mod;
        let Some(seed) = self
            .item_attrs
            .get(&(m, AttrTarget::Item(f.name.clone())))
            .and_then(|a| a.test)
        else {
            return;
        };
        let reason = if f.const_fn.is_some() {
            Some("const")
        } else if !f.type_params.is_empty() {
            Some("type_params")
        } else if !f.params.is_empty() {
            Some("params")
        } else if f.ret.is_some() {
            Some("return")
        } else if f.yields.is_some() {
            Some("yields")
        } else {
            None
        };
        match reason {
            Some(reason) => self.error(
                f.pos,
                DiagCode::InvalidTestFn,
                vec![
                    ("name", DiagArg::Str(f.name.clone())),
                    ("reason", DiagArg::Str(reason.to_string())),
                ],
            ),
            None => self.tests.push(TestDecl {
                module: m,
                pos: f.pos,
                flat,
                label,
                seed,
            }),
        }
    }

    /// Whether the label has `#[history(local)]` and `#[explore(skip)]`, after checking that the values a skipped label
    /// can return can be listed (`explore_skip_return`).
    pub(super) fn label_attrs(
        &mut self,
        l: &crate::syntax::ast::LabelDecl,
        ret: &RetTy,
    ) -> (bool, bool) {
        let key = (self.cur_mod, AttrTarget::Item(l.name.clone()));
        let Some(a) = self.item_attrs.get(&key) else {
            return (false, false);
        };
        let (local_history, skip) = (a.local_history, a.explore_skip);
        let find = |name: &str| crate::value::find_type(&self.types, name);
        let unlisted = match ret {
            RetTy::Ty(ty) if crate::value::values_of(ty, find).is_none() => Some(ty.name()),
            RetTy::Never => Some("!".to_string()),
            _ => None,
        };
        if skip && let Some(ty) = unlisted {
            self.error(
                l.pos,
                DiagCode::ExploreSkipReturn,
                vec![
                    ("name", DiagArg::Str(l.name.clone())),
                    ("type", DiagArg::Str(ty)),
                ],
            );
        }
        (local_history, skip)
    }

    /// The warning `deprecated_item` for a use (at `pos` of the current module) of what `key` resolves to, when it is
    /// deprecated. Not inside the deprecated declarations themselves, and once for each position.
    pub(super) fn deprecated_use(&mut self, key: &DepKey, pos: Pos) {
        if self.deprecated.is_empty() {
            return;
        }
        let Some(info) = self.deprecated.get(key) else {
            return;
        };
        let m = self.cur_mod;
        if self
            .dep_spans
            .get(&m)
            .is_some_and(|spans| spans.iter().any(|&(a, b)| a <= pos.line && pos.line < b))
        {
            return;
        }
        if !self.dep_reported.insert((m, pos)) {
            return;
        }
        let mut args = vec![("name", DiagArg::Str(info.path.clone()))];
        if let Some(n) = &info.d.note {
            args.push(("note", DiagArg::Str(n.clone())));
        }
        if let Some(s) = &info.d.since {
            args.push(("since", DiagArg::Str(s.clone())));
        }
        self.warn(pos, DiagCode::DeprecatedItem, args);
    }

    /// The types as `match` sees them from the current module: an `enum` that is `#[non_exhaustive]` in another crate
    /// has one more variant that no pattern names (so only `_` covers it).
    pub(super) fn exhaust_types(&self) -> alloc::borrow::Cow<'_, [crate::value::TypeDecl]> {
        let foreign: Vec<u32> = self
            .non_exhaustive
            .keys()
            .copied()
            .filter(|&i| self.foreign_non_exhaustive(i))
            .collect();
        if foreign.is_empty() {
            return alloc::borrow::Cow::Borrowed(&self.types);
        }
        let mut types = self.types.clone();
        for i in foreign {
            if let crate::value::TypeKind::Enum { variants } = &mut types[i as usize].kind {
                variants.push(crate::value::VariantDecl {
                    name: HIDDEN_VARIANT.into(),
                    args: Vec::new(),
                    fields: None,
                });
            }
        }
        alloc::borrow::Cow::Owned(types)
    }

    /// Whether type `idx` is `#[non_exhaustive]` and declared in another crate than the current module's.
    pub(super) fn foreign_non_exhaustive(&self, idx: u32) -> bool {
        self.non_exhaustive
            .get(&idx)
            .is_some_and(|&owner| self.crate_root(owner) != self.crate_root(self.cur_mod))
    }

    /// The methods of `impl`s of a trait whose declaration of the method is `#[deprecated]` are deprecated too (a call
    /// resolves to the `impl`'s `fn`).
    pub(super) fn mark_deprecated_trait_methods(&mut self) {
        if self.item_attrs.is_empty() {
            return;
        }
        let mut found = Vec::new();
        for imp in &self.impls {
            let mut t = imp.trait_idx;
            while let Some((base, _)) = &self.traits[t].base {
                t = *base;
            }
            let tr = &self.traits[t];
            let short = tr.name.rsplit("::").next().unwrap_or(&tr.name).to_string();
            for (m, flat) in &imp.methods {
                let target = AttrTarget::Member(short.clone(), m.clone());
                if let Some(d) = self
                    .item_attrs
                    .get(&(tr.module, target))
                    .and_then(|a| a.deprecated.clone())
                {
                    let path = format!("{}::{m}", tr.name);
                    found.push((DepKey::Fn(*flat), DepInfo { path, d }));
                }
            }
        }
        for (t, tr) in self.traits.iter().enumerate() {
            if tr.base.is_some() {
                continue;
            }
            let short = tr.name.rsplit("::").next().unwrap_or(&tr.name);
            for m in &tr.methods {
                let target = AttrTarget::Member(short.to_string(), m.name.clone());
                if let Some(d) = self
                    .item_attrs
                    .get(&(tr.module, target))
                    .and_then(|a| a.deprecated.clone())
                {
                    let path = format!("{}::{}", tr.name, m.name);
                    found.push((DepKey::TraitMethod(t, m.name.clone()), DepInfo { path, d }));
                }
            }
        }
        self.deprecated.extend(found);
    }

    /// The warning for a call (at `pos`) of method `name` of trait `t` (or of an instance of it) when it is deprecated.
    pub(super) fn trait_method_deprecated_use(&mut self, t: usize, name: &str, pos: Pos) {
        if self.deprecated.is_empty() {
            return;
        }
        let mut t = t;
        while let Some((base, _)) = &self.traits[t].base {
            t = *base;
        }
        self.deprecated_use(&DepKey::TraitMethod(t, name.to_string()), pos);
    }
}
