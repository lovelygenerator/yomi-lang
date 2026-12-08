//! VM: inspecting and changing state, for the host.

use crate::vm::*;

impl<'a> Vm<'a> {
    /// Whether it is stopped at a stop point. False when a load restored it with `LabelStart` (start with `run`).
    pub fn is_stopped(&self) -> bool {
        self.current.is_some()
    }

    /// The `Yield` while stopped.
    pub fn current(&self) -> Option<&Yield> {
        self.current.as_ref()
    }

    /// The list of variables (module variables, then local variables). Local variables are only those of the label being run.
    pub fn variables(&self) -> Vec<Variable> {
        let mut out = self.module_and_host_variables();
        let code = &self.program.labels[self.label];
        // Do not show the iteration state of `for` (hidden local variables whose names start with `$`), or variables of function
        // types that are not used at the stop point
        out.extend(
            code.locals
                .iter()
                .zip(&self.locals)
                .filter(|(l, _)| !l.name.starts_with('$') && !l.ty.contains_fn())
                .map(|(l, v)| Variable {
                    module: None,
                    name: l.name.clone(),
                    value: v.clone(),
                    local: true,
                    persistent: false,
                }),
        );
        out
    }

    /// Module variables and host-declared variables (`variables` without local variables).
    pub(crate) fn module_and_host_variables(&self) -> Vec<Variable> {
        let mut out: Vec<Variable> = self
            .program
            .globals
            .iter()
            .zip(&self.globals)
            .map(|(g, v)| Variable {
                module: Some(self.program.modules[g.module as usize].clone()),
                name: g.name.clone(),
                value: v.clone(),
                local: false,
                persistent: g.persistent,
            })
            .collect();
        // Host-declared variables. `module` is the namespace (the package name), `name` is the variable name
        out.extend(
            self.registry
                .vars()
                .iter()
                .zip(&self.host_vars)
                .map(|(d, v)| {
                    let (ns, name) =
                        crate::base::ident::split_last(&d.name).unwrap_or(("", d.name.as_str()));
                    Variable {
                        module: Some(ns.to_string()),
                        name: name.to_string(),
                        value: v.clone(),
                        local: false,
                        persistent: d.kind == Kind::Persistent,
                    }
                }),
        );
        out
    }

    /// The name of the current label (without the module name).
    pub fn label_name(&self) -> &str {
        &self.program.labels[self.label].name
    }

    /// The name of the module containing the current label.
    pub fn module_name(&self) -> &str {
        &self.program.modules[self.program.labels[self.label].module as usize]
    }

    /// Passed stop points (`module.label#id`). The host saves them as persistent data (read by `seen`).
    /// They grow when a stop point is reached (right before returning a `Yield`) and when an option is chosen.
    pub fn seen_points(&self) -> Vec<String> {
        self.seen.iter().cloned().collect()
    }

    /// Replaces the passed stop points (used to restore previously saved [`Vm::seen_points`]).
    /// If they are needed to rebuild the arguments of a stop point on load, pass them with [`VmConfig::seen_points`].
    pub fn set_seen_points<I, S>(&mut self, points: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.seen = points.into_iter().map(Into::into).collect();
    }

    /// Whether the current stop point had been passed before this visit (`seen` for a stop point with a stable ID, the
    /// fingerprints in the persistent data for one without). `NotStopped` when not stopped.
    pub fn is_read(&self) -> Result<bool, VmError> {
        let State::Stopped { ordinal } = self.state else {
            return Err(self.misuse(VmErrorKind::NotStopped));
        };
        if let Some((label, stop, before)) = self.entry
            && label == self.label
            && stop == ordinal
        {
            return Ok(before);
        }
        let stop = &self.program.labels[self.label].stops[ordinal as usize];
        Ok(match &stop.id {
            Some(id) => self
                .seen
                .contains(&crate::vm::seen_key(&self.program, self.label, id)),
            None => self.read.contains_key(&crate::vm::read_key(
                &self.program,
                self.label,
                ordinal as usize,
            )),
        })
    }

    /// The key (`spec/host/05-texts.md` 5.2) of the current stop point: the explicit key when it has a stable ID, otherwise
    /// the derived key. For a choice, the key of its first option. `None` when the stop point has no body (a command
    /// without a translatable argument). `NotStopped` when not stopped.
    pub fn stop_key(&self) -> Result<Option<String>, VmError> {
        let State::Stopped { ordinal } = self.state else {
            return Err(self.misuse(VmErrorKind::NotStopped));
        };
        let stop = &self.program.labels[self.label].stops[ordinal as usize];
        let option = stop.choice.as_ref().and_then(|c| c.options.first());
        if let Some(id) = option.map_or(stop.id.as_ref(), |o| o.id.as_ref()) {
            return Ok(Some(crate::vm::seen_key(&self.program, self.label, id)));
        }
        Ok(self.program.derived_key(self.label, ordinal as usize, 0))
    }

    /// The position of the line that made the current stop point (`spec/host/13-source-map.md` 13.3): the module, the label
    /// containing it, and the first character of the line. Available while stopped, including right after a load, `restore`
    /// or `reload`. `None` when not stopped.
    pub fn stop_position(&self) -> Option<StopPosition> {
        let (label, ordinal) = self.stop_at()?;
        let code = &self.program.labels[label];
        let stop = &code.stops[ordinal as usize];
        Some(StopPosition {
            module: self.program.modules[code.module as usize].clone(),
            label: code.name.clone(),
            at: SourcePos::new(stop.line, stop.col),
        })
    }

