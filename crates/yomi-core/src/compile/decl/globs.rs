//! Compilation: `use path::*` (the names of a module, a package, `std::f64::consts`, or the variants of an `enum`).
//!
//! The names a `*` brings in are copied into the module's tables once the module's own declarations of that kind are
//! known, unless the module declares the name itself or names an `use` with it. A name brought in by two `*`s is left out
//! and reported as `ambiguous_name` where it is used.

use crate::compile::*;
use crate::syntax::ast::Import;

/// What the `use path::*` of a module bring in.
#[derive(Clone, Default)]
pub(in crate::compile) struct Globs {
    /// The modules: index, path written, whether the `use` re-exports (`pub use`), where the `use` starts.
    modules: Vec<(usize, String, Reexport, Pos)>,
    /// The items brought in one by one (`use module::name`).
    items: Vec<ItemUse>,
    /// The items (index into `items`) that brought something in.
    matched: HashSet<usize>,
    /// The names copied, by kind → where the name is declared (its first module) and whether an item `use` brought it.
    done: HashMap<(GlobKind, String), (String, bool)>,
    /// The names an `use` brought in → the full name of the declaration (for names passed on by `pub use`).
    origins: HashMap<String, String>,
    /// The packages (name), whose commands, types and variables can be written without the package's name.
    pub(in crate::compile) packages: Vec<String>,
    /// The `enum`s whose variants are brought in (`use Color::*`).
    enums: Vec<EnumGlob>,
    /// Variant name → the `enum` (index into `types`) of a variant brought in.
    pub(in crate::compile) variants: HashMap<String, u32>,
    /// Names brought in by more than one `*` → their full paths.
    pub(in crate::compile) ambiguous: HashMap<String, Vec<String>>,
    /// Names copied into the tables (not this module's declarations).
    pub(in crate::compile) provided: HashSet<String>,
    /// The variants brought in one by one with `use Type::Variant`, resolved once the types are known.
    uses: Vec<VariantUse>,
    /// The names that `use Type::Variant` brought in (once checked): `use` names, which a `let` or a parameter cannot take.
    pub(in crate::compile) named: HashSet<String>,
    /// The names given with `as` (`use Rank::Common as C`) → the variant's own name.
    pub(in crate::compile) renamed: HashMap<String, String>,
}

/// Whether an `use` re-exports what it brings in: `None` (no `pub`: private to the module), `Some(None)` (`pub use`),
/// `Some(Some(area))` (`pub(…) use`).
pub(in crate::compile) type Reexport = Option<Option<VisArea>>;

/// An `use module::name` (a variable, constant, label, `fn`, type, trait, alias or identity of another module).
#[derive(Clone)]
struct ItemUse {
    /// The module that has the name.
    src: usize,
    name: String,
    /// The name in the module (the alias if `as` gives one).
    local: String,
    path: String,
    pos: Pos,
    decl_at: Pos,
    vis: Reexport,
}

/// One name found for a module: the name in the module, the full path written, the full name of the declaration, the
/// entry, the item `use` (index) that brought it (`None`: a `*`), whether it re-exports, where its `use` starts.
struct Found {
    name: String,
    full: String,
    origin: String,
    entry: Entry,
    item: Option<usize>,
    vis: Reexport,
    decl_at: Pos,
}

/// An `use Type::Variant` (or `use module::Type::Variant`).
#[derive(Clone)]
struct VariantUse {
    /// The module that declares the type.
    module: usize,
    ty: String,
    variant: String,
    path: String,
    /// The name in the module (the alias if `as` gives one).
    local: String,
    pos: Pos,
    /// Where the variant's name is written.
    leaf: Pos,
    /// Whether the `use` re-exports the variant (`pub use Color::Red`).
    vis: Reexport,
    /// Where the `use` starts.
    decl_at: Pos,
}

