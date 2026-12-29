//! Applying the `migrate` blocks to the variables of a save or persistent data when loading it
//! (`spec/host/04-save/`, 4.6; `spec/language/14-migrate.md`).

use alloc::collections::{BTreeMap, BTreeSet};

mod walk;

use super::adapt::Fitting;
use super::*;
use crate::host::type_expand::Expander;
use crate::program::{MigrateBlock, MigrateOp, TypeStatements};
use crate::value::saved::SavedNode;
use crate::value::{Ty, TypeDecl};

/// The migrations of one package: its blocks and frozen schemas, and its current schema version.
#[derive(Clone, Copy)]
pub(in crate::vm) struct Scope<'p> {
    pub code: &'p crate::program::MigrateCode,
    pub to: u32,
}

impl<'p> Scope<'p> {
    /// The root package's.
    pub(in crate::vm) fn root(program: &'p Program) -> Self {
        Scope {
            code: &program.migrate,
            to: program.schema_version(),
        }
    }
}

/// The result of the migration.
#[derive(Default)]
pub(in crate::vm) struct Migration {
    /// Variables made by `convert` or `rename` (the new names).
    pub migrated: Vec<String>,
    /// Variables whose `convert` failed and that were left out (`Lenient`).
    pub failed: Vec<String>,
    /// The types whose values were fitted to a newer declaration on the way.
    pub adapted: Vec<String>,
}

/// Which declarations the type of a variable is written in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Decls {
    /// The declarations in the save.
    Saved,
    /// A frozen schema of that version.
    Frozen(u32),
    /// The current scripts.
    Script,
}

#[derive(Clone)]
struct Var {
    value: SavedValue,
    /// The type as written (declared types are not expanded).
    ty: String,
    decls: Decls,
    migrated: bool,
}

/// The data to load and the declarations its types are written in.
pub(in crate::vm) struct Saved<'s> {
    pub types: &'s [(String, String)],
    pub decls: &'s [TypeDecl],
    pub vars: &'s mut Vec<(String, SavedValue)>,
    pub host_vars: &'s mut Vec<(String, SavedValue)>,
    pub var_types: &'s mut Vec<(String, String)>,
}

/// Renames the types of the `struct` and `enum` values in `value`. `f` returns the new name, or `None` to keep it.
fn rename_types(value: &mut SavedValue, f: &dyn Fn(&str) -> Option<String>) {
    for node in &mut value.0 {
        match node {
            SavedNode::Struct { ty, .. }
            | SavedNode::Enum { ty, .. }
            | SavedNode::EnumNamed { ty, .. } => {
                if let Some(n) = f(ty) {
                    *ty = n.into();
                }
            }
            _ => {}
        }
    }
}

/// The declarations of a schema version, as `TypeDecl`s and as shapes.
type VersionKinds = (Vec<TypeDecl>, Vec<(String, String)>);

/// The declarations of each kind, as `TypeDecl`s (to fit values) and as shapes (to expand types).
struct Kinds<'p> {
    program: &'p Program,
    /// The declarations of each frozen version, with the current declarations of the types it does not declare (the
    /// types of other packages, already migrated to their current shape), as `TypeDecl`s and as shapes.
    frozen: BTreeMap<u32, VersionKinds>,
    saved_decls: &'p [TypeDecl],
    saved_types: &'p [(String, String)],
    current: Vec<(String, String)>,
}

/// The declarations of each frozen version of `code`, completed with the current declarations it does not have.
fn frozen_kinds(
    program: &Program,
    code: &crate::program::MigrateCode,
) -> BTreeMap<u32, VersionKinds> {
    code.schemas
        .iter()
        .map(|(k, f)| {
            let mut types = f.types.clone();
            let mut shapes = f.decls.clone();
            for t in &program.types {
                if !types.iter().any(|x| x.name == t.name) {
                    types.push(t.clone());
                }
                if !shapes.iter().any(|(n, _)| **n == *t.name) {
                    shapes.push((t.name.to_string(), t.signature()));
                }
            }
            (*k, (types, shapes))
        })
        .collect()
}

