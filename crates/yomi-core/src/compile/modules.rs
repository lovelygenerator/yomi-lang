//! The body of compiling multiple modules.

use super::*;

/// The body of [`compile_modules_impl`]. When `repl` is given, compiles with the REPL module (`<repl>`; the syntax trees
/// of declarations and input are held by `repl`) added after `modules` (the script's modules) (`spec/host/07-repl/`).
pub(super) fn compile_modules_core(
    modules: &[(&str, &str)],
    registry: &Registry,
    options: &CompileOptions,
    failed_sites: &mut Vec<IdSite>,
    facts: &mut Inference,
    repl: Option<&repl::ReplCompile<'_>>,
    outcome: &mut Option<repl::ReplOutcome>,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    // Module names are handled after normalizing to NFC (because file systems normalize file names differently)
    let incremental = repl.and_then(|r| r.incremental.as_ref());
    // Package sources (`spec/host/03-packages.md` 3.1a): (path written in `use`, package name, source). The modules given
    // with these names (taken back from a program's sources) are dropped and added again for the packages that are used.
    // The REPL keeps the modules of its base program, whose indices it relies on.
    let pkg_sources: Vec<(String, &str, &str)> = registry.package_sources().collect();
    let is_pkg_path = |n: &str| pkg_sources.iter().any(|(p, _, _)| p == n);
    let normalized: Vec<(String, &str)> = modules
        .iter()
        .map(|(n, src)| (crate::base::ident::normalize_name(n), *src))
        .filter(|(n, _)| repl.is_some() || !is_pkg_path(n))
        .collect();
    let mut modules: Vec<(&str, &str)> = normalized.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    let (mut parsed, mut diags) = match incremental {
        Some(_) => (Vec::new(), Vec::new()),
        None => parse_modules(&modules),
    };
    if repl.is_none() {
        for (path, _, src) in &pkg_sources {
            let used = parsed
                .iter()
                .any(|m| m.imports.iter().any(|i| i.path == *path));
            if used {
                let (ast, mut d) = parse_with(src, path, &IdentMap::new());
                diags.append(&mut d);
                modules.push((path.as_str(), src));
                parsed.push(ast);
            }
        }
    }
    let pkg_modules: HashMap<String, usize> = modules
        .iter()
        .enumerate()
        .filter_map(|(i, (n, _))| {
            pkg_sources
                .iter()
                .find(|(p, _, _)| p == n)
                .map(|(_, name, _)| ((*name).to_string(), i))
        })
        .collect();
    let n_base = modules.len();
    let repl_idx = repl.map(|_| n_base);
    if repl.is_some() {
        modules.push((repl::REPL_MODULE, ""));
    }
    let modules = &modules[..];
    let mut asts: Vec<&Module> = match incremental {
        Some(inc) => inc.asts.iter().collect(),
        None => parsed.iter().collect(),
    };
    let repl_cur: Option<usize> = repl.and_then(|rc| {
        rc.cur_module
            .and_then(|m| modules[..n_base].iter().position(|(n, _)| *n == m))
    });
    let repl_ast;
    if let Some(rc) = repl {
        repl_ast = repl::build_ast(rc, &asts, repl_cur);
        asts.push(&repl_ast);
    }
    for (name, &m) in &pkg_modules {
        check_package_source(name, modules[m].0, asts[m], &mut diags);
    }
    let (module_index, decls) = declare_modules(
        modules,
        (repl_idx, &pkg_modules),
        registry,
        &asts,
        &mut diags,
    );
    let mut migrate_diags: Vec<Diagnostic> = Vec::new();
    let migrate_info = if repl.is_some() {
        migrate::MigrateInfo::none()
    } else {
        migrate::check_structure(options, &mut migrate_diags)
    };
    let (label_base, fn_base, total_labels, total_fns) = module_bases(&asts);
    if let Some(inc) = incremental {
        let usable = inc.base.migrate == MigrateCode::default()
            && inc.base.labels.len() == label_base[n_base]
            && inc.base.fns.len() >= fn_base[n_base]
            && inc.base.modules.len() == n_base;
        if !usable {
            inc.declined.set(true);
            return Err(Vec::new());
        }
    }
    let mut c = Compiler::start(
        registry,
        options,
        decls,
        module_index,
        (total_labels, total_fns),
    );
    c.pkg_modules = pkg_modules;
    if let (Some(rc), Some(idx)) = (repl, repl_idx) {
        c.repl = Some(repl::ReplState::new(rc, idx, repl_cur));
    }
    if let Some(inc) = incremental {
        c.seed_from_base(inc, fn_base[n_base]);
    }
    // With a base program, only the `<repl>` module's labels and `fn`s are compiled: the others are taken from the base.
    let first = if incremental.is_some() { n_base } else { 0 };
    c.declare_all(&asts, &label_base, &fn_base);
    let mut labels: Vec<Arc<LabelCode>> =
        incremental.map_or_else(Vec::new, |inc| inc.base.labels.clone());
    let mut refs: Vec<LabelRefs> = Vec::new();
    let mut falls: Vec<bool> = Vec::new();
    let mut label_pos: Vec<(usize, Pos)> = Vec::new();
    for (m, ast) in asts.iter().enumerate().skip(first) {
        c.cur_mod = m;
        for (i, l) in ast.labels.iter().enumerate() {
            let (code, falls_through, label_refs) = c.label(l, (label_base[m] + i) as u32);
            labels.push(Arc::new(code));
            refs.push(label_refs);
            falls.push(falls_through);
            label_pos.push((m, l.pos));
        }
    }
    // `fn` (compiled after labels; `fn`s do not affect the order of label diagnostics)
    let mut fns: Vec<Arc<FnCode>> =
        incremental.map_or_else(Vec::new, |inc| inc.base.fns[..fn_base[n_base]].to_vec());
    for (m, ast) in asts.iter().enumerate().skip(first) {
        c.cur_mod = m;
        for (i, f) in ast.fns.iter().enumerate() {
            fns.push(Arc::new(c.fn_code(f, (fn_base[m] + i) as u32)));
        }
    }
    let mut migrate_labels: Vec<LabelCode> = Vec::new();
    let mut migrate_code = MigrateCode::default();
    if repl.is_none() {
        let n_types = c.types.len();
        let planned = migrate::plan(&migrate_info, &mut c, labels.len(), &mut migrate_diags);
        // The versioned copies of old types were only for compiling the expressions
        c.types.truncate(n_types);
        migrate_labels = planned.labels;
        migrate_code = planned.code;
    }
    let mut skip_lambdas = 0;
    if let Some(inc) = incremental {
        skip_lambdas = inc.base.fns.len() - fn_base[n_base];
        fns.extend_from_slice(&inc.base.fns[fn_base[n_base]..]);
    }
    fns.extend(
        std::mem::take(&mut c.lambdas)
            .into_iter()
            .skip(skip_lambdas)
            .map(|f| Arc::new(f.expect("ラムダ式の fn は、作り終えている"))),
    );
    if let Some(inc) = incremental
        && !c.literals.is_empty()
    {
        // Checking a position literal needs the stop IDs of the base labels, which are not collected here
        inc.declined.set(true);
        return Err(Vec::new());
    }
    c.check_literals(&labels, &refs);
    if !c.diags.iter().any(|d| d.severity == Severity::Error) {
        for (m, pos) in std::mem::take(&mut c.reg_overflow) {
            c.cur_mod = m;
            c.error(
                pos,
                DiagCode::TooManyRegisters,
                vec![("limit", DiagArg::Int(i64::from(MAX_REGS)))],
            );
        }
    }
    // When there are errors the usage records are cut off partway, so only warn when there are no errors
    let quiet = repl.is_some_and(|r| r.quiet);
    if !quiet && !c.diags.iter().any(|d| d.severity == Severity::Error) {
        c.warn_unused_imports();
        c.warn_unused_variables();
    }
    let pkg_idx: HashSet<usize> = c.pkg_modules.values().copied().collect();
    if !quiet && incremental.is_none() {
        c.warn_falling_labels(
            (&labels, &refs, &falls, &label_pos),
            modules,
            options,
            |m| Some(m) == repl_idx || pkg_idx.contains(&m),
        );
    }
    // A package's source is the package's own: its warnings are not shown to the scripts' authors
    c.diags.retain(|d| {
        d.severity == Severity::Error
            || !pkg_idx
                .iter()
                .any(|&m| modules.get(m).is_some_and(|(n, _)| *n == d.module))
    });
    diags.append(&mut c.diags);
    diags.append(&mut migrate_diags);
    sort_diagnostics(&mut diags, modules);
    let module_names: Vec<String> = modules.iter().map(|(n, _)| (*n).to_string()).collect();
    // The code of `convert` expressions is attributed to the first module (the `migrations` module is not in the program)
    for l in &mut migrate_labels {
        l.module = 0;
    }
    for f in &mut fns {
        if f.module as usize >= module_names.len() {
            Arc::make_mut(f).module = 0;
        }
    }
    labels.extend(migrate_labels.into_iter().map(Arc::new));
    facts.locals = c
        .local_types
        .iter()
        .filter(|(m, _, _)| *m < modules.len())
        .map(|(m, pos, ty)| LocalType {
            module: modules[*m].0.to_string(),
            line: pos.line,
            col: pos.col,
            ty: ty.clone(),
        })
        .collect();
    let mut blocks: Vec<BlockModule> = c
        .block_modules
        .iter()
        .filter(|(m, _, _)| *m < modules.len())
        .map(|(m, pos, omit)| BlockModule {
            module: modules[*m].0.to_string(),
            line: pos.line,
            col: pos.col,
            omit: omit.clone(),
        })
        .collect();
    let mut hints: Vec<VariantHint> = c
        .variant_hints
        .iter()
        .filter(|(m, _, _)| *m < modules.len())
        .map(|(m, pos, ty)| VariantHint {
            module: modules[*m].0.to_string(),
            line: pos.line,
            col: pos.col,
            ty: ty.clone(),
        })
        .collect();
    hints.sort_by(|a, b| (&a.module, a.line, a.col).cmp(&(&b.module, b.line, b.col)));
    hints.dedup();
    facts.variant_hints = hints;
    let mut fixed: Vec<FixedLiteral> = c
        .fixed_literals
        .iter()
        .filter(|(m, _, _, _)| *m < modules.len())
        .map(|(m, pos, value, exact)| FixedLiteral {
            module: modules[*m].0.to_string(),
            line: pos.line,
            col: pos.col,
            value: *value,
            exact: *exact,
        })
        .collect();
    fixed.sort_by(|a, b| (&a.module, a.line, a.col).cmp(&(&b.module, b.line, b.col)));
    fixed.dedup();
    facts.fixed_literals = fixed;
    blocks.sort_by(|a, b| (&a.module, a.line, a.col).cmp(&(&b.module, b.line, b.col)));
    blocks.dedup();
    facts.blocks = blocks;
    if diags.iter().any(|d| d.severity == Severity::Error) {
        *failed_sites = c.id_sites;
        return Err(diags);
    }
    if let Some(r) = c.repl.take() {
        let flat = label_base[r.idx];
        *outcome = Some(r.finish(flat));
    }
    let trait_dispatch = c.trait_dispatch();
    let dyn_impls = c.dyn_impls();
    let (eq_impls, ord_impls) = c.builtin_impls();
    let command_calls = sorted_calls(c.calls, &module_names);
    let label_entries = c.sigs.iter().map(|sig| sig.entry()).collect();
    let fn_entries = c.fn_sigs.iter().map(|sig| sig.entry()).collect();
    let value_names = crate::value::ValueNames::of(&c.types, &mut c.names);
    let mut package_modules: Vec<u32> = c.pkg_modules.values().map(|&m| m as u32).collect();
    package_modules.sort_unstable();
    let mut program = Program {
        package_modules,
        fn_defaults: Vec::new(),
        value_names,
        modules: module_names,
        globals: c.globals,
        labels,
        fns,
        commands: c.commands,
        natives: c.natives,
        host_vars: c.host_vars,
        types: c.types,
        id_sites: c.id_sites,
        command_calls,
        identities: collect_identities(&asts),
        sources: match incremental {
            Some(inc) => inc.base.sources.clone(),
            None => modules[..n_base]
                .iter()
                .map(|(_, src)| (*src).to_string())
                .collect(),
        },
        source_kinds: match incremental {
            Some(inc) => inc.base.source_kinds.clone(),
            None => options.source_kinds.clone(),
        },
        schema_version: migrate_info.schema_version,
        min_save_version: migrate_info.min_save_version,
        migrate: migrate_code,
        trait_dispatch,
        dyn_impls,
        eq_impls,
        ord_impls,
        label_entries,
        fn_entries,
        shared_fns: crate::program::SharedFns {
            hofs: c.hofs,
            options: c.opt_fns,
            results: c.res_fns,
        },
    };
    program.fn_defaults = program
        .fns
        .iter()
        .map(|f| {
            f.locals[f.params as usize..]
                .iter()
                .map(|l| program.default_value(&l.ty))
                .collect()
        })
        .collect();
    crate::compile::lower::inline::expand(&mut program);
    Ok((program, diags))
}

