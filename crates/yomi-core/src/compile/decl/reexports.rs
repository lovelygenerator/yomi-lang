//! Compilation: modules and packages a module brings in with `use` and passes on (`pub use inner`, `pub use std::text`),
//! so that another module reaches them through it (`use facade::inner`, `use facade::*`).
//!
//! They are found from every module's `use`s before any `use` is registered, repeating while a `pub use` passes on what
//! another `pub use` brought in. An `use` without `pub` is found too (private to its module), so that reaching it from
//! outside reports `private_item`.

use crate::compile::*;
use crate::syntax::ast::{Module, VisScope};

/// What an `use` of a module brings in under its name: a module or a package.
#[derive(Clone, PartialEq, Eq)]
pub(in crate::compile) enum ReexportTarget {
    Module(usize),
    /// The package's name (`text` for `std::text`).
    Package(String),
}

/// A module or package that a module brought in with `use` (by the full path it is reached at, `facade::inner`).
#[derive(Clone)]
pub(in crate::compile) struct ModuleReexport {
    pub(in crate::compile) target: ReexportTarget,
    /// The module whose `use` it is.
    pub(in crate::compile) owner: usize,
    /// `None`: without `pub` (private to the owner); `Some(None)`: `pub`; `Some(Some(area))`: `pub(…)`.
    pub(in crate::compile) vis: Option<Option<VisArea>>,
    /// Where the `use` starts.
    pub(in crate::compile) decl_at: Pos,
}

/// A command a path reaches: package, command, and the hidden `use` when it is not visible.
type CommandAt = (String, String, Option<(usize, Pos)>);

/// A command of a package that a module brings in by itself at the top (`use std::text::len`, `pub use facade::len as
/// size`).
#[derive(Clone)]
pub(in crate::compile) struct CommandReexport {
    /// The module whose `use` it is.
    pub(in crate::compile) owner: usize,
    /// The name in the module.
    pub(in crate::compile) local: String,
    pub(in crate::compile) package: String,
    pub(in crate::compile) command: String,
    /// As [`ModuleReexport::vis`].
    pub(in crate::compile) vis: Option<Option<VisArea>>,
    pub(in crate::compile) decl_at: Pos,
}

