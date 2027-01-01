//! The body of compiling multiple modules.

use super::decl::const_fn;
use super::decl::globs::GlobKind;
use super::*;

mod declare;
mod sources;
use declare::*;
#[cfg(feature = "repl")]
pub(super) use sources::parse_program_modules;
use sources::*;

/// The body of [`compile_modules_impl`]. When `repl` is given, compiles with the REPL module (`<repl>`; the syntax trees
/// of declarations and input are held by `repl`) added after `modules` (the script's modules) (`spec/host/07-repl/`).
pub(super) fn compile_modules_core(
    modules: &[(&str, &str)],
    registry: &Registry,
    options: &CompileOptions,
    failed_sites: &mut Vec<IdSite>,
    facts: &mut Facts,
    repl: Option<&repl::ReplCompile<'_>>,
    outcome: &mut Option<repl::ReplOutcome>,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    // Module names are handled after normalizing to NFC (because file systems normalize file names differently)
    let incremental = repl.and_then(|r| r.incremental.as_ref());
    // Package sources (`spec/host/03-packages.md` 3.1a): (path written in `use`, package name, source). The modules given
    // with these names (taken back from a program's sources) are dropped and added again for the packages that are used.
    // The REPL keeps the modules of its base program, whose indices it relies on.
    let pkg_sources: Vec<(String, String, &str)> = registry.package_sources().collect();
    let is_pkg_path = |n: &str| pkg_sources.iter().any(|(p, _, _)| p == n);
    let normalized: Vec<(String, &str)> = modules
        .iter()
        .map(|(n, src)| (crate::base::ident::normalize_name(n), *src))
        .filter(|(n, _)| repl.is_some() || !is_pkg_path(n))
        .collect();
    let mut modules: Vec<(&str, &str)> = normalized.iter().map(|(n, s)| (n.as_str(), *s)).collect();
    let (mut parsed, mut diags) = match incremental {
        Some(_) => (Vec::new(), Vec::new()),
        None => parse_modules(
            &modules,
            &options.source_kinds,
            &options.lowered_lines,
            &options.packages,
        ),
    };
    if repl.is_none() {
        add_package_sources(
            registry,
            &pkg_sources,
            &mut modules,
            &mut parsed,
            &mut diags,
        );
    }
    let input = PassInput {
        modules,
        parsed,
        diags,
        pkg_sources: &pkg_sources,
    };
    let sites = failed_sites.len();
    const_fn::compile_in_passes(registry, |run| {
        failed_sites.truncate(sites);
        *facts = Facts::default();
        *outcome = None;
        compile_modules_pass(
            &input,
            (registry, options),
            failed_sites,
            facts,
            (repl, outcome),
            run,
        )
    })
}

/// What every pass of [`compile_modules_core`] starts from: the modules (with the package sources that are used) and
/// their syntax trees.
struct PassInput<'a> {
    modules: Vec<(&'a str, &'a str)>,
    parsed: Vec<Module>,
    /// The diagnostics of reading the modules.
    diags: Vec<Diagnostic>,
    pkg_sources: &'a [(String, String, &'a str)],
}