/// The compiled labels with, for each, what it refers to, whether it may reach the end, and its module and position.
type CompiledLabels<'a> = (
    &'a [Arc<LabelCode>],
    &'a [LabelRefs],
    &'a [bool],
    &'a [(usize, Pos)],
);

/// For each module, the number of its first label and first `fn` in the whole program, and the totals.
fn module_bases(asts: &[&Module]) -> (Vec<usize>, Vec<usize>, usize, usize) {
    let mut label_base = Vec::new();
    let mut fn_base = Vec::new();
    let mut total_labels = 0;
    let mut total_fns = 0;
    for ast in asts {
        label_base.push(total_labels);
        total_labels += ast.labels.len();
        fn_base.push(total_fns);
        total_fns += ast.fns.len();
    }
    (label_base, fn_base, total_labels, total_fns)
}

impl<'a> Compiler<'a> {
    /// A compiler with the declarations of the modules, before any declaration is resolved.
    fn start(
        registry: &'a Registry,
        options: &CompileOptions,
        decls: Vec<ModDecl>,
        module_index: HashMap<String, usize>,
        (total_labels, total_fns): (usize, usize),
    ) -> Self {
        let mut module_last: HashMap<String, usize> = HashMap::new();
        for (path, &i) in &module_index {
            let e = module_last
                .entry(last_segment(path).to_string())
                .or_insert(i);
            *e = (*e).min(i);
        }
        Compiler {
            registry,
            ref_log: Vec::new(),
            names: Default::default(),
            diags: Vec::new(),
            modules: decls,
            module_index,
            used_imports: std::cell::RefCell::new(HashSet::new()),
            import_sites: Vec::new(),
            module_last,
            pkg_modules: HashMap::new(),
            cur_mod: 0,
            globals: Vec::new(),
            sigs: vec![Sig::default(); total_labels],
            fn_sigs: vec![Sig::default(); total_fns],
            commands: Vec::new(),
            natives: Vec::new(),
            host_vars: Vec::new(),
            cur: None,
            literals: Vec::new(),
            types: registry.types().to_vec(),
            registry_types: registry.types().len(),
            types_ready: false,
            pending_keys: Vec::new(),
            pending_bounds: Vec::new(),
            traits: Vec::new(),
            impls: Vec::new(),
            impl_index: HashMap::new(),
            op_impls: Vec::new(),
            infix_fns: HashSet::new(),
            trait_slots: 0,
            require_text_ids: options.require_text_ids,
            script_modules: options
                .source_kinds
                .iter()
                .filter(|(_, k)| *k == SourceKind::Script)
                .map(|(m, _)| crate::base::ident::normalize_name(m))
                .collect(),
            keep_variables: options.keep_variables,
            id_sites: Vec::new(),
            local_types: Vec::new(),
            variant_hints: Vec::new(),
            fixed_literals: Vec::new(),
            block_modules: Vec::new(),
            repl: None,
            reg_overflow: Vec::new(),
            unused_vars: Vec::new(),
            fn_total: total_fns as u32,
            lambdas: Vec::new(),
            hofs: HashMap::new(),
            opt_fns: HashMap::new(),
            res_fns: HashMap::new(),
            migrate_expr: false,
            const_stack: Vec::new(),
            const_quiet: false,
            const_trace: None,
            value_depth: 0,
            value_kinds: Vec::new(),
            omit: Vec::new(),
            type_params: Vec::new(),
            unit: None,
            calls: Vec::new(),
        }
    }

