//! VM: common parts for executing instructions (the execution loop is `regexec`).

use crate::value::OptionValue;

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
        let (f, mut module, mut function, lines) = match self.cur_fn {
            Some(f) => {
                let c = &program.fns[f];
                (Some(f), c.module, c.name.as_str(), c.lines.as_slice())
            }
            None => {
                let c = &program.labels[self.label];
                (None, c.module, c.name.as_str(), c.lines.as_slice())
            }
        };
        let mut line = lines.get(self.pc.saturating_sub(1)).copied();
        // In a package's source or a hidden function of `T::name`, the caller is the nearest call from outside it
        if program.is_hidden_code(f, module)
            && let Some(outside) =
                crate::vm::outside_caller(program, &self.fn_frames, &self.frames, self.label)
        {
            (module, function, line) = outside;
        }
        let caller = crate::host::package::Caller {
            module: &program.modules[module as usize],
            function,
            line: line.unwrap_or(0),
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
        let mut touched = false;
        let mut warned = Vec::new();
        let env = Env {
            index,
            packages: reg.package_entries(),
            before,
            own,
            after,
            persistent: &mut self.persist[index],
            persistent_touched: &mut touched,
            rng: &mut self.rng,
            interrupt: &self.interrupt,
            cost,
            caller,
            clock: self.cfg.clock.as_ref(),
            host_data: &self.cfg.host_data,
            cues,
            warnings: &mut warned,
            max_value_bytes: self.cfg.max_value_bytes,
        };
        // The arguments are gone through when they are converted to the types of the function, and the result below
        let gone_through = |values: &[Value]| -> u64 {
            let size = values.iter().map(crate::vm::run::regexec::size_cost).sum();
            if decl.sized {
                sized_cost(values.iter()).max(size)
            } else {
                size
            }
        };
        cost.charge(gone_through(args)).map_err(VmErrorKind::from)?;
        if !decl.ranges.is_empty() {
            check_arg_ranges(&decl.name, &decl.params, &decl.ranges, args)?;
        }
        let out = (decl.func)(env, args);
        if touched {
            self.persistent_rev += 1;
        }
        let out = out.map_err(VmErrorKind::from)?;
        cost.charge(gone_through(core::slice::from_ref(&out)))
            .map_err(VmErrorKind::from)?;
        if !out.depth_within(crate::value::MAX_VALUE_DEPTH) {
            return Err(VmErrorKind::too_deep());
        }
        if let Some(r) = decl.returns_range {
            // Commands that rewrite the caller's place return `[result, rewritten…]`
            let ret = match &out {
                Value::List(all) if decl.muts.contains(&true) => all.as_slice().iter().next(),
                v => Some(v),
            };
            if let Some(Value::Int(x)) = ret
                && !r.contains(*x)
            {
                return Err(VmErrorKind::CommandFailed {
                    code: "core.return_out_of_range".to_string(),
                    args: vec![
                        ("command", DiagArg::Str(decl.name.clone())),
                        ("value", DiagArg::Int(*x)),
                        ("range", DiagArg::Str(r.to_string())),
                    ],
                });
            }
        }
        if self.interrupt.is_interrupted() {
            return Err(VmErrorKind::Interrupted);
        }
        // Add the new cues to the table in the order written (the cues were lent to `env`, so borrow them again here)
        let cues_after = self.cues[index].len();
        self.cue_order
            .extend((cues_before..cues_after).map(|i| (index as u32, i)));
        let mut budget = self.cfg.max_value_bytes;
        let out = normalize_result(out, &mut budget)?;
        // The bytes of the strings are within the limit, but not yet the size of the lists and other values
        if !matches!(out, Value::Str(_)) && out.approx_bytes() > self.cfg.max_value_bytes {
            return Err(VmErrorKind::ValueTooLarge);
        }
        if !warned.is_empty() {
            self.warnings.extend(self.fibers.cur, caller, warned);
        }
        match out {
            Value::Unit => Ok(None),
            v => Ok(Some(v)),
        }
    }
}

/// Checks the arguments of the parameters with ranges ([`Registry::param_range`]) before a command gets them.
pub(in crate::vm) fn check_arg_ranges(
    command: &str,
    params: &[Option<String>],
    ranges: &[Option<crate::IntRange>],
    args: &[Value],
) -> Result<(), VmErrorKind> {
    for (i, (r, v)) in ranges.iter().zip(args).enumerate() {
        if let (Some(r), Value::Int(x)) = (r, v)
            && !r.contains(*x)
        {
            let param = params
                .get(i)
                .cloned()
                .flatten()
                .unwrap_or_else(|| (i + 1).to_string());
            return Err(VmErrorKind::CommandFailed {
                code: "core.arg_out_of_range".to_string(),
                args: vec![
                    ("command", DiagArg::Str(command.to_string())),
                    ("param", DiagArg::Str(param)),
                    ("value", DiagArg::Int(*x)),
                    ("range", DiagArg::Str(r.to_string())),
                ],
            });
        }
    }
    Ok(())
}

/// The cost of the values a sized command takes or returns: the bytes of the strings ÷ 16 plus the elements of the lists
/// and maps ÷ 16 (strings and elements inside any nesting included).
fn sized_cost<'v>(values: impl Iterator<Item = &'v Value>) -> u64 {
    fn walk(v: &Value, bytes: &mut u64, elems: &mut u64) {
        match v {
            Value::Str(s) => *bytes += s.len() as u64,
            Value::List(items) => {
                *elems += items.len() as u64;
                for x in items.as_slice() {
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
            Value::Option(OptionValue(Some(x))) => walk(x, bytes, elems),
            Value::Result(r) => match r.get() {
                Ok(x) | Err(x) => walk(x, bytes, elems),
            },
            Value::Struct(st) | Value::Tuple(st) => {
                st.values().iter().for_each(|x| walk(x, bytes, elems))
            }
            Value::Enum(e) => e.args().iter().for_each(|x| walk(x, bytes, elems)),
            _ => {}
        }
    }
    let (mut bytes, mut elems) = (0, 0);
    for v in values {
        walk(v, &mut bytes, &mut elems);
    }
    bytes / 16 + elems / 16
}
