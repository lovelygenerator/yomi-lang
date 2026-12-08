//! Loading a save: decoding, resolving the position, restoring variables and the call stack.

use super::*;

impl<'a> Vm<'a> {
    /// Makes a VM restored to a stop point from the bytes of a save.
    ///
    /// If `cfg` has [`VmConfig::persistent`], the persistent data is put in first (so that when the arguments of the stop
    /// point are rebuilt, scripts that read `persistent var`s and `seen` get the same arguments as when saved).
    pub fn load(
        program: &'a Program,
        registry: &'a Registry,
        cfg: VmConfig,
        bytes: &[u8],
    ) -> Result<(Self, LoadReport), LoadError> {
        Self::load_inner(
            ProgRef::Borrowed(program),
            RegRef::Borrowed(registry),
            cfg,
            bytes,
        )
    }

    pub(in crate::vm) fn load_inner(
        prog: ProgRef<'a>,
        reg: RegRef<'a>,
        cfg: VmConfig,
        bytes: &[u8],
    ) -> Result<(Self, LoadReport), LoadError> {
        let program: &Program = &prog;
        let registry: &Registry = &reg;
        let (mut body, rng, mut history) = decode_save(bytes)?;
        schema::check_version(program, body.schema_version)?;
        let migration = apply_migrations(
            program,
            registry,
            &cfg,
            body.schema_version,
            false,
            &body.types,
            &mut body.vars,
            &mut body.var_types,
        )?;
        // After a migration, the types of the variables are already expanded
        let var_decls: &[(String, String)] = if migrated_types(program, body.schema_version) {
            &[]
        } else {
            &body.types
        };
        let diffs =
            schema::script_var_diffs(program, var_decls, &body.var_types, &body.vars, false)?;
        if cfg.load_policy == LoadPolicy::Strict && !diffs.is_empty() {
            return fail(LoadErrorKind::SchemaMismatch(diffs));
        }
        let mismatched: std::collections::BTreeSet<String> =
            diffs.into_iter().map(|d| d.name).collect();
        let compat = Compat::new(program, &body.types);
        let persistent_body = match &cfg.persistent {
            Some(b) => Some(persistent::parse(b)?),
            None => None,
        };
        let mut vm = Vm::blank_for_load(prog.clone(), reg.clone(), cfg)?;
        vm.fresh = false;
        vm.host_entry = body.host_entry;
        let persistent_report = match persistent_body {
            Some(b) => Some(vm.apply_persistent(b)?),
            None => None,
        };
        // Packages' state slices (restored before rebuilding the arguments of the stop point, because query commands read them)
        let slice_report = vm.apply_state_slices(&body.slices)?;
        // Packages whose rule versions differ from when saved (only a warning; the load continues)
        let changed_rules: Vec<String> = vm
            .registry
            .package_entries()
            .iter()
            .filter(|e| {
                body.rules
                    .iter()
                    .any(|(n, v)| *n == e.name && *v != e.rules_version)
            })
            .map(|e| e.name.clone())
            .collect();
        vm.clear_cues();
        vm.rng = rng.clone();
        vm.args_rng = rng.clone();
        let keep = history.len().saturating_sub(vm.cfg.history_limit);
        history.drain(..keep);
        vm.history = history;
        if body.idle {
            vm.restore_entered(program, &body);
            let VarChanges {
                added,
                removed,
                type_changed,
            } = vm.restore_save_vars(program, &body, &compat, &mismatched);
            vm.state = State::Ended;
            let report = LoadReport {
                resolved_by: ResolvedBy::Id,
                added_vars: added
                    .into_iter()
                    .filter(|n| !migration.failed.contains(n))
                    .collect(),
                removed_vars: removed,
                type_changed_vars: type_changed,
                changed_types: compat.changed.iter().cloned().collect(),
                type_changed_locals: Vec::new(),
                ignored_slices: slice_report.ignored,
                defaulted_slices: slice_report.defaulted,
                migrated_slices: slice_report.migrated,
                changed_rules,
                from_schema_version: body.schema_version,
                to_schema_version: program.schema_version(),
                migrated_vars: migration.migrated,
                migrate_failed_vars: migration.failed,
                persistent: persistent_report,
            };
            return Ok((vm, report));
        }
        let pos = &body.position;
        if !program.modules.contains(&pos.module) {
            return fail(LoadErrorKind::ModuleMismatch(pos.module.clone()));
        }
        let Some(label) = find_label(program, &pos.module, &pos.label) else {
            return fail(LoadErrorKind::LabelNotFound(pos.label.clone()));
        };
        let code = &program.labels[label];

        vm.restore_entered(program, &body);
        vm.visited.insert(label as u32);

        let VarChanges {
            added,
            removed,
            type_changed,
        } = vm.restore_save_vars(program, &body, &compat, &mismatched);
        // A variable whose `convert` failed becomes its initial value (reported as `migrate_failed_vars`, not as added)
        let added: Vec<String> = added
            .into_iter()
            .filter(|n| !migration.failed.contains(n))
            .collect();
        // Local variables whose type changed (the current label and each call stack frame)
        let mut type_changed_locals = local_type_changes(program, code, &body.locals, &compat);
        for fb in &body.frames {
            if let Some(fl) = find_label(program, &fb.position.module, &fb.position.label) {
                type_changed_locals.extend(local_type_changes(
                    program,
                    &program.labels[fl],
                    &fb.locals,
                    &compat,
                ));
            }
        }
        // Local variables. If even one name, type or count differs from when saved, the position of the stop point cannot be
        // trusted, so go back to the start of the label.
        // The entries running the block of a label call (checked to be stacked as `yield` stacks them)
        let n = body.frames.len();
        let mut in_block = vec![false; n + 1];
        for &(entry, _) in &body.blocks {
            match in_block.get_mut(entry as usize) {
                Some(b) => *b = true,
                None => return fail(LoadErrorKind::Corrupt),
            }
        }
        for &(entry, owner) in &body.blocks {
            if block_owner(|i| in_block[i], entry as usize) != owner as usize
                || owner as usize == entry as usize
                || in_block[owner as usize]
            {
                return fail(LoadErrorKind::Corrupt);
            }
        }
        let locals = if in_block[n] {
            Some(Vec::new())
        } else {
            restore_locals(program, code, &body.locals, &compat)
        };
        // The call stack. If any frame cannot be resolved, also go back to the start of the label (the call stack is discarded).
        let stack = restore_frames(program, &body.frames, label, &in_block, &compat).filter(
            |(frames, _)| {
                // A block runs in the label that wrote it
                body.blocks.iter().all(|&(entry, owner)| {
                    let label_of = |i: usize| frames.get(i).map_or(label, |f| f.label);
                    label_of(entry as usize) == label_of(owner as usize)
                })
            },
        );

        // Resolve the position
        let (ordinal, mut resolved_by) = match (&locals, &stack) {
            (Some(_), Some(_)) if type_changed.is_empty() && migration.failed.is_empty() => {
                resolve(code, pos, &body.prints)
            }
            _ => (None, ResolvedBy::LabelStart),
        };
        vm.label = label;
        let report = |by: ResolvedBy| LoadReport {
            resolved_by: by,
            added_vars: added.clone(),
            removed_vars: removed.clone(),
            type_changed_vars: type_changed.clone(),
            changed_types: compat.changed.iter().cloned().collect(),
            type_changed_locals: type_changed_locals.clone(),
            ignored_slices: slice_report.ignored.clone(),
            defaulted_slices: slice_report.defaulted.clone(),
            migrated_slices: slice_report.migrated.clone(),
            changed_rules: changed_rules.clone(),
            from_schema_version: body.schema_version,
            to_schema_version: program.schema_version(),
            migrated_vars: migration.migrated.clone(),
            migrate_failed_vars: migration.failed.clone(),
            persistent: persistent_report.clone(),
        };
        let (Some(ordinal), Some(locals), Some((frames, frames_by))) = (ordinal, locals, stack)
        else {
            // Go back to the start of the label (not stopped)
            vm.restart_label(program, code);
            return Ok((vm, report(ResolvedBy::LabelStart)));
        };
        vm.locals = locals;
        vm.frames = frames;
        vm.in_block = in_block[n];
        // The locals of a group are kept by its topmost entry
        for &(entry, owner) in &body.blocks {
            let is_top = !body.blocks.iter().any(|&(e, o)| o == owner && e > entry);
            if is_top {
                let held = std::mem::take(&mut vm.frames[owner as usize].locals);
                if entry as usize == n {
                    vm.locals = held;
                } else {
                    vm.frames[entry as usize].locals = held;
                }
            }
        }
        for f in &vm.frames {
            vm.visited.insert(f.label as u32);
        }
        // Make the stop notification from the stopping instruction (if the arguments cannot be re-evaluated, go back to the start
        // of the label)
        let Some(y) = vm.rebuild_yield(ordinal)? else {
            // The arguments cannot be re-evaluated (the scripts changed). Go back to the start of the label.
            vm.rng = rng.clone();
            vm.args_rng = rng;
            vm.stack.clear();
            vm.frames.clear();
            vm.restart_label(program, code);
            return Ok((vm, report(ResolvedBy::LabelStart)));
        };
        vm.state = State::Stopped { ordinal };
        vm.install_current(y, ordinal);
        vm.sync_current_record();
        resolved_by = weakest(resolved_by, frames_by);
        Ok((vm, report(resolved_by)))
    }