    /// Takes over what an incremental compilation shares with its base program.
    fn seed_from_base(&mut self, inc: &repl::Incremental<'_>, base_fns: usize) {
        self.commands = inc.base.commands.clone();
        self.natives = inc.base.natives.clone();
        self.host_vars = inc.base.host_vars.clone();
        self.id_sites = inc.base.id_sites.clone();
        self.calls = inc.base.command_calls.clone();
        self.hofs = inc.base.shared_fns.hofs.clone();
        self.opt_fns = inc.base.shared_fns.options.clone();
        self.res_fns = inc.base.shared_fns.results.clone();
        // The base's lambdas are taken as they are; only their numbers are reserved
        self.lambdas = vec![None; inc.base.fns.len() - base_fns];
    }

    /// Declares everything of the modules in order (imports, traits, types, `impl`s, identities, `const`s, variables, labels
    /// and `fn`s), so that bodies can be compiled.
    fn declare_all(&mut self, asts: &[&Module], label_base: &[usize], fn_base: &[usize]) {
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.repl_seed(repl::Seed::Imports);
            self.declare_imports(ast);
        }
        self.declare_builtin_traits();
        self.declare_host_operators();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.repl_seed(repl::Seed::Traits);
            self.declare_trait_names(ast);
        }
        let mut type_slots: Vec<Vec<Option<u32>>> = Vec::new();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.repl_seed(repl::Seed::Types);
            type_slots.push(self.declare_type_names(ast));
        }
        self.show_ordering();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.resolve_type_decls(ast, &type_slots[m]);
        }
        self.check_type_graph(asts, &type_slots);
        self.types_ready = true;
        let mut impl_slots: Vec<Vec<Option<usize>>> = Vec::new();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            impl_slots.push(self.declare_impls(ast));
        }
        for (m, pos, key) in std::mem::take(&mut self.pending_keys) {
            self.cur_mod = m;
            if !key.is_key_in(&self.types) || self.has_custom_eq(&key) {
                self.error(pos, DiagCode::InvalidMapKey, vec![("type", s(&key.name()))]);
            }
        }
        for (m, pos, name, ty, bound, ctx) in std::mem::take(&mut self.pending_bounds) {
            self.cur_mod = m;
            let outer = std::mem::replace(&mut self.type_params, ctx);
            if !self.meets(&ty, &bound) {
                self.constraint_error(pos, &name, &ty, &bound);
            }
            self.type_params = outer;
        }
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.repl_seed(repl::Seed::EarlyIdentities);
            for d in &ast.identities {
                self.modules[m]
                    .early_identities
                    .entry(d.name.clone())
                    .or_insert_with(|| d.display.clone());
            }
        }
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.declare_consts(ast);
        }
        self.compute_consts();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.repl_seed(repl::Seed::Decls);
            self.declare(ast, label_base[m], fn_base[m]);
        }
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.resolve_trait_methods(ast, fn_base[m]);
        }
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.check_impls(ast, fn_base[m], &impl_slots[m]);
            self.check_op_impls(ast, fn_base[m]);
        }
    }

    /// Warns about labels that are never `call`ed or `jump`ed to, are not an entry label, and may reach the end.
    fn warn_falling_labels(
        &mut self,
        (labels, refs, falls, label_pos): CompiledLabels<'_>,
        modules: &[(&str, &str)],
        options: &CompileOptions,
        skip: impl Fn(usize) -> bool,
    ) {
        let mut referenced: HashSet<u32> = HashSet::new();
        for r in refs {
            referenced.extend(&r.targets);
        }
        let single_module = modules.len() - self.pkg_modules.len() == 1;
        let is_entry = |m: usize, name: &str| {
            if options.entry_labels.is_empty() {
                return name == "start";
            }
            options
                .entry_labels
                .iter()
                .any(|e| match e.rsplit_once("::") {
                    Some((em, el)) => el == name && modules[m].0 == em,
                    None => single_module && e == name,
                })
        };
        for flat in 0..label_pos.len() {
            let (m, pos) = label_pos[flat];
            if skip(m) {
                continue;
            }
            if labels[flat].name == "start" && is_entry(m, "start") {
                let entry = self.sigs[flat].entry();
                let reason = if entry.blocked == Some("yields") {
                    Some("yields")
                } else if entry.defaults.iter().any(Option::is_none) {
                    Some("arguments")
                } else {
                    None
                };
                if let Some(reason) = reason {
                    self.cur_mod = m;
                    self.warn(
                        pos,
                        DiagCode::StartLabelNotStartable,
                        vec![("name", s(&labels[flat].name)), ("reason", s(reason))],
                    );
                }
            }
            // When a label with a return type may reach the end, it is already an error (`missing_return`)
            if matches!(self.sigs[flat].ret, RetTy::None)
                && falls[flat]
                && !referenced.contains(&(flat as u32))
                && !is_entry(m, &labels[flat].name)
            {
                self.cur_mod = m;
                self.warn(
                    pos,
                    DiagCode::LabelFallsThrough,
                    vec![("name", s(&labels[flat].name))],
                );
            }
        }
    }
}