/// An `use Type::*` (or `use module::Type::*`).
#[derive(Clone)]
struct EnumGlob {
    /// The module that declares the type.
    module: usize,
    ty: String,
    path: String,
    pos: Pos,
    /// Whether the `use` re-exports the variants (`pub use Color::*`).
    vis: Reexport,
    /// Where the `use` starts.
    decl_at: Pos,
}

/// The kinds of names copied together (each once the modules' own declarations of that kind are known).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::compile) enum GlobKind {
    Traits,
    Types,
    Aliases,
    /// Variables, constants, labels, `fn`s and variants.
    Values,
}

/// One name a module's `*` can bring in.
pub(in crate::compile) enum Entry {
    Trait(usize),
    Type(u32),
    Alias(crate::compile::decl::aliases::Alias),
    Global(u32, Ty),
    Const(crate::compile::decl::consts::ConstEntry),
    Label(u32),
    Fn(u32),
    /// The `enum` and the variant's own name.
    Variant(u32, String),
    Identity(String),
}

impl Compiler<'_> {
    /// Registers an `use` whose path may be a variant of an `enum` (`Type::Variant`, `module::Type::Variant`), to be checked
    /// once the types are known. Returns `false` if the path cannot be one (no module declares the type).
    pub(in crate::compile) fn declare_variant_use(&mut self, imp: &Import, path: &str) -> bool {
        let Some((head, variant)) = path.rsplit_once("::") else {
            return false;
        };
        let (module, ty) = match head.rsplit_once("::") {
            None => (Some(self.cur_mod), head),
            Some((m, t)) => (self.module_by_path(m), t),
        };
        let Some(module) = module else {
            return false;
        };
        let vis = imp
            .reexport
            .as_ref()
            .map(|scope| scope.as_ref().map(|sc| self.resolve_scope(sc, imp.decl_at)));
        self.md_mut().globs.uses.push(VariantUse {
            module,
            ty: ty.to_string(),
            variant: variant.to_string(),
            path: imp.path.clone(),
            local: imp.local.clone(),
            pos: imp.pos,
            leaf: imp.leaf,
            vis,
            decl_at: imp.decl_at,
        });
        true
    }

    /// The `reason` of `unknown_module` for an `use` path whose type `ty` in module `module` is not an `enum`: `enum` when
    /// the type exists, `item` when the path starts with a module or package (`use story::ch9`), `module` otherwise.
    pub(in crate::compile) fn missing_enum_reason(
        &self,
        module: usize,
        ty: &str,
        path: &str,
    ) -> &'static str {
        if self.modules[module].type_map.contains_key(ty) {
            "enum"
        } else if self.use_parent_exists(path) {
            "item"
        } else {
            "module"
        }
    }

    /// Checks the `use Type::Variant`s of every module (once the types are known) and brings their variants in. A variant
    /// brought in this way is counted as an `use` (`unused_import` when never written by name).
    pub(in crate::compile) fn apply_variant_uses(&mut self) {
        let outer = self.cur_mod;
        for m in 0..self.modules.len() {
            self.cur_mod = m;
            for u in core::mem::take(&mut self.modules[m].globs.uses) {
                let found = self.modules[u.module]
                    .type_map
                    .get(&u.ty)
                    .copied()
                    .filter(|&t| matches!(self.types[t as usize].kind, TypeKind::Enum { .. }));
                let Some(t) = found else {
                    let reason = self.missing_enum_reason(u.module, &u.ty, &u.path);
                    self.unknown_module(&u.path, u.pos, true, reason);
                    self.md_mut().bad_imports.insert(u.local);
                    continue;
                };
                let has = match &self.types[t as usize].kind {
                    TypeKind::Enum { variants } => variants.iter().any(|v| *v.name == *u.variant),
                    _ => false,
                };
                if !has {
                    let full = self.types[t as usize].name.clone();
                    self.unknown_variant_error(&full, &u.variant, u.leaf);
                    self.md_mut().bad_imports.insert(u.local);
                    continue;
                }
                let name = u.local.as_str();
                let md = self.md();
                if md.imports.contains_key(name)
                    || md.pkg_imports.contains(name)
                    || md.std_consts.contains_key(name)
                    || md.globs.named.contains(name)
                {
                    self.name_error(u.pos, DiagCode::DuplicateImport, name);
                    continue;
                }
                if self.declared_here(name) {
                    self.name_error(u.pos, DiagCode::DuplicateName, name);
                    continue;
                }
                let origin = format!("{}::{}", self.types[t as usize].name, u.variant);
                let md = self.md_mut();
                md.globs.named.insert(u.local.clone());
                md.globs.ambiguous.remove(&u.local);
                md.globs.variants.insert(u.local.clone(), t);
                md.globs.origins.insert(u.local.clone(), origin);
                // Without `pub`, private to the module (and the modules under it), as a declaration
                match &u.vis {
                    None => drop(md.private.entry(u.local.clone()).or_insert(u.decl_at)),
                    Some(None) => {}
                    Some(Some(area)) => {
                        md.private.entry(u.local.clone()).or_insert(u.decl_at);
                        md.scopes.insert(u.local.clone(), area.clone());
                    }
                }
                if u.local != u.variant {
                    md.globs.renamed.insert(u.local.clone(), u.variant);
                }
                if u.vis.is_some() {
                    // A `pub use` is for other modules, so it is not reported as unused
                    continue;
                }
                self.import_sites.push(ImportSite {
                    module: m,
                    local: u.local,
                    path: u.path,
                    pos: u.pos,
                    item: false,
                });
            }
        }
        self.cur_mod = outer;
    }

    /// The module and the name of an `use module::name` (the module is known; whether it has the name is checked once
    /// the declarations are known).
    pub(in crate::compile) fn item_use_source<'p>(
        &self,
        path: &'p str,
    ) -> Option<(usize, &'p str)> {
        let (head, name) = path.rsplit_once("::")?;
        let src = self.module_by_path(head)?;
        Some((src, name))
    }

    /// Registers an `use module::name` of the current module.
    pub(in crate::compile) fn declare_item_use(&mut self, imp: &Import, path: &str) {
        let Some((src, name)) = self.item_use_source(path) else {
            return;
        };
        if src == self.cur_mod && imp.local == name {
            // The module's own name brought in again
            self.name_error(imp.pos, DiagCode::DuplicateName, &imp.local);
            return;
        }
        let vis = imp
            .reexport
            .as_ref()
            .map(|scope| scope.as_ref().map(|sc| self.resolve_scope(sc, imp.decl_at)));
        let item = ItemUse {
            src,
            name: name.to_string(),
            local: imp.local.clone(),
            path: imp.path.clone(),
            pos: imp.pos,
            decl_at: imp.decl_at,
            vis,
        };
        if imp.reexport.is_none() {
            // A `pub use` is for other modules, so it is not reported as unused
            self.import_sites.push(ImportSite {
                module: self.cur_mod,
                local: imp.local.clone(),
                path: imp.path.clone(),
                pos: imp.pos,
                item: true,
            });
        }
        let md = self.md_mut();
        md.globs.named.insert(item.local.clone());
        md.globs.items.push(item);
    }

    /// Reports the item `use`s that brought nothing in (once every kind is copied): `private_item` if the module has the
    /// name but the current module cannot use it, `unknown_module` otherwise.
    pub(in crate::compile) fn check_item_uses(&mut self) {
        let outer = self.cur_mod;
        for m in 0..self.modules.len() {
            self.cur_mod = m;
            let items = self.modules[m].globs.items.clone();
            for (i, u) in items.into_iter().enumerate() {
                if self.modules[m].globs.matched.contains(&i) {
                    continue;
                }
                if self.modules[u.src].private.contains_key(&u.name)
                    && self.private_use(u.src, &u.name, u.pos)
                {
                    self.md_mut().bad_imports.insert(u.local);
                    continue;
                }
                self.unknown_module(&u.path, u.pos, true, "item");
                self.md_mut().bad_imports.insert(u.local);
            }
        }
        self.cur_mod = outer;
    }

    /// Registers the `use path::*` of the current module (with the other `use`s).
    pub(in crate::compile) fn declare_globs(&mut self, globs: &[Import]) {
        for g in globs {
            let target = self.use_target(&g.path);
            let path = target.as_str();
            let module = self.module_by_path(path);
            if path == crate::compile::expr::std_names::FLOAT_CONSTS_PATH {
                let vis = g
                    .reexport
                    .as_ref()
                    .map(|scope| scope.as_ref().map(|sc| self.resolve_scope(sc, g.decl_at)));
                for c in crate::compile::expr::std_names::float_const_names() {
                    if self.md().std_consts.contains_key(c) {
                        continue;
                    }
                    self.md_mut()
                        .std_consts
                        .insert(c.to_string(), Some(c.to_string()));
                    if let Some(vis) = &vis {
                        self.md_mut().std_reexports.push((
                            c.to_string(),
                            Some(vis.clone()),
                            g.decl_at,
                        ));
                    } else {
                        self.md_mut()
                            .std_const_uses
                            .insert(c.to_string(), g.decl_at);
                    }
                }
                continue;
            }
            if let Some(i) = module {
                let vis = g
                    .reexport
                    .as_ref()
                    .map(|scope| scope.as_ref().map(|sc| self.resolve_scope(sc, g.decl_at)));
                self.md_mut()
                    .globs
                    .modules
                    .push((i, g.path.clone(), vis, g.decl_at));
                if i != self.cur_mod {
                    self.glob_reexports(i);
                }
                continue;
            }
            if let Some(pkg) = self.glob_package(path) {
                let md = self.md_mut();
                md.pkg_imports.insert(pkg.to_string());
                md.globs.packages.push(pkg.to_string());
                continue;
            }
            // `Type::*` (this module's type) or `module::Type::*`
            let (module, ty) = match path.rsplit_once("::") {
                None => (Some(self.cur_mod), path),
                Some((m, t)) => (self.module_by_path(m), t),
            };
            let vis = g
                .reexport
                .as_ref()
                .map(|scope| scope.as_ref().map(|sc| self.resolve_scope(sc, g.decl_at)));
            match module {
                Some(m) => self.md_mut().globs.enums.push(EnumGlob {
                    module: m,
                    ty: ty.to_string(),
                    path: g.path.clone(),
                    pos: g.pos,
                    vis,
                    decl_at: g.decl_at,
                }),
                None => self.unknown_module(path, g.pos, true, "module"),
            }
        }
    }

    /// The package named by the path of an `use path::*`.
    pub(in crate::compile) fn glob_package<'p>(&self, path: &'p str) -> Option<&'p str> {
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

    /// Copies the names of the given kind that the `use`s of every module bring in (`use module::name` and `use path::*`).
    /// All modules' names are taken before any is copied; the passes repeat while a name passed on by a `pub use` brings
    /// in more.
    pub(in crate::compile) fn apply_globs(&mut self, kind: GlobKind) {
        // Each pass copies at least one new name, or ends
        for _ in 0..=self.modules.len() {
            if !self.apply_globs_once(kind) {
                break;
            }
        }
    }

    /// One pass of [`Compiler::apply_globs`]. Returns whether a name was copied.
    fn apply_globs_once(&mut self, kind: GlobKind) -> bool {
        let n = self.modules.len();
        let mut found: Vec<Vec<Found>> = Vec::with_capacity(n);
        for m in 0..n {
            found.push(self.glob_entries(m, kind));
        }
        let outer = self.cur_mod;
        let mut changed = false;
        for (m, entries) in found.into_iter().enumerate() {
            self.cur_mod = m;
            let mut by_name: HashMap<String, Vec<Found>> = HashMap::default();
            for f in entries {
                by_name.entry(f.name.clone()).or_default().push(f);
            }
            let mut names: Vec<String> = by_name.keys().cloned().collect();
            names.sort();
            for name in names {
                let mut from = by_name.remove(&name).unwrap_or_default();
                // An item `use` comes before the `*`s
                let by_item = from.iter().any(|f| f.item.is_some());
                if by_item {
                    from.retain(|f| f.item.is_some());
                    for f in &from {
                        let idx = f.item.unwrap_or_default();
                        self.md_mut().globs.matched.insert(idx);
                    }
                } else if self.glob_shadowed(&name) || self.md().globs.ambiguous.contains_key(&name)
                {
                    continue;
                }
                let mut origins: Vec<&str> = from.iter().map(|f| f.origin.as_str()).collect();
                origins.sort_unstable();
                origins.dedup();
                let key = (kind, name.clone());
                if let Some((origin, item)) = self.md().globs.done.get(&key) {
                    // Copied in an earlier pass: the same declaration, or one an item `use` already chose
                    if *item || (origins.len() == 1 && origins[0] == origin) {
                        continue;
                    }
                    if !by_item {
                        let mut paths: Vec<String> = from.iter().map(|f| f.full.clone()).collect();
                        paths.push(origin.clone());
                        paths.sort();
                        paths.dedup();
                        self.remove_copied(kind, &name);
                        self.md_mut().globs.ambiguous.insert(name, paths);
                        changed = true;
                        continue;
                    }
                }
                if origins.len() > 1 {
                    let mut seen = HashSet::default();
                    let mut paths: Vec<String> = from
                        .iter()
                        .filter(|f| seen.insert(f.origin.clone()))
                        .map(|f| f.full.clone())
                        .collect();
                    paths.sort();
                    self.md_mut().globs.ambiguous.insert(name, paths);
                    continue;
                }
                let origin = from[0].origin.clone();
                let md = self.md_mut();
                md.globs.provided.insert(name.clone());
                md.globs.done.insert(key, (origin.clone(), by_item));
                md.globs.origins.insert(name.clone(), origin);
                // Brought in without `pub`: private to the module (and the modules under it), as a declaration
                let vis = from
                    .iter()
                    .map(|f| (f.vis.clone(), f.decl_at))
                    .max_by_key(|(v, _)| match v {
                        None => 0,
                        Some(Some(_)) => 1,
                        Some(None) => 2,
                    });
                if let Some((vis, at)) = vis {
                    match vis {
                        None => drop(md.private.entry(name.clone()).or_insert(at)),
                        Some(None) => drop(md.private.remove(&name)),
                        Some(Some(area)) => {
                            md.private.entry(name.clone()).or_insert(at);
                            md.scopes.insert(name.clone(), area);
                        }
                    }
                }
                for f in from.drain(..) {
                    match f.entry {
                        Entry::Trait(t) => drop(md.trait_map.insert(name.clone(), t)),
                        Entry::Type(t) => drop(md.type_map.insert(name.clone(), t)),
                        Entry::Alias(a) => drop(md.aliases.insert(name.clone(), a)),
                        Entry::Global(i, t) => drop(md.global_map.insert(name.clone(), (i, t))),
                        Entry::Const(c) => drop(md.consts.insert(name.clone(), c)),
                        Entry::Label(l) => drop(md.label_map.insert(name.clone(), l)),
                        Entry::Fn(f) => drop(md.fn_map.insert(name.clone(), f)),
                        Entry::Variant(t, v) => {
                            md.globs.variants.insert(name.clone(), t);
                            if v != name {
                                md.globs.renamed.insert(name.clone(), v);
                            }
                        }
                        Entry::Identity(d) => {
                            md.identities.insert(name.clone(), d.clone());
                            md.early_identities.entry(name.clone()).or_insert(d);
                        }
                    }
                }
                changed = true;
            }
        }
        self.cur_mod = outer;
        changed
    }

    /// Takes a name copied for `kind` out of the current module's tables (it turned out to be ambiguous).
    fn remove_copied(&mut self, kind: GlobKind, name: &str) {
        let md = self.md_mut();
        match kind {
            GlobKind::Traits => drop(md.trait_map.remove(name)),
            GlobKind::Types => drop(md.type_map.remove(name)),
            GlobKind::Aliases => drop(md.aliases.remove(name)),
            GlobKind::Values => {
                md.global_map.remove(name);
                md.consts.remove(name);
                md.label_map.remove(name);
                md.fn_map.remove(name);
                md.globs.variants.remove(name);
                md.globs.renamed.remove(name);
                md.identities.remove(name);
            }
        }
        md.globs.done.remove(&(kind, name.to_string()));
    }

    /// Whether the current module declares `name` itself (or names an `use` with it), so that no `*` brings it in.
    fn glob_shadowed(&self, name: &str) -> bool {
        let m = self.md();
        if m.globs.provided.contains(name) {
            // Copied for another kind: the kinds of one module's name come together
            return false;
        }
        self.declared_here(name) || m.std_consts.contains_key(name)
    }

    /// The full name of the declaration that `name` of module `src` stands for (where a `pub use` passed it on from).
    fn origin_of(&self, src: usize, name: &str) -> String {
        let d = &self.modules[src];
        d.globs
            .origins
            .get(name)
            .cloned()
            .unwrap_or_else(|| format!("{}::{name}", d.name))
    }

    /// The entries of the given kind that module `src` has under `name` (those another module can bring in).
    pub(in crate::compile) fn entries_of(
        &self,
        src: usize,
        name: &str,
        kind: GlobKind,
    ) -> Vec<Entry> {
        let d = &self.modules[src];
        let mut out = Vec::new();
        match kind {
            GlobKind::Traits => out.extend(d.trait_map.get(name).map(|&t| Entry::Trait(t))),
            GlobKind::Types => out.extend(d.type_map.get(name).map(|&t| Entry::Type(t))),
            GlobKind::Aliases => out.extend(d.aliases.get(name).map(|a| Entry::Alias(a.clone()))),
            GlobKind::Values => {
                out.extend(
                    d.global_map
                        .get(name)
                        .map(|(i, t)| Entry::Global(*i, t.clone())),
                );
                out.extend(d.consts.get(name).map(|c| Entry::Const(c.clone())));
                out.extend(d.label_map.get(name).map(|&l| Entry::Label(l)));
                out.extend(d.fn_map.get(name).map(|&f| Entry::Fn(f)));
                out.extend(d.identities.get(name).map(|i| Entry::Identity(i.clone())));
                out.extend(d.globs.variants.get(name).map(|&t| {
                    let own = d
                        .globs
                        .renamed
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| name.to_string());
                    Entry::Variant(t, own)
                }));
            }
        }
        out
    }

    /// The names of the given kind that the `use`s of module `m` bring in.
    fn glob_entries(&self, m: usize, kind: GlobKind) -> Vec<Found> {
        let mut out = Vec::new();
        let g = &self.modules[m].globs;
        for (idx, u) in g.items.iter().enumerate() {
            if u.name.contains('.')
                || u.name.starts_with('$')
                || self.hidden_from(m, u.src, &u.name)
            {
                continue;
            }
            let origin = self.origin_of(u.src, &u.name);
            for entry in self.entries_of(u.src, &u.name, kind) {
                out.push(Found {
                    name: u.local.clone(),
                    full: u.path.clone(),
                    origin: origin.clone(),
                    entry,
                    item: Some(idx),
                    vis: u.vis.clone(),
                    decl_at: u.decl_at,
                });
            }
        }
        for (src, path, vis, decl_at) in &g.modules {
            if *src == m {
                continue;
            }
            let d = &self.modules[*src];
            let visible = |name: &str| {
                !name.contains('.') && !self.hidden_from(m, *src, name) && !name.starts_with('$')
            };
            let mut names: Vec<&String> = match kind {
                GlobKind::Traits => d.trait_map.keys().collect(),
                GlobKind::Types => d.type_map.keys().collect(),
                GlobKind::Aliases => d.aliases.keys().collect(),
                GlobKind::Values => d
                    .global_map
                    .keys()
                    .chain(d.consts.keys())
                    .chain(d.label_map.keys())
                    .chain(d.fn_map.keys())
                    .chain(d.identities.keys())
                    .chain(d.globs.variants.keys())
                    .collect(),
            };
            names.sort();
            names.dedup();
            for name in names {
                if !visible(name) {
                    continue;
                }
                let origin = self.origin_of(*src, name);
                for entry in self.entries_of(*src, name, kind) {
                    out.push(Found {
                        name: name.clone(),
                        full: format!("{path}::{name}"),
                        origin: origin.clone(),
                        entry,
                        item: None,
                        vis: vis.clone(),
                        decl_at: *decl_at,
                    });
                }
            }
        }
        if kind == GlobKind::Values {
            for e in &g.enums {
                let Some(&t) = self.modules[e.module].type_map.get(&e.ty) else {
                    continue;
                };
                if let TypeKind::Enum { variants } = &self.types[t as usize].kind {
                    let tname = &self.types[t as usize].name;
                    out.extend(variants.iter().map(|v| Found {
                        name: v.name.to_string(),
                        full: format!("{}::{}", e.path, v.name),
                        origin: format!("{tname}::{}", v.name),
                        entry: Entry::Variant(t, v.name.to_string()),
                        item: None,
                        vis: e.vis.clone(),
                        decl_at: e.decl_at,
                    }));
                }
            }
        }
        out
    }

    /// Reports the `use Type::*` whose type is not an `enum` of that module (once the types are known).
    pub(in crate::compile) fn check_enum_globs(&mut self) {
        let outer = self.cur_mod;
        for m in 0..self.modules.len() {
            let enums = self.modules[m].globs.enums.clone();
            self.cur_mod = m;
            for EnumGlob {
                module: src,
                ty,
                path,
                pos,
                ..
            } in enums
            {
                let is_enum = self.modules[src]
                    .type_map
                    .get(&ty)
                    .is_some_and(|&t| matches!(self.types[t as usize].kind, TypeKind::Enum { .. }));
                if !is_enum {
                    let reason = self.missing_enum_reason(src, &ty, &path);
                    self.unknown_module(&path, pos, true, reason);
                }
            }
        }
        self.cur_mod = outer;
    }

    /// `ambiguous_name` if `name` is brought in by more than one `*` of the current module. Returns whether it is.
    pub(in crate::compile) fn ambiguous_glob(&mut self, name: &str, pos: Pos) -> bool {
        let Some(paths) = self.md().globs.ambiguous.get(name).cloned() else {
            return false;
        };
        self.error(
            pos,
            DiagCode::AmbiguousName,
            vec![("name", s(name)), ("candidates", DiagArg::List(paths))],
        );
        true
    }

    /// The package of a `use package::*` of the current module that has a command `name` (only one), or the command an
    /// `use std::text::len` brought in under the name: the package and the command (both empty when ambiguous, already
    /// reported).
    pub(in crate::compile) fn glob_command(
        &mut self,
        name: &str,
        pos: Pos,
    ) -> Option<(String, String)> {
        if name.contains("::") {
            return None;
        }
        if let Some(found) = self.md().command_uses.get(name).cloned() {
            self.mark_import(name);
            return Some(found);
        }
        if self.md().globs.packages.is_empty() {
            return None;
        }
        let pkgs: Vec<String> = self
            .md()
            .globs
            .packages
            .iter()
            .filter(|p| {
                self.registry
                    .find_command(&format!("{p}::{name}"))
                    .is_some()
            })
            .cloned()
            .collect();
        match pkgs.as_slice() {
            [] => None,
            [p] => {
                self.mark_import(p);
                Some((p.clone(), name.to_string()))
            }
            _ => {
                let paths = pkgs.iter().map(|p| format!("{p}::{name}")).collect();
                self.error(
                    pos,
                    DiagCode::AmbiguousName,
                    vec![("name", s(name)), ("candidates", DiagArg::List(paths))],
                );
                Some((String::new(), String::new()))
            }
        }
    }
}