/// One pass of [`compile_modules_core`] (more than one when `const fn` calls are computed).
fn compile_modules_pass(
    input: &PassInput<'_>,
    (registry, options): (&Registry, &CompileOptions),
    failed_sites: &mut Vec<IdSite>,
    facts: &mut Facts,
    (repl, outcome): (
        Option<&repl::ReplCompile<'_>>,
        &mut Option<repl::ReplOutcome>,
    ),
    run: &mut const_fn::ConstFnRun,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let incremental = repl.and_then(|r| r.incremental.as_ref());
    let pkg_sources = input.pkg_sources;
    let mut modules = input.modules.clone();
    let parsed = &input.parsed;
    let mut diags = input.diags.clone();
    let pkg_modules: HashMap<String, usize> = modules
        .iter()
        .enumerate()
        .filter_map(|(i, (n, _))| {
            pkg_sources
                .iter()
                .find(|(p, _, _)| p == n)
                .map(|(_, name, _)| (name.clone(), i))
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
    let roots = modules[..n_base].iter().enumerate();
    let names = delegate::Names {
        modules: &modules[..n_base],
        asts: &asts,
        roots: roots
            .map(|(i, (n, _))| {
                decl::declare::crate_root_of((i, n), &pkg_modules, &options.packages)
            })
            .collect(),
    };
    let expanded = delegate::expand(&names);
    for (a, e) in asts.iter_mut().zip(&expanded) {
        if let Some(e) = e {
            *a = e;
        }
    }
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
        check_package_source(package_of(name), modules[m].0, asts[m], &mut diags);
    }
    let (module_index, decls) = declare_modules(
        modules,
        (repl_idx, &pkg_modules),
        registry,
        &asts,
        &mut diags,
    );
    let mut migrate_diags: Vec<Diagnostic> = Vec::new();
    let migrate_infos = if repl.is_some() {
        vec![migrate::MigrateInfo::none()]
    } else {
        migrate::check_structure(options, &mut migrate_diags)
    };
    let migrate_info = &migrate_infos[0];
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
    c.package_names = shared_names(registry, pkg_sources, &c.module_index);
    c.pkg_modules = pkg_modules;
    c.sources = modules.iter().map(|(_, src)| Arc::from(*src)).collect();
    for (i, ast) in asts.iter().enumerate().take(n_base) {
        c.cur_mod = i;
        if !ast.attrs.is_empty() {
            c.keep_attrs(i, &ast.attrs);
        }
        if !ast.invariants.is_empty() {
            c.module_invariants.insert(i, ast.invariants.clone());
        }
        if !ast.script_lines.is_empty() {
            let lines = ast
                .script_lines
                .iter()
                .map(|(a, b)| (a.line, b.line))
                .collect();
            c.script_lines.insert(i, lines);
        }
        for (name, scope, at) in &ast.scopes {
            let scope = c.resolve_scope(scope, *at);
            c.modules[i].scopes.insert(name.clone(), scope);
        }
    }
    c.cur_mod = 0;
    c.const_run = Box::new(core::mem::take(run));
    if let (Some(rc), Some(idx)) = (repl, repl_idx) {
        c.repl = Some(repl::ReplState::new(rc, idx, repl_cur));
    }
    if let Some(inc) = incremental {
        c.seed_from_base(inc, fn_base[n_base]);
    }
    // With a base program, only the `<repl>` module's labels and `fn`s are compiled: the others are taken from the base.
    let first = if incremental.is_some() { n_base } else { 0 };
    c.declare_all(&asts, &label_base, &fn_base);
    c.mark_deprecated_trait_methods();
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
        c.check_unused_invariants();
    }
    for entry in core::mem::take(&mut c.spawn_labels) {
        let (code, falls_through, label_refs, m, pos) =
            entry.expect("インライン spawn のラベルは作り終えている");
        labels.push(Arc::new(code));
        refs.push(label_refs);
        falls.push(falls_through);
        label_pos.push((m, pos));
    }
    // `fn` (compiled after labels; `fn`s do not affect the order of label diagnostics)
    let mut fns: Vec<Arc<FnCode>> =
        incremental.map_or_else(Vec::new, |inc| inc.base.fns[..fn_base[n_base]].to_vec());
    for (m, ast) in asts.iter().enumerate().skip(first) {
        c.cur_mod = m;
        // A `fn` written in a body is compiled after the body around it, which records the names it sees
        let mut order: Vec<usize> = (0..ast.fns.len()).collect();
        order.sort_by_key(|&i| ast.fns[i].name.matches("::").count());
        let mut done: Vec<Option<Arc<FnCode>>> = vec![None; ast.fns.len()];
        for i in order {
            let f = &ast.fns[i];
            done[i] = Some(Arc::new(c.local_fn_code(f, (fn_base[m] + i) as u32)));
        }
        fns.extend(done.into_iter().flatten());
    }
    c.compile_instance_defaults(&asts, &fn_base);
    c.check_op_tables();
    let mut migrate_labels: Vec<LabelCode> = Vec::new();
    let mut migrate_code = MigrateCode::default();
    let mut package_migrate = Vec::new();
    let n_types = c.types.len();
    if repl.is_none() {
        let mut names = migrate::CodeNames::default();
        if migrate_infos.iter().any(|i| i.renames_code()) {
            let full = |m: u32, name: &str| crate::base::ident::join(modules[m as usize].0, name);
            names.labels = labels.iter().map(|l| full(l.module, &l.name)).collect();
            let sites = fns.iter().filter_map(|f| f.site.as_deref());
            names.fns = sites.map(crate::program::written_fn).collect();
        }
        for (i, info) in migrate_infos.iter().enumerate() {
            let base = labels.len() + migrate_labels.len();
            let planned = migrate::plan(info, &mut c, base, &names, &mut migrate_diags);
            migrate_labels.extend(planned.labels);
            if i == 0 {
                migrate_code = planned.code;
            } else {
                package_migrate.push(crate::program::PackageMigrate {
                    name: info.package.clone(),
                    schema_version: info.schema_version,
                    min_save_version: info.min_save_version,
                    code: planned.code,
                });
            }
        }
    }
    let old_types = c.types.split_off(n_types);
    let mut skip_lambdas = 0;
    if let Some(inc) = incremental {
        skip_lambdas = inc.base.fns.len() - fn_base[n_base];
        fns.extend_from_slice(&inc.base.fns[fn_base[n_base]..]);
    }
    fns.extend(
        core::mem::take(&mut c.lambdas)
            .into_iter()
            .skip(skip_lambdas)
            .map(|f| Arc::new(f.expect("ラムダ式の fn は、作り終えている"))),
    );
    c.finish_open(&mut labels, &mut fns);
    if let Some(inc) = incremental
        && !c.literals.is_empty()
    {
        // Checking a position literal needs the stop IDs of the base labels, which are not collected here
        inc.declined.set(true);
        return Err(Vec::new());
    }
    *run = core::mem::take(&mut *c.const_run);
    c.check_literals(&labels, &refs);
    if !c.diags.iter().any(|d| d.severity == Severity::Error) {
        for (m, pos) in core::mem::take(&mut c.reg_overflow) {
            c.cur_mod = m;
            c.error(
                pos,
                DiagCode::TooManyRegisters,
                vec![("limit", DiagArg::Int(i64::from(MAX_REGS)))],
            );
        }
    }
    c.hint_jumped_names();
    // When there are errors the usage records are cut off partway, so only warn when there are no errors
    let quiet = repl.is_some_and(|r| r.quiet);
    if !quiet && !c.diags.iter().any(|d| d.severity == Severity::Error) {
        c.mark_item_uses_written(modules);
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
    facts.methods = method_refs(&c.inherent_calls, modules);
    facts.inference.locals = c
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
        .filter(|(m, _, _, _)| *m < modules.len())
        .map(|(m, pos, ty, qualify)| VariantHint {
            module: modules[*m].0.to_string(),
            line: pos.line,
            col: pos.col,
            ty: ty.clone(),
            qualify: qualify.clone(),
        })
        .collect();
    hints.sort_by(|a, b| (&a.module, a.line, a.col).cmp(&(&b.module, b.line, b.col)));
    hints.dedup();
    facts.inference.variant_hints = hints;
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
    facts.inference.fixed_literals = fixed;
    blocks.sort_by(|a, b| (&a.module, a.line, a.col).cmp(&(&b.module, b.line, b.col)));
    blocks.dedup();
    facts.inference.blocks = blocks;
    let mut receivers: Vec<ReceiverBlock> = c
        .receiver_blocks
        .iter()
        .filter(|(m, _, _)| *m < modules.len())
        .map(|(m, pos, ty)| ReceiverBlock {
            module: modules[*m].0.to_string(),
            line: pos.line,
            col: pos.col,
            ty: ty.name(),
        })
        .collect();
    receivers.sort_by(|a, b| (&a.module, a.line, a.col).cmp(&(&b.module, b.line, b.col)));
    receivers.dedup();
    facts.inference.receivers = receivers;
    // A form of another language: what else is wrong on its line comes from it
    let foreign: Vec<(String, u32)> = diags
        .iter()
        .filter(|d| d.code == DiagCode::ForeignSyntax)
        .map(|d| (d.module.clone(), d.line))
        .collect();
    diags.retain(|d| {
        d.code == DiagCode::ForeignSyntax
            || !foreign.iter().any(|(m, l)| *l == d.line && *m == d.module)
    });
    if diags.iter().any(|d| d.severity == Severity::Error) {
        *failed_sites = c.id_sites;
        // An assignment that failed to compile is not counted as a rewrite, so `mut` is not reported unused then
        diags.retain(|d| d.code != DiagCode::UnusedMut);
        return Err(diags);
    }
    if let Some(r) = c.repl.take() {
        let flat = label_base[r.idx];
        *outcome = Some(r.finish(flat));
    }
    let op_dispatch = c.op_dispatch();
    let trait_dispatch = c.trait_dispatch();
    let dyn_impls = c.dyn_impls();
    // Again with the `dyn` types the bodies wrote (`Holder<dyn Bag<Item = int>>`)
    c.fill_projections();
    let [eq_impls, ord_impls, display_impls] = c.builtin_impls();
    let mut unit_calls = core::mem::take(&mut c.unit_calls);
    {
        let order = |m: &str| {
            module_names
                .iter()
                .position(|n| n == m)
                .unwrap_or(usize::MAX)
        };
        unit_calls.sort_by_key(|c| (order(&c.module), c.range.start));
        unit_calls.dedup_by(|a, b| a.module == b.module && a.range == b.range);
    }
    let mut strings = core::mem::take(&mut c.strings);
    {
        let order = |m: &str| {
            module_names
                .iter()
                .position(|n| n == m)
                .unwrap_or(usize::MAX)
        };
        strings.sort_by_key(|s| (order(&s.module), s.range.start));
        strings.dedup_by(|a, b| a.module == b.module && a.range == b.range);
    }
    c.record_value_calls(&labels);
    let mut label_transitions = core::mem::take(&mut c.label_transitions);
    {
        let order = |m: &str| {
            module_names
                .iter()
                .position(|n| n == m)
                .unwrap_or(usize::MAX)
        };
        label_transitions.sort_by_key(|t| (order(&t.module), t.at));
        label_transitions.dedup();
    }
    let units = match incremental {
        Some(inc) => inc.base.units.clone(),
        None => {
            let scripts: Vec<usize> = (0..n_base)
                .filter(|m| !c.pkg_modules.values().any(|p| p == m))
                .collect();
            collect_units(&c, &asts, &scripts, (&label_base, &fn_base))
        }
    };
    let command_calls = sorted_calls(c.calls, &module_names);
    let label_entries = c.sigs.iter().map(|sig| sig.entry()).collect();
    let fn_entries = c.fn_sigs.iter().map(|sig| sig.entry()).collect();
    let value_names = crate::value::ValueNames::of(c.types.iter().chain(&old_types), &mut c.names);
    let mut package_modules: Vec<u32> = c.pkg_modules.values().map(|&m| m as u32).collect();
    package_modules.sort_unstable();
    let mut tests: Vec<crate::compile::attrs::TestDecl> = c
        .tests
        .iter()
        .copied()
        .filter(|t| package_modules.binary_search(&(t.module as u32)).is_err())
        .collect();
    tests.sort_by_key(|t| (&module_names[t.module], t.pos.line, t.pos.col));
    let tests = tests
        .into_iter()
        .map(|t| {
            let name = if t.label {
                &labels[t.flat as usize].name
            } else {
                &fns[t.flat as usize].name
            };
            crate::program::TestInfo {
                name: crate::base::ident::join(&module_names[t.module], name),
                label: t.label,
                seed: t.seed,
            }
        })
        .collect();
    let mut program = Program {
        tests,
        package_modules,
        // Only the host's hidden fields are left out of `${}`: the fields of scripts' types show whether `pub` or not (as
        // Rust's `Debug`)
        private_fields: c
            .registry
            .private_fields
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        has_sources: true,
        schemas: Default::default(),
        impl_bounds: Default::default(),
        fn_defaults: Vec::new(),
        typed: Vec::new(),
        typed_labels: Default::default(),
        local_holds: HashMap::default(),
        global_holds: Vec::new(),
        value_names,
        modules: module_names,
        globals: c.globals,
        labels,
        fns,
        commands: c.commands,
        natives: c.natives,
        host_vars: c.host_vars,
        types: c.types,
        old_types,
        id_sites: c.id_sites,
        command_calls,
        unit_calls,
        strings,
        units,
        label_transitions,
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
        package_migrate,
        library: options.root_package.clone(),
        trait_dispatch,
        op_dispatch,
        dyn_impls,
        eq_impls,
        ord_impls,
        display_impls,
        label_entries,
        fn_entries,
        shared_fns: crate::program::SharedFns {
            hofs: c.hofs,
            options: c.opt_fns,
            results: c.res_fns,
        },
    };
    program.fn_defaults = program.make_fn_defaults();
    program.impl_bounds = program.make_impl_bounds();
    crate::compile::lower::stop_effects::mark(&mut program);
    crate::compile::lower::inline::expand(&mut program);
    program.typed = program.make_typed();
    program.typed_labels = program.label_forms();
    program.mark_typed_loops();
    program.local_holds = program.make_local_holds();
    program.global_holds = program.make_global_holds();
    let schemas = crate::vm::save::make_schemas(&program, c.registry);
    debug_assert!(
        [&schemas.save, &schemas.persistent]
            .into_iter()
            .flatten()
            .all(|s| !s.broken),
        "a type without a declaration or a parameter outside its declaration"
    );
    program.schemas = Arc::new(schemas);
    debug_assert!(
        crate::program::verify(&program),
        "an instruction names something that the program does not have"
    );
    Ok((program, diags))
}

/// The compiled labels with, for each, what it refers to, whether it may reach the end, and its module and position.
type CompiledLabels<'a> = (
    &'a [Arc<LabelCode>],
    &'a [LabelRefs],
    &'a [bool],
    &'a [(usize, Pos)],
);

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
    // Each word of a path joined with `::` (`story::ch1`) is an identifier and not a reserved word. A built-in type name
    // can be used (`fixed`): the module's own name is not written inside it, and an `use` of it needs another name
    // (`import_hides_builtin_type`). The first word `std` is the namespace of standard packages, so it cannot be used
    let first = name.split("::").next().unwrap_or("");
    name.split("::")
        .all(|seg| crate::base::ident::is_identifier(seg) && !is_reserved(seg))
        && first != STD_NAMESPACE
        && first != "schema"
        && first != "migrations"
        && !crate::syntax::expr::is_version_name(first)
}