impl Kinds<'_> {
    fn decls(&self, d: Decls) -> &[TypeDecl] {
        match d {
            Decls::Saved => self.saved_decls,
            Decls::Frozen(k) => self.frozen.get(&k).map_or(&[][..], |s| &s.0[..]),
            Decls::Script => &self.program.types,
        }
    }

    fn shapes(&self, d: Decls) -> &[(String, String)] {
        match d {
            Decls::Saved => self.saved_types,
            Decls::Frozen(k) => self.frozen.get(&k).map_or(&[][..], |s| &s.1[..]),
            Decls::Script => &self.current,
        }
    }

    fn expand(&self, v: &Var) -> String {
        Expander::new(self.shapes(v.decls)).expand(&v.ty)
    }

    /// Fits the variables written in older declarations to the declarations `to`. A variable whose type then has the same
    /// shape as in `to` is written in `to` from then on. Returns the fitted types, or `None` if a value is broken.
    fn fit_all(
        &self,
        state: &mut BTreeMap<String, Var>,
        to: Decls,
        stmts: &TypeStatements,
    ) -> Option<Vec<String>> {
        let mut adapted = Vec::new();
        let mut fittings: BTreeMap<Decls, Fitting> = BTreeMap::new();
        let target = self.decls(to);
        let target_shapes = self.shapes(to);
        for v in state.values_mut().filter(|v| v.decls != to) {
            let f = fittings.entry(v.decls).or_insert_with(|| {
                Fitting::new(self.decls(v.decls), target, stmts, &|f| {
                    super::resolve::fn_name(self.program, f)
                })
            });
            if !f.fit(&mut v.value) {
                return None;
            }
            let mut shapes = self.shapes(v.decls).to_vec();
            for (name, sig) in &mut shapes {
                let converted = stmts.converted.iter().any(|(o, _)| o == name);
                if let Some(n) = f.target(name) {
                    *name = n.to_string();
                }
                if (converted || f.adapted.contains(name))
                    && let Some(t) = crate::value::find_type(target, name)
                {
                    *sig = t.signature();
                }
            }
            let ty = f.rename_in(&v.ty);
            if Expander::new(&shapes).expand(&ty) == Expander::new(target_shapes).expand(&ty) {
                v.ty = ty;
                v.decls = to;
            }
            adapted.extend(f.adapted.iter().cloned());
        }
        Some(adapted)
    }
}

