//! Compilation: the `use`s and `fn`s written in a body. Their names are seen in the block that holds them (from its first
//! statement, as in Rust): they are put in the module's tables when the block starts and taken out when it ends.

use crate::compile::decl::globs::{Entry, GlobKind};
use crate::compile::*;
use crate::syntax::ast::{Import, Stmt};

/// What the `use`s and `fn`s of a block changed in the module's tables: each name with what it named before.
#[derive(Default)]
pub(in crate::compile) struct LocalNames {
    imports: Vec<(String, Option<usize>)>,
    pkg_imports: Vec<(String, bool)>,
    std_consts: Vec<(String, Option<Option<String>>)>,
    variants: Vec<(String, Option<u32>, bool, Option<String>)>,
    fns: Vec<(String, Option<u32>)>,
    /// Names an item `use` or a module's `*` put in the tables (`use inner::f`, `use inner::*`), with what they named
    /// before.
    items: Vec<(String, Old)>,
    /// Packages whose commands a `use package::*` let the block write alone (`use std::text::*`).
    glob_packages: usize,
    /// Commands brought in by name (`use std::text::len`), with what the name named before.
    commands: Vec<(String, Option<(String, String)>)>,
}

/// What a name named in one table before a body's `use` put another thing there.
enum Old {
    Trait(Option<usize>),
    Type(Option<u32>),
    Alias(Option<crate::compile::decl::aliases::Alias>),
    Global(Option<(u32, Ty)>),
    Const(Option<crate::compile::decl::consts::ConstEntry>),
    Label(Option<u32>),
    Fn(Option<u32>),
    Identity(Option<String>, Option<String>),
}