/// The DSL name of contract files (`名前.contract.yomi`), which are not sources: they are read by `yomi-contract`.
pub(crate) const CONTRACT_DSL: &str = "contract";

/// The module name and the file kind of a path relative to the search directory (separated by `/`; `story/ch1.script.yomi`
/// is `story::ch1`, a script). `None` if the path does not end with `.yomi`. A name that is not an identifier (or is a
/// reserved word) gives the diagnostic `invalid_module_name`, and an unknown DSL name gives
/// `unknown_dsl` (`spec/language/09-modules/` 9.1 and 9.2). The name is normalized to NFC. `migrations.yomi` and the files under `schema/` are not told apart (they
/// give names that are not module names); the host decides how to treat them. A contract file (`name.contract.yomi`) is not
/// a source either: `None`.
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
    if dsl == Some(CONTRACT_DSL) {
        return None;
    }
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
            None => {
                return Some(Err(fail(DiagCode::UnknownDsl, d)));
            }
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

/// The method calls of inherent `fn`s for editors. Kept out of `compile_modules_core`, whose frame must stay small.
#[inline(never)]
fn method_refs(
    calls: &[(usize, Pos, usize, String, String)],
    modules: &[(&str, &str)],
) -> Vec<MethodRef> {
    let mut refs: Vec<MethodRef> = calls
        .iter()
        .filter(|(m, _, owner, _, _)| *m < modules.len() && *owner < modules.len())
        .map(|(m, pos, owner, ty, name)| MethodRef {
            module: modules[*m].0.to_string(),
            line: pos.line,
            col: pos.col,
            owner: modules[*owner].0.to_string(),
            ty: ty.clone(),
            name: name.clone(),
        })
        .collect();
    refs.sort();
    refs.dedup();
    refs
}