/// Applies `migrate (from+1)` … `migrate (to)` to the variables (`save var`s and the host's `Kind::Save` variables, or
/// the `persistent` ones), fitting the values to each version's declarations after its statements and to the scripts'
/// at the end, and rewrites their types in `var_types` as expanded type strings. Does nothing when the save is as new as
/// the scripts. `Strict` fails on a `convert` that fails at run time; `Lenient` leaves the variable out.
pub(in crate::vm) fn apply(
    program: &Program,
    registry: &Registry,
    cfg: &VmConfig,
    (scope, from, force): (Scope<'_>, u32, bool),
    persistent: bool,
    saved: Saved<'_>,
) -> Result<Migration, LoadError> {
    let to = scope.to;
    if from >= to && !force {
        return Ok(Migration::default());
    }
    let Saved {
        types: saved_types,
        decls: saved_decls,
        vars,
        host_vars,
        var_types,
    } = saved;
    let mut state: BTreeMap<String, Var> = BTreeMap::new();
    for (name, value) in vars.drain(..).chain(host_vars.drain(..)) {
        let Some((_, ty)) = var_types.iter().find(|(n, _)| *n == name) else {
            return fail(LoadErrorKind::Corrupt);
        };
        state.insert(
            name,
            Var {
                value,
                ty: ty.clone(),
                decls: Decls::Saved,
                migrated: false,
            },
        );
    }
    var_types.clear();
    let kinds = Kinds {
        program,
        frozen: frozen_kinds(program, scope.code),
        saved_decls,
        saved_types,
        current: program
            .types
            .iter()
            .map(|t| (t.name.to_string(), t.signature()))
            .collect(),
    };
    let mut evaluator: Option<Vm<'_>> = None;
    let mut failed: Vec<String> = Vec::new();
    let mut adapted: Vec<String> = Vec::new();
    let no_stmts = TypeStatements::default();
    for n in from + 1..=to {
        let block = scope.code.blocks.iter().find(|b| b.version == n);
        if let Some(block) = block {
            let mut runner = Runner {
                program,
                code: scope.code,
                registry,
                cfg,
                evaluator: &mut evaluator,
            };
            run_block(
                &mut runner,
                &kinds,
                (block, persistent),
                &mut state,
                &mut failed,
            )?;
        }
        let target = if scope.code.schemas.contains_key(&n) {
            Decls::Frozen(n)
        } else {
            Decls::Script
        };
        let stmts = block.map_or(&no_stmts, |b| &b.types);
        match kinds.fit_all(&mut state, target, stmts) {
            Some(a) => adapted.extend(a),
            None => return fail(LoadErrorKind::Corrupt),
        }
    }
    match kinds.fit_all(&mut state, Decls::Script, &no_stmts) {
        Some(a) => adapted.extend(a),
        None => return fail(LoadErrorKind::Corrupt),
    }
    if cfg.load_policy == LoadPolicy::Strict && !failed.is_empty() {
        failed.sort();
        failed.dedup();
        return fail(LoadErrorKind::MigrateFailed(failed));
    }
    let kind = if persistent {
        Kind::Persistent
    } else {
        Kind::Save
    };
    let is_host = |name: &str| {
        registry
            .vars()
            .iter()
            .any(|d| d.kind == kind && d.name == *name)
    };
    let mut migrated = Vec::new();
    let mut host_types = Vec::new();
    for (name, v) in state {
        let entry = (name.clone(), kinds.expand(&v));
        if v.migrated {
            migrated.push(name.clone());
        }
        if is_host(&name) {
            host_types.push(entry);
            host_vars.push((name, v.value));
        } else {
            var_types.push(entry);
            vars.push((name, v.value));
        }
    }
    var_types.extend(host_types);
    failed.sort();
    failed.dedup();
    adapted.sort();
    adapted.dedup();
    Ok(Migration {
        migrated,
        failed,
        adapted,
    })
}

/// Runs the `convert` expressions of the blocks, on a VM made when the first one runs.
struct Runner<'p, 'e> {
    program: &'p Program,
    code: &'p crate::program::MigrateCode,
    registry: &'p Registry,
    cfg: &'e VmConfig,
    evaluator: &'e mut Option<Vm<'p>>,
}

impl Runner<'_, '_> {
    /// Runs the hidden label of a `convert` of block `n` on a value written in the names of the older version. Returns
    /// the new value, written in the names of the block's version, or `None` if it failed at run time.
    fn run(
        &mut self,
        n: u32,
        label: usize,
        new_frozen: bool,
        value: &SavedValue,
    ) -> Result<Option<SavedValue>, LoadError> {
        let old_names = self
            .code
            .schemas
            .get(&(n - 1))
            .map(|s| &s.versioned[..])
            .unwrap_or(&[]);
        let mut arg = value.clone();
        rename_types(&mut arg, &|t| {
            old_names
                .iter()
                .any(|x| x == t)
                .then(|| format!("v{}::{t}", n - 1))
        });
        let Some(arg) = arg.decode() else {
            return fail(LoadErrorKind::Corrupt);
        };
        if self.evaluator.is_none() {
            *self.evaluator = Some(Vm::blank_for_load(
                ProgRef::Borrowed(self.program),
                RegRef::Borrowed(self.registry),
                self.cfg.clone(),
            )?);
        }
        let vm = self.evaluator.as_mut().expect("作った");
        let Some(res) = vm.eval_label(label, arg) else {
            return Ok(None);
        };
        let mut out = SavedValue::from_value(&res);
        if new_frozen {
            let prefix = format!("v{n}::");
            rename_types(&mut out, &|t| t.strip_prefix(&prefix).map(str::to_string));
        }
        Ok(Some(out))
    }

    /// Converts the values of the types of the block's `convert type`s in `value`: by the type `ty` written in `decls`
    /// when it is known, otherwise by the names of the values. `Ok(false)` if a conversion failed at run time.
    fn convert_types(
        &mut self,
        block: &MigrateBlock,
        value: &mut SavedValue,
        typed: Option<(&Ty, &[TypeDecl])>,
    ) -> Result<bool, LoadError> {
        let Some(start) = walk::starts(&value.0) else {
            return fail(LoadErrorKind::Corrupt);
        };
        let Some(last) = value.0.len().checked_sub(1) else {
            return Ok(true);
        };
        let mut roots = match typed {
            Some((ty, decls)) => {
                let mut out = Vec::new();
                walk::Typed {
                    nodes: &value.0,
                    start: &start,
                    decls,
                    converts: &block.converts,
                }
                .roots(last, ty, &mut out);
                out
            }
            None => walk::named_roots(&value.0, &start, &block.converts),
        };
        roots.sort_by_key(|r| core::cmp::Reverse(r.0));
        for (root, c) in roots {
            let first = start[root];
            let conv = &block.converts[c];
            let sub = SavedValue(value.0[first..=root].to_vec());
            match self.run(block.version, conv.label, conv.new_frozen, &sub)? {
                Some(out) => {
                    value.0.splice(first..=root, out.0);
                }
                None => return Ok(false),
            }
        }
        Ok(true)
    }
}

/// Runs the statements of one `migrate` block on the variables: the variable statements, then the `convert type`s on the
/// values of the variables that no `convert` made.
fn run_block(
    runner: &mut Runner<'_, '_>,
    kinds: &Kinds<'_>,
    (block, persistent): (&MigrateBlock, bool),
    state: &mut BTreeMap<String, Var>,
    failed: &mut Vec<String>,
) -> Result<(), LoadError> {
    let n = block.version;
    let mut handled: BTreeSet<String> = BTreeSet::new();
    let mut made: Vec<(String, Var)> = Vec::new();
    let mut converted: BTreeSet<String> = BTreeSet::new();
    for op in block.ops.iter().filter(|o| op_persistent(o) == persistent) {
        match op {
            MigrateOp::Drop { old, .. } => {
                handled.insert(old.clone());
            }
            MigrateOp::Rename { old, new, .. } => {
                handled.insert(old.clone());
                if let Some(v) = state.get(old) {
                    made.push((
                        new.clone(),
                        Var {
                            migrated: true,
                            ..v.clone()
                        },
                    ));
                }
            }
            MigrateOp::Convert {
                old,
                new,
                new_ty,
                label,
                new_frozen,
                ..
            } => {
                handled.insert(old.clone());
                let Some(v) = state.get(old) else {
                    continue;
                };
                converted.insert(new.clone());
                match runner.run(n, *label, *new_frozen, &v.value)? {
                    Some(out) => made.push((
                        new.clone(),
                        Var {
                            value: out,
                            ty: new_ty.clone(),
                            decls: if *new_frozen {
                                Decls::Frozen(n)
                            } else {
                                Decls::Script
                            },
                            migrated: true,
                        },
                    )),
                    None => failed.push(new.clone()),
                }
            }
        }
    }
    for old in &handled {
        state.remove(old);
    }
    state.extend(made);
    if block.converts.is_empty() {
        return Ok(());
    }
    let mut lost = Vec::new();
    for (name, v) in state.iter_mut().filter(|(k, _)| !converted.contains(*k)) {
        let decls = kinds.decls(v.decls);
        let ty = walk::parse_type(&v.ty, decls);
        let typed = ty.as_ref().map(|t| (t, decls));
        if !runner.convert_types(block, &mut v.value, typed)? {
            lost.push(name.clone());
        }
    }
    for name in lost {
        state.remove(&name);
        failed.push(name);
    }
    Ok(())
}

/// Calls a function on each value until it returns `false` (and then returns `false`).
pub(in crate::vm) type EachValue<'a> = dyn FnMut(&mut super::TypedEach<'_>) -> bool + 'a;