impl Compiler<'_> {
    /// Puts the names of the `use`s and `fn`s of `body` in the module's tables. `None` when it has none.
    pub(in crate::compile) fn local_names_enter(&mut self, body: &[Stmt]) -> Option<LocalNames> {
        if !body
            .iter()
            .any(|s| matches!(s, Stmt::Use { .. } | Stmt::LocalFn { .. }))
        {
            return None;
        }
        let items: Vec<Stmt> = body
            .iter()
            .filter(|s| matches!(s, Stmt::Use { .. } | Stmt::LocalFn { .. }))
            .cloned()
            .collect();
        self.local_chain.push(items);
        for st in body {
            if let Stmt::LocalFn { flat, .. } = st
                && !self.local_replay
            {
                let chain = self.local_chain.clone();
                self.local_scopes
                    .insert((self.cur_mod, flat.clone()), chain);
            }
        }
        // Names put again for a `fn` written in a body were reported where they were written
        let quiet = self.local_replay;
        let n_diags = self.diags.len();
        let n_sites = self.import_sites.len();
        let mut saved = LocalNames::default();
        let mut seen: HashSet<String> = HashSet::default();
        for st in body {
            match st {
                Stmt::LocalFn { name, flat, pos } => {
                    if !seen.insert(name.clone()) {
                        self.name_error(*pos, DiagCode::DuplicateName, name);
                        continue;
                    }
                    let Some(&flat) = self.md().fn_map.get(flat) else {
                        continue;
                    };
                    let old = self.md_mut().fn_map.insert(name.clone(), flat);
                    saved.fns.push((name.clone(), old));
                }
                Stmt::Use { imports, globs, .. } => {
                    for imp in imports {
                        if !seen.insert(imp.local.clone()) {
                            self.name_error(imp.pos, DiagCode::DuplicateImport, &imp.local);
                            continue;
                        }
                        self.local_import(imp, &mut saved);
                    }
                    let named: HashSet<String> = body
                        .iter()
                        .filter_map(|s| match s {
                            Stmt::Use { imports, .. } => {
                                Some(imports.iter().map(|i| i.local.clone()))
                            }
                            _ => None,
                        })
                        .flatten()
                        .collect();
                    for g in globs {
                        self.local_glob(g, &mut saved, &named);
                    }
                }
                _ => {}
            }
        }
        if quiet {
            self.diags.truncate(n_diags);
            self.import_sites.truncate(n_sites);
        }
        Some(saved)
    }

    /// Compiles a `fn`. A `fn` written in a body sees the `use`s and `fn`s of the blocks around it.
    pub(in crate::compile) fn local_fn_code(
        &mut self,
        f: &crate::syntax::ast::LabelDecl,
        flat: u32,
    ) -> FnCode {
        let Some(chain) = self
            .local_scopes
            .get(&(self.cur_mod, f.name.clone()))
            .cloned()
        else {
            return self.fn_code(f, flat);
        };
        let outer_chain = core::mem::take(&mut self.local_chain);
        let mut entered = Vec::new();
        for items in &chain {
            let replay = core::mem::replace(&mut self.local_replay, true);
            entered.push(self.local_names_enter(items));
            self.local_replay = replay;
        }
        let code = self.fn_code(f, flat);
        for saved in entered.into_iter().rev() {
            self.local_names_exit(saved);
        }
        self.local_chain = outer_chain;
        code
    }

    /// Takes the names of a block's `use`s and `fn`s out of the module's tables again.
    pub(in crate::compile) fn local_names_exit(&mut self, saved: Option<LocalNames>) {
        let Some(saved) = saved else {
            return;
        };
        self.local_chain.pop();
        let md = self.md_mut();
        for (name, old) in saved.commands.into_iter().rev() {
            match old {
                Some(c) => drop(md.command_uses.insert(name, c)),
                None => drop(md.command_uses.remove(&name)),
            }
        }
        for _ in 0..saved.glob_packages {
            if let Some(p) = md.globs.packages.pop() {
                md.pkg_imports.remove(&p);
            }
        }
        for (name, old) in saved.items.into_iter().rev() {
            fn back<V>(map: &mut HashMap<String, V>, name: String, old: Option<V>) {
                match old {
                    Some(v) => drop(map.insert(name, v)),
                    None => drop(map.remove(&name)),
                }
            }
            match old {
                Old::Trait(o) => back(&mut md.trait_map, name, o),
                Old::Type(o) => back(&mut md.type_map, name, o),
                Old::Alias(o) => back(&mut md.aliases, name, o),
                Old::Global(o) => back(&mut md.global_map, name, o),
                Old::Const(o) => back(&mut md.consts, name, o),
                Old::Label(o) => back(&mut md.label_map, name, o),
                Old::Fn(o) => back(&mut md.fn_map, name, o),
                Old::Identity(o, e) => {
                    back(&mut md.identities, name.clone(), o);
                    back(&mut md.early_identities, name, e);
                }
            }
        }
        for (name, old) in saved.fns.into_iter().rev() {
            match old {
                Some(f) => drop(md.fn_map.insert(name, f)),
                None => drop(md.fn_map.remove(&name)),
            }
        }
        for (name, old) in saved.imports.into_iter().rev() {
            match old {
                Some(i) => drop(md.imports.insert(name, i)),
                None => drop(md.imports.remove(&name)),
            }
        }
        for (name, had) in saved.pkg_imports.into_iter().rev() {
            if had {
                md.pkg_imports.insert(name);
            } else {
                md.pkg_imports.remove(&name);
            }
        }
        for (name, old) in saved.std_consts.into_iter().rev() {
            match old {
                Some(c) => drop(md.std_consts.insert(name, c)),
                None => drop(md.std_consts.remove(&name)),
            }
        }
        for (name, old, named, renamed) in saved.variants.into_iter().rev() {
            match old {
                Some(t) => drop(md.globs.variants.insert(name.clone(), t)),
                None => drop(md.globs.variants.remove(&name)),
            }
            if !named {
                md.globs.named.remove(&name);
            }
            match renamed {
                Some(r) => drop(md.globs.renamed.insert(name, r)),
                None => drop(md.globs.renamed.remove(&name)),
            }
        }
    }

    /// One name of an `use` in a body: a module, a package, a constant of `std::f64::consts` or a variant.
    fn local_import(&mut self, imp: &Import, saved: &mut LocalNames) {
        let local = imp.local.clone();
        let site = ImportSite {
            module: self.cur_mod,
            local: local.clone(),
            path: imp.path.clone(),
            pos: imp.pos,
            item: false,
        };
        if crate::syntax::keywords::is_builtin_type_name(&local) {
            self.error(
                imp.pos,
                DiagCode::ImportHidesBuiltinType,
                vec![("name", s(&local)), ("path", s(&imp.path))],
            );
            return;
        }
        // `self::`, `super::` and `crate::` are read from this module, as in a `use` at the top of it
        let path = self.use_target(&imp.path);
        if let Some(rest) = path.strip_prefix(crate::compile::expr::std_names::FLOAT_CONSTS_PATH) {
            let c = match rest.strip_prefix("::") {
                None if rest.is_empty() => Some(None),
                Some(c) if crate::compile::expr::std_names::float_const(c).is_some() => {
                    Some(Some(c.to_string()))
                }
                _ => None,
            };
            if let Some(c) = c {
                let old = self.md_mut().std_consts.insert(local.clone(), c);
                saved.std_consts.push((local, old));
                self.import_sites.push(site);
                return;
            }
        }
        if let Some(&i) = self.module_index.get(&path) {
            let old = self.md_mut().imports.insert(local.clone(), i);
            saved.imports.push((local, old));
            self.import_sites.push(site);
            return;
        }
        if let Some(pkg) = self.package_path(&path).map(str::to_string) {
            if imp.aliased {
                self.name_error(imp.pos, DiagCode::PackageAlias, &imp.path);
                return;
            }
            let had = !self.md_mut().pkg_imports.insert(pkg.clone());
            saved.pkg_imports.push((pkg.clone(), had));
            self.import_sites.push(ImportSite { local: pkg, ..site });
            return;
        }
        // A module or package that another module brought in (`use facade::inner`)
        let old_module = self.md().imports.get(&local).copied();
        let packages = self.md().pkg_imports.clone();
        if self.declare_reexported_use(imp, &path) {
            let md = self.md();
            let pkgs: Vec<String> = md.pkg_imports.difference(&packages).cloned().collect();
            if md.imports.get(&local).copied() != old_module {
                saved.imports.push((local, old_module));
            }
            saved
                .pkg_imports
                .extend(pkgs.into_iter().map(|p| (p, false)));
            return;
        }
        if self.local_item_use(imp, saved) {
            self.import_sites.push(ImportSite { item: true, ..site });
            return;
        }
        // A command of a package (`use std::text::len`, `use facade::len`)
        if let Some((pkg, cmd, hidden)) = self.command_path(&path) {
            if let Some(decl) = hidden
                && !self.sees_every_item()
            {
                let leaf = path.rsplit("::").next().unwrap_or(&path);
                let written = format!("{}::{leaf}", self.modules[decl.0].name);
                self.private_item_error(imp.pos, &written, Some(decl));
            }
            let old = self.md_mut().command_uses.insert(local.clone(), (pkg, cmd));
            saved.commands.push((local, old));
            self.import_sites.push(site);
            return;
        }
        let Some((t, variant)) = self.local_enum(&imp.path, imp.pos, true) else {
            return;
        };
        let variant = variant.unwrap_or_default();
        let has = match &self.types[t as usize].kind {
            TypeKind::Enum { variants } => variants.iter().any(|v| *v.name == *variant),
            _ => false,
        };
        if !has {
            let full = self.types[t as usize].name.clone();
            self.unknown_variant_error(&full, &variant, imp.leaf);
            return;
        }
        let renamed = (local != variant).then_some(variant);
        self.put_variant(&local, t, renamed, saved);
        self.import_sites.push(site);
    }

    /// An item `use` in a body (`use inner::f`, `use facade::Item as It`): puts what module `inner` has under the name in
    /// the module's tables (every kind: a type and a `fn` of one name come together). Returns whether the path names
    /// one (a private one is reported).
    fn local_item_use(&mut self, imp: &Import, saved: &mut LocalNames) -> bool {
        let path = self.use_target(&imp.path);
        let Some((head, name)) = path.rsplit_once("::") else {
            return false;
        };
        let Some(src) = self.module_by_path(head) else {
            return false;
        };
        const KINDS: [GlobKind; 4] = [
            GlobKind::Traits,
            GlobKind::Types,
            GlobKind::Aliases,
            GlobKind::Values,
        ];
        let entries: Vec<Entry> = KINDS
            .iter()
            .flat_map(|&k| self.entries_of(src, name, k))
            .collect();
        if entries.is_empty() {
            return false;
        }
        // A private one is reported and still brought in, so that its uses report nothing more
        self.private_use(src, name, imp.pos);
        for e in entries {
            self.put_entry(&imp.local, e, saved);
        }
        true
    }

    /// Puts one name a body's `use` brought in in the module's tables, keeping what the name named before.
    fn put_entry(&mut self, name: &str, e: Entry, saved: &mut LocalNames) {
        let n = name.to_string();
        let md = self.md_mut();
        let old = match e {
            Entry::Trait(t) => Old::Trait(md.trait_map.insert(n.clone(), t)),
            Entry::Type(t) => Old::Type(md.type_map.insert(n.clone(), t)),
            Entry::Alias(a) => Old::Alias(md.aliases.insert(n.clone(), a)),
            Entry::Global(i, t) => Old::Global(md.global_map.insert(n.clone(), (i, t))),
            Entry::Const(c) => Old::Const(md.consts.insert(n.clone(), c)),
            Entry::Label(l) => Old::Label(md.label_map.insert(n.clone(), l)),
            Entry::Fn(f) => Old::Fn(md.fn_map.insert(n.clone(), f)),
            Entry::Identity(d) => Old::Identity(
                md.identities.insert(n.clone(), d.clone()),
                md.early_identities.insert(n.clone(), d),
            ),
            Entry::Variant(t, own) => {
                let renamed = (own != name).then_some(own);
                self.put_variant(name, t, renamed, saved);
                return;
            }
        };
        saved.items.push((n, old));
    }

    /// An `use path::*` in a body: the names of a module (`use inner::*`), the commands of a package
    /// (`use std::text::*`), or the variants of an `enum` (`use Color::*`). A name the block names with its own `use`
    /// comes first.
    fn local_glob(&mut self, g: &Import, saved: &mut LocalNames, named: &HashSet<String>) {
        let path = self.use_target(&g.path);
        if let Some(src) = self.module_by_path(&path) {
            let d = &self.modules[src];
            let mut names: Vec<String> = d
                .trait_map
                .keys()
                .chain(d.type_map.keys())
                .chain(d.aliases.keys())
                .chain(d.global_map.keys())
                .chain(d.consts.keys())
                .chain(d.label_map.keys())
                .chain(d.fn_map.keys())
                .chain(d.identities.keys())
                .chain(d.globs.variants.keys())
                .filter(|n| !n.contains('.') && !n.starts_with('$'))
                .cloned()
                .collect();
            names.sort();
            names.dedup();
            let cur = self.cur_mod;
            for name in names {
                if src == cur || named.contains(&name) || self.hidden_from(cur, src, &name) {
                    continue;
                }
                for k in [
                    GlobKind::Traits,
                    GlobKind::Types,
                    GlobKind::Aliases,
                    GlobKind::Values,
                ] {
                    for e in self.entries_of(src, &name, k) {
                        self.put_entry(&name, e, saved);
                    }
                }
            }
            if src != cur {
                self.local_glob_reexports(src, saved, named);
            }
            return;
        }
        if let Some(pkg) = self.glob_package(&path).map(str::to_string) {
            let md = self.md_mut();
            if !md.pkg_imports.contains(&pkg) && !md.globs.packages.contains(&pkg) {
                md.pkg_imports.insert(pkg.clone());
                md.globs.packages.push(pkg);
                saved.glob_packages += 1;
            }
            return;
        }
        let Some((t, _)) = self.local_enum(&g.path, g.pos, false) else {
            return;
        };
        let names: Vec<String> = match &self.types[t as usize].kind {
            TypeKind::Enum { variants } => variants.iter().map(|v| v.name.to_string()).collect(),
            _ => Vec::new(),
        };
        for name in names {
            self.put_variant(&name, t, None, saved);
        }
    }

    /// The modules and packages that module `src` passes on, for an `use src::*` in a body (as
    /// [`Self::glob_reexports`] does for one at the top): modules and packages it names, and the packages whose
    /// commands it passes on by `*`.
    fn local_glob_reexports(
        &mut self,
        src: usize,
        saved: &mut LocalNames,
        named: &HashSet<String>,
    ) {
        use crate::compile::decl::reexports::ReexportTarget;
        let prefix = format!("{}::", self.modules[src].name);
        let cur = self.cur_mod;
        let mut found: Vec<(String, ReexportTarget)> = self
            .module_reexports
            .iter()
            .filter(|(k, r)| {
                k.strip_prefix(&prefix)
                    .is_some_and(|leaf| !leaf.contains("::"))
                    && r.owner == src
                    && self.reexport_visible(cur, r)
            })
            .map(|(k, r)| (k[prefix.len()..].to_string(), r.target.clone()))
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let packages: Vec<String> = self
            .package_glob_reexports
            .iter()
            .filter(|r| r.owner == src && self.reexport_visible(cur, r))
            .filter_map(|r| match &r.target {
                ReexportTarget::Package(p) => Some(p.clone()),
                ReexportTarget::Module(_) => None,
            })
            .collect();
        for (local, pkg, cmd) in self.passed_commands(src) {
            if named.contains(&local) || self.md().command_uses.contains_key(&local) {
                continue;
            }
            self.md_mut().command_uses.insert(local.clone(), (pkg, cmd));
            saved.commands.push((local, None));
        }
        for p in packages {
            let md = self.md_mut();
            if !md.globs.packages.contains(&p) {
                let had = md.pkg_imports.contains(&p);
                md.globs.packages.push(p.clone());
                md.pkg_imports.insert(p.clone());
                saved.glob_packages += 1;
                // `local_names_exit` takes the package out of `pkg_imports` with the glob; keep one the module had
                if had {
                    saved.pkg_imports.push((p, true));
                }
            }
        }
        for (leaf, target) in found {
            if named.contains(&leaf) {
                continue;
            }
            match target {
                ReexportTarget::Module(i) => {
                    if self.md().imports.contains_key(&leaf) {
                        continue;
                    }
                    let old = self.md_mut().imports.insert(leaf.clone(), i);
                    saved.imports.push((leaf, old));
                }
                ReexportTarget::Package(p) => {
                    let had = self.md().pkg_imports.contains(&p);
                    if !had {
                        self.md_mut().pkg_imports.insert(p.clone());
                        saved.pkg_imports.push((p, false));
                    }
                }
            }
        }
    }

    /// The `enum` that the path of an `use` in a body names (`Type`, `self::Type`, `module::Type`), with the variant
    /// after it when `variant` (`Type::Variant`). Reports a path that names none.
    fn local_enum(&mut self, path: &str, pos: Pos, variant: bool) -> Option<(u32, Option<String>)> {
        let target = self.use_target(path);
        let (head, leaf) = if variant {
            let Some((h, v)) = target.rsplit_once("::") else {
                self.unknown_module(path, pos, true, "module");
                return None;
            };
            (h, Some(v.to_string()))
        } else {
            (target.as_str(), None)
        };
        let (module, ty) = match head.rsplit_once("::") {
            None => (Some(self.cur_mod), head),
            Some(("self", t)) => (Some(self.cur_mod), t),
            Some((m, t)) => (self.module_by_path(m), t),
        };
        let found = module.and_then(|m| {
            self.modules[m]
                .type_map
                .get(ty)
                .copied()
                .filter(|&t| matches!(self.types[t as usize].kind, TypeKind::Enum { .. }))
        });
        if found.is_none() {
            let reason = match module {
                Some(m) => self.missing_enum_reason(m, ty, path),
                None => "module",
            };
            self.unknown_module(path, pos, true, reason);
        }
        Some((found?, leaf))
    }

    /// Puts a variant in the module's tables under `name` (`renamed`: the variant's own name, when `as` gave another).
    fn put_variant(&mut self, name: &str, t: u32, renamed: Option<String>, saved: &mut LocalNames) {
        let md = self.md_mut();
        let old = md.globs.variants.insert(name.to_string(), t);
        let named = !md.globs.named.insert(name.to_string());
        let old_renamed = match renamed {
            Some(r) => md.globs.renamed.insert(name.to_string(), r),
            None => md.globs.renamed.remove(name),
        };
        saved
            .variants
            .push((name.to_string(), old, named, old_renamed));
    }
}