impl Compiler<'_> {
    /// Finds the modules and packages every module brings in with `use` (named or by a `*` of a module that passes them
    /// on), before the `use`s are registered.
    pub(in crate::compile) fn find_module_reexports(&mut self, asts: &[&Module]) {
        let outer = self.cur_mod;
        for _ in 0..=asts.len() {
            let mut changed = false;
            for (m, ast) in asts.iter().enumerate() {
                self.cur_mod = m;
                let own = self.modules[m].name.clone();
                for imp in &ast.imports {
                    let key = format!("{own}::{}", imp.local);
                    if self.module_reexports.contains_key(&key)
                        || self.module_index.contains_key(&key)
                    {
                        continue;
                    }
                    let path = self.use_target(&imp.path);
                    let target = if let Some(&i) = self.module_index.get(&path) {
                        ReexportTarget::Module(i)
                    } else if let Some(pkg) = self.package_path(&path) {
                        if imp.aliased {
                            continue;
                        }
                        ReexportTarget::Package(pkg.to_string())
                    } else if let Some(r) = self.module_reexports.get(&path)
                        && self.reexport_visible(m, r)
                    {
                        r.target.clone()
                    } else {
                        // A command of a package (`use std::text::len`, `use facade::len`)
                        if !self
                            .command_reexports
                            .iter()
                            .any(|r| r.owner == m && r.local == imp.local)
                            && let Some((package, command, _)) = self.command_path(&path)
                        {
                            let vis = self.reexport_vis(imp.reexport.as_ref(), imp.decl_at);
                            self.command_reexports.push(CommandReexport {
                                owner: m,
                                local: imp.local.clone(),
                                package,
                                command,
                                vis,
                                decl_at: imp.decl_at,
                            });
                            changed = true;
                        }
                        continue;
                    };
                    let vis = self.reexport_vis(imp.reexport.as_ref(), imp.decl_at);
                    self.module_reexports.insert(
                        key,
                        ModuleReexport {
                            target,
                            owner: m,
                            vis,
                            decl_at: imp.decl_at,
                        },
                    );
                    changed = true;
                }
                for g in &ast.globs {
                    let path = self.use_target(&g.path);
                    if g.reexport.is_some()
                        && let Some(pkg) = self
                            .module_by_path(&path)
                            .is_none()
                            .then(|| self.glob_package(&path))
                            .flatten()
                    {
                        let pkg = pkg.to_string();
                        if !self.package_glob_reexports.iter().any(|r| {
                            r.owner == m && r.target == ReexportTarget::Package(pkg.clone())
                        }) {
                            let vis = self.reexport_vis(g.reexport.as_ref(), g.decl_at);
                            self.package_glob_reexports.push(ModuleReexport {
                                target: ReexportTarget::Package(pkg),
                                owner: m,
                                vis,
                                decl_at: g.decl_at,
                            });
                            changed = true;
                        }
                        continue;
                    }
                    let Some(src) = self.module_by_path(&path) else {
                        continue;
                    };
                    if src == m {
                        continue;
                    }
                    if g.reexport.is_some() {
                        // The packages `src` passes on by `*` go on with this `pub use src::*`
                        let passed: Vec<ReexportTarget> = self
                            .package_glob_reexports
                            .iter()
                            .filter(|r| r.owner == src && self.reexport_visible(m, r))
                            .map(|r| r.target.clone())
                            .collect();
                        for target in passed {
                            if self
                                .package_glob_reexports
                                .iter()
                                .any(|r| r.owner == m && r.target == target)
                            {
                                continue;
                            }
                            let vis = self.reexport_vis(g.reexport.as_ref(), g.decl_at);
                            self.package_glob_reexports.push(ModuleReexport {
                                target,
                                owner: m,
                                vis,
                                decl_at: g.decl_at,
                            });
                            changed = true;
                        }
                    }
                    let prefix = format!("{}::", self.modules[src].name);
                    let mut passed: Vec<(String, ReexportTarget)> = self
                        .module_reexports
                        .iter()
                        .filter(|(k, r)| {
                            k.strip_prefix(&prefix)
                                .is_some_and(|leaf| !leaf.contains("::"))
                                && r.owner == src
                                && self.reexport_visible(m, r)
                        })
                        .map(|(k, r)| (k[prefix.len()..].to_string(), r.target.clone()))
                        .collect();
                    passed.sort_by(|a, b| a.0.cmp(&b.0));
                    let vis = self.reexport_vis(g.reexport.as_ref(), g.decl_at);
                    for (leaf, target) in passed {
                        let key = format!("{own}::{leaf}");
                        // A name the module brings in itself, or a module under it, comes first
                        if self.module_reexports.contains_key(&key)
                            || self.module_index.contains_key(&key)
                            || ast.imports.iter().any(|i| i.local == leaf)
                        {
                            continue;
                        }
                        self.module_reexports.insert(
                            key,
                            ModuleReexport {
                                target,
                                owner: m,
                                vis: vis.clone(),
                                decl_at: g.decl_at,
                            },
                        );
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        self.cur_mod = outer;
    }

    /// The visibility an `use` gives what it brings in (the current module is the one with the `use`).
    fn reexport_vis(
        &mut self,
        reexport: Option<&Option<VisScope>>,
        at: Pos,
    ) -> Option<Option<VisArea>> {
        let scope = reexport?;
        Some(scope.as_ref().map(|sc| self.resolve_scope(sc, at)))
    }

    /// The package whose command `member` module `src` passes on by `pub use package::*` and the current module can reach
    /// (`facade::len(…)` for `pub use std::text::*` in `facade`).
    /// Also a command the module passes on by itself (`pub use std::text::len as size`: `facade::size(…)`). Returns the
    /// package and the command.
    pub(in crate::compile) fn passed_package_command(
        &self,
        src: usize,
        member: &str,
    ) -> Option<(String, String)> {
        let reach = |vis: &Option<Option<VisArea>>, owner: usize| {
            let r = ModuleReexport {
                target: ReexportTarget::Module(owner),
                owner,
                vis: vis.clone(),
                decl_at: Pos::default(),
            };
            self.reexport_visible(self.cur_mod, &r) || self.sees_every_item()
        };
        if let Some(r) = self
            .command_reexports
            .iter()
            .find(|r| r.owner == src && r.local == member && reach(&r.vis, r.owner))
        {
            return Some((r.package.clone(), r.command.clone()));
        }
        self.package_glob_reexports
            .iter()
            .filter(|r| {
                r.owner == src && (self.reexport_visible(self.cur_mod, r) || self.sees_every_item())
            })
            .find_map(|r| match &r.target {
                ReexportTarget::Package(p)
                    if self
                        .registry
                        .find_command(&format!("{p}::{member}"))
                        .is_some() =>
                {
                    Some((p.clone(), member.to_string()))
                }
                _ => None,
            })
    }

    /// The command of a package that an `use` path names (`std::text::len`, `facade::len` for a module that passes the
    /// package or the command on, `facade::probe::get`): the package, the command, and, when the module that passes the
    /// command on keeps it from the current module, that module and where its `use` starts (for `private_item`).
    pub(in crate::compile) fn command_path(&self, path: &str) -> Option<CommandAt> {
        let (head, leaf) = path.rsplit_once("::")?;
        let has = |p: &str, c: &str| self.registry.find_command(&format!("{p}::{c}")).is_some();
        if let Some(pkg) = self.package_path(head)
            && self.module_by_path(head).is_none()
        {
            return has(pkg, leaf).then(|| (pkg.to_string(), leaf.to_string(), None));
        }
        if let Some((pkg, ..)) = self.passed_package_at(head)
            && has(&pkg, leaf)
        {
            return Some((pkg, leaf.to_string(), None));
        }
        let src = self.module_by_path(head)?;
        if let Some((pkg, cmd)) = self.passed_package_command(src, leaf) {
            return Some((pkg, cmd, None));
        }
        let r = self
            .command_reexports
            .iter()
            .find(|r| r.owner == src && r.local == leaf)?;
        Some((
            r.package.clone(),
            r.command.clone(),
            Some((r.owner, r.decl_at)),
        ))
    }

    /// The package that a written path of modules ends at, through a module that passes it on (`facade::probe` for
    /// `pub use std::probe` in `facade`, `facade::inner::text`), with whether the current module can reach it and the
    /// re-export (for `private_item`). `None` if the path does not end at a package passed on.
    pub(in crate::compile) fn passed_package_at(&self, path: &str) -> Option<PassedPackage> {
        let (m, leaf) = path.rsplit_once("::")?;
        let owner = self.peek_module(m)?;
        let key = format!("{}::{leaf}", self.modules[owner].name);
        if self.module_index.contains_key(&key) {
            return None;
        }
        let r = self.module_reexports.get(&key)?;
        let ReexportTarget::Package(p) = &r.target else {
            return None;
        };
        let visible = self.reexport_visible(self.cur_mod, r) || self.sees_every_item();
        Some((p.clone(), visible, Some((r.owner, r.decl_at)), key))
    }

    /// The command `pkg::member` that a written path names through modules that pass the package on
    /// (`facade::probe::get` for `pub use std::probe` in `facade`, `facade::len` for `pub use std::text::*`), with the
    /// package. The current module's reach is not checked (see [`Self::passed_package_at`]).
    pub(in crate::compile) fn passed_command(&self, written: &str) -> Option<(String, String)> {
        let (m, member) = written.rsplit_once("::")?;
        if let Some((pkg, ..)) = self.passed_package_at(m)
            && self
                .registry
                .find_command(&format!("{pkg}::{member}"))
                .is_some()
        {
            return Some((format!("{pkg}::{member}"), pkg));
        }
        let midx = self.peek_module(m)?;
        let (pkg, cmd) = self.passed_package_command(midx, member)?;
        Some((format!("{pkg}::{cmd}"), pkg))
    }

    /// Whether module `acc` can reach what `r` brings in.
    pub(in crate::compile) fn reexport_visible(&self, acc: usize, r: &ModuleReexport) -> bool {
        match &r.vis {
            Some(None) => true,
            Some(Some(area)) => self.sees_scope_from(acc, r.owner, Some(area)),
            None => self.sees_scope_from(acc, r.owner, None),
        }
    }

    /// The module at `path`: a module itself, or one that another module passes on (`facade::inner` for
    /// `pub use inner` in `facade`). Whether the current module can reach it is not checked.
    pub(in crate::compile) fn module_by_path(&self, path: &str) -> Option<usize> {
        if let Some(&i) = self.module_index.get(path) {
            return Some(i);
        }
        match self.module_reexports.get(path)?.target {
            ReexportTarget::Module(i) => Some(i),
            ReexportTarget::Package(_) => None,
        }
    }

    /// Registers an `use` of a module or package that another module brought in (`use facade::inner`). Returns whether
    /// `path` is one.
    pub(in crate::compile) fn declare_reexported_use(
        &mut self,
        imp: &crate::syntax::ast::Import,
        path: &str,
    ) -> bool {
        let Some(r) = self.module_reexports.get(path).cloned() else {
            return false;
        };
        if self.module_index.contains_key(path) {
            return false;
        }
        if !self.reexport_visible(self.cur_mod, &r) && !self.sees_every_item() {
            let leaf = path.rsplit("::").next().unwrap_or(path);
            let written = format!("{}::{leaf}", self.modules[r.owner].name);
            self.private_item_error(imp.pos, &written, Some((r.owner, r.decl_at)));
            // Still brought in, so that its uses report nothing more (`yomi fix` adds `pub` to the `use`)
            match r.target {
                ReexportTarget::Module(i) => {
                    self.md_mut().imports.insert(imp.local.clone(), i);
                }
                ReexportTarget::Package(pkg) => {
                    self.md_mut().pkg_imports.insert(pkg);
                }
            }
            return true;
        }
        let site = ImportSite {
            module: self.cur_mod,
            local: imp.local.clone(),
            path: imp.path.clone(),
            pos: imp.pos,
            item: false,
        };
        // A `pub use` is for other modules, so it is not reported as unused
        let report = imp.reexport.is_none();
        match r.target {
            ReexportTarget::Module(i) => {
                self.md_mut().imports.insert(imp.local.clone(), i);
                if report {
                    self.import_sites.push(site);
                }
            }
            ReexportTarget::Package(pkg) => {
                if imp.aliased {
                    self.name_error(imp.pos, DiagCode::PackageAlias, &imp.path);
                    return true;
                }
                self.md_mut().pkg_imports.insert(pkg.clone());
                if report {
                    self.import_sites.push(ImportSite { local: pkg, ..site });
                }
            }
        }
        true
    }

    /// The commands module `src` brings in by themselves that the current module can reach (for an `use src::*`): the
    /// name, the package and the command.
    pub(in crate::compile) fn passed_commands(&self, src: usize) -> Vec<(String, String, String)> {
        let cur = self.cur_mod;
        self.command_reexports
            .iter()
            .filter(|r| {
                r.owner == src && {
                    let m = ModuleReexport {
                        target: ReexportTarget::Module(src),
                        owner: src,
                        vis: r.vis.clone(),
                        decl_at: r.decl_at,
                    };
                    self.reexport_visible(cur, &m)
                }
            })
            .map(|r| (r.local.clone(), r.package.clone(), r.command.clone()))
            .collect()
    }

    /// Brings in the modules and packages that module `src` passes on, for an `use src::*` of the current module (unless
    /// the module names an `use` the same).
    pub(in crate::compile) fn glob_reexports(&mut self, src: usize) {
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
        // The packages it passes on by `*`: their commands are written alone (`use facade::*` then `len(…)`)
        let packages: Vec<String> = self
            .package_glob_reexports
            .iter()
            .filter(|r| r.owner == src && self.reexport_visible(cur, r))
            .filter_map(|r| match &r.target {
                ReexportTarget::Package(p) => Some(p.clone()),
                ReexportTarget::Module(_) => None,
            })
            .collect();
        for p in packages {
            let md = self.md_mut();
            if !md.globs.packages.contains(&p) {
                md.globs.packages.push(p.clone());
            }
            md.pkg_imports.insert(p);
        }
        for (local, pkg, cmd) in self.passed_commands(src) {
            self.md_mut()
                .command_uses
                .entry(local)
                .or_insert((pkg, cmd));
        }
        for (leaf, target) in found {
            let md = self.md_mut();
            match target {
                ReexportTarget::Module(i) => {
                    md.imports.entry(leaf).or_insert(i);
                }
                ReexportTarget::Package(p) => {
                    md.pkg_imports.insert(p);
                }
            }
        }
    }
}

/// A package reached through a module that passes it on ([`Compiler::passed_package_at`]): the package, whether the
/// current module can reach it, the re-export's module and position (for `private_item`), and the written key.
pub(in crate::compile) type PassedPackage = (String, bool, Option<(usize, Pos)>, String);