/// To classify lines (whether `name「` is a quote line), first picks up the identity names of all modules, then parses the
/// modules.
pub(super) fn parse_program_modules(modules: &[(&str, &str)]) -> Vec<Module> {
    parse_modules(modules).0
}

fn parse_modules(modules: &[(&str, &str)]) -> (Vec<Module>, Vec<Diagnostic>) {
    let mut asts: Vec<Module> = Vec::new();
    let mut diags: Vec<Diagnostic> = Vec::new();
    let mut idents = IdentMap::new();
    for (name, source) in modules {
        idents
            .entry((*name).to_string())
            .or_insert_with(|| scan_identities(source));
    }
    for (name, source) in modules {
        let (ast, mut d) = parse_with(source, name, &idents);
        diags.append(&mut d);
        asts.push(ast);
    }
    (asts, diags)
}

/// Reports what a package's source cannot declare (`spec/host/03-packages.md` 3.1a): only `use`, labels and `fn`s.
fn check_package_source(package: &str, module: &str, ast: &Module, diags: &mut Vec<Diagnostic>) {
    let found = ast
        .vars
        .iter()
        .map(|d| ("variable", d.pos))
        .chain(ast.consts.iter().map(|d| ("const", d.pos)))
        .chain(ast.types.iter().map(|d| ("type", d.pos)))
        .chain(ast.traits.iter().map(|d| ("type", d.pos)))
        .chain(ast.impls.iter().map(|d| ("type", d.pos)))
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
fn declare_modules(
    modules: &[(&str, &str)],
    (repl_idx, pkg_modules): (Option<usize>, &HashMap<String, usize>),
    registry: &Registry,
    asts: &[&Module],
    diags: &mut Vec<Diagnostic>,
) -> (HashMap<String, usize>, Vec<ModDecl>) {
    let mut module_index: HashMap<String, usize> = HashMap::new();
    let mut decls: Vec<ModDecl> = Vec::new();
    for (i, (name, _)) in modules.iter().enumerate() {
        let problem = if Some(i) == repl_idx || pkg_modules.values().any(|&m| m == i) {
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
            global_map: HashMap::new(),
            consts: HashMap::new(),
            label_map: HashMap::new(),
            fn_map: HashMap::new(),
            identities: HashMap::new(),
            early_identities: HashMap::new(),
            poisoned: asts[i].poisoned.clone(),
            private: asts[i].privates.iter().map(|(n, _)| n.clone()).collect(),
            imports: HashMap::new(),
            pkg_imports: HashSet::new(),
            bad_imports: HashSet::new(),
            type_map: HashMap::new(),
            trait_map: HashMap::new(),
        });
    }
    (module_index, decls)
}

