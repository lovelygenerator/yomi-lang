//! Methods called on a value (`w.describe()`): the method of the type's `impl`, or of a trait an `impl` implements for the
//! type, found from the type of the value. Hover and definition use it where no reference was recorded.

use super::completion::{
    base_type, impl_parts, inherent_impl_of, last_segment, qualify, type_home, type_of_detail,
};
use super::*;

/// The method found for `path.name`.
pub(super) struct FoundMethod {
    /// The declaration shown (the method written in the `impl`, or the trait's method).
    pub shown: usize,
    /// Where the code that runs is declared: the written method, or, for a delegating `impl`, the method of the field's
    /// type (the trait's method when that is not found).
    pub target: usize,
    /// For a delegating `impl`: the `impl` (`impl Describe for W by self.inner`).
    pub delegated: Option<String>,
}

impl Workspace {
    /// The module that a path of modules written in `module` names (`story::ch1`, `facade::inner`).
    pub(super) fn module_at_path(&mut self, module: &str, path: &str) -> Option<String> {
        let snap = self.snapshot();
        let known = |m: &str| snap.files.iter().any(|f| f.is_module() && f.module == m);
        snap.analysis.module_of_path(module, path, &known)
    }

    /// The method called as `word` (`w.describe`, `w.inner.describe`) at `col` of a line of the module, when the
    /// position is on the method's name.
    pub(super) fn method_at(
        &mut self,
        module: &str,
        line: u32,
        col: u32,
        word: &str,
    ) -> Option<FoundMethod> {
        let (path, name) = word.rsplit_once('.')?;
        let text = self
            .snapshot()
            .file_of_module(module)?
            .line(line)
            .to_string();
        // The position must be on the name after the last `.`
        let chars: Vec<char> = text.chars().collect();
        let at = (col as usize).saturating_sub(1).min(chars.len());
        let dot = (0..at).rev().find(|&i| !is_name_char(chars[i]))?;
        if chars[dot] != '.' {
            return None;
        }
        let ty = self.type_of_path(module, line, path)?;
        self.method_of_type(module, &ty, name, 0)
    }

    fn method_of_type(
        &mut self,
        module: &str,
        ty: &str,
        name: &str,
        depth: usize,
    ) -> Option<FoundMethod> {
        let packages = self.package_paths();
        let snap = self.snapshot();
        let symbols = &snap.analysis.symbols;
        let base = base_type(ty);
        let (home, ty_name) = type_home(snap, &packages, module, base);
        // A method of an inherent `impl` of the type
        if let Some(id) = symbols.iter().position(|s| {
            s.kind == SymbolKind::Method
                && s.module == home
                && s.name == name
                && s.container
                    .as_deref()
                    .is_some_and(|c| inherent_impl_of(c) == Some(ty_name.as_str()))
        }) {
            return Some(FoundMethod {
                shown: id,
                target: id,
                delegated: None,
            });
        }
        for im in symbols.iter().filter(|s| s.kind == SymbolKind::Impl) {
            let Some((tr, target)) = impl_parts(&im.name) else {
                continue;
            };
            let target = base_type(target);
            let same = target == base
                || (im.module != module && format!("{}::{target}", im.module) == base)
                || (im.module == home && target == ty_name);
            if !same {
                continue;
            }
            // Written in the `impl`
            if let Some(id) = symbols.iter().position(|s| {
                s.kind == SymbolKind::Method
                    && s.module == im.module
                    && s.name == name
                    && s.container.as_deref() == Some(im.name.as_str())
            }) {
                return Some(FoundMethod {
                    shown: id,
                    target: id,
                    delegated: None,
                });
            }
            let (trait_module, trait_name) = match tr.rsplit_once("::") {
                Some((m, t)) => match snap
                    .files
                    .iter()
                    .find(|f| f.module == m || last_segment(&f.module) == m)
                {
                    Some(f) => (f.module.clone(), t),
                    None => continue,
                },
                None => (im.module.clone(), tr),
            };
            let Some(trait_method) = symbols.iter().position(|s| {
                s.kind == SymbolKind::Method
                    && s.module == trait_module
                    && s.name == name
                    && s.container.as_deref() == Some(trait_name)
            }) else {
                continue;
            };
            let field = im
                .detail
                .split_once(" by self.")
                .map(|(_, f)| f.to_string());
            let Some(field) = field else {
                return Some(FoundMethod {
                    shown: trait_method,
                    target: trait_method,
                    delegated: None,
                });
            };
            // The type of the field, then its method of the same name
            let impl_module = im.module.clone();
            let delegated = Some(im.detail.clone());
            let field_ty = symbols.iter().find_map(|s| {
                (s.kind == SymbolKind::Field
                    && s.module == impl_module
                    && s.container.as_deref() == Some(target)
                    && s.name == field)
                    .then(|| {
                        type_of_detail(&s.detail)
                            .map(|t| qualify(snap, &packages, (&impl_module, module), t))
                    })
                    .flatten()
            });
            let inner = match field_ty {
                Some(t) if depth < 8 => self.method_of_type(module, &t, name, depth + 1),
                _ => None,
            };
            return Some(FoundMethod {
                shown: trait_method,
                target: inner.map_or(trait_method, |f| f.target),
                delegated,
            });
        }
        None
    }
}