/// Applies the statements about types of `migrate (from+1)` … `migrate (to)` to values outside the variables (local
/// variables, the call stack, other flows), version by version, and rewrites the saved declarations `types` to the
/// current names and shapes of the types they changed. Does nothing when no block in between has such statements. A value
/// whose `convert type` fails becomes `()` (its local variable then no longer fits, and the position goes back).
pub(in crate::vm) fn apply_to_values(
    program: &Program,
    registry: &Registry,
    cfg: &VmConfig,
    (scope, from, saved_decls): (Scope<'_>, u32, &[TypeDecl]),
    types: &mut [(String, String)],
    each: &mut EachValue<'_>,
) -> Result<(), LoadError> {
    let to = scope.to;
    let blocks: Vec<&MigrateBlock> = scope
        .code
        .blocks
        .iter()
        .filter(|b| b.version > from && b.version <= to)
        .collect();
    if blocks
        .iter()
        .all(|b| b.converts.is_empty() && b.types == TypeStatements::default())
    {
        return Ok(());
    }
    let kinds = Kinds {
        program,
        frozen: frozen_kinds(program, scope.code),
        saved_decls,
        saved_types: &[],
        current: Vec::new(),
    };
    let mut evaluator: Option<Vm<'_>> = None;
    let mut runner = Runner {
        program,
        code: scope.code,
        registry,
        cfg,
        evaluator: &mut evaluator,
    };
    let no_stmts = TypeStatements::default();
    // The name each saved type has at the current step, and the saved types whose values changed shape
    let mut names: Vec<(String, String)> =
        types.iter().map(|(n, _)| (n.clone(), n.clone())).collect();
    let mut touched: BTreeSet<String> = BTreeSet::new();
    let mut cur = Decls::Saved;
    let mut steps: Vec<(Decls, Option<&MigrateBlock>)> = (from + 1..=to)
        .map(|n| {
            let target = if scope.code.schemas.contains_key(&n) {
                Decls::Frozen(n)
            } else {
                Decls::Script
            };
            (target, blocks.iter().find(|b| b.version == n).copied())
        })
        .collect();
    steps.push((Decls::Script, None));
    // The type of each value the save holds one for, as written in the declarations of the current step
    let mut tys: Vec<Option<String>> = Vec::new();
    each(&mut |_, t| {
        tys.push(t.map(Ty::name));
        true
    });
    for (target, block) in steps {
        if let Some(b) = block.filter(|b| !b.converts.is_empty()) {
            let mut error = None;
            let decls = kinds.decls(cur);
            let mut k = 0;
            let ok = each(&mut |v, _| {
                let ty = tys.get(k).cloned().flatten();
                k += 1;
                let parsed = ty.as_deref().and_then(|t| walk::parse_type(t, decls));
                match runner.convert_types(b, v, parsed.as_ref().map(|t| (t, decls))) {
                    Ok(true) => true,
                    Ok(false) => {
                        *v = SavedValue::from_value(&Value::Unit);
                        true
                    }
                    Err(e) => {
                        error = Some(e);
                        false
                    }
                }
            });
            if let Some(e) = error {
                return Err(e);
            }
            if !ok {
                return fail(LoadErrorKind::Corrupt);
            }
        }
        if cur == target && block.is_none() {
            continue;
        }
        let stmts = block.map_or(&no_stmts, |b| &b.types);
        let f = Fitting::new(kinds.decls(cur), kinds.decls(target), stmts, &|f| {
            super::resolve::fn_name(program, f)
        });
        if !each(&mut |v, _| f.fit(v)) {
            return fail(LoadErrorKind::Corrupt);
        }
        for t in tys.iter_mut().flatten() {
            *t = f.rename_in(t);
        }
        for (orig, now) in &mut names {
            let converted = stmts.converted.iter().any(|(o, _)| o == now);
            if let Some(t) = f.target(now) {
                *now = t.to_string();
            }
            if converted || f.adapted.contains(now) {
                touched.insert(orig.clone());
            }
        }
        cur = target;
    }
    for ((name, sig), (orig, now)) in types.iter_mut().zip(names) {
        *name = now;
        if touched.contains(&orig)
            && let Some(t) = crate::value::find_type(&program.types, name)
        {
            *sig = t.signature();
        }
    }
    Ok(())
}

/// The schema versions a save or persistent data was saved with: the root package's, and the other packages'.
pub(in crate::vm) struct SavedVersions<'s> {
    pub root: u32,
    pub packages: &'s [(String, u32)],
}