/// Sorts diagnostics by module order, line and column. Modules that are not in `modules` (the `migrations` module and frozen
/// schema files) come after them: frozen schema files in path order, then `migrations`.
fn sort_diagnostics(diags: &mut [Diagnostic], modules: &[(&str, &str)]) {
    let order: HashMap<&str, usize> = {
        let mut order = HashMap::new();
        for (i, (name, _)) in modules.iter().enumerate() {
            order.entry(*name).or_insert(i);
        }
        order
    };
    diags.sort_by_cached_key(|d| {
        let idx = order.get(d.module.as_str()).copied();
        (
            idx.unwrap_or(usize::MAX),
            idx.is_none() && d.module == migrate::MIGRATIONS_MODULE,
            if idx.is_none() {
                d.module.clone()
            } else {
                String::new()
            },
            d.line,
            d.col,
        )
    });
}

/// Identity declarations (in module order, then declaration order; duplicates of the same name are errors, so they do not
/// come here).
fn collect_identities(asts: &[&Module]) -> Vec<IdentityInfo> {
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

/// Turns the parts of a body into parts of the original text (characters and positions of `${expr}`).
pub(super) fn text_parts_of(parts: &[StrPart]) -> Vec<TextPart> {
    parts
        .iter()
        .map(|p| match p {
            StrPart::Text(t, ..) => TextPart::Lit(t.clone()),
            StrPart::Interp(..) => TextPart::Interp,
        })
        .collect()
}

/// Whether it can be used as a module name (an identifier that is not a reserved word).
pub(super) fn is_module_name(name: &str) -> bool {
    // Each word of a path joined with `::` (`story::ch1`) is an identifier. The first word `std` is the namespace of
    // standard packages, so it cannot be used
    let first = name.split("::").next().unwrap_or("");
    name.split("::")
        .all(|seg| crate::base::ident::is_identifier(seg) && !is_reserved(seg))
        && first != STD_NAMESPACE
        && first != "schema"
        && first != "migrations"
        && !crate::syntax::expr::is_version_name(first)
}

/// The module name and the file kind of a path relative to the search directory (separated by `/`; `story/ch1.script.yomi`
/// is `story::ch1`, a script). `None` if the path does not end with `.yomi`. A name that is not an identifier gives the
/// diagnostic `invalid_module_name`, and an unknown DSL name gives `unknown_dsl` (`spec/language/04-labels-modules.md`
/// 4.1 and 4.1a). The name is normalized to NFC. `migrations.yomi` and the files under `schema/` are not told apart (they
/// give names that are not module names); the host decides how to treat them.
pub fn module_from_path(path: &str) -> Option<Result<(String, SourceKind), Diagnostic>> {
    let stem = path.strip_suffix(".yomi")?;
    let (dir, file) = match stem.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, stem),
    };
    let (base, dsl) = match file.split_once('.') {
        Some((b, d)) => (b, Some(d)),
        None => (file, None),
    };
    let mut words: Vec<&str> = dir.map_or_else(Vec::new, |d| {
        d.split('/').filter(|w| !w.is_empty()).collect()
    });
    words.push(base);
    let name = crate::base::ident::normalize_name(&words.join("::"));
    let fail = |code: DiagCode, arg: &str| Diagnostic {
        module: name.clone(),
        line: 1,
        col: 1,
        severity: Severity::Error,
        code,
        args: vec![("name", DiagArg::Str(arg.to_string()))],
    };
    let kind = match dsl {
        None => SourceKind::Core,
        Some(d) => match SourceKind::from_dsl_name(d) {
            Some(k) => k,
            None => return Some(Err(fail(DiagCode::UnknownDsl, d))),
        },
    };
    if kind.is_module() && !is_module_name(&name) && !is_reserved_path(&name) {
        return Some(Err(fail(DiagCode::InvalidModuleName, &name)));
    }
    Some(Ok((name, kind)))
}

/// `migrations` and `schema::…` are not module names, but they are the names of the inputs of save migration.
fn is_reserved_path(name: &str) -> bool {
    name == "migrations" || name.starts_with("schema::")
}

/// The namespace of standard packages (`use std::audio`).
pub(super) const STD_NAMESPACE: &str = "std";

/// The last word of a module path (`story::ch1`) (the name used in the script when the `use` has no alias).
pub(super) fn last_segment(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

/// The command calls in module order, then source order. A body compiled twice records its calls twice; they are kept once.
fn sorted_calls(
    mut calls: Vec<crate::tools::source_map::CommandCall>,
    modules: &[String],
) -> Vec<crate::tools::source_map::CommandCall> {
    let order = |m: &str| modules.iter().position(|n| n == m).unwrap_or(usize::MAX);
    calls.sort_by_key(|c| (order(&c.module), c.range.start));
    calls.dedup_by(|a, b| a.module == b.module && a.range == b.range);
    calls
}
