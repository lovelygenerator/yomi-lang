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
        let args = self.take_regs(start, n);
        let meter = crate::host::package::CostMeter::new(m.left());
        let muts = &self.registry.natives()[self.native_ids[native as usize]].muts;
        let out = if muts.is_empty() {
            self.call_native(native as usize, &args, &meter)
        } else {
            let muts = muts.clone();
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
        let (min, max) = (int(&self.locals, a), int(&self.locals, b));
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
    pub(super) fn op_seen(&mut self, dst: Reg, a: Reg, visited: bool) {
        let Value::Str(text) = &self.locals[a as usize] else {
            unreachable!("文字列のはず")
        };
        let text = text.to_string();
        let r = if visited {
            self.has_visited(&text)
        } else {
            self.has_seen(&text)
        };
        put_bool(&mut self.locals[dst as usize], r);
    }

    #[inline(never)]
    pub(super) fn op_once_available(&mut self, at: Here<'_>, dst: Reg, key: Idx<String>) {
        let done = self
            .once_done
            .contains(&(self.label as u32, at.code.names[key].clone()));
        put_bool(&mut self.locals[dst as usize], !done);
    }

    #[inline(never)]
    pub(super) fn op_mark_seen(&mut self, at: Here<'_>, key: Idx<String>, stop: u32) {
        let k = seen_key(at.program, self.label, &at.code.names[key]);
        let before = !self.seen.insert(k);
        self.entry = Some((self.label, stop, before));
    }

    #[inline(never)]
    pub(super) fn op_mark_read(&mut self, at: Here<'_>, stop: u32) {
        let k = read_key(at.program, self.label, stop as usize);
        let before = self.read.contains_key(&k);
        if !before {
            let print = stop_print(&at.program.labels[self.label].stops[stop as usize]);
            self.read.insert(k, ReadMeta::new(stop as usize, &print));
        }
        self.entry = Some((self.label, stop, before));
    }

    #[inline(never)]
    pub(super) fn op_mark_once(&mut self, at: Here<'_>, key: Idx<String>) {
        self.once_done
            .insert((self.label as u32, at.code.names[key].clone()));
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
