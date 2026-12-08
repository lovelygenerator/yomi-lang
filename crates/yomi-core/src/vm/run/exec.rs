//! VM: common parts for executing instructions (the execution loop is `regexec`).

use crate::vm::*;

/// After executing one instruction, whether to go on or stop.
pub(in crate::vm) enum Step {
    /// Go on to the next instruction.
    Next,
    /// Stop at a stop point or the end.
    Yield(Inner),
}

impl<'a> Vm<'a> {
    /// Calls the function of an effect or query command. `None` if the return value is `()`.
    pub(in crate::vm) fn call_native(
        &mut self,
        native: usize,
        args: &[Value],
        cost: &crate::host::package::CostMeter,
    ) -> Result<Option<Value>, VmErrorKind> {
        let reg: &Registry = &self.registry;
        let decl = &reg.natives()[self.native_ids[native]];
        let index = decl.package;
        let program: &Program = &self.program;
        let (mut module, mut function, mut lines, mut pc) = match self.cur_fn {
            Some(f) => {
                let c = &program.fns[f];
                (c.module, c.name.as_str(), c.lines.as_slice(), self.pc)
            }
            None => {
                let c = &program.labels[self.label];
                (c.module, c.name.as_str(), c.lines.as_slice(), self.pc)
            }
        };
        // In a package's source, the caller is the nearest call from outside it
        if self.cur_fn.is_none() && program.is_package_module(module) {
            for f in self.frames.iter().rev() {
                let c = &program.labels[f.label];
                if !program.is_package_module(c.module) {
                    (module, function, lines, pc) =
                        (c.module, c.name.as_str(), c.lines.as_slice(), f.ret_pc);
                    break;
                }
            }
        }
        let caller = crate::host::package::Caller {
            module: &program.modules[module as usize],
            function,
            line: lines.get(pc.saturating_sub(1)).copied().unwrap_or(0),
        };
        let (before, rest) = self.states.split_at_mut(index);
        let Some((own, after)) = rest.split_first_mut() else {
            return Err(VmErrorKind::CommandFailed {
                code: "core.package_slice_missing".to_string(),
                args: Vec::new(),
            });
        };
        let cues = &mut self.cues[index];
        let cues_before = cues.len();
        let env = Env {
            index,
            packages: reg.package_entries(),
            before,
            own,
            after,
            persistent: &mut self.persist[index],
            rng: &mut self.rng,
            interrupt: &self.interrupt,
            cost,
            caller,
            clock: self.cfg.clock.as_ref(),
            cues,
        };
        if decl.sized {
            cost.charge(sized_cost(args.iter()))
                .map_err(VmErrorKind::from)?;
        }
        let out = (decl.func)(env, args).map_err(VmErrorKind::from)?;
        if decl.sized {
            cost.charge(sized_cost(std::iter::once(&out)))
                .map_err(VmErrorKind::from)?;
        }
        if !out.depth_within(crate::value::MAX_VALUE_DEPTH) {
            return Err(VmErrorKind::too_deep());
        }
        if self.interrupt.is_interrupted() {
            return Err(VmErrorKind::Interrupted);
        }
        // Add the new cues to the table in the order written (the cues were lent to `env`, so borrow them again here)
        let cues_after = self.cues[index].len();
        self.cue_order
            .extend((cues_before..cues_after).map(|i| (index as u32, i)));
        let mut budget = self.cfg.max_value_bytes;
        match normalize_result(out, &mut budget)? {
            Value::Unit => Ok(None),
            v => Ok(Some(v)),
        }
    }
}

/// The cost of the values a sized command takes or returns: the bytes of the strings ÷ 16 plus the elements of the lists
/// and maps ÷ 16 (strings inside lists and maps included).
fn sized_cost<'v>(values: impl Iterator<Item = &'v Value>) -> u64 {
    fn walk(v: &Value, bytes: &mut u64, elems: &mut u64) {
        match v {
            Value::Str(s) => *bytes += s.len() as u64,
            Value::List(items) => {
                *elems += items.len() as u64;
                for x in items.iter() {
                    walk(x, bytes, elems);
                }
            }
            Value::Map(entries) => {
                *elems += entries.len() as u64;
                for (k, x) in entries.iter() {
                    walk(k, bytes, elems);
                    walk(x, bytes, elems);
                }
            }
            Value::Option(Some(x)) => walk(x, bytes, elems),
            _ => {}
        }
    }
    let (mut bytes, mut elems) = (0, 0);
    for v in values {
        walk(v, &mut bytes, &mut elems);
    }
    bytes / 16 + elems / 16
}
