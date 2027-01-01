//! Parsing the modules and gathering what they declare before the passes.

use super::*;

#[cfg(feature = "repl")]
/// To classify lines (whether `name「` is a quote line), first picks up the identity names of all modules, then parses the
/// modules.
pub(in crate::compile) fn parse_program_modules(
    modules: &[(&str, &str)],
    kinds: &[(String, SourceKind)],
) -> Vec<Module> {
    parse_modules(modules, kinds, &[], &[]).0
}

/// `kinds` are the file kinds given at compile time; a module not given as a script is a core language file. `lowered` are
/// the lines that replaced block embeddings, and `packages` the packages whose modules are named under them.
pub(super) fn parse_modules(
    modules: &[(&str, &str)],
    kinds: &[(String, SourceKind)],
    lowered: &[LoweredLines],
    packages: &[String],
) -> (Vec<Module>, Vec<Diagnostic>) {
    let mut asts: Vec<Module> = Vec::new();
    let mut diags: Vec<Diagnostic> = Vec::new();
    let mut idents = IdentMap::default();
    for (name, source) in modules {
        idents
            .entry((*name).to_string())
            .or_insert_with(|| scan_identities(source));
    }
    if !packages.is_empty() {
        let packages = packages.iter().cloned().collect();
        idents.insert(crate::syntax::parser::CRATES.to_string(), packages);
    }
    crate::syntax::parser::add_reexported_identities(&mut idents, modules);
    for (name, source) in modules {
        let script = kinds.iter().any(|(m, k)| {
            *k == SourceKind::Script && crate::base::ident::normalize_name(m) == *name
        });
        let lines = lowered
            .iter()
            .find(|(m, _)| m == name)
            .map_or(&[][..], |(_, l)| l);
        let (ast, mut d) =
            crate::syntax::parser::parse_lowered(source, name, &idents, !script, lines);
        diags.append(&mut d);
        asts.push(ast);
    }
    (asts, diags)
}

/// Reports what a package's source cannot declare (`spec/host/03-packages.md` 3.1a): only `use`, labels and `fn`s.
pub(super) fn check_package_source(
    package: &str,
    module: &str,
    ast: &Module,
    diags: &mut Vec<Diagnostic>,
) {
    let found = ast
        .vars
        .iter()
        .map(|d| ("variable", d.pos))
        .chain(ast.identities.iter().map(|d| ("identity", d.pos)));
    for (what, pos) in found {
        diags.push(Diagnostic {
            module: module.to_string(),
            line: pos.line,
            col: pos.col,
            severity: Severity::Error,
            code: DiagCode::InvalidPackageSource,
            args: vec![("package", s(package)), ("what", s(what))],
        });
    }
}

/// Checks module names, and makes a table to look them up by name and the containers for declarations. Only the first
/// module with a valid name can be looked up by name.
pub(super) fn declare_modules(
    modules: &[(&str, &str)],
    (repl_idx, pkg_modules): (Option<usize>, &HashMap<String, usize>),
    registry: &Registry,
    asts: &[&Module],
    diags: &mut Vec<Diagnostic>,
) -> (HashMap<String, usize>, Vec<ModDecl>) {
    let mut module_index: HashMap<String, usize> = HashMap::default();
    let mut decls: Vec<ModDecl> = Vec::new();
    for (i, (name, _)) in modules.iter().enumerate() {
        let pkg_key = pkg_modules.iter().find(|(_, m)| **m == i).map(|(k, _)| k);
        let problem = if Some(i) == repl_idx || pkg_key.is_some() {
            // The modules under a package's own module are found by their paths, as the script's modules are
            if pkg_key.is_some_and(|k| k.contains("::")) {
                module_index.insert((*name).to_string(), i);
            }
            None
        } else if !is_module_name(name) {
            Some(DiagCode::InvalidModuleName)
        } else if module_index.contains_key(*name)
            || registry.module_collides(name)
            || registry.is_package_path(name)
        {
            // Packages (and namespaces in which the host declared variables) and module names cannot collide. A module may
            // start with a package namespace other than `std` (`sketch::util`) unless its path is a package (`sketch::gfx`)
            Some(DiagCode::DuplicateModule)
        } else {
            module_index.insert((*name).to_string(), i);
            None
        };
        if let Some(code) = problem {
            diags.push(Diagnostic {
                module: (*name).to_string(),
                line: 1,
                col: 1,
                severity: Severity::Error,
                code,
                args: vec![("name", s(name))],
            });
        }
        decls.push(ModDecl {
            name: (*name).to_string(),
            global_map: HashMap::default(),
            consts: HashMap::default(),
            label_map: HashMap::default(),
            fn_map: HashMap::default(),
            identities: HashMap::default(),
            early_identities: HashMap::default(),
            early_fns: HashMap::default(),
            early_labels: HashMap::default(),
            poisoned: asts[i].poisoned.clone(),
            private: asts[i].privates.iter().cloned().collect(),
            scopes: HashMap::default(),
            imports: HashMap::default(),
            pkg_imports: HashSet::default(),
            bad_imports: HashSet::default(),
            std_consts: HashMap::default(),
            std_reexports: Vec::new(),
            std_const_uses: HashMap::default(),
            command_uses: HashMap::default(),
            type_map: HashMap::default(),
            trait_map: HashMap::default(),
            aliases: HashMap::default(),
            globs: Default::default(),
        });
    }
    (module_index, decls)
}

