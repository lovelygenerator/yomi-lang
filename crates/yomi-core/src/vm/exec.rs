//! VM: common parts for executing instructions (the execution loop is `regexec`).

use super::*;

/// After executing one instruction, whether to go on or stop.
pub(super) enum Step {
    /// Go on to the next instruction.
    Next,
    /// Stop at a stop point or the end.
    Yield(Inner),
}

impl<'a> Vm<'a> {
    /// Calls the function of an effect or query command. `None` if the return value is `()`.
    pub(super) fn call_native(
        &mut self,
        native: usize,
        args: &[Value],
        cost: &crate::package::CostMeter,
    ) -> Result<Option<Value>, VmErrorKind> {
        let reg: &Registry = &self.registry;
        let decl = &reg.natives()[self.native_ids[native]];
        let index = decl.package;
        let (before, rest) = self.states.split_at_mut(index);
        let Some((own, after)) = rest.split_first_mut() else {
            return Err(VmErrorKind::CommandFailed {
                code: "core.package_slice_missing".to_string(),
                args: Vec::new(),
            });
        };
        let cue_fn = reg.package_entries()[index].cue_len;
        let cues_before = cue_fn(own);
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
        // Add the new cues to the table in the order written (`own` was lent to `env`, so borrow it again here)
        let cues_after = cue_fn(&self.states[index]);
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
