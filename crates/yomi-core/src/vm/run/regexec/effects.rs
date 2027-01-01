//! Instructions that reach the host or the run's records: commands and queries, random numbers, what has been seen or
//! read, `once`, and the parts of a choice or a text being built.
//!
//! They are kept out of the execution loop (`#[inline(never)]`) for the same reason as those in `collect`.

use super::*;
use crate::vm::save::persistent::ReadMeta;
use crate::vm::save::prints::stop_print;

impl Vm<'_> {
    #[inline(never)]
    pub(super) fn op_call_native(
        &mut self,
        m: &mut Meter,
        dst: Reg,
        start: Reg,
        n: u16,
        native: u32,
    ) -> OpResult {
        // A few arguments are passed without a list made for them
        let mut few = [Value::Unit, Value::Unit, Value::Unit, Value::Unit];
        let n = usize::from(n);
        let many = if n <= few.len() {
            let at = start as usize;
            let regs = self.locals.get_mut(at..at + n).ok_or(Corrupt)?;
            for (v, r) in few.iter_mut().zip(regs) {
                *v = take_value(r);
            }
            None
        } else {
            Some(self.take_regs(start, n as u16)?)
        };
        let decl = &self.registry.natives()[self.native_ids[native as usize]];
        if self.replaying && decl.skip_on_replay {
            return Ok(());
        }
        let meter = crate::host::package::CostMeter::new(m.left());
        let muts = &decl.muts;
        let out = if muts.is_empty() {
            let args = match &many {
                Some(all) => all.as_slice(),
                None => &few[..n],
            };
            self.call_native(native as usize, args, &meter)
        } else {
            let muts = muts.clone();
            let args = many.unwrap_or_else(|| few.into_iter().take(n).collect());
            self.call_native_with_refs(native as usize, args, &muts, &meter)
        };
        m.charge(meter.used.get())?;
        if let Some(v) = out? {
            put(&mut self.locals[dst as usize], v);
        }
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_random(&mut self, dst: Reg, a: Reg, b: Reg) -> OpResult {
        let (min, max) = (int(&self.locals, a)?, int(&self.locals, b)?);
        if min > max {
            return Err(VmErrorKind::InvalidRandomRange { min, max }.into());
        }
        let v = self.rng.main.range_inclusive(min, max);
        put_int(&mut self.locals[dst as usize], v);
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_random_float(&mut self, dst: Reg) {
        let v = self.rng.main.unit_f64();
        put_float(&mut self.locals[dst as usize], v);
    }

    #[inline(never)]
    pub(super) fn op_seen(&mut self, dst: Reg, a: Reg, visited: bool) -> OpResult {
        if let (true, Value::Label(l)) = (visited, &self.locals[a as usize]) {
            let r = self.visited.contains(&l.0);
            put_bool(&mut self.locals[dst as usize], r);
            return Ok(());
        }
        // Share the string (not copy it): looking it up borrows the VM
        let Value::Str(text) = self.locals[a as usize].clone() else {
            return Err(Corrupt.into());
        };
        let r = if visited {
            self.has_visited(&text)
        } else {
            self.has_seen(&text)
        };
        put_bool(&mut self.locals[dst as usize], r);
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_once_available(&mut self, at: Here<'_>, dst: Reg, key: Idx<String>) {
        let done = self
            .once_done
            .contains(self.label as u32, &at.code.names[key]);
        put_bool(&mut self.locals[dst as usize], !done);
    }

    #[inline(never)]
    pub(super) fn op_mark_seen(&mut self, at: Here<'_>, key: Idx<String>, stop: u32) -> OpResult {
        self.mark_seen(&at.code.names[key], stop)
    }

    /// Marks the stop point as passed, as computing its arguments does.
    pub(in crate::vm) fn enter_stop(&mut self, code: &LabelCode, stop: &StopInfo) {
        let range = stop.args_pc as usize..stop.pc as usize;
        for op in &code.reg.ops[range] {
            let marked = match op {
                RegOp::MarkSeen { key, stop } => self.mark_seen(&code.reg.names[*key], *stop),
                RegOp::MarkRead { stop } => self.mark_read(*stop),
                _ => continue,
            };
            debug_assert!(marked.is_ok(), "停止点の番号は検査済み");
            return;
        }
    }

    fn mark_seen(&mut self, id: &str, stop: u32) -> OpResult {
        self.check_stop(&self.program, stop)?;
        let k = seen_key(&self.program, self.label, id);
        let before = !self.seen.insert(k);
        if !before {
            self.persistent_rev += 1;
        }
        self.entry = Some((self.label, stop, before));
        Ok(())
    }

    /// Whether `stop` is a stop point of the current label (the entry of a stop point is read by its number later).
    fn check_stop(&self, program: &Program, stop: u32) -> Result<(), Corrupt> {
        if (stop as usize) < program.labels[self.label].stops.len() {
            Ok(())
        } else {
            Err(Corrupt)
        }
    }

    #[inline(never)]
    pub(super) fn mark_read(&mut self, stop: u32) -> OpResult {
        self.check_stop(&self.program, stop)?;
        let k = read_key(&self.program, self.label, stop as usize);
        let before = self.read.contains_key(&k);
        if !before {
            let print = stop_print(&self.program.labels[self.label].stops[stop as usize]);
            self.read.insert(k, ReadMeta::new(stop as usize, &print));
            self.persistent_rev += 1;
        }
        self.entry = Some((self.label, stop, before));
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_mark_once(&mut self, at: Here<'_>, key: Idx<String>) {
        self.once_done
            .insert(self.label as u32, &at.code.names[key]);
    }

    #[inline(never)]
    pub(super) fn op_choice_item(&mut self, at: Here<'_>, text: Reg, id: Reg, orig: u32) {
        let text = self.operand(at, text);
        let id = self.operand(at, id);
        self.choice.texts.push(text);
        self.choice.ids.push(id);
        self.choice.orig.push(orig);
    }

    #[inline(never)]
    pub(super) fn op_capture(&mut self, src: Reg) {
        if let (Value::Str(text), Some(unit)) = (&self.locals[src as usize], self.cap.last_mut()) {
            unit.push(text.to_string());
        }
    }
}