/// The namespace of standard packages (`use std::flow`).
pub(super) const STD_NAMESPACE: &str = "std";

/// The last word of a module path (`story::ch1`) (the name used in the script when the `use` has no alias).
pub(super) fn last_segment(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

/// The command calls in module order, then source order. A body compiled twice records its calls twice; they are kept once.
fn sorted_calls(
    mut calls: Vec<crate::tooling::source_map::CommandCall>,
    modules: &[String],
) -> Vec<crate::tooling::source_map::CommandCall> {
    let order = |m: &str| modules.iter().position(|n| n == m).unwrap_or(usize::MAX);
    calls.sort_by_key(|c| (order(&c.module), c.range.start));
    calls.dedup_by(|a, b| a.module == b.module && a.range == b.range);
    calls
}

/// The package of a module of a package's source, from its name within the package (`ui` for `ui::widgets`).
pub(super) fn package_of(key: &str) -> &str {
    key.split("::").next().unwrap_or(key)
}

/// The full names of the types and traits of the packages whose names modules of the scripts have (`gfx` and
/// `sketch::gfx`). They do not depend on which packages the scripts `use`, so that the names of the scripts' own types,
/// which saves hold, do not either.
#[inline(never)]
fn shared_names(
    registry: &Registry,
    pkg_sources: &[(String, String, &str)],
    module_index: &HashMap<String, usize>,
) -> HashSet<String> {
    let mut out: HashSet<String> = registry
        .types()
        .iter()
        .filter(|t| {
            crate::base::ident::split_last(&t.name)
                .is_some_and(|(m, _)| module_index.contains_key(m))
        })
        .map(|t| t.name.to_string())
        .collect();
    for (path, key, src) in pkg_sources {
        if path != key && module_index.contains_key(key) {
            let (ast, _) = parse_with_kind(src, path, &IdentMap::default(), true);
            let types = ast.types.iter().map(|t| &t.name);
            out.extend(
                types
                    .chain(ast.traits.iter().map(|t| &t.name))
                    .map(|n| crate::base::ident::join(key, n)),
            );
        }
    }
    out
}

/// Adds the modules of the packages' sources that the program uses (`spec/host/03-packages.md` 3.1a) to `modules`, with
/// their syntax trees. Kept out of [`compile_modules_core`] so that its frame stays small (deeply nested scripts are
/// compiled below it).
#[inline(never)]
fn add_package_sources<'a>(
    registry: &Registry,
    pkg_sources: &'a [(String, String, &'a str)],
    modules: &mut Vec<(&'a str, &'a str)>,
    parsed: &mut Vec<Module>,
    diags: &mut Vec<Diagnostic>,
) {
    let mut needed = registry.source_type_users();
    // The modules of a package come in together (they are one crate), when a script `use`s one of them or the program
    // needs a type of the package's own source
    let mut rest = pkg_sources;
    while let Some((_, first, _)) = rest.first() {
        let pkg = package_of(first);
        let len = rest
            .iter()
            .take_while(|(_, k, _)| package_of(k) == pkg)
            .count();
        let (group, tail) = rest.split_at(len);
        rest = tail;
        let mut read = needed
            .iter()
            .position(|(n, _, _)| n == pkg)
            .map(|i| needed.swap_remove(i));
        let used = read.is_some()
            || parsed.iter().any(|m| {
                m.imports.iter().chain(&m.globs).any(|i| {
                    group.iter().any(|(p, _, _)| {
                        i.path == *p
                            || i.path
                                .strip_prefix(p.as_str())
                                .is_some_and(|r| r.starts_with("::"))
                    })
                })
            });
        if !used {
            continue;
        }
        for (path, key, src) in group {
            let (ast, mut d) = match read.take_if(|_| key == pkg) {
                Some((_, ast, d)) => (ast, d),
                None => parse_with_kind(src, path, &IdentMap::default(), true),
            };
            diags.append(&mut d);
            modules.push((path.as_str(), src));
            parsed.push(ast);
        }
    }
}