    /// Restores the labels entered and the `once` options already chosen (those removed from the scripts are discarded).
    pub(super) fn restore_entered(&mut self, program: &Program, body: &SaveBody) {
        for (m, l) in &body.visited {
            if let Some(i) = find_label(program, m, l) {
                self.visited.insert(i as u32);
            }
        }
        for (m, l, id) in &body.once_done {
            if let Some(i) = find_label(program, m, l) {
                self.once_done.insert((i as u32, id.clone()));
            }
        }
    }

    /// An empty VM for loading.
    pub(in crate::vm) fn blank_for_load(
        program: ProgRef<'a>,
        registry: RegRef<'a>,
        cfg: VmConfig,
    ) -> Result<Self, LoadError> {
        match Vm::blank(program, registry, cfg) {
            Ok(vm) => Ok(vm),
            Err(VmError {
                kind: VmErrorKind::CommandMissing(n),
                ..
            }) => fail(LoadErrorKind::CommandMissing(n)),
            Err(VmError {
                kind: VmErrorKind::DeclOnlyRegistry,
                ..
            }) => fail(LoadErrorKind::DeclOnlyRegistry),
            Err(_) => fail(LoadErrorKind::Corrupt),
        }
    }

    /// Compatibility of variables (`save var`s and host-declared `Kind::Save`; `persistent var`s are persistent data). Only
    /// values of matching types are put in.
    pub(super) fn restore_save_vars(
        &mut self,
        program: &Program,
        body: &SaveBody,
        compat: &Compat<'_>,
        mismatched: &std::collections::BTreeSet<String>,
    ) -> VarChanges {
        let mut added = Vec::new();
        let mut type_changed = Vec::new();
        for (i, g) in program
            .globals
            .iter()
            .enumerate()
            .filter(|(_, g)| !g.persistent)
        {
            let name = global_name(program, g.module, &g.name);
            match body.vars.iter().find(|(n, _)| *n == name) {
                // The type was checked against the saved type in `schema::script_var_diffs`
                Some((_, v)) if !mismatched.contains(&name) => {
                    self.globals[i] = v.clone().into_value();
                }
                Some(_) => type_changed.push(name),
                None => added.push(name),
            }
        }
        // Host-declared variables (`Kind::Save`). Same rules as script variables
        for (i, d) in self
            .registry
            .vars()
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind == Kind::Save)
        {
            match body.host_vars.iter().find(|(n, _)| *n == d.name) {
                Some((_, v)) if compat.ok(&v.clone().into_value(), &d.ty) => {
                    self.host_vars[i] = v.clone().into_value();
                }
                Some(_) => type_changed.push(d.name.clone()),
                None => added.push(d.name.clone()),
            }
        }
        let mut removed: Vec<String> = body
            .vars
            .iter()
            .filter(|(n, _)| {
                !program
                    .globals
                    .iter()
                    .any(|g| !g.persistent && global_name(program, g.module, &g.name) == *n)
            })
            .map(|(n, _)| n.clone())
            .collect();
        removed.extend(
            body.host_vars
                .iter()
                .filter(|(n, _)| {
                    !self
                        .registry
                        .vars()
                        .iter()
                        .any(|d| d.kind == Kind::Save && d.name == *n)
                })
                .map(|(n, _)| n.clone()),
        );
        VarChanges {
            added,
            removed,
            type_changed,
        }
    }

    /// Goes back to the start of the label (not stopped).
    pub(super) fn restart_label(&mut self, program: &Program, code: &LabelCode) {
        self.pc = 0;
        self.locals = default_locals(program, code);
        self.state = State::Ready;
    }

    /// Rebuilds the arguments of the `ordinal`-th stop point of the current label by running the instructions.
    ///
    /// The random generator starts from the state when computing the arguments began (`args_rng`). If rebuilt, empties the
    /// stack, advances past the stopping instruction, and returns the stop notification. If they could not be re-evaluated
    /// (a runtime error, or no options to choose), `None`. `state` is left as it was before the call.
    pub(in crate::vm) fn rebuild_yield(
        &mut self,
        ordinal: u32,
    ) -> Result<Option<Yield>, LoadError> {
        let program_ref = self.program.clone();
        let program: &Program = &program_ref;
        let code = &program.labels[self.label];
        let stop = &code.stops[ordinal as usize];
        let reached = matches!(self.rerun_stop_args(stop), Ok(Inner::Reached));
        if !reached {
            return Ok(None);
        }
        let rebuilt = match self.rebuilt_yield(code, stop) {
            Rebuilt::Yield(y) => Some(y),
            // Choice: if the list is empty, the scripts changed and there are no options to choose
            Rebuilt::NoChoice => None,
            Rebuilt::NotStop => return fail(LoadErrorKind::Corrupt),
        };
        self.stack.clear();
        self.pc = stop.pc as usize + 1;
        Ok(rebuilt)
    }

    /// Reruns the instructions that compute the arguments of the stop point, from the random state `args_rng`, up to just
    /// before the stopping instruction. Even on failure, follows the `fn` frames back to the label's local variables, and
    /// leaves `state` as it was before the call.
    pub(in crate::vm) fn rerun_stop_args(&mut self, stop: &StopInfo) -> Result<Inner, VmError> {
        let before = self.state.clone();
        self.stack.clear();
        self.cap.clear();
        self.rng.clone_from(&self.args_rng);
        self.pc = stop.args_pc as usize;
        self.fn_frames.clear();
        self.refs.clear();
        self.pending_refs.clear();
        self.cur_fn = None;
        self.total = self.recount_total();
        self.total_valid = true;
        let result = self.exec(Some(stop.pc as usize));
        while let Some(fr) = self.fn_frames.pop() {
            self.locals = fr.locals;
        }
        self.cur_fn = None;
        self.total_valid = false;
        self.state = before;
        result
    }

    /// Also reflects the rebuilt arguments in the last history record (the current stop point). So that `current()` and the
    /// history do not diverge when `persistent var`s or `seen` changed after saving and the arguments changed.
    pub(in crate::vm) fn sync_current_record(&mut self) {
        let (Some(Yield::Stop { command, id, .. }), Some(src)) = (&self.current, &self.cur_src)
        else {
            return;
        };
        let key = id
            .as_ref()
            .map(|id| format!("{}#{id}", crate::vm::label_path(&self.program, self.label)));
        let name = &self.registry.command(*command).name;
        if let Some(last) = self.history.last_mut()
            && last.key == key
            && last.command == *name
        {
            let last = Arc::make_mut(last);
            last.args = src.args.clone();
            last.values = src.values.clone();
        }
    }
}