/// Sorts diagnostics by module order, line and column. Modules that are not in `modules` (the `migrations` module and frozen
/// schema files) come after them: frozen schema files in path order, then `migrations`. One place read more than once (a
/// constraint, for the `fn` and for its body) reports the same diagnostic each time: one is kept.
pub(super) fn sort_diagnostics(diags: &mut Vec<Diagnostic>, modules: &[(&str, &str)]) {
    let order: HashMap<&str, usize> = {
        let mut order = HashMap::default();
        for (i, (name, _)) in modules.iter().enumerate() {
            order.entry(*name).or_insert(i);
        }
        order
    };
    diags.sort_by_cached_key(|d| {
        let idx = order.get(d.module.as_str()).copied();
        (
            idx.unwrap_or(usize::MAX),
            idx.is_none() && migrate::is_migrations_module(&d.module),
            if idx.is_none() {
                d.module.clone()
            } else {
                String::new()
            },
            d.line,
            d.col,
        )
    });
    let mut kept: Vec<Diagnostic> = Vec::with_capacity(diags.len());
    for d in diags.drain(..) {
        let same_place = |k: &&Diagnostic| (&k.module, k.line, k.col) == (&d.module, d.line, d.col);
        if !kept.iter().rev().take_while(same_place).any(|k| *k == d) {
            kept.push(d);
        }
    }
    *diags = kept;
}

/// Identity declarations (in module order, then declaration order; duplicates of the same name are errors, so they do not
/// come here).
pub(super) fn collect_units(
    c: &Compiler<'_>,
    asts: &[&Module],
    scripts: &[usize],
    (label_base, fn_base): (&[usize], &[usize]),
) -> Vec<crate::tooling::source_map::UnitDecl> {
    use crate::tooling::source_map::{UnitDecl, UnitKind, UnitParam};
    let decl = |m: usize, d: &LabelDecl, sig: &Sig, kind: UnitKind| UnitDecl {
        module: c.modules[m].name.clone(),
        name: d.name.clone(),
        kind,
        name_at: crate::compile::stmt::text::src_pos(d.pos),
        params: d
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| UnitParam {
                name: p.name.clone(),
                ty: crate::syntax::canon::ty(&p.ty),
                default: sig.defaults.get(i).cloned().flatten().map(|v| {
                    match sig.params.get(i).and_then(Option::as_ref) {
                        Some(ty) => v.without_tables(ty, &c.types),
                        None => v,
                    }
                }),
                mut_ref: p.mut_ref.is_some(),
            })
            .collect(),
    };
    let mut out = Vec::new();
    for &m in scripts {
        let ast = asts[m];
        let mut units: Vec<(Pos, UnitDecl)> = Vec::new();
        for (i, l) in ast.labels.iter().enumerate() {
            let sig = &c.sigs[label_base[m] + i];
            units.push((l.pos, decl(m, l, sig, UnitKind::Label)));
        }
        // Methods are kept with their type's name (`Type.name`)
        for (i, f) in ast.fns.iter().enumerate() {
            if !f.name.contains('.') {
                let sig = &c.fn_sigs[fn_base[m] + i];
                units.push((f.pos, decl(m, f, sig, UnitKind::Fn)));
            }
        }
        units.sort_by_key(|(p, _)| (p.line, p.col));
        out.extend(units.into_iter().map(|(_, u)| u));
    }
    out
}

pub(super) fn collect_identities(asts: &[&Module]) -> Vec<IdentityInfo> {
    let mut identities: Vec<IdentityInfo> = Vec::new();
    for (m, ast) in asts.iter().enumerate() {
        for d in &ast.identities {
            if !identities
                .iter()
                .any(|i| i.module as usize == m && i.name == d.name)
            {
                identities.push(IdentityInfo {
                    module: m as u32,
                    name: d.name.clone(),
                    display: d.display.clone(),
                    parts: vec![TextPart::Lit(d.display.clone())],
                    name_at: crate::compile::stmt::text::src_pos(d.pos),
                    map: crate::compile::stmt::text::body_map(
                        &d.display_parts,
                        Pos {
                            line: d.display_at.line,
                            col: d.display_at.col + 1,
                        },
                        None,
                    ),
                });
            }
        }
    }
    identities
}