/// Checks the saved schema versions of the packages other than the root against the program (`SaveFromNewerVersion`,
/// `SaveVersionUnsupported` with the package). A package missing from the save is not checked (its variables start from
/// their initial values).
pub(in crate::vm) fn check_package_versions(
    program: &Program,
    saved: &[(String, u32)],
) -> Result<(), LoadError> {
    for p in &program.package_migrate {
        let Some(&(_, v)) = saved.iter().find(|(n, _)| *n == p.name) else {
            continue;
        };
        let package = Some(p.name.clone());
        if v > p.schema_version {
            return fail(LoadErrorKind::SaveFromNewerVersion {
                saved: v,
                current: p.schema_version,
                package,
            });
        }
        if v < p.min_save_version {
            return fail(LoadErrorKind::SaveVersionUnsupported {
                saved: v,
                min: p.min_save_version,
                package,
            });
        }
    }
    Ok(())
}

/// Whether loading data saved with `saved` runs migrations (the types of its variables are then already expanded).
pub(in crate::vm) fn migrated_types(program: &Program, saved: &SavedVersions<'_>) -> bool {
    saved.root < program.schema_version()
        || program.package_migrate.iter().any(|p| {
            saved
                .packages
                .iter()
                .any(|(n, v)| *n == p.name && *v < p.schema_version)
        })
}