    /// The history of stop points (oldest first; up to the newest `VmConfig::history_limit` entries). Recorded every time a
    /// stop point is reached. Included in saves and undone by rollback.
    pub fn history(&self) -> &[Arc<StopRecord>] {
        let start = self.history.len().saturating_sub(self.cfg.history_limit);
        &self.history[start..]
    }

    /// The label (index into `Program::labels`) and the sequential number of the stop point in it, while stopped.
    pub(crate) fn stop_at(&self) -> Option<(usize, u32)> {
        match self.state {
            State::Stopped { ordinal } => Some((self.label, ordinal)),
            _ => None,
        }
    }

    /// For a choice stop point, the numbers in the order written of the options in the list given to the host.
    pub(crate) fn choice_origins(&self) -> &[u32] {
        &self.choice.orig
    }

    /// The labels entered, as indices into `Program::labels`.
    pub(crate) fn visited_indices(&self) -> &BTreeSet<u32> {
        &self.visited
    }

    /// Labels entered (`module.label`). Read by `visited`.
    pub fn visited_labels(&self) -> Vec<String> {
        self.visited
            .iter()
            .map(|&l| label_path(&self.program, l as usize))
            .collect()
    }

    /// `once` options already chosen (`module.label#id`).
    pub fn chosen_once(&self) -> Vec<String> {
        self.once_done
            .iter()
            .map(|(l, id)| format!("{}#{id}", label_path(&self.program, *l as usize)))
            .collect()
    }

    /// The depth of the call stack (the number of frames pushed by `call` that have not returned yet).
    pub fn call_depth(&self) -> usize {
        self.frames.len()
    }

    /// Reads the state slice of package `P` (the host reads it at a stop point and reflects it on the screen and so on; read
    /// only). `None` if `P` is not registered.
    pub fn package_state<P: Package>(&self) -> Option<&P::State> {
        let i = self
            .registry
            .package_entries()
            .iter()
            .position(|e| e.name == P::NAME)?;
        self.states.get(i)?.downcast_ref::<P::State>()
    }

    /// Reads the cues of package `P`: what its commands added since the last `run` / `resume` (`spec/host/03-packages.md`,
    /// 3.6; read only). `None` if `P` is not registered.
    pub fn package_cues<P: Package>(&self) -> Option<&P::Cues> {
        let i = self
            .registry
            .package_entries()
            .iter()
            .position(|e| e.name == P::NAME)?;
        self.cues.get(i)?.downcast_ref::<P::Cues>()
    }

    /// Returns the cues added after the last `run` / `resume`, in the order they were added (the order written in the script).
    ///
    /// Cues are in each package's state (`cues`), and their order across packages is known from this table. Use each entry's
    /// `package` (`Package::NAME`) and `index` (the position in that package's `cues`) to take them from `package_state`.
    /// Emptied by the next `run` / `resume` and by loading or restoring.
    pub fn cue_order(&self) -> impl Iterator<Item = CueRef<'_>> {
        let entries = self.registry.package_entries();
        self.cue_order.iter().map(move |&(p, index)| CueRef {
            package: entries[p as usize].name.as_str(),
            index,
        })
    }

    /// Reads the persistent slice of package `P` (read only). `None` if `P` is not registered.
    pub fn package_persistent<P: Package>(&self) -> Option<&P::Persistent> {
        let i = self
            .registry
            .package_entries()
            .iter()
            .position(|e| e.name == P::NAME)?;
        self.persist.get(i)?.downcast_ref::<P::Persistent>()
    }

    /// Reads the value of a host-declared variable ([`Registry::var`]). `None` if not registered.
    pub fn get_var(&self, name: &str) -> Option<Value> {
        let i = self.registry.var_index(name)?;
        self.host_vars.get(i).cloned()
    }

    /// Writes a host-declared variable. `read_only` variables can be written too. `UnknownVariable` if the name does not
    /// exist, `BadInput` if the type does not match (in both cases, the VM is unchanged).
    pub fn set_var(&mut self, name: &str, value: Value) -> Result<(), VmError> {
        let Some(i) = self.registry.var_index(name) else {
            return Err(self.misuse(VmErrorKind::UnknownVariable(name.to_string())));
        };
        if !value.depth_within(crate::value::MAX_VALUE_DEPTH) {
            return Err(self.misuse(VmErrorKind::too_deep()));
        }
        let Some(value) = value.normalized() else {
            return Err(self.misuse(VmErrorKind::NonFiniteFloat));
        };
        let expected = self.registry.vars()[i].ty.clone();
        if !value.matches_in(&expected, self.program.types()) {
            return Err(self.misuse(VmErrorKind::BadInput {
                found: Box::new(value.ty()),
                expected: Box::new(expected),
            }));
        }
        self.host_vars[i] = value;
        self.total_valid = false;
        Ok(())
    }
}

/// One entry of the table of cues in the order written ([`Vm::cue_order`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CueRef<'a> {
    /// The name of the package that added the cue (`Package::NAME`).
    pub package: &'a str,
    /// The position within the `cues` of that package's state.
    pub index: usize,
}
