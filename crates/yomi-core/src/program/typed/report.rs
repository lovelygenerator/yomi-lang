//! Which `fn`s have no typed form and why, for the people who work on Yomi.

use alloc::string::ToString;
use core::fmt::Write;

use super::*;

impl Program {
    /// A line for each `fn`, in the order of the program: its module and name, the number of its instructions, and
    /// `typed`, or why it has no typed form.
    pub(crate) fn typed_report(&self) -> String {
        let mut out = String::new();
        let (mut typed, mut all) = (0, 0);
        for (f, fc) in self.fns.iter().enumerate() {
            let module = &self.modules[fc.module as usize];
            let why = match &self.typed[f] {
                Some(t) if t.full => "typed (values)".to_string(),
                Some(_) => "typed (numbers)".to_string(),
                None => self.why_not_typed(f),
            };
            let _ = writeln!(out, "{module}::{}\t{}\t{why}", fc.name, fc.reg.ops.len());
            all += 1;
            typed += usize::from(self.typed[f].is_some());
        }
        let _ = writeln!(out, "{typed}/{all}");
        out
    }

    fn why_not_typed(&self, f: usize) -> String {
        let fc = &*self.fns[f];
        // As the last try to make the typed form
        let Some(step) = TypedStep::new(self, fc, Rows::None) else {
            return "too many registers".into();
        };
        if step.states(f).is_none() {
            return match step.stuck.get() {
                Some(pc) => {
                    let line = fc.lines.get(pc).copied().unwrap_or(0);
                    format!("line {line}: {:?}", fc.reg.ops[pc])
                }
                None if !fc.reg.defers.is_empty() => "defer".into(),
                None => "variables or registers".into(),
            };
        }
        let callee = fc.reg.ops.iter().find_map(|op| match op {
            RegOp::CallFn { f, .. } if self.typed[*f as usize].is_none() => Some(*f),
            _ => None,
        });
        match callee {
            Some(f) => format!("calls {}", self.fns[f as usize].name),
            None if fc.name == LAMBDA_NAME => "only called as a value".into(),
            None if !fc.reg.runs_long() => "short, and no code calls it".into(),
            None => "too many rows".into(),
        }
    }
}
