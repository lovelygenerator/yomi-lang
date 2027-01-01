//! Compilation: registering a module's declarations (import, variables, functions, labels) and resolving names.

use super::reexports::ReexportTarget;
use crate::compile::*;
use crate::syntax::ast::VisScope;

impl Compiler<'_> {
    /// The name of this module (the last word of the path; `ch1` for `story::ch1`).
    pub(in crate::compile) fn own_name(&self) -> &str {
        last_segment(&self.md().name)
    }

    /// The prefix of the full names of this module's types and traits: the package's name in a package's source
    /// (`tween::Track`), the module's name otherwise.
    pub(in crate::compile) fn decl_prefix(&self) -> String {
        self.pkg_modules
            .iter()
            .find(|(_, m)| **m == self.cur_mod)
            .map_or_else(|| self.md().name.clone(), |(p, _)| p.clone())
    }

    /// The full name of the type or trait `name` declared in the current module: `module::name`, or `crate::module::name`
    /// in a module of the scripts when a package of the module's name has a type or trait of that name (`gfx::Shape` is
    /// then the package's).
    pub(in crate::compile) fn decl_name(&self, name: &str) -> String {
        let full = crate::base::ident::join(&self.decl_prefix(), name);
        if self.package_names.contains(&full) && self.cur_package().is_none() {
            return crate::base::ident::join(crate::base::ident::SCRIPT_CRATE, &full);
        }
        full
    }

    /// Whether the type with the full name `ty` is declared in the current module.
    pub(in crate::compile) fn own_type(&self, ty: &str) -> bool {
        self.type_modules.get(ty) == Some(&self.cur_mod)
    }

    /// The package whose source the current module is (its own source or a module under it).
    pub(in crate::compile) fn cur_package(&self) -> Option<&str> {
        self.pkg_modules
            .iter()
            .find(|(_, m)| **m == self.cur_mod)
            .map(|(k, _)| crate::compile::modules::package_of(k))
    }

    /// The module of the source of the `use`d package `name` (`spec/host/03-packages.md` 3.1a), marking the `use` as
    /// used.
    pub(in crate::compile) fn pkg_source(&self, name: &str) -> Option<usize> {
        if !self.md().pkg_imports.contains(name) {
            return None;
        }
        let m = self.pkg_modules.get(name).copied()?;
        self.mark_import(name);
        Some(m)
    }

    /// Whether the source of the `use`d package `package` declares the constant `name`.
    pub(in crate::compile) fn pkg_source_has_const(&self, package: &str, name: &str) -> bool {
        self.md().pkg_imports.contains(package)
            && self
                .pkg_modules
                .get(package)
                .is_some_and(|&m| self.modules[m].consts.contains_key(name))
    }

    /// The `use`d packages that have a source, with the source's module (for looking up methods).
    pub(in crate::compile) fn source_imports(&self) -> Vec<(String, usize)> {
        self.md()
            .pkg_imports
            .iter()
            .filter_map(|p| self.pkg_modules.get(p).map(|&m| (p.clone(), m)))
            .collect()
    }

    /// Whether a name written in the script is the name of this module (which is not written in the module itself:
    /// `own_module_path`; `self::` is written instead).
    pub(in crate::compile) fn is_own_name(&self, name: &str) -> bool {
        self.module_index.contains_key(&self.md().name) && self.own_name() == name
    }

    /// Whether `name`, written as the head of a path, is `self` (this module: `self::score`).
    pub(in crate::compile) fn is_self_head(&self, name: &str) -> bool {
        name == "self"
    }

    /// The index of the module whose path ends with the word `name` (whether `use`d or not).
    pub(in crate::compile) fn module_named(&self, name: &str) -> Option<usize> {
        self.module_last.get(name).copied()
    }

    /// The index of this module or an `use`d module (no diagnostics).
    /// The module's own name gives this module too (reported as `own_module_path` where the path is compiled).
    pub(in crate::compile) fn peek_module(&self, name: &str) -> Option<usize> {
        if name.contains("::") && !self.md().imports.contains_key(name) {
            return self.peek_module_path(name);
        }
        if self.is_self_head(name) {
            return Some(self.cur_mod);
        }
        let found = self.md().imports.get(name).copied();
        if found.is_some() {
            self.mark_import(name);
            return found;
        }
        (self.is_own_name(name)
            && !self.md().pkg_imports.contains(name)
            && !crate::syntax::keywords::is_builtin_type_name(name))
        .then_some(self.cur_mod)
    }

    /// Reports `own_module_path` (once per place) when `head`, the start of a path written at `pos` (`main` or
    /// `main::Item`), is this module's own name and nothing else takes the name (an `use`, a variable, a type, a trait or a
    /// namespace of the host: `@agent::request()` in `agent`). A built-in type name means the built-in type (`fixed::MAX` in
    /// `fixed`).
    pub(in crate::compile) fn check_own_head(&mut self, head: &str, pos: Pos) {
        let head = head.split("::").next().unwrap_or(head);
        if !self.is_own_name(head)
            || crate::syntax::keywords::is_builtin_type_name(head)
            || self.md().imports.contains_key(head)
            || self.md().pkg_imports.contains(head)
            || self.md().bad_imports.contains(head)
            || self.var_exists(head)
            || self.md().type_map.contains_key(head)
            || self.md().trait_map.contains_key(head)
            || self.registry.has_namespace(head)
            || self.registry.has_command_namespace(head)
        {
            return;
        }
        if self.own_paths.insert((self.cur_mod, pos)) {
            self.name_error(pos, DiagCode::OwnModulePath, head);
        }
    }

    /// Marks the `use` with the script name (the name used by the `use`) as used.
    pub(in crate::compile) fn mark_import(&self, name: &str) {
        self.used_imports
            .borrow_mut()
            .insert((self.cur_mod, name.to_string()));
    }

    /// Marks the item `use`s (`use module::name` without `pub`) whose name the module's source writes as used. A name
    /// brought in this way is reached from many places (calls, types, patterns, quote lines…), so the source is read
    /// instead: the name counts when it is written outside comments, not right after `.` or after `::` (other than
    /// `self::`), and on an `use` line only as the head of a path (`use Color::Red`).
    pub(in crate::compile) fn mark_item_uses_written(&self, sources: &[(&str, &str)]) {
        let mut names: HashMap<usize, HashSet<String>> = HashMap::default();
        for site in self.import_sites.iter().filter(|s| s.item) {
            if self
                .used_imports
                .borrow()
                .contains(&(site.module, site.local.clone()))
            {
                continue;
            }
            let Some((_, source)) = sources.get(site.module) else {
                continue;
            };
            let written = names
                .entry(site.module)
                .or_insert_with(|| names_written(source));
            if written.contains(&site.local) {
                self.used_imports
                    .borrow_mut()
                    .insert((site.module, site.local.clone()));
            }
        }
    }

    /// Warnings for unused `use`s (not for the REPL).
    pub(in crate::compile) fn warn_unused_imports(&mut self) {
        if self.repl.is_some() {
            return;
        }
        let sites = core::mem::take(&mut self.import_sites);
        for site in sites {
            if self
                .used_imports
                .borrow()
                .contains(&(site.module, site.local.clone()))
            {
                continue;
            }
            self.cur_mod = site.module;
            self.warn(
                site.pos,
                DiagCode::UnusedImport,
                vec![("name", s(&site.path))],
            );
        }
    }

    /// Adds to each `unknown_name` in a label the label that jumps to it with a variable of that name (the variable is
    /// gone after the `jump`).
    pub(in crate::compile) fn hint_jumped_names(&mut self) {
        for (at, flat, name) in core::mem::take(&mut self.unknown_in_labels) {
            let from = (self.jump_locals.iter())
                .find(|(to, _, names)| *to == flat && names.contains(&name))
                .map(|(_, from, _)| from.clone());
            // A trial compile may have removed the diagnostic
            if let Some(from) = from
                && let Some(d) = self.diags.get_mut(at)
                && d.code == DiagCode::UnknownName
                && d.arg_str("name") == Some(&name[..])
                && d.arg_str("jumped_from").is_none()
            {
                d.args.push(("jumped_from", s(&from)));
            }
        }
    }

    /// Warnings for `let` variables that are never read, in the order of declaration.
    pub(in crate::compile) fn warn_unused_variables(&mut self) {
        for (m, pos, name) in core::mem::take(&mut self.unused_vars) {
            self.cur_mod = m;
            self.warn(pos, DiagCode::UnusedVariable, vec![("name", s(&name))]);
        }
    }

    /// Whether the `use` `imp` (of `path`) brings in the same thing by the same name as an earlier one, and one of the two
    /// is in a lowered block embedding, whose converter does not know the rest of the file.
    fn repeats_use(&self, ast: &Module, imp: &crate::syntax::ast::Import, path: &str) -> bool {
        ast.imports
            .iter()
            .take_while(|p| !core::ptr::eq(*p, imp))
            .any(|p| {
                (p.lowered || imp.lowered)
                    && p.local == imp.local
                    && p.reexport == imp.reexport
                    && self.use_target(&p.path) == path
            })
    }

    /// Registers `use`s (done for all modules before type declarations).
    pub(in crate::compile) fn declare_imports(&mut self, ast: &Module) {
        for imp in &ast.imports {
            let local = &imp.local;
            // `self::`, `super::` and `crate::` are read from this module; the path as written stays for messages
            let path = self.use_target(&imp.path);
            if self.repeats_use(ast, imp, &path) {
                continue;
            }
            let site = |c: &Self, local: &str| ImportSite {
                module: c.cur_mod,
                local: local.to_string(),
                path: imp.path.clone(),
                pos: imp.pos,
                item: false,
            };
            let std_const = path
                .strip_prefix(crate::compile::expr::std_names::FLOAT_CONSTS_PATH)
                .and_then(|rest| match rest.strip_prefix("::") {
                    None if rest.is_empty() => Some(None),
                    Some(c) if crate::compile::expr::std_names::float_const(c).is_some() => {
                        Some(Some(c.to_string()))
                    }
                    _ => None,
                });
            let passed_on =
                self.module_reexports.contains_key(&path) && !self.module_index.contains_key(&path);
            // A command of a package (`use std::text::len`, `use facade::len`), found with the re-exports
            let command = (std_const.is_none()
                && !self.module_index.contains_key(&path)
                && self.package_path(&path).is_none()
                && !passed_on)
                .then(|| {
                    self.command_reexports
                        .iter()
                        .find(|r| r.owner == self.cur_mod && r.local == *local)
                        .map(|r| (r.package.clone(), r.command.clone()))
                })
                .flatten();
            let item = std_const.is_none()
                && command.is_none()
                && !self.module_index.contains_key(&path)
                && self.package_path(&path).is_none()
                && !passed_on
                && self.item_use_source(&path).is_some();
            if imp.reexport.is_some() && std_const == Some(None) {
                // A module's item, a module, a package, a variant or a constant of `std::f64::consts` can be re-exported;
                // not `std::f64::consts` itself (it is not a module)
                self.error(
                    imp.decl_at,
                    DiagCode::PubNotAllowed,
                    vec![("what", s("reexport"))],
                );
            }
            if self.md().imports.contains_key(local)
                || self.md().pkg_imports.contains(local)
                || self.md().std_consts.contains_key(local)
                || self.md().globs.named.contains(local)
                || self.md().command_uses.contains_key(local)
            {
                self.name_error(imp.pos, DiagCode::DuplicateImport, local);
            } else if crate::syntax::keywords::is_builtin_type_name(local) {
                // The name would hide the built-in type (`fixed::MAX`): give another name with `as`
                self.error(
                    imp.pos,
                    DiagCode::ImportHidesBuiltinType,
                    vec![("name", s(local)), ("path", s(&imp.path))],
                );
                self.md_mut().bad_imports.insert(local.clone());
            } else if let Some(c) = std_const {
                if c.is_some()
                    && let Some(scope) = &imp.reexport
                {
                    let vis = scope.as_ref().map(|sc| self.resolve_scope(sc, imp.decl_at));
                    self.md_mut()
                        .std_reexports
                        .push((local.clone(), Some(vis), imp.decl_at));
                }
                if c.is_some() && imp.reexport.is_none() {
                    self.md_mut()
                        .std_const_uses
                        .insert(local.clone(), imp.decl_at);
                }
                self.md_mut().std_consts.insert(local.clone(), c);
                let st = site(self, local);
                if imp.reexport.is_none() {
                    self.import_sites.push(st);
                }
            } else if let Some(&i) = self.module_index.get(&path) {
                self.md_mut().imports.insert(local.clone(), i);
                let st = site(self, local);
                if imp.reexport.is_none() {
                    self.import_sites.push(st);
                }
            } else if let Some(pkg) = self.package_path(&path) {
                if imp.aliased {
                    self.name_error(imp.pos, DiagCode::PackageAlias, &imp.path);
                } else {
                    self.md_mut().pkg_imports.insert(pkg.to_string());
                    let st = site(self, pkg);
                    if imp.reexport.is_none() {
                        self.import_sites.push(st);
                    }
                }
            } else if let Some(found) = command {
                // Kept from the current module by the module that passes it on: reported, and still brought in
                if let Some((_, _, Some(decl))) = self.command_path(&path)
                    && !self.sees_every_item()
                {
                    let leaf = path.rsplit("::").next().unwrap_or(&path);
                    let written = format!("{}::{leaf}", self.modules[decl.0].name);
                    self.private_item_error(imp.pos, &written, Some(decl));
                }
                self.md_mut().command_uses.insert(local.clone(), found);
                let st = site(self, local);
                if imp.reexport.is_none() {
                    self.import_sites.push(st);
                }
            } else if passed_on {
                self.declare_reexported_use(imp, &path);
            } else if item {
                self.declare_item_use(imp, &path);
            } else if !self.declare_variant_use(imp, &path) {
                let reason = if self.use_parent_exists(&path) {
                    "item"
                } else {
                    "module"
                };
                self.unknown_module(&imp.path, imp.pos, true, reason);
                self.md_mut().bad_imports.insert(local.clone());
            }
        }
        self.declare_globs(&ast.globs);
    }

    /// The path of an `use` with a leading `self::`, `super::` or `crate::` read from the current module (`self::token`
    /// in `parser` is `parser::token`). Other paths are returned as written.
    pub(in crate::compile) fn use_target(&self, path: &str) -> String {
        let mut segs = path.split("::").peekable();
        if !matches!(segs.peek(), Some(&("self" | "super" | "crate"))) {
            return path.to_string();
        }
        let m = self.modules[self.cur_mod].name.clone();
        let root = self.crate_root(self.cur_mod);
        let mut cur = m;
        let mut first = true;
        let mut out: Vec<&str> = Vec::new();
        for seg in segs {
            match seg {
                "crate" if first => cur = root.clone(),
                "self" if first => {}
                "super" if out.is_empty() => {
                    if cur == root {
                        // Above the crate's root: leave the path as written (it names no module)
                        return path.to_string();
                    }
                    cur = cur
                        .rsplit_once("::")
                        .map_or(String::new(), |(a, _)| a.to_string());
                }
                _ => out.push(seg),
            }
            first = false;
        }
        let rest = out.join("::");
        match (cur.is_empty(), rest.is_empty()) {
            (true, _) => rest,
            (false, true) => cur,
            (false, false) => format!("{cur}::{rest}"),
        }
    }

    /// Whether the part of an `use` path before its last word names a module, a package or `std::f64::consts`.
    pub(in crate::compile) fn use_parent_exists(&self, path: &str) -> bool {
        path.rsplit_once("::").is_some_and(|(parent, _)| {
            self.module_by_path(parent).is_some()
                || self.module_reexports.contains_key(parent)
                || self.package_path(parent).is_some()
                || parent == crate::compile::expr::std_names::FLOAT_CONSTS_PATH
        })
    }

    /// If the path of an `use` points to a package, its name. Packages with a namespace are `namespace::name` (standard
    /// packages are `std::name`); other packages (and namespaces in which the host declared variables or types) are `name`.
    pub(in crate::compile) fn package_path<'p>(&self, path: &'p str) -> Option<&'p str> {
        match path.split_once("::") {
            Some((ns, name)) if !name.contains("::") => {
                (self.registry.package_namespace(name) == Some(ns)).then_some(name)
            }
            Some(_) => None,
            None => (self.registry.has_namespace(path)
                && self.registry.package_namespace(path).is_none())
            .then_some(path),
        }
    }

    /// Whether the name collides with a variable or label of this module, or an `use`d module.
    pub(in crate::compile) fn declared_here(&self, name: &str) -> bool {
        let m = self.md();
        // A name an `use path::name` brought in is the module's (as with `use Type::Variant`)
        if m.globs.named.contains(name) {
            return true;
        }
        // A name a `use path::*` brought in can be declared again (the declaration hides it)
        if m.globs.provided.contains(name) {
            return self.repl_has_var(name);
        }
        self.repl_has_var(name)
            || m.global_map.contains_key(name)
            || m.label_map.contains_key(name)
            || m.fn_map.contains_key(name)
            || m.imports.contains_key(name)
            || m.pkg_imports.contains(name)
            || m.globs.named.contains(name)
            || m.identities.contains_key(name)
            || m.type_map.contains_key(name)
            || m.trait_map.contains_key(name)
            || m.aliases.contains_key(name)
            || m.consts.contains_key(name)
            || self.package_has(name)
    }

    /// In a package's source, whether the package registered a command or type named `name` (the source's declarations
    /// share the package's names).
    fn package_has(&self, name: &str) -> bool {
        let prefix = self.decl_prefix();
        self.pkg_modules.get(&prefix) == Some(&self.cur_mod)
            && (self
                .registry
                .find_command(&format!("{prefix}::{name}"))
                .is_some()
                || self.registry_type_index(&prefix, name).is_some())
    }

    /// Decides the parameter and return types of a label (emits diagnostics if type names are invalid).
    pub(in crate::compile) fn signature(&mut self, l: &LabelDecl) -> Sig {
        let outer = self.enter_type_params(&l.type_params, true);
        let params: Vec<Option<Ty>> = l.params.iter().map(|p| self.ty_from_name(&p.ty)).collect();
        let names = l.params.iter().map(|p| p.name.clone()).collect();
        let mut defaults = Vec::with_capacity(l.params.len());
        let mut literal_defaults = Vec::new();
        let mut seen_default = false;
        for (i, (p, ty)) in l.params.iter().zip(&params).enumerate() {
            // A number literal for a parameter whose type is a type parameter is read where the call is
            if let (Some(e), Some(Ty::Param(name))) = (&p.default, ty)
                && l.type_params.iter().any(|tp| *tp.name == **name)
                && p.mut_ref.is_none()
                && crate::compile::expr::is_number_literal(e)
                && let Some(v) = self.const_value(e, None)
            {
                literal_defaults.resize(i, None);
                literal_defaults.push(Some(e.clone()));
                defaults.push(Some(v));
                seen_default = true;
                continue;
            }
            // If a default value is invalid (a diagnostic was emitted), fill in the default value of the type (so that calls do not
            // also report missing arguments)
            let value = match (&p.default, ty) {
                (Some(e), Some(ty)) => match self.const_value(e, Some(ty)) {
                    Some(v) if v.matches_in(ty, &self.types) => Some(v),
                    Some(v) => {
                        self.type_mismatch(e.pos(), &ty.name(), &v.ty().name());
                        Some(self.default_const(ty, e.pos()))
                    }
                    None => Some(self.default_const(ty, e.pos())),
                },
                (Some(_), None) => Some(Value::Unit),
                (None, _) => None,
            };
            if let (Some(_), Some(at)) = (&p.default, p.mut_ref) {
                self.error(at, DiagCode::InvalidMutRef, vec![("what", s("default"))]);
            }
            if p.default.is_some() {
                seen_default = true;
            } else if seen_default {
                self.error(
                    p.pos,
                    DiagCode::RequiredAfterDefault,
                    vec![("name", s(&l.name)), ("arg", s(&p.name))],
                );
            }
            defaults.push(value);
        }
        let ret = match &l.ret {
            None => RetTy::None,
            Some(t) if t.name == "!" => RetTy::Never,
            Some(t) => match self.ty_from_name(t) {
                Some(ty) => RetTy::Ty(ty),
                None => RetTy::Bad,
            },
        };
        let yields = l
            .yields
            .as_ref()
            .map(|ts| ts.iter().map(|t| self.ty_from_name(t)).collect());
        let type_params = core::mem::replace(&mut self.type_params, outer);
        // Resolved outside the type parameters, so that a default names a type of its own
        let mut type_defaults = Vec::new();
        if l.type_params.iter().any(|tp| tp.default.is_some()) {
            type_defaults = l
                .type_params
                .iter()
                .map(|tp| tp.default.as_ref().and_then(|d| self.ty_from_name(d)))
                .collect();
            // The constraints can name the parameters (`T: Mul<T, Output = T> = float`)
            let map: Vec<(String, Ty)> = type_params
                .iter()
                .zip(&type_defaults)
                .filter_map(|(tp, d)| Some((tp.name.to_string(), d.clone()?)))
                .collect();
            for ((tp, d), ast) in type_params.iter().zip(&type_defaults).zip(&l.type_params) {
                if let Some(d) = d {
                    let tp = self.decided_bounds(tp, &map);
                    self.check_bounds(&tp, d, ast.pos, &map);
                }
            }
        }
        let muts = if l.params.iter().any(|p| p.mut_ref.is_some()) {
            l.params.iter().map(|p| p.mut_ref.is_some()).collect()
        } else {
            Vec::new()
        };
        Sig {
            params,
            names,
            defaults,
            ret,
            type_params,
            yields,
            muts,
            type_defaults,
            literal_defaults,
        }
    }

    /// Registers a module's `use`s, variables and labels in the order written. For duplicate names, reports the one written
    /// later. `label_base` is the sequential number, across the whole program, of this module's first label.
    pub(in crate::compile) fn declare(&mut self, ast: &Module, label_base: usize, fn_base: usize) {
        enum Decl<'x> {
            Var(&'x VarDecl),
            Label(usize, &'x LabelDecl),
            Fn(usize, &'x LabelDecl),
            Identity(&'x IdentityDecl),
        }
        let mut order: Vec<(Pos, Decl)> = Vec::new();
        order.extend(ast.vars.iter().map(|v| (v.pos, Decl::Var(v))));
        order.extend(ast.identities.iter().map(|d| (d.pos, Decl::Identity(d))));
        order.extend(
            ast.labels
                .iter()
                .enumerate()
                .map(|(i, l)| (l.pos, Decl::Label(i, l))),
        );
        order.extend(
            ast.fns
                .iter()
                .enumerate()
                .map(|(i, f)| (f.pos, Decl::Fn(i, f))),
        );
        if ast.repl_order.is_empty() {
            order.sort_by_key(|(p, _)| (p.line, p.col));
        } else {
            // The REPL module gathers declarations from multiple inputs (positions are per input). Order them by declaration
            let rank = |kind: u8, i: usize| {
                ast.repl_order
                    .iter()
                    .position(|&(k, j)| k == kind && j == i)
                    .unwrap_or(usize::MAX)
            };
            let mut ranked: Vec<(usize, (Pos, Decl))> = Vec::new();
            let mut ids = 0;
            let mut labels = 0;
            let mut fns = 0;
            for (p, d) in order {
                let r = match &d {
                    Decl::Var(_) => 0,
                    Decl::Identity(_) => {
                        ids += 1;
                        rank(1, ids - 1)
                    }
                    Decl::Fn(..) => {
                        fns += 1;
                        rank(2, fns - 1)
                    }
                    Decl::Label(..) => {
                        labels += 1;
                        rank(3, labels - 1)
                    }
                };
                ranked.push((r, (p, d)));
            }
            ranked.sort_by_key(|(r, _)| *r);
            order = ranked.into_iter().map(|(_, x)| x).collect();
        }
        for (_, d) in order {
            match d {
                Decl::Var(v) => self.declare_var(v),
                Decl::Identity(d) => {
                    if self.declared_here(&d.name) {
                        self.name_error(d.pos, DiagCode::DuplicateName, &d.name);
                    } else {
                        self.md_mut()
                            .identities
                            .insert(d.name.clone(), d.display.clone());
                    }
                }
                Decl::Label(i, l) => {
                    let flat = label_base + i;
                    for at in l.params.iter().filter_map(|p| p.mut_ref) {
                        self.error(at, DiagCode::InvalidMutRef, vec![("what", s("label"))]);
                    }
                    let mut sig = self.signature(l);
                    sig.muts.clear();
                    self.sigs[flat] = sig;
                    if self.declared_here(&l.name) {
                        self.name_error(l.pos, DiagCode::DuplicateName, &l.name);
                        continue;
                    }
                    self.md_mut().label_map.insert(l.name.clone(), flat as u32);
                    self.note_attrs(
                        crate::syntax::ast::AttrTarget::Item(l.name.clone()),
                        crate::compile::attrs::DepKey::Label(flat as u32),
                    );
                    self.note_test(l, flat as u32, true);
                }
                Decl::Fn(i, f) => {
                    let flat = fn_base + i;
                    self.fn_sigs[flat] = match self.const_fn_sigs.remove(&(flat as u32)) {
                        Some(sig) => sig,
                        None => self.signature(f),
                    };
                    // The methods of traits and `impl`s are called by their traits, not by name
                    if f.name.contains('.') {
                        continue;
                    }
                    // A name cannot be the same as a command (calls of `@name(...)` would become confusing)
                    let command = self.registry.find_command(&f.name).is_some()
                        || self.registry.command_id(&f.name).is_some();
                    if self.declared_here(&f.name) || command {
                        self.name_error(f.pos, DiagCode::DuplicateName, &f.name);
                        continue;
                    }
                    self.warn_if_builtin(&f.name, f.pos);
                    self.md_mut().fn_map.insert(f.name.clone(), flat as u32);
                    self.note_attrs(
                        crate::syntax::ast::AttrTarget::Item(f.name.clone()),
                        crate::compile::attrs::DepKey::Fn(flat as u32),
                    );
                    self.note_test(f, flat as u32, false);
                    if f.infix.is_some() {
                        self.declare_infix(f, flat as u32);
                    }
                }
            }
        }
    }

    /// Checks the type and initial value (a constant) of `save var` / `persistent var` declarations and registers them in the
    /// module.
    pub(in crate::compile) fn declare_var(&mut self, v: &VarDecl) {
        let ty = self.ty_from_name(&v.ty);
        let what = if v.persistent { "persistent" } else { "var" };
        let ty = self.saveable(ty, v.ty.pos, what);
        // If the type is invalid, a diagnostic was emitted. The initial value is not checked (diagnostics about being unable to
        // decide the type of `[]` or `map {}` would cascade)
        let lambda = crate::compile::stmt::assign::written_lambda(&v.init);
        let init = match (&ty, lambda) {
            (Some(t), Some(at)) => {
                self.fn_not_saveable(t, "lambda", at);
                None
            }
            (Some(t), None) => self.const_value(&v.init, Some(t)),
            (None, _) => None,
        };
        if self.declared_here(&v.name) {
            self.name_error(v.pos, DiagCode::DuplicateName, &v.name);
            return;
        }
        self.warn_if_builtin(&v.name, v.pos);
        let Some(ty) = ty else {
            // The type is invalid. Do not report "undeclared" when it is used.
            self.md_mut().poisoned.insert(v.name.clone());
            return;
        };
        let value = match init {
            Some(init) if init.matches_in(&ty, &self.types) => init,
            Some(init) => {
                self.type_mismatch(v.init.pos(), &ty.name(), &init.ty().name());
                self.default_const(&ty, v.init.pos())
            }
            None => self.default_const(&ty, v.init.pos()),
        };
        let slot = self.globals.len() as u32;
        let module = self.cur_mod as u32;
        self.md_mut()
            .global_map
            .insert(v.name.clone(), (slot, ty.clone()));
        self.note_attrs(
            crate::syntax::ast::AttrTarget::Item(v.name.clone()),
            crate::compile::attrs::DepKey::Global(slot),
        );
        self.globals.push(GlobalInfo {
            module,
            persistent: v.persistent,
            name: v.name.clone(),
            ty,
            init: value,
        });
    }

    /// The diagnostic for a module (or package) that does not exist (with candidate close names). If `full`, it is the path
    /// written in the `use` (`story::ch1`), so candidates are paths too. Otherwise, the name used in the script (the last
    /// word of the path). `reason` chooses the code: `module` (`unknown_module`), `package` (`unexpected_package`), `item`
    /// (`unknown_item`) or `enum` (`not_an_enum`).
    pub(in crate::compile) fn unknown_module(
        &mut self,
        name: &str,
        pos: Pos,
        full: bool,
        reason: &'static str,
    ) {
        if name == "Box" && reason == "module" {
            let args = vec![("what", s("box")), ("name", s("Box"))];
            return self.error(pos, DiagCode::RustOnlySyntax, args);
        }
        let mut names: Vec<String> = if full {
            self.module_index.keys().cloned().collect()
        } else {
            self.module_last.keys().cloned().collect()
        };
        for n in self.registry.namespaces() {
            // Packages with a namespace are `namespace::name` in `use`s, and `name` inside scripts
            match self.registry.package_namespace(&n) {
                Some(ns) if full => names.push(format!("{ns}::{n}")),
                _ => names.push(n),
            }
        }
        let mut found = suggest(name, names.iter().map(String::as_str));
        // When the namespace was forgotten or is another one, as in `use audio` and `use std::image`, make the package's
        // path the first candidate
        let last = name.rsplit("::").next().unwrap_or(name);
        if full && let Some(ns) = self.registry.package_namespace(last) {
            let path = format!("{ns}::{last}");
            found.retain(|f| *f != path);
            found.insert(0, path);
            found.truncate(3);
        }
        let code = match reason {
            "package" => DiagCode::UnexpectedPackage,
            "item" => DiagCode::UnknownItem,
            "enum" => DiagCode::NotAnEnum,
            _ => DiagCode::UnknownModule,
        };
        self.error(pos, code, name_args(name, found));
    }

    /// Whether the name is an `use`d module or package.
    pub(in crate::compile) fn is_import(&self, name: &str) -> bool {
        if self.md().imports.contains_key(name) || self.md().pkg_imports.contains(name) {
            self.mark_import(name);
            return true;
        }
        self.md().type_map.contains_key(name)
    }

    /// Resolves the first half of `name.` written in a script: this module, an `use`d module, or an `use`d package.
    /// If it cannot be resolved, emits a diagnostic and returns `None`.
    /// Whether `name`, written before a `.`, names something reached with `::` instead (a module, a package, or a type or
    /// trait of this module) and not a value.
    pub(in crate::compile) fn is_path_head(&self, name: &str) -> bool {
        !self.var_exists(name)
            && !self.md().poisoned.contains(name)
            && !self.md().consts.contains_key(name)
            && !self.repl_const_exists(name)
            && !self.is_identity_name(name)
            && (self.is_own_name(name)
                || self.md().imports.contains_key(name)
                || self.md().pkg_imports.contains(name)
                || self.md().bad_imports.contains(name)
                || self.module_last.contains_key(name)
                || self.registry.has_namespace(name)
                || self.md().type_map.contains_key(name)
                || self.md().trait_map.contains_key(name))
    }

    /// Reports `legacy_path_dot` for `head.member` (the old form of `head::member`).
    pub(in crate::compile) fn legacy_dot(&mut self, head: &str, member: &str, pos: Pos) {
        self.error(
            pos,
            DiagCode::LegacyPathDot,
            vec![
                ("written", s(&format!("{head}.{member}"))),
                (
                    "suggestion",
                    s(&format!("{}::{member}", head.replace('.', "::"))),
                ),
            ],
        );
    }

    pub(in crate::compile) fn resolve_target(&mut self, name: &str, pos: Pos) -> Option<Target> {
        if name.contains("::") && !self.md().imports.contains_key(name) {
            return self.resolve_module_path(name, pos).map(Target::Module);
        }
        if self.is_self_head(name) {
            return Some(Target::Module(self.cur_mod));
        }
        if let Some(&i) = self.md().imports.get(name) {
            self.mark_import(name);
            return Some(Target::Module(i));
        }
        if self.md().pkg_imports.contains(name) {
            self.mark_import(name);
            return Some(Target::Package);
        }
        if self.md().bad_imports.contains(name) {
            return None;
        }
        if self.is_own_name(name) && !crate::syntax::keywords::is_builtin_type_name(name) {
            // The module's own name is not written inside it (`self::` is); resolved to this module after the diagnostic
            if !self.own_head_quiet {
                self.check_own_head(name, pos);
            }
            return Some(Target::Module(self.cur_mod));
        }
        if self.module_last.contains_key(name) || self.registry.has_namespace(name) {
            self.module_not_imported(pos, name);
        } else {
            self.unknown_module(name, pos, false, "module");
        }
        None
    }

    /// The `use`d module `name`, or the module at a path through modules (`story::ch1`; no diagnostics).
    pub(in crate::compile) fn import_or_path(&self, name: &str) -> Option<usize> {
        if name.contains("::") && !self.md().imports.contains_key(name) {
            self.peek_module_path(name)
        } else {
            self.md().imports.get(name).copied()
        }
    }

    /// The module a word `seg` names under module `of`: a module under it (`story::ch1` for `story/ch1.yomi`), or one
    /// that `of` passes on with an `use` (`facade::inner` for `pub use inner`). The flag tells whether the current module
    /// can reach it (a module under another is always reached; one passed on, by the `use`'s visibility). A package passed
    /// on is `Err` with its name.
    pub(in crate::compile) fn module_step(
        &self,
        of: usize,
        seg: &str,
    ) -> Option<Result<(usize, bool), String>> {
        let key = format!("{}::{seg}", self.modules[of].name);
        if let Some(&i) = self.module_index.get(&key) {
            return Some(Ok((i, true)));
        }
        let r = self.module_reexports.get(&key)?;
        let visible = self.reexport_visible(self.cur_mod, r) || self.sees_every_item();
        Some(match &r.target {
            ReexportTarget::Module(i) => Ok((*i, visible)),
            ReexportTarget::Package(p) => Err(p.clone()),
        })
    }

    /// The module at a path of modules written in a script (`story::ch1`, `facade::inner`, `self::ch1`): the first word
    /// is this module or an `use`d module, each later one a module under the one before or one it passes on (no
    /// diagnostics: one that is private to the module passing it on is given too, as it is reported where the path is
    /// read; a package passed on gives `None`).
    pub(in crate::compile) fn peek_module_path(&self, path: &str) -> Option<usize> {
        let mut segs = path.split("::");
        let mut cur = self.peek_module(segs.next()?)?;
        for seg in segs {
            cur = self.module_step(cur, seg)?.ok()?.0;
        }
        Some(cur)
    }

    /// Whether `path` (two words or more) names a module through modules, whether or not the current module can reach
    /// the last ones (a package passed on counts too).
    pub(in crate::compile) fn is_module_path(&self, path: &str) -> bool {
        let mut segs = path.split("::");
        let Some(head) = segs.next() else {
            return false;
        };
        let Some(mut cur) = self.peek_module(head) else {
            return false;
        };
        let segs: Vec<&str> = segs.collect();
        for (k, seg) in segs.iter().enumerate() {
            // A type of the module before comes first (`facade::Color::Red`)
            if self.modules[cur].type_map.contains_key(*seg)
                || self.modules[cur].trait_map.contains_key(*seg)
            {
                return false;
            }
            match self.module_step(cur, seg) {
                Some(Ok((i, _))) => cur = i,
                Some(Err(_)) => return k + 1 == segs.len(),
                None => return false,
            }
        }
        !segs.is_empty()
    }

    /// Resolves a path of modules (`story::ch1`, `facade::inner`) like [`Self::resolve_module`], with diagnostics:
    /// `private_item` for a module another passes on without `pub` (still resolved, so that nothing more is reported),
    /// `module_not_imported` for a package passed on (it is reached by an `use` of the path), `unknown_module` for a
    /// word that names no module.
    pub(in crate::compile) fn resolve_module_path(
        &mut self,
        path: &str,
        pos: Pos,
    ) -> Option<usize> {
        if !self.module_path_reports.insert((self.cur_mod, pos)) {
            return self.peek_module_path(path);
        }
        let mut segs = path.split("::");
        let head = segs.next()?;
        let mut cur = self.resolve_module(head, pos)?;
        for seg in segs {
            match self.module_step(cur, seg) {
                Some(Ok((i, visible))) => {
                    if !visible {
                        let key = format!("{}::{seg}", self.modules[cur].name);
                        let decl = self
                            .module_reexports
                            .get(&key)
                            .map(|r| (r.owner, r.decl_at));
                        self.private_item_error(pos, &key, decl);
                    }
                    cur = i;
                }
                Some(Err(_)) => {
                    // A package passed on cannot be reached through the module (`facade::text::T`): the `use` of the
                    // written path gives its name alone, so no fix adds it (`via`)
                    let via = self.modules[cur].name.clone();
                    self.error(
                        pos,
                        DiagCode::ModuleNotImported,
                        vec![("name", s(seg)), ("path", s(path)), ("via", s(&via))],
                    );
                    return None;
                }
                None => {
                    let full = format!("{}::{seg}", self.modules[cur].name);
                    self.unknown_module(&full, pos, true, "module");
                    return None;
                }
            }
        }
        Some(cur)
    }

    /// Resolves a module name written in a script: this module or an `use`d module. If it cannot be resolved, emits a
    /// diagnostic and returns `None` (an `use`d package is not a module, so `unknown_module`).
    pub(in crate::compile) fn resolve_module(&mut self, name: &str, pos: Pos) -> Option<usize> {
        match self.resolve_target(name, pos)? {
            Target::Module(i) => Some(i),
            Target::Package => {
                self.unknown_module(name, pos, false, "package");
                None
            }
        }
    }

    /// Looks up the host-declared variable `package.name`. If not found, emits a diagnostic (with candidate close names) and
    /// returns `None`. If found, returns the index into `Program::host_vars` and the variable's declaration.
    pub(in crate::compile) fn host_var(
        &mut self,
        package: &str,
        name: &str,
        pos: Pos,
    ) -> Option<(u32, Ty, bool)> {
        let full = format!("{package}::{name}");
        let Some(i) = self.registry.var_index(&full) else {
            let found = suggest(
                &full,
                self.registry.vars_in(package).map(|v| v.name.as_str()),
            );
            self.error(pos, DiagCode::UnknownName, name_args(&full, found));
            return None;
        };
        let decl = &self.registry.vars()[i];
        let (ty, read_only) = (decl.ty.clone(), decl.read_only);
        let idx = match self.host_vars.iter().position(|n| *n == full) {
            Some(k) => k,
            None => {
                self.host_vars.push(full);
                self.host_vars.len() - 1
            }
        };
        Some((idx as u32, ty, read_only))
    }

    /// Resolves a label name (`label` or `module::label`). If not found, emits a diagnostic and returns `None`.
    /// `pos` is the position of the label diagnostic (the module diagnostic is at the position of the module name).
    pub(in crate::compile) fn resolve_label(
        &mut self,
        target: &LabelRef,
        pos: Pos,
    ) -> Option<(u32, Sig)> {
        let midx = match &target.module {
            Some((m, mp)) => match self.resolve_target(m, *mp)? {
                Target::Module(i) => i,
                // The labels of a package's source (`spec/host/03-packages.md` 3.1a)
                Target::Package => match self.pkg_modules.get(m.as_str()) {
                    Some(&i) => i,
                    None => {
                        self.unknown_module(m, *mp, false, "package");
                        return None;
                    }
                },
            },
            None => self.cur_mod,
        };
        if let Some(&flat) = self.modules[midx].label_map.get(&target.name) {
            if self.private_use(midx, &target.name, pos) {
                return None;
            }
            self.deprecated_use(&crate::compile::attrs::DepKey::Label(flat), pos);
            return Some((flat, self.sigs[flat as usize].clone()));
        }
        if target.module.is_none() && self.ambiguous_glob(&target.name, pos) {
            return None;
        }
        if !self.modules[midx].poisoned.contains(&target.name) {
            let mut found = suggest(
                &target.name,
                self.modules[midx].label_map.keys().map(String::as_str),
            );
            if let Some((m, _)) = &target.module {
                for f in &mut found {
                    *f = format!("{m}::{f}");
                }
            }
            self.error(
                pos,
                DiagCode::UnknownLabel,
                name_args(&target.written(), found),
            );
        }
        None
    }

    /// The diagnostic for a variable of another module. Not emitted for names whose declaration failed.
    pub(in crate::compile) fn unknown_qualified(
        &mut self,
        midx: usize,
        module: &str,
        name: &str,
        pos: Pos,
    ) {
        if self.modules[midx].poisoned.contains(name) {
            return;
        }
        // A constant of `std::f64::consts` the module brings in without `pub`
        if let Some(&at) = self.modules[midx].std_const_uses.get(name)
            && midx != self.cur_mod
        {
            let written = format!("{}::{name}", self.modules[midx].name);
            self.private_item_error(pos, &written, Some((midx, at)));
            return;
        }
        let found: Vec<String> = suggest(
            name,
            self.modules[midx].global_map.keys().map(String::as_str),
        )
        .into_iter()
        .map(|f| format!("{module}::{f}"))
        .collect();
        self.error(
            pos,
            DiagCode::UnknownName,
            name_args(&format!("{module}::{name}"), found),
        );
    }

    /// Whether privacy does not apply here: the REPL can use every declaration (`spec/host/07-repl/`), and the `convert`
    /// expressions of `migrations` read and make the saved values of every module (`spec/language/14-migrate.md`).
    pub(in crate::compile) fn sees_every_item(&self) -> bool {
        self.repl.is_some()
            || self.migrate_expr
            || self
                .modules
                .get(self.cur_mod)
                .is_some_and(|m| crate::compile::migrate::is_migrations_module(&m.name))
    }

    /// The root of the crate of module `midx`: the package's name for a package given by `CompileOptions::package` (a
    /// dependency, the root library), the module's own name for the source of a host package (`std::log`), and `""` for
    /// the program's own modules.
    pub(in crate::compile) fn crate_root(&self, midx: usize) -> String {
        crate_root_of(
            (midx, &self.modules[midx].name),
            &self.pkg_modules,
            &self.packages,
        )
    }

    /// Where a declaration of the current module written with `pub(…)` can be used. `pub(in path)` and `pub(super)`
    /// that do not name a module the declaration is in are `visibility_not_ancestor` (then it is private).
    pub(in crate::compile) fn resolve_scope(&mut self, scope: &VisScope, at: Pos) -> VisArea {
        let m = self.modules[self.cur_mod].name.clone();
        let root = self.crate_root(self.cur_mod);
        let parent = |p: &str| -> Option<String> {
            if p == root {
                return None;
            }
            Some(
                p.rsplit_once("::")
                    .map_or(String::new(), |(a, _)| a.to_string()),
            )
        };
        let (target, written) = match scope {
            VisScope::Crate => return VisArea::Crate(root),
            VisScope::SelfModule => (Some(m.clone()), "self".to_string()),
            VisScope::Super => (parent(&m), "super".to_string()),
            VisScope::In(segs) => {
                let mut cur = Some(match segs[0].as_str() {
                    "crate" => root.clone(),
                    "self" => m.clone(),
                    _ => m.clone(),
                });
                for (i, seg) in segs.iter().enumerate() {
                    let Some(c) = cur else { break };
                    cur = match seg.as_str() {
                        "crate" | "self" if i == 0 => Some(c),
                        "super" => parent(&c),
                        _ if c.is_empty() => Some(seg.clone()),
                        _ => Some(format!("{c}::{seg}")),
                    };
                }
                (cur, segs.join("::"))
            }
        };
        let what = match scope {
            VisScope::Crate => unreachable!("returned above"),
            VisScope::SelfModule => "pub_self",
            VisScope::Super => "pub_super",
            VisScope::In(_) => "pub_in",
        };
        let inside = |t: &str| {
            t == m || t.is_empty() || m.strip_prefix(t).is_some_and(|r| r.starts_with("::"))
        };
        if target.as_deref().is_some_and(|t| t == root || inside(t)) {
            self.deprecated_syntax(at, what);
        }
        match target {
            Some(t) if t == root => VisArea::Crate(root),
            Some(t) if inside(&t) => VisArea::Path(t),
            _ => {
                self.error(
                    at,
                    DiagCode::VisibilityNotAncestor,
                    vec![("path", s(&written))],
                );
                VisArea::Path(m)
            }
        }
    }

    /// Whether module `acc` is the module at `path` or under it.
    fn under(&self, acc: usize, path: &str) -> bool {
        let name = &self.modules[acc].name;
        name == path || name.strip_prefix(path).is_some_and(|r| r.starts_with("::"))
    }

    /// Whether module `acc` can use a private declaration of module `owner` that can be used in `scope` (`None`: written
    /// without `pub`, so in `owner` and the modules under it).
    pub(in crate::compile) fn sees_scope_from(
        &self,
        acc: usize,
        owner: usize,
        scope: Option<&VisArea>,
    ) -> bool {
        match scope {
            None => self.under(acc, &self.modules[owner].name),
            Some(VisArea::Path(p)) => self.under(acc, p),
            Some(VisArea::Crate(c)) => self.crate_root(acc) == *c,
        }
    }

    /// [`Compiler::sees_scope_from`] for the current module.
    pub(in crate::compile) fn sees_scope(&self, owner: usize, scope: Option<&VisArea>) -> bool {
        self.sees_scope_from(self.cur_mod, owner, scope)
    }

    /// Whether `name` of module `midx` is private to module `acc`.
    pub(in crate::compile) fn hidden_from(&self, acc: usize, midx: usize, name: &str) -> bool {
        self.modules[midx].private.contains_key(name)
            && !self.sees_scope_from(acc, midx, self.modules[midx].scopes.get(name))
    }

    /// Whether `name` of module `midx` is private to the current module.
    pub(in crate::compile) fn item_hidden(&self, midx: usize, name: &str) -> bool {
        !self.sees_every_item() && self.hidden_from(self.cur_mod, midx, name)
    }

    /// `private_item` when `name` of module `midx` is private to the current module. Returns whether it is.
    pub(in crate::compile) fn private_use(&mut self, midx: usize, name: &str, pos: Pos) -> bool {
        if !self.item_hidden(midx, name) {
            return false;
        }
        let at = self.modules[midx].private[name];
        let written = format!("{}::{name}", self.modules[midx].name);
        self.private_item_error(pos, &written, Some((midx, at)));
        true
    }

    /// Whether `field` of the `struct` named `ty` is private to the current module (the REPL sees every field, as with
    /// [`Compiler::private_use`]). Types registered by the host belong to their package's source.
    pub(in crate::compile) fn hidden_field(&self, ty: &str, field: &str) -> bool {
        !self.sees_every_item()
            && self
                .private_fields
                .get(ty)
                .is_some_and(|fs| fs.iter().any(|f| f == field))
            && !self.sees_field(ty, field)
    }

    /// Whether the `struct` named `ty` has fields private to the current module.
    pub(in crate::compile) fn has_hidden_fields(&self, ty: &str) -> bool {
        !self.sees_every_item()
            && self
                .private_fields
                .get(ty)
                .is_some_and(|fs| fs.iter().any(|f| !self.sees_field(ty, f)))
    }

    /// Whether the current module can use the private field `field` of the type named `ty`.
    fn sees_field(&self, ty: &str, field: &str) -> bool {
        let Some((m, _)) = ty.rsplit_once("::") else {
            return true;
        };
        let registered = self.types[..self.registry_types]
            .iter()
            .any(|d| *d.name == *ty);
        let owner = if registered {
            self.pkg_modules.get(m).copied()
        } else {
            self.type_modules.get(ty).copied()
        };
        let Some(owner) = owner else {
            return false;
        };
        let scope = self.field_scopes.get(&(ty.to_string(), field.to_string()));
        self.sees_scope(owner, scope)
    }

    /// Reports `private_field`.
    pub(in crate::compile) fn private_field_error(&mut self, pos: Pos, ty: &str, field: &str) {
        let key = (ty.to_string(), field.to_string());
        let vis = if self.field_scopes.contains_key(&key) {
            "restricted"
        } else {
            "private"
        };
        let mut args = vec![
            ("type", DiagArg::from(ty)),
            ("field", DiagArg::from(field)),
            ("vis", DiagArg::from(vis)),
        ];
        let at = self
            .field_pub_at
            .get(&(ty.to_string(), field.to_string()))
            .copied();
        args.extend(self.decl_args(at));
        self.error(pos, DiagCode::PrivateField, args);
    }

    /// [`Compiler::private_use`] for the type at `idx` of `types` (whose name is `module.TypeName`).
    pub(in crate::compile) fn private_type_use(&mut self, idx: u32, pos: Pos) -> bool {
        let full = self.types[idx as usize].name.to_string();
        let Some((m, name)) = full.rsplit_once("::") else {
            return false;
        };
        let owner = self.type_modules.get(&full);
        match owner.or_else(|| self.pkg_modules.get(m)) {
            Some(&midx) => self.private_use(midx, name, pos),
            None => false,
        }
    }

    /// [`Compiler::private_use`] for a call or value of a `fn` written `module::name`.
    pub(in crate::compile) fn private_fn_use(&mut self, written: &str, pos: Pos) -> bool {
        let Some((m, name)) = written.rsplit_once("::") else {
            return false;
        };
        match self.peek_module(m).or_else(|| self.pkg_source(m)) {
            Some(midx) => self.private_use(midx, name, pos),
            None => false,
        }
    }

    /// Makes the type parameters `tps` visible to type names (`check`: report duplicates). Returns the ones before.
    pub(in crate::compile) fn enter_type_params(
        &mut self,
        tps: &[TypeParamAst],
        check: bool,
    ) -> Vec<TypeParam> {
        let mut out: Vec<TypeParam> = Vec::new();
        let mut pending = Vec::new();
        let mut bindings = Vec::new();
        // The trait arguments of a constraint can name the parameters of the same list (`C: Convert<T>`)
        let outer_params = self.type_params.clone();
        let placeholders: Vec<TypeParam> = tps
            .iter()
            .filter(|tp| self.subst_of(&tp.name).is_none())
            .map(|tp| TypeParam::new(tp.name.as_str(), Vec::new()))
            .collect();
        self.type_params.extend(placeholders);
        for tp in tps {
            // In a copy of a default body for an instance, the trait's type parameters are types
            if self.subst_of(&tp.name).is_some() {
                continue;
            }
            if check
                && (out.iter().any(|o| *o.name == *tp.name)
                    || self.md().type_map.contains_key(&tp.name))
            {
                self.name_error(tp.pos, DiagCode::DuplicateName, &tp.name);
            }
            let mut constraints = Vec::new();
            for (i, (c, cpos)) in tp.constraints.iter().enumerate() {
                let c = match c {
                    Constraint::Trait(written)
                        if crate::compile::expr::operators::is_operator_trait(written)
                            && !self.hides_builtin_trait(written) =>
                    {
                        let args = tp.op_args.iter().find(|a| a.index == i);
                        let output = args.and_then(|a| a.output.clone());
                        let Some(output) = output else {
                            if check {
                                self.error(
                                    *cpos,
                                    DiagCode::OperatorTraitConstraint,
                                    vec![("trait", s(written))],
                                );
                            }
                            continue;
                        };
                        let rhs = args.and_then(|a| a.rhs.clone());
                        let unary = crate::compile::expr::operators::OpTrait::from_name(written)
                            .is_some_and(|o| o.is_unary());
                        if unary && rhs.is_some() {
                            if check {
                                self.arg_count_error(written, 0, 1, *cpos);
                            }
                            continue;
                        }
                        pending.push((out.len(), written.clone(), rhs, output, unary));
                        continue;
                    }
                    Constraint::Trait(written)
                        if written == crate::compile::decl::traits::LERP
                            && !self.hides_builtin_trait(written) =>
                    {
                        let args = tp
                            .trait_args
                            .iter()
                            .find(|(j, _)| *j == i)
                            .map_or(&[][..], |(_, a)| a.as_slice());
                        match self.builtin_lerp(args, *cpos, check) {
                            Some(full) => Constraint::Trait(full.to_string()),
                            None => continue,
                        }
                    }
                    Constraint::Trait(written)
                        if (written == crate::compile::decl::traits::DISPLAY
                            || written == crate::compile::decl::traits::DEFAULT)
                            && !self.hides_builtin_trait(written) =>
                    {
                        c.clone()
                    }
                    // `I: Iterator<Item = int>`
                    Constraint::Trait(written)
                        if written == crate::compile::decl::traits::ITERATOR
                            && !self.hides_builtin_trait(written) =>
                    {
                        let t = self.trait_index(written).expect("組み込みのトレイト");
                        let args = tp
                            .trait_args
                            .iter()
                            .find(|(j, _)| *j == i)
                            .map_or(&[][..], |(_, a)| a.as_slice());
                        for a in args {
                            match a.args.first() {
                                Some(ty) if a.name.starts_with('=') => bindings.push((
                                    tp.name.clone(),
                                    t,
                                    a.name[1..].to_string(),
                                    ty.clone(),
                                    a.pos,
                                )),
                                _ => {
                                    if check {
                                        self.arg_count_error(written, 0, args.len(), *cpos);
                                    }
                                    break;
                                }
                            }
                        }
                        c.clone()
                    }
                    // Built-in constraints hidden by a trait of this module
                    Constraint::Eq
                    | Constraint::Ord
                    | Constraint::Key
                    | Constraint::Serializable
                        if self.hides_builtin_trait(c.name()) =>
                    {
                        match self.resolve_trait(c.name(), *cpos) {
                            Some(t) => Constraint::Trait(self.traits[t].name.clone()),
                            None => continue,
                        }
                    }
                    Constraint::Trait(written)
                        if !self.hides_builtin_trait(written)
                            && let Some(c) =
                                Constraint::std_alias(written).and_then(Constraint::from_name) =>
                    {
                        c
                    }
                    Constraint::Trait(written) => {
                        let all = tp
                            .trait_args
                            .iter()
                            .find(|(j, _)| *j == i)
                            .map_or(&[][..], |(_, a)| a.as_slice());
                        // `Item = int` names an associated type, not a type argument
                        let (named, args): (Vec<&TyName>, Vec<&TyName>) =
                            all.iter().partition(|a| a.name.starts_with('='));
                        let args: Vec<TyName> = args.into_iter().cloned().collect();
                        // The `Self` of a trait's own methods is the trait itself, with its own parameters
                        let t = if tp.name == "Self" && self.param_subst.is_empty() {
                            self.resolve_trait(written, *cpos)
                        } else {
                            self.resolve_trait_args(written, &args, (*cpos, check))
                        };
                        match t {
                            Some(t) => {
                                for a in named {
                                    if let Some(ty) = a.args.first() {
                                        bindings.push((
                                            tp.name.clone(),
                                            t,
                                            a.name[1..].to_string(),
                                            ty.clone(),
                                            a.pos,
                                        ));
                                    }
                                }
                                Constraint::Trait(self.traits[t].name.clone())
                            }
                            None => continue,
                        }
                    }
                    other => other.clone(),
                };
                if !constraints.contains(&c) {
                    constraints.push(c);
                }
            }
            // A trait's supertraits are constraints too
            self.add_super_constraints(&mut constraints);
            out.push(TypeParam {
                name: tp.name.as_str().into(),
                constraints,
            });
        }
        self.type_params = outer_params;
        // The right-hand sides and results of operator traits can name any of the type parameters
        if !pending.is_empty() {
            let outer = core::mem::replace(&mut self.type_params, out.clone());
            let before = self.diags.len();
            for (at, name, rhs, output, unary) in pending {
                let rhs = match rhs {
                    Some(r) => self.ty_from_name(&r),
                    None if unary => None,
                    None => Some(Ty::Param(out[at].name.clone())),
                };
                let output = self.ty_from_name(&output);
                if let Some(output) = output
                    && (unary || rhs.is_some())
                {
                    let c = Constraint::Op { name, rhs, output };
                    if !out[at].constraints.contains(&c) {
                        out[at].constraints.push(c);
                    }
                }
            }
            if !check {
                self.diags.truncate(before);
            }
            self.type_params = outer;
        }
        // The associated types of the traits are hidden type parameters (`T::Item`)
        let before = self.diags.len();
        self.assoc_params(&mut out, bindings);
        if !check {
            self.diags.truncate(before);
        }
        core::mem::replace(&mut self.type_params, out)
    }
}

/// The names a module's source writes where they can name something of the module (see
/// [`Compiler::mark_item_uses_written`]).
fn names_written(source: &str) -> HashSet<String> {
    use crate::base::ident::{is_ident_continue, is_ident_start, normalize_name};
    let (source, _, _) = crate::syntax::parser::blank_block_comments(source, false);
    let mut out = HashSet::default();
    for line in source.split('\n') {
        let line = crate::syntax::parser::strip_comment(line);
        let t = line.trim_start_matches([' ', '\t']);
        let t = &t[crate::syntax::parser::decl::pub_prefix(t).unwrap_or(0)..];
        let use_line = t
            .strip_prefix("use")
            .is_some_and(|r| r.starts_with([' ', '\t']));
        let chars: Vec<(usize, char)> = line.char_indices().collect();
        let mut i = 0;
        while i < chars.len() {
            let (start, c) = chars[i];
            if !is_ident_start(c) {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while j < chars.len() && is_ident_continue(chars[j].1) {
                j += 1;
            }
            let end = chars.get(j).map_or(line.len(), |&(e, _)| e);
            let word = &line[start..end];
            i = j;
            let before = line[..start].trim_end_matches([' ', '\t']);
            if before.ends_with('.') && !before.ends_with("..") {
                continue;
            }
            if let Some(head) = before.strip_suffix("::") {
                // `self::name` is this module's name; `other::name` is another's
                let head = head.trim_end_matches([' ', '\t']);
                let own = head
                    .strip_suffix("self")
                    .is_some_and(|h| !h.chars().next_back().is_some_and(is_ident_continue));
                if !own {
                    continue;
                }
            }
            if use_line && !line[end..].starts_with("::") {
                continue;
            }
            out.insert(normalize_name(word));
        }
    }
    out
}

/// [`Compiler::crate_root`] of the module `name` with the index `midx`.
pub(in crate::compile) fn crate_root_of(
    (midx, name): (usize, &str),
    pkg_modules: &HashMap<String, usize>,
    packages: &[String],
) -> String {
    let head = name.split("::").next().unwrap_or(name);
    // The sources of a package that the host registered are a crate of their own, whose root is the package's own module
    // (`std::log`; `gamekit::ui` for `gamekit::ui::widgets`)
    if let Some((key, _)) = pkg_modules.iter().find(|(_, m)| **m == midx) {
        return match key.split_once("::") {
            Some((_, rel)) => name
                .strip_suffix(rel)
                .and_then(|r| r.strip_suffix("::"))
                .unwrap_or(name)
                .to_string(),
            None => name.to_string(),
        };
    }
    if packages.iter().any(|p| p == head) {
        head.to_string()
    } else {
        String::new()
    }
}