/// Applies the migrations of every package: the packages other than the root first, in their order, each to its own
/// variables, then the root package to the rest and the host's variables (`spec/host/04-save/`, 4.6).
pub(in crate::vm) fn apply_packages(
    program: &Program,
    registry: &Registry,
    cfg: &VmConfig,
    saved_versions: &SavedVersions<'_>,
    persistent: bool,
    saved: Saved<'_>,
) -> Result<Migration, LoadError> {
    let force = migrated_types(program, saved_versions);
    if program.package_migrate.is_empty() {
        return apply(
            program,
            registry,
            cfg,
            (Scope::root(program), saved_versions.root, force),
            persistent,
            saved,
        );
    }
    let Saved {
        types,
        decls,
        vars,
        host_vars,
        var_types,
    } = saved;
    let names: Vec<String> = program
        .package_migrate
        .iter()
        .map(|p| p.name.clone())
        .collect();
    let owner = |name: &str| {
        crate::base::ident::split_package(name, &names)
            .0
            .to_string()
    };
    let mut all_vars = core::mem::take(vars);
    let mut all_types = core::mem::take(var_types);
    let mut total = Migration::default();
    let mut out_vars = Vec::new();
    let mut out_types = Vec::new();
    let mut run = |package: &str,
                   scope: Scope<'_>,
                   from: u32,
                   host: &mut Vec<(String, SavedValue)>,
                   all_vars: &mut Vec<(String, SavedValue)>,
                   all_types: &mut Vec<(String, String)>|
     -> Result<(), LoadError> {
        let mut sub_vars: Vec<(String, SavedValue)> = Vec::new();
        let mut rest = Vec::new();
        for v in all_vars.drain(..) {
            if owner(&v.0) == package {
                sub_vars.push(v);
            } else {
                rest.push(v);
            }
        }
        *all_vars = rest;
        let mut sub_types: Vec<(String, String)> = Vec::new();
        let mut rest = Vec::new();
        for t in all_types.drain(..) {
            let host_var = package.is_empty() && host.iter().any(|(n, _)| *n == t.0);
            if host_var || (owner(&t.0) == package && sub_vars.iter().any(|(n, _)| *n == t.0)) {
                sub_types.push(t);
            } else {
                rest.push(t);
            }
        }
        *all_types = rest;
        let m = apply(
            program,
            registry,
            cfg,
            (scope, from, force),
            persistent,
            Saved {
                types,
                decls,
                vars: &mut sub_vars,
                host_vars: host,
                var_types: &mut sub_types,
            },
        )?;
        total.migrated.extend(m.migrated);
        total.failed.extend(m.failed);
        total.adapted.extend(m.adapted);
        out_vars.extend(sub_vars);
        out_types.extend(sub_types);
        Ok(())
    };
    let mut no_host = Vec::new();
    for p in &program.package_migrate {
        let from = saved_versions
            .packages
            .iter()
            .find(|(n, _)| *n == p.name)
            .map_or(p.schema_version, |(_, v)| *v);
        let scope = Scope {
            code: &p.code,
            to: p.schema_version,
        };
        run(
            &p.name,
            scope,
            from,
            &mut no_host,
            &mut all_vars,
            &mut all_types,
        )?;
    }
    run(
        "",
        Scope::root(program),
        saved_versions.root,
        host_vars,
        &mut all_vars,
        &mut all_types,
    )?;
    // The variables first, then the host's (the order the types are read in)
    let (host_types, var_part): (Vec<_>, Vec<_>) = out_types
        .into_iter()
        .partition(|(n, _)| host_vars.iter().any(|(h, _)| h == n));
    *vars = out_vars;
    *var_types = var_part;
    var_types.extend(host_types);
    total.failed.sort();
    total.failed.dedup();
    total.adapted.sort();
    total.adapted.dedup();
    Ok(total)
}

