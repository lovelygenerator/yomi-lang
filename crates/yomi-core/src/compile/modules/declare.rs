//! The start of a compile: the compiler with the declarations of every module.

use super::*;

/// For each module, the number of its first label and first `fn` in the whole program, and the totals.
pub(super) fn module_bases(asts: &[&Module]) -> (Vec<usize>, Vec<usize>, usize, usize) {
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
    pub(super) fn start(
        registry: &'a Registry,
        options: &CompileOptions,
        decls: Vec<ModDecl>,
        module_index: HashMap<String, usize>,
        (total_labels, total_fns): (usize, usize),
    ) -> Self {
        let mut module_last: HashMap<String, usize> = HashMap::default();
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
            module_reexports: HashMap::default(),
            package_glob_reexports: Vec::new(),
            command_reexports: Vec::new(),
            package_through: None,
            written_through: None,
            used_imports: core::cell::RefCell::new(HashSet::default()),
            own_paths: HashSet::default(),
            module_path_reports: HashSet::default(),
            by_sites: HashSet::default(),
            own_head_quiet: false,
            import_sites: Vec::new(),
            local_chain: Vec::new(),
            local_scopes: HashMap::default(),
            local_replay: false,
            module_last,
            pkg_modules: HashMap::default(),
            package_names: HashSet::default(),
            type_modules: HashMap::default(),
            cur_mod: 0,
            globals: Vec::new(),
            sigs: vec![Sig::default(); total_labels],
            spawn_labels: Vec::new(),
            spawn_seq: 0,
            infer_spawn_ret: false,
            fn_sigs: vec![Sig::default(); total_fns],
            commands: Vec::new(),
            natives: Vec::new(),
            host_vars: Vec::new(),
            cur: None,
            literals: Vec::new(),
            types: registry.types().to_vec(),
            registry_types: registry.types().len(),
            private_fields: registry
                .private_fields
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            field_pub_at: HashMap::default(),
            field_scopes: HashMap::default(),
            packages: options.packages.clone(),
            types_ready: false,
            holds_iter_seen: core::cell::RefCell::default(),
            depth_seen: (0, HashMap::default()),
            pending_keys: Vec::new(),
            pending_bounds: Vec::new(),
            call_hints: Vec::new(),
            open: Vec::new(),
            open_eqs: Vec::new(),
            open_call: None,
            explicit: Vec::new(),
            traits: Vec::new(),
            impls: Vec::new(),
            impl_index: HashMap::default(),
            inherent: HashMap::default(),
            inherent_self: HashMap::default(),
            trait_impl_self: HashMap::default(),
            impl_targets: HashMap::default(),
            body_self: None,
            dicts: HashMap::default(),
            body_dicts: Vec::new(),
            pending_assoc: Vec::new(),
            dict_fns: HashMap::default(),
            dicts_making: Vec::new(),
            self_slots: HashMap::default(),
            assoc_alias: HashMap::default(),
            templates: HashSet::default(),
            self_dispatch: Vec::new(),
            lambda_no_dicts: false,
            body_by_value: None,
            table_used: false,
            uses_tables: HashSet::default(),
            op_table_uses: Vec::new(),
            assoc_consts: HashMap::default(),
            trait_consts: HashMap::default(),
            op_impls: Vec::new(),
            infix_fns: HashSet::default(),
            trait_slots: 0,
            require_text_ids: options.require_text_ids,
            script_modules: options
                .source_kinds
                .iter()
                .filter(|(_, k)| *k == SourceKind::Script)
                .map(|(m, _)| crate::base::ident::normalize_name(m))
                .collect(),
            script_lines: HashMap::default(),
            item_attrs: HashMap::default(),
            deprecated: HashMap::default(),
            dep_spans: HashMap::default(),
            dep_reported: HashSet::default(),
            non_exhaustive: HashMap::default(),
            tests: Vec::new(),
            sources: Vec::new(),
            module_invariants: HashMap::default(),
            invariants_compiled: HashSet::default(),
            contract_targets: HashMap::default(),
            trait_impl_methods: HashMap::default(),
            trait_contracts: HashMap::default(),
            in_contract: false,
            contract_calls: false,
            next_contract: None,
            keep_variables: options.keep_variables,
            migrate: options.migrate,
            id_sites: Vec::new(),
            local_types: Vec::new(),
            inherent_calls: Vec::new(),
            variant_hints: Vec::new(),
            discriminants: HashMap::default(),
            fixed_literals: Vec::new(),
            block_modules: Vec::new(),
            receiver_blocks: Vec::new(),
            open_results: Vec::new(),
            repl: None,
            reg_overflow: Vec::new(),
            unused_vars: Vec::new(),
            jump_locals: Vec::new(),
            unknown_in_labels: Vec::new(),
            fn_total: total_fns as u32,
            lambdas: Vec::new(),
            lambda_sites: HashMap::default(),
            instance_defaults: Vec::new(),
            table_traits: HashSet::default(),
            untyped_dyns: Vec::new(),
            dicts_decided: false,
            param_subst: Vec::new(),
            hofs: HashMap::default(),
            opt_fns: HashMap::default(),
            res_fns: HashMap::default(),
            migrate_expr: false,
            const_stack: Vec::new(),
            const_quiet: false,
            const_bytes_left: crate::compile::decl::const_eval::MAX_CONST_BYTES,
            const_trace: None,
            value_depth: 0,
            join_at: None,
            value_kinds: Vec::new(),
            head_depths: Vec::new(),
            omit: Vec::new(),
            receivers: Vec::new(),
            type_params: Vec::new(),
            unit: None,
            calls: Vec::new(),
            unit_calls: Vec::new(),
            strings: Vec::new(),
            label_transitions: Vec::new(),
            value_calls: Vec::new(),
            value_labels: HashSet::default(),
            const_fns: HashMap::default(),
            const_fn_sigs: HashMap::default(),
            const_fn_values: Vec::new(),
            const_fn_body: None,
            const_run: Default::default(),
            const_stand_in: false,
            const_unknown: false,
        }
    }

    /// Takes over what an incremental compilation shares with its base program.
    pub(super) fn seed_from_base(&mut self, inc: &repl::Incremental<'_>, base_fns: usize) {
        self.commands = inc.base.commands.clone();
        self.natives = inc.base.natives.clone();
        self.host_vars = inc.base.host_vars.clone();
        self.id_sites = inc.base.id_sites.clone();
        self.calls = inc.base.command_calls.clone();
        self.unit_calls = inc.base.unit_calls.clone();
        self.strings = inc.base.strings.clone();
        self.label_transitions = inc.base.label_transitions.clone();
        self.hofs = inc.base.shared_fns.hofs.clone();
        self.opt_fns = inc.base.shared_fns.options.clone();
        self.res_fns = inc.base.shared_fns.results.clone();
        // The base's lambdas are taken as they are; only their numbers are reserved
        self.lambdas = vec![None; inc.base.fns.len() - base_fns];
    }

    /// Declares everything of the modules in order (imports, traits, types, `impl`s, identities, `const`s, variables, labels
    /// and `fn`s), so that bodies can be compiled.
    pub(super) fn declare_all(
        &mut self,
        asts: &[&Module],
        label_base: &[usize],
        fn_base: &[usize],
    ) {
        self.find_module_reexports(asts);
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
        self.apply_globs(GlobKind::Traits);
        let mut type_slots: Vec<Vec<Option<u32>>> = Vec::new();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.repl_seed(repl::Seed::Types);
            type_slots.push(self.declare_type_names(ast));
        }
        self.apply_globs(GlobKind::Types);
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.declare_aliases(ast);
        }
        for m in 0..asts.len() {
            self.cur_mod = m;
            self.resolve_aliases();
        }
        self.apply_globs(GlobKind::Aliases);
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.resolve_supertraits(ast);
        }
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.check_supertrait_cycles(ast);
        }
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.resolve_assoc_types(ast);
        }
        self.show_ordering();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.resolve_type_decls(ast, &type_slots[m]);
        }
        self.check_type_graph(asts, &type_slots);
        self.check_enum_globs();
        self.types_ready = true;
        let mut impl_slots: Vec<Vec<Option<usize>>> = Vec::new();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            impl_slots.push(self.declare_impls(ast));
        }
        for (m, pos, key) in core::mem::take(&mut self.pending_keys) {
            self.cur_mod = m;
            if !key.is_key_in(&self.types) || self.has_custom_eq(&key) {
                self.error(pos, DiagCode::InvalidMapKey, vec![("type", s(&key.name()))]);
            }
        }
        for (m, pos, name, ty, bound, ctx) in core::mem::take(&mut self.pending_bounds) {
            self.cur_mod = m;
            let outer = core::mem::replace(&mut self.type_params, ctx);
            if !self.meets(&ty, &bound) {
                self.constraint_error(pos, Some(&name), &ty, &bound);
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
            self.declare_inherent(ast, fn_base[m]);
            self.note_trait_consts(asts, &impl_slots[m]);
        }
        for (m, ast) in asts.iter().enumerate() {
            for (i, f) in ast.fns.iter().enumerate() {
                if !f.name.contains('.') {
                    let flat = (fn_base[m] + i) as u32;
                    self.modules[m]
                        .early_fns
                        .entry(f.name.clone())
                        .or_insert(flat);
                }
            }
        }
        for (m, ast) in asts.iter().enumerate() {
            for (i, l) in ast.labels.iter().enumerate() {
                self.modules[m]
                    .early_labels
                    .entry(l.name.clone())
                    .or_insert((label_base[m] + i) as u32);
            }
        }
        self.declare_const_fns(asts, fn_base);
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.declare_consts(ast);
        }
        self.compute_consts();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.decide_discriminants(ast, &type_slots[m]);
        }
        self.keep_field_defaults();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.repl_seed(repl::Seed::Decls);
            self.declare(ast, label_base[m], fn_base[m]);
        }
        // Variants brought in one by one come before the `*`s (and are passed on by `pub use`)
        self.apply_variant_uses();
        self.apply_globs(GlobKind::Values);
        self.check_item_uses();
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.resolve_trait_methods(ast, fn_base[m]);
        }
        for (m, ast) in asts.iter().enumerate() {
            self.cur_mod = m;
            self.check_impls(ast, fn_base[m], &impl_slots[m]);
            self.check_op_impls(ast, fn_base[m]);
        }
        self.decide_dicts(asts, fn_base);
        self.fill_projections();
        self.give_const_tables();
        self.check_const_fn_values();
    }

    /// Warns about labels that are never `call`ed or `jump`ed to, are not an entry label, and may reach the end.
    pub(super) fn warn_falling_labels(
        &mut self,
        (labels, refs, falls, label_pos): CompiledLabels<'_>,
        modules: &[(&str, &str)],
        options: &CompileOptions,
        skip: impl Fn(usize) -> bool,
    ) {
        let mut referenced: HashSet<u32> = self.value_labels.clone();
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
                let reason = if entry.blocked == Some(crate::program::Blocked::Yields) {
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
                && !self.tests.iter().any(|t| t.label && t.flat == flat as u32)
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
