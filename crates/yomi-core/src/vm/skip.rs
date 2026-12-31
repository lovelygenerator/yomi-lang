//! Labels whose body does not run (`#[explore(skip)]`, `spec/host/08-test.md`): a program where such a label stops at its
//! entry, and answering that stop point with the value the label returns.

use super::*;

/// The command of the stop point that stands for the body, in the code ([`RegOp::Stop`]).
pub(crate) const SKIP_CMD: u32 = u32::MAX;
/// The command of the stop point that stands for the body, in its notification. No registry has it.
pub(crate) const SKIPPED: CommandId = CommandId(u32::MAX);

impl Vm<'_> {
    /// Stops at the stop point that stands for the body.
    #[cold]
    #[inline(never)]
    pub(in crate::vm) fn stop_skipped(&mut self) -> Yield {
        let program = self.program.clone();
        let y = self.stop_yield(SKIP_CMD, &program.labels[self.label].stops[0], Vec::new());
        self.mark_stop_order();
        self.current = Some(y.clone());
        self.state = State::Stopped { ordinal: 0 };
        y
    }
}

#[cfg(feature = "dev")]
impl LabelCode {
    /// Whether the body was replaced ([`Program::skipping`]).
    pub(crate) fn is_skipped(&self) -> bool {
        matches!(
            self.reg.ops.first(),
            Some(RegOp::Stop { cmd: SKIP_CMD, .. })
        )
    }

    /// The label with a stop point in place of its body: it returns the answer.
    fn skipped(&self) -> LabelCode {
        let dst = self.locals.len() as crate::program::Reg;
        let line = self.lines.first().copied().unwrap_or(0);
        let stop = RegOp::Stop {
            dst,
            start: 0,
            n: 0,
            cmd: SKIP_CMD,
            stop: 0,
        };
        let back = RegOp::Return {
            src: self.ret.is_some().then_some(dst),
        };
        LabelCode {
            reg: Box::new(crate::program::RegCode {
                ops: vec![stop, back],
                regs: u32::from(dst) + 1,
                vars: u32::from(dst),
                ..Default::default()
            }),
            lines: vec![line; 2],
            stops: vec![StopInfo {
                kind: StopKind::Command,
                text: Vec::new(),
                text_arg: None,
                args_pc: 0,
                pc: 0,
                id: None,
                hash: 0,
                nth: 0,
                line,
                col: 0,
                choice: None,
                map: None,
                binds: true,
                type_arg: None,
                // Nothing to compute again when the persistent data is replaced
                fn_args: true,
                fn_live: false,
                fn_seq: 0,
                locals: Default::default(),
            }],
            calls: Vec::new(),
            local_history: false,
            ..self.clone()
        }
    }
}

#[cfg(feature = "dev")]
impl Program {
    /// The program with a stop point in place of the body of every `#[explore(skip)]` label that `skips` accepts. `None`
    /// when there is none.
    pub(crate) fn skipping(&self, skips: impl Fn(usize) -> bool) -> Option<Program> {
        let labels: Vec<usize> = (0..self.labels.len())
            .filter(|&l| self.labels[l].explore_skip && skips(l))
            .collect();
        if labels.is_empty() {
            return None;
        }
        let mut program = self.clone();
        for l in labels {
            program.labels[l] = Arc::new(self.labels[l].skipped());
        }
        Some(program)
    }
}

#[cfg(feature = "dev")]
impl Vm<'_> {
    /// Whether the current stop point stands for the body of a label.
    pub(crate) fn at_skipped(&self) -> bool {
        matches!(&self.current, Some(Yield::Stop { command, .. }) if *command == SKIPPED)
    }

    /// The flow that waits at such a stop point (the first one).
    pub(crate) fn skipped_fiber(&self) -> Option<crate::FiberId> {
        (self.waiting().iter()).find_map(|y| match y {
            Yield::Stop { command, fiber, .. } if *command == SKIPPED => Some(*fiber),
            _ => None,
        })
    }

    /// The labels on the call stacks of the flows.
    pub(crate) fn entered_labels(&self) -> Vec<usize> {
        (self.fibers.parked.iter())
            .flat_map(|f| f.frames.iter().map(|f| f.label).chain([f.label]))
            .chain(self.frames.iter().map(|f| f.label))
            .chain([self.label])
            .collect()
    }

    /// Returns `value` from the label whose body the current stop point stands for.
    pub(crate) fn return_skipped(&mut self, value: Value) -> Result<(), VmError> {
        if !matches!(self.state, State::Stopped { .. }) || !self.at_skipped() {
            return Err(self.misuse(VmErrorKind::NotStopped));
        }
        let expected = self.program.labels[self.label].ret.clone();
        let expected = expected.unwrap_or(Ty::Unit);
        if !value.matches(&expected) {
            return Err(self.misuse(VmErrorKind::BadInput {
                found: Box::new(value.ty()),
                expected: Box::new(expected),
            }));
        }
        self.deliver(value);
        self.clear_cues();
        self.state = State::Ready;
        self.current = None;
        self.cur_src = None;
        self.generation += 1;
        Ok(())
    }
}
