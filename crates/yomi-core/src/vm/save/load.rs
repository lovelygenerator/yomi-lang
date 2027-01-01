//! Loading a save: decoding, resolving the position, restoring variables and the call stack.

use crate::prelude::*;
use crate::program::reach::{Met, Walk};
use crate::program::{PlaceRef, RegOp};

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
        Self::load_exact(
            ProgRef::Borrowed(program),
            RegRef::Borrowed(registry),
            cfg,
            bytes,
        )
    }

    /// A load of a save: under `LoadPolicy::Strict`, a position found only by a guess (`Similar`, `Gap`) is lost.
    /// A reload takes the guesses, so it calls `load_inner`.
    pub(in crate::vm) fn load_exact(
        prog: ProgRef<'a>,
        reg: RegRef<'a>,
        cfg: VmConfig,
        bytes: &[u8],
    ) -> Result<(Self, LoadReport), LoadError> {
        let strict = cfg.load_policy == LoadPolicy::Strict;
        let (vm, report) = Self::load_inner(prog, reg, cfg, bytes, false)?;
        if strict {
            let guessed = |by| matches!(by, ResolvedBy::Similar | ResolvedBy::Gap);
            let lost = if guessed(report.resolved_by) {
                Some(vm.label)
            } else {
                report.fibers.iter().find_map(|&(id, load)| match load {
                    FiberLoad::Resolved(by) if guessed(by) => Some(
                        vm.fibers
                            .parked
                            .iter()
                            .find(|f| f.id == id)
                            .map_or(vm.label, |f| f.label),
                    ),
                    _ => None,
                })
            };
            if let Some(label) = lost {
                return fail(position_lost(&vm.program, label));
            }
        }
        Ok((vm, report))
    }

    /// `reload`: the arguments of the stop points are computed by the scripts, to show what was changed in them.
    pub(in crate::vm) fn load_inner(
        prog: ProgRef<'a>,
        reg: RegRef<'a>,
        cfg: VmConfig,
        bytes: &[u8],
        reload: bool,
    ) -> Result<(Self, LoadReport), LoadError> {
        let (mut body, rng, history) = decode_save(bytes, Some(&prog))?;
        if reload {
            body.compute_shown();
        }
        let mut senders = alloc::collections::BTreeSet::new();
        body.each_value(&mut |v| {
            for node in &v.0 {
                if let crate::value::saved::SavedNode::Channel { id, send: true } = node {
                    senders.insert(crate::ChannelId(*id));
                }
            }
            true
        });
        let (mut vm, report) = match body.replay.take() {
            Some(replay) => Self::load_replay(prog, reg, cfg, body, history, *replay),
            None => Self::load_body(prog, reg, cfg, body, rng, history),
        }?;
        vm.close_lost_channels(&senders);
        vm.settle_history();
        Ok((vm, report))
    }

    /// Removes the history records of `#[history(local)]` labels that no flow is in any more (the scripts or the position
    /// changed).
    fn settle_history(&mut self) {
        let program = self.program.clone();
        let flows: Vec<(crate::FiberId, Vec<bool>)> = (self.fibers.parked.iter())
            .map(|f| (f.id, f.label, &f.frames))
            .chain([(self.fibers.cur, self.label, &self.frames)])
            .map(|(id, label, frames)| {
                let labels = frames.iter().map(|f| f.label).chain([label]);
                (
                    id,
                    labels.map(|l| program.labels[l].local_history).collect(),
                )
            })
            .collect();
        self.history.leave(|flow, depth| {
            !flows
                .iter()
                .any(|(id, local)| *id == flow && local.get(depth as usize) == Some(&true))
        });
    }

    /// Loads a save body read from bytes (without a checkpoint).
    pub(super) fn load_body(
        prog: ProgRef<'a>,
        reg: RegRef<'a>,
        cfg: VmConfig,
        mut body: SaveBody,
        rng: RngSet,
        mut history: Vec<Arc<StopRecord>>,
    ) -> Result<(Self, LoadReport), LoadError> {
        let program: &Program = &prog;
        let registry: &Registry = &reg;
        let cfg_policy = cfg.load_policy;
        check_package_versions(program, &body.package_versions)?;
        let saved_versions = SavedVersions {
            root: body.schema_version,
            packages: &body.package_versions,
        };
        let migrated = migrated_types(program, &saved_versions);
        let migration = apply_migrations(
            program,
            registry,
            &cfg,
            &saved_versions,
            false,
            migrate::Saved {
                types: &body.types,
                decls: &body.decls,
                vars: &mut body.vars,
                host_vars: &mut body.host_vars,
                var_types: &mut body.var_types,
            },
        )?;
        let (from, decls) = (body.schema_version, core::mem::take(&mut body.decls));
        let mut types = core::mem::take(&mut body.types);
        migrate::apply_to_values(
            program,
            registry,
            &cfg,
            (migrate::Scope::root(program), from, &decls),
            &mut types,
            &mut |f| body.each_state_value(f),
        )?;
        body.types = types;
        body.decls = decls;
        let mut adapted = body.fit(program)?;
        adapted.extend(migration.adapted.iter().cloned());
        adapted.sort();
        adapted.dedup();
        // After a migration, the types of the variables are already expanded
        let var_decls: &[(String, String)] = if migrated { &[] } else { &body.types };
        let diffs = schema::script_var_diffs(
            program,
            registry,
            var_decls,
            &body.var_types,
            (&body.vars, &body.host_vars),
            false,
            &super::Handles::new(program, Some(&body.fibers)),
        )?;
        if cfg.load_policy == LoadPolicy::Strict && !diffs.is_empty() {
            return fail(LoadErrorKind::SchemaMismatch(diffs));
        }
        let mismatched: alloc::collections::BTreeSet<String> =
            diffs.into_iter().map(|d| d.name).collect();
        let compat = Compat::new(
            program,
            &body.types,
            super::Handles::new(program, Some(&body.fibers)),
        );
        let persistent_body = match &cfg.persistent {
            Some(b) => Some(persistent::parse(b, program.schemas.persistent.as_ref())?),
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
        crate::vm::shared::keep_within(&mut history, vm.cfg.history_limit);
        vm.history = crate::vm::shared::History::from_vec(history);
        if body.idle {
            vm.fibers.last = body.fibers.last;
            vm.fibers.seq = body.fibers.seq;
            vm.fibers.last_channel = body.fibers.last_channel;
            vm.restore_entered(program, &body);
            let VarChanges {
                added,
                removed,
                type_changed,
            } = vm.restore_save_vars(program, &body, &mismatched);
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
                adapted_types: adapted,
                type_changed_locals: Vec::new(),
                ignored_slices: slice_report.ignored,
                defaulted_slices: slice_report.defaulted,
                migrated_slices: slice_report.migrated,
                changed_rules,
                from_schema_version: body.schema_version,
                to_schema_version: program.schema_version(),
                package_schema_versions: super::package_schema_versions(
                    program,
                    &body.package_versions,
                ),
                migrated_vars: migration.migrated,
                migrate_failed_vars: migration.failed,
                persistent: persistent_report,
                replay: None,
                fibers: Vec::new(),
            };
            return Ok((vm, report));
        }
        let pos = &body.position;
        if !program.modules.contains(&pos.module) {
            return fail(LoadErrorKind::ModuleMismatch(pos.module.clone()));
        }
        let found = find_label(program, &pos.module, &pos.label);
        if found.is_none() && body.fibers.cur == crate::FiberId::MAIN.get() {
            return fail(LoadErrorKind::LabelNotFound(pos.label.clone()));
        }
        // A fiber whose label is gone starts again from the one it was started with, or is cancelled
        let label = found.unwrap_or_default();
        let code = &program.labels[label];

        vm.restore_entered(program, &body);
        if let Some(l) = found {
            vm.visited.insert(l as u32);
        }
        vm.load_fiber_head(program, &body.fibers, &compat);

        let VarChanges {
            added,
            removed,
            type_changed,
        } = vm.restore_save_vars(program, &body, &mismatched);
        // A variable whose `convert` failed becomes its initial value (reported as `migrate_failed_vars`, not as added)
        let added: Vec<String> = added
            .into_iter()
            .filter(|n| !migration.failed.contains(n))
            .collect();
        // The entries running the block of a label call (checked to be stacked as `yield` stacks them)
        let n = body.frames.len();
        let mut in_block = vec![false; n + 1];
        for &BlockEntry { entry, .. } in &body.blocks {
            match in_block.get_mut(entry as usize) {
                Some(b) => *b = true,
                None => return fail(LoadErrorKind::Corrupt),
            }
        }
        for &BlockEntry { entry, owner } in &body.blocks {
            if block_owner(|i| in_block[i], entry as usize) != owner as usize
                || owner as usize == entry as usize
                || in_block[owner as usize]
            {
                return fail(LoadErrorKind::Corrupt);
            }
        }
        // The position first: which local variables are needed depends on it
        let (ordinal, mut resolved_by) = match found {
            Some(_) => resolve(code, pos, &body.prints),
            None => (None, ResolvedBy::LabelStart),
        };
        let site = ordinal.map(|o| &code.stops[o as usize].locals);
        let mut lost = LostLocals::default();
        let locals = match site {
            None => None,
            Some(_) if in_block[n] => Some(Vec::new()),
            Some(site) => restore_locals(program, code, site, &body.locals, &compat, &mut lost),
        };
        // The call stack. If any frame cannot be resolved, also go back to the start of the label (the call stack is discarded).
        let stack = restore_frames(
            program,
            &body.frames,
            (label, site),
            &in_block,
            &compat,
            &mut lost,
        )
        .filter(|(frames, _)| {
            // A block runs in the label that wrote it
            body.blocks.iter().all(|&BlockEntry { entry, owner }| {
                let label_of = |i: usize| frames.get(i).map_or(label, |f| f.label);
                label_of(entry as usize) == label_of(owner as usize)
            })
        });

        let trust = type_changed.is_empty() && migration.failed.is_empty();
        let ordinal = ordinal.filter(|_| trust);
        vm.label = label;
        vm.loop_miss = [usize::MAX; 4];
        let report = |by: ResolvedBy, fibers: Vec<(crate::FiberId, FiberLoad)>| LoadReport {
            resolved_by: by,
            added_vars: added.clone(),
            removed_vars: removed.clone(),
            type_changed_vars: type_changed.clone(),
            changed_types: compat.changed.iter().cloned().collect(),
            adapted_types: adapted.clone(),
            type_changed_locals: lost.type_changed.clone(),
            ignored_slices: slice_report.ignored.clone(),
            defaulted_slices: slice_report.defaulted.clone(),
            migrated_slices: slice_report.migrated.clone(),
            changed_rules: changed_rules.clone(),
            from_schema_version: body.schema_version,
            to_schema_version: program.schema_version(),
            package_schema_versions: super::package_schema_versions(
                program,
                &body.package_versions,
            ),
            migrated_vars: migration.migrated.clone(),
            migrate_failed_vars: migration.failed.clone(),
            persistent: persistent_report.clone(),
            replay: None,
            fibers,
        };
        let strict = cfg_policy == LoadPolicy::Strict;
        let mut flows_lost = LostLocals::default();
        let front = || format!("{}::{}", pos.module, pos.label);
        let (Some(ordinal), Some(locals), Some((frames, frames_by))) = (ordinal, locals, stack)
        else {
            if strict {
                return Err(LoadError {
                    kind: LoadErrorKind::PositionLost(front()),
                    locals: lost.names,
                });
            }
            // Go back to the start of a label (not stopped)
            let kept = restore_frames(
                program,
                &body.frames,
                (label, None),
                &in_block,
                &compat,
                &mut LostLocals::default(),
            )
            .filter(|_| body.blocks.is_empty())
            .map(|(frames, _)| frames);
            vm.restart_lenient(program, label, &body.frames, kept)?;
            let placed = vm.place_flows(program, &body, &compat, trust, &mut flows_lost)?;
            let fibers = vm.stop_flows(program, &body, placed, &compat)?;
            let (by, fibers) = vm.settle_flows(program, &body, ResolvedBy::LabelStart, fibers)?;
            return Ok((vm, report(by, fibers)));
        };
        // Before the arguments of any stop point are made again: they can ask about the other flows (`h.is_done()`)
        let placed = vm.place_flows(program, &body, &compat, trust, &mut flows_lost)?;
        if strict {
            strict_flows(&body, &placed, flows_lost)?;
        }
        let kept = body.blocks.is_empty().then(|| frames.clone());
        vm.locals = locals;
        vm.frames = frames;
        vm.in_block = in_block[n];
        // The locals of a group are kept by its topmost entry
        for &BlockEntry { entry, owner } in &body.blocks {
            let is_top = !body
                .blocks
                .iter()
                .any(|b| b.owner == owner && b.entry > entry);
            if is_top {
                let held = core::mem::take(&mut vm.frames[owner as usize].locals);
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
        let rebuilt = vm.restore_yield(ordinal, body.shown.as_ref(), pos.hash, &compat)?;
        let Some(y) = rebuilt else {
            // The arguments cannot be re-evaluated (the scripts changed). Go back to the start of the label.
            vm.rng = rng.clone();
            vm.args_rng = rng;
            if strict {
                return fail(LoadErrorKind::PositionLost(front()));
            }
            vm.stack.clear();
            vm.restart_lenient(program, label, &body.frames, kept)?;
            let fibers = vm.stop_flows(program, &body, placed, &compat)?;
            let (by, fibers) = vm.settle_flows(program, &body, ResolvedBy::LabelStart, fibers)?;
            return Ok((vm, report(by, fibers)));
        };
        vm.state = State::Stopped { ordinal };
        vm.install_current(y, ordinal);
        vm.sync_current_record();
        resolved_by = weakest(resolved_by, frames_by);
        let fibers = vm.stop_flows(program, &body, placed, &compat)?;
        let (resolved_by, fibers) = vm.settle_flows(program, &body, resolved_by, fibers)?;
        if strict {
            let lost = fibers
                .iter()
                .find(|(_, l)| !matches!(l, FiberLoad::Resolved(_)));
            if let Some(&(id, _)) = lost {
                let flow = body.fibers.flows.iter().find(|f| f.id == id.get());
                let p = flow.map_or(pos, |f| &f.position);
                return fail(LoadErrorKind::PositionLost(format!(
                    "{}::{}",
                    p.module, p.label
                )));
            }
            if resolved_by == ResolvedBy::LabelStart {
                return fail(LoadErrorKind::PositionLost(front()));
            }
        }
        Ok((vm, report(resolved_by, fibers)))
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
                self.once_done.insert(i as u32, id);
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
        mismatched: &alloc::collections::BTreeSet<String>,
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
                    self.globals[i] = global_value(program, v, &g.ty);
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
                Some((_, v)) if !mismatched.contains(&d.name) => {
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

    /// Under `LoadPolicy::Lenient`, when the flow in front lost its position: a fiber starts again from the label it was
    /// started with (with the saved arguments), and the main flow as [`lenient_start`] says.
    pub(super) fn restart_lenient(
        &mut self,
        program: &Program,
        label: usize,
        saved: &[FrameBody],
        kept: Option<Vec<Frame>>,
    ) -> Result<(), LoadError> {
        if self.fibers.cur != crate::FiberId::MAIN || self.fibers.cur_root.is_some() {
            self.restart_front(program, &program.labels[label]);
            return Ok(());
        }
        let Some(start) = lenient_start(program, label, saved, kept) else {
            return fail(position_lost(program, label));
        };
        self.frames = start.frames;
        self.in_block = false;
        self.fibers.cur_scopes.clear();
        self.label = start.label;
        self.loop_miss = [usize::MAX; 4];
        self.pc = 0;
        self.locals = start.locals;
        self.state = State::Ready;
        if let Some(from) = start.from {
            self.fibers.cur_from = from;
        }
        self.visited.insert(start.label as u32);
        Ok(())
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

    /// The stop notification of the `ordinal`-th stop point of the current label after a load: what it showed when saved,
    /// or made again when that is not known or may be outdated. `None` when it cannot be made. `hash` is the one of the
    /// saved stop point.
    pub(super) fn restore_yield(
        &mut self,
        ordinal: u32,
        shown: Option<&Shown>,
        hash: u64,
        compat: &Compat<'_>,
    ) -> Result<Option<Yield>, LoadError> {
        let program = self.program.clone();
        let code = &program.labels[self.label];
        let stop = &code.stops[ordinal as usize];
        if let Some(shown) = shown
            && stop.hash == hash
            && (stop.fn_args || !(shown.compute_first || self.args_read_persistent(code, stop)))
            && let Some(y) = self.yield_from_shown(code, stop, shown, compat)
        {
            return Ok(Some(y));
        }
        if stop.fn_args {
            Ok(self.yield_from_record(code, stop, ordinal))
        } else {
            self.rebuild_yield(ordinal)
        }
    }

    /// Whether computing the arguments of a stop point can read persistent data: a `persistent var`, a host variable of
    /// `Kind::Persistent`, `seen`, or a command of a package with a persistent slice.
    pub(in crate::vm) fn args_read_persistent(&self, code: &LabelCode, stop: &StopInfo) -> bool {
        let program: &Program = &self.program;
        let mut found = false;
        let mut walk = Walk::new(program, |met, _| {
            found |= match met {
                Met::Op(
                    RegOp::LoadGlobal { g, .. }
                    | RegOp::LoadField {
                        place: PlaceRef::Global(g),
                        ..
                    },
                    _,
                ) => program.globals[*g as usize].persistent,
                Met::Op(
                    RegOp::LoadHost { h, .. }
                    | RegOp::LoadField {
                        place: PlaceRef::Host(h),
                        ..
                    },
                    _,
                ) => {
                    let name = &program.host_vars[*h as usize];
                    (self.registry.vars().iter())
                        .any(|d| d.name == *name && d.kind == Kind::Persistent)
                }
                Met::Op(RegOp::Seen { .. }, _) => true,
                Met::Native(name) => self.registry.reads_persistent(name),
                Met::Op(..) => false,
            };
        });
        walk.stop_args(code, stop);
        walk.run();
        found
    }

    /// The stop notification of `stop` with the arguments saved. Goes on after the stopping instruction, as
    /// [`Vm::yield_from_record`] does. `None` when they do not fit the current scripts.
    fn yield_from_shown(
        &mut self,
        code: &LabelCode,
        stop: &StopInfo,
        shown: &Shown,
        compat: &Compat<'_>,
    ) -> Option<Yield> {
        let program = self.program.clone();
        let args = (shown.args.iter())
            .map(|v| named_value(&program, v))
            .collect::<Option<Vec<_>>>()?;
        let y = match (&code.reg.ops[stop.pc as usize], &stop.choice) {
            (RegOp::Stop { cmd, .. }, None) => {
                let y = self.stop_yield(*cmd, stop, args);
                let Yield::Stop {
                    command,
                    args,
                    type_arg,
                    ..
                } = &y
                else {
                    return None;
                };
                let decl = self.registry.command(*command);
                let decided = (decl.type_param.as_ref()).zip(type_arg.as_deref());
                let fits = |(v, ty): (&Value, &crate::value::Ty)| match decided {
                    Some((p, t)) => compat.handles.fits(v, &ty.put_params(&[(&p.name, t.ty())])),
                    None => compat.handles.fits(v, ty),
                };
                if args.len() != decl.args.len() || !args.iter().zip(&decl.args).all(fits) {
                    return None;
                }
                y
            }
            (RegOp::ChoiceStop { cmd, .. }, Some(info)) => {
                let Some(Value::List(texts)) = args.first() else {
                    return None;
                };
                let texts = texts.as_slice();
                let listed = &shown.options;
                if listed.is_empty()
                    || texts.len() != listed.len()
                    || !texts.iter().all(|t| matches!(t, Value::Str(_)))
                    || !listed.is_sorted_by(|a, b| a < b)
                {
                    return None;
                }
                let ids = (listed.iter())
                    .map(|&i| {
                        let id = info.options.get(i as usize)?.id.as_deref();
                        Some(Value::option(id.map(|s| Value::Str(s.into()))))
                    })
                    .collect::<Option<Vec<_>>>()?;
                self.choice = crate::vm::ChoiceBuild {
                    texts: texts.to_vec(),
                    ids,
                    orig: listed.clone(),
                };
                self.choice_yield(*cmd)
            }
            _ => return None,
        };
        self.cap.clone_from(&shown.values);
        self.stack.clear();
        self.pc = stop.pc as usize + 1;
        self.enter_stop(code, stop);
        Some(y)
    }

    /// The stop notification of the `ordinal`-th stop point of the current label, made from the last history record, for a
    /// stop point whose arguments cannot be computed again (`StopInfo::fn_args`). Sets the `${expr}` values from the record,
    /// empties the stack and advances past the stopping instruction. `None` (go back to the start of the label) when the
    /// last record is not of this stop point (no history kept) or the stop point is a choice.
    pub(super) fn yield_from_record(
        &mut self,
        code: &LabelCode,
        stop: &StopInfo,
        ordinal: u32,
    ) -> Option<Yield> {
        let RegOp::Stop { cmd, .. } = &code.reg.ops[stop.pc as usize] else {
            return None;
        };
        let label = self.names.label(&self.program, self.label);
        let record = self
            .history
            .view()
            .newest_first()
            .find(|r| r.fiber == self.fibers.cur)
            .filter(|r| *r.label == *label && r.ordinal == ordinal && r.hash == stop.hash)?;
        let y = self.stop_yield(*cmd, stop, record.args.to_vec());
        self.cap = record.values.to_vec();
        self.stack.clear();
        self.pc = stop.pc as usize + 1;
        Some(y)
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
            .map(|id| crate::vm::seen_key(&self.program, self.label, id));
        let name = &self.registry.command(*command).name;
        let fiber = self.fibers.cur;
        if let Some(last) = self.history.rfind_mut(|r| r.fiber == fiber)
            && last.key.as_deref() == key.as_deref()
            && *last.command == **name
        {
            let last = Arc::make_mut(last);
            last.args = src.args.clone();
            last.values = src.values.clone();
        }
    }
}

/// Under `LoadPolicy::Strict`: fails when a flow other than the one in front was not put back where it was saved.
fn strict_flows(body: &SaveBody, loads: &[FiberLoad], lost: LostLocals) -> Result<(), LoadError> {
    for (fb, load) in body.fibers.flows.iter().zip(loads) {
        if !matches!(load, FiberLoad::Resolved(_)) {
            let p = &fb.position;
            return Err(LoadError {
                kind: LoadErrorKind::PositionLost(format!("{}::{}", p.module, p.label)),
                locals: lost.names,
            });
        }
    }
    Ok(())
}

/// The error of a flow that cannot be put back in `label`.
pub(super) fn position_lost(program: &Program, label: usize) -> LoadErrorKind {
    let code = &program.labels[label];
    LoadErrorKind::PositionLost(format!(
        "{}::{}",
        program.modules[code.module as usize], code.name
    ))
}

/// Where the main flow starts again ([`lenient_start`]).
pub(super) struct LenientStart {
    pub label: usize,
    pub locals: Vec<Value>,
    /// The callers kept under the label.
    pub frames: Vec<Frame>,
    /// When the label is a caller of the saved one: the number of the last fiber when it was entered.
    pub from: Option<u32>,
}

/// Where the main flow starts again when it lost its position in `label`: the innermost label of its call stack that can
/// start with the declared defaults of its parameters (never with made-up arguments), its local variables, and the frames
/// that stay below it. `kept`: the resolved call stack, if the frames below the label can stay; otherwise the call stack
/// is dropped, and the label must not return a value. `None` if no label can start again.
pub(super) fn lenient_start(
    program: &Program,
    label: usize,
    saved: &[FrameBody],
    kept: Option<Vec<Frame>>,
) -> Option<LenientStart> {
    let n = saved.len();
    for j in (0..=n).rev() {
        let l = if j == n {
            Some(label)
        } else if let Some(frames) = &kept {
            frames.get(j).map(|f| f.label)
        } else {
            let p = &saved[j].position;
            find_label(program, &p.module, &p.label)
        };
        let Some(l) = l else { continue };
        let code = &program.labels[l];
        let args: Option<Vec<Value>> = match program.label_entries.get(l) {
            Some(sig) if sig.blocked.is_none() && sig.params.len() == code.params as usize => {
                sig.defaults.iter().cloned().collect()
            }
            None if code.params == 0 => Some(Vec::new()),
            _ => None,
        };
        let Some(args) = args else { continue };
        if kept.is_none() && code.ret.is_some() {
            continue;
        }
        let mut frames = kept.unwrap_or_default();
        frames.truncate(j);
        let mut locals = default_locals(program, code);
        for (slot, v) in locals.iter_mut().zip(args) {
            *slot = v;
        }
        return Some(LenientStart {
            label: l,
            locals,
            frames,
            from: saved.get(j).map(|f| f.from),
        });
    }
    None
}