fn op_persistent(op: &MigrateOp) -> bool {
    match op {
        MigrateOp::Rename { persistent, .. }
        | MigrateOp::Convert { persistent, .. }
        | MigrateOp::Drop { persistent, .. } => *persistent,
    }
}

impl Vm<'_> {
    /// Runs a hidden label made for a `convert` with `arg` as its parameter. `None` if it failed at run time.
    fn eval_label(&mut self, label: usize, arg: Value) -> Option<Value> {
        self.begin_input(label);
        self.locals[0] = arg;
        let ran = self.run();
        let value = self.stack_top();
        self.clear_stack();
        ran.ok().and(value)
    }

    /// Prepares to run from the start of a label that computes a value (a `convert` or REPL input) (clears the call stack, the stack and the stop state).
    pub(crate) fn begin_input(&mut self, label: usize) {
        let program = self.program.clone();
        self.label = label;
        self.loop_miss = [usize::MAX; 4];
        self.pc = 0;
        self.locals = crate::vm::default_locals(&program, &program.labels[label]);
        self.frames.clear();
        self.fn_frames.clear();
        self.refs.clear();
        self.pending_refs.clear();
        self.cur_fn = None;
        self.stack.clear();
        self.state = State::Ready;
        self.current = None;
        self.cur_src = None;
        self.cap.clear();
        self.choice = crate::vm::ChoiceBuild::default();
        self.total_valid = false;
    }

    /// The value on top of the stack (the value of an expression label).
    pub(crate) fn stack_top(&self) -> Option<Value> {
        self.stack.last().cloned()
    }

    /// Empties the stack.
    pub(crate) fn clear_stack(&mut self) {
        self.stack.clear();
    }
}
