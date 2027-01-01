//! VM: starting labels and calling `fn`s from the host (`spec/host/01-execution/`, 1.4b).

use crate::prelude::*;

use crate::vm::*;

impl<'a> Vm<'a> {
    /// The program this VM runs (after `reload`, the new one). For resolving names in advance ([`Program::label_entry`],
    /// [`Program::fn_entry`]) and reading values (`Program::value_from_json`, feature `json`).
    pub fn program(&self) -> &Program {
        &self.program
    }

    /// The registry.
    pub(crate) fn registry(&self) -> &crate::host::registry::RegRef<'a> {
        &self.registry
    }

    /// Whether the VM is idle: nothing is running and it is not stopped (before the first `run`, after `Yield::End` or
    /// `Yield::Returned`, or after loading a save taken while idle). The host can then start a label with
    /// [`Vm::start_label`].
    pub fn is_idle(&self) -> bool {
        match self.state {
            State::Ended => true,
            State::Ready => self.fresh,
            _ => false,
        }
    }

    /// Starts the label `name` (`module::label`) with arguments. Only while idle ([`Vm::is_idle`]); the next `run` runs it.
    /// Its stop points give `Yield::Stop` as usual; its end (or a `return` without a caller) gives `Yield::Returned`, and
    /// `end` gives `Yield::End`. Trailing parameters with defaults can be left out.
    ///
    /// Fails, leaving the VM unchanged, with `NotIdle`, `EntryNotFound`, `EntryNotCallable` (a label that takes a block),
    /// `ArgCount` or `ArgMismatch`.
    pub fn start_label(&mut self, name: &str, args: Vec<Value>) -> Result<(), VmError> {
        if !self.is_idle() {
            return Err(self.misuse(VmErrorKind::NotIdle));
        }
        let Some(idx) = find_label(&self.program, name) else {
            return Err(self.misuse(VmErrorKind::EntryNotFound(name.to_string())));
        };
        self.start_label_at(idx, name, args)
    }

    /// [`Vm::start_label`] with a name resolved in advance ([`Program::label_entry`]). `EntryNotFound` if this VM's
    /// program does not hold the label the entry points to (after `reload`, or from another compilation).
    pub fn start_label_entry(
        &mut self,
        label: &LabelEntry,
        args: Vec<Value>,
    ) -> Result<(), VmError> {
        if !self.is_idle() {
            return Err(self.misuse(VmErrorKind::NotIdle));
        }
        match self.program.labels.get(label.index) {
            Some(code) if Arc::ptr_eq(code, &label.code) => {
                self.start_label_at(label.index, &label.name, args)
            }
            _ => Err(self.misuse(VmErrorKind::EntryNotFound(label.name.to_string()))),
        }
    }

    /// Leaves the current stop point and the call stack and starts the label `name` (`module::label`) with arguments, as
    /// [`Vm::start_label`] does. While idle or stopped; the stop point is not answered, and variables, package states, the
    /// random generator, the history, passed stop points, `visited` and `once` are kept. The next `run` runs the label;
    /// its end gives `Yield::Returned`. To come back to the stop point, take a [`Vm::snapshot`] before.
    ///
    /// The flows left (the main flow and the fibers, which are all cancelled) run their `defer`s at the start of that
    /// `run`, before the label: the last started first and the main flow last, as `cancel` does. A runtime error in one of
    /// those `defer`s leaves the rest of its body and goes on to the next, also in the main flow; it is in
    /// [`Vm::failed_fibers`]. Until that `run`, the VM is neither idle nor stopped (no save, no snapshot).
    ///
    /// Fails, leaving the VM unchanged (still at the same stop point), with `NotIdle` (after `resume`, `start_label` or
    /// `jump_label` before `run`, or paused by the debugger), `Poisoned`, `EntryNotFound`, `EntryNotCallable` (a label that
    /// takes a block), `ArgCount` or `ArgMismatch`.
    pub fn jump_label(&mut self, name: &str, args: Vec<Value>) -> Result<(), VmError> {
        self.check_jumpable()?;
        let Some(idx) = find_label(&self.program, name) else {
            return Err(self.misuse(VmErrorKind::EntryNotFound(name.to_string())));
        };
        self.start_label_at(idx, name, args)
    }

    /// [`Vm::jump_label`] with a name resolved in advance ([`Program::label_entry`]). `EntryNotFound` if this VM's
    /// program does not hold the label the entry points to (after `reload`, or from another compilation).
    pub fn jump_label_entry(
        &mut self,
        label: &LabelEntry,
        args: Vec<Value>,
    ) -> Result<(), VmError> {
        self.check_jumpable()?;
        match self.program.labels.get(label.index) {
            Some(code) if Arc::ptr_eq(code, &label.code) => {
                self.start_label_at(label.index, &label.name, args)
            }
            _ => Err(self.misuse(VmErrorKind::EntryNotFound(label.name.to_string()))),
        }
    }

    fn check_jumpable(&self) -> Result<(), VmError> {
        match self.state {
            State::Poisoned => Err(self.misuse(VmErrorKind::Poisoned)),
            State::Stopped { .. } => Ok(()),
            _ if self.is_idle() => Ok(()),
            _ => Err(self.misuse(VmErrorKind::NotIdle)),
        }
    }

    fn start_label_at(&mut self, idx: usize, name: &str, args: Vec<Value>) -> Result<(), VmError> {
        self.begin_label(idx, name, args, true)
    }

    /// Starts the label `idx` with arguments. `host_entry` tells whether its end gives `Yield::Returned` (a label the host
    /// started) or not (the label `run` starts in a new VM).
    pub(in crate::vm) fn begin_label(
        &mut self,
        idx: usize,
        name: &str,
        args: Vec<Value>,
        host_entry: bool,
    ) -> Result<(), VmError> {
        let program = self.program.clone();
        let sig = program.label_entries.get(idx).unwrap_or(&NO_SIG);
        let args = self.entry_args(name, sig, args)?;
        self.replay_entry(idx, &args, host_entry);
        self.fibers.cancelled.clear();
        self.fibers.failed.clear();
        self.warnings.clear();
        self.fibers.events.clear();
        if matches!(self.state, State::Stopped { .. }) && self.leave_flows() {
            self.fibers.entering = Some((idx, args));
            self.fresh = false;
            return Ok(());
        }
        self.place_label(idx, args, host_entry);
        Ok(())
    }

    /// Starts the label the host moved to, after the flows left ran their `defer`s.
    pub(in crate::vm) fn enter_pending(&mut self) {
        let Some((idx, args)) = self.fibers.entering.take() else {
            return;
        };
        self.forget_flows();
        self.frames.clear();
        self.locals.clear();
        // The checkpoint of a replay is the state now, as if idle
        self.state = State::Ended;
        self.replay_entry(idx, &args, true);
        self.replay.ran = true;
        self.place_label(idx, args, true);
    }

    fn place_label(&mut self, idx: usize, args: Vec<Value>, host_entry: bool) {
        let program = self.program.clone();
        let code = &program.labels[idx];
        let mut locals = default_locals(&program, code);
        for (slot, v) in locals.iter_mut().zip(args) {
            *slot = v;
        }
        self.drop_fibers();
        self.leave_all_history();
        self.label = idx;
        self.loop_miss = [usize::MAX; 4];
        self.fibers.cur_from = self.fibers.last;
        self.pc = 0;
        self.locals = locals;
        self.in_block = false;
        self.frames.clear();
        self.stack.clear();
        self.current = None;
        self.cur_src = None;
        self.choice = ChoiceBuild::default();
        self.yielded.clear();
        self.visited.insert(idx as u32);
        #[cfg(feature = "dev")]
        {
            self.dbg_entered = Some(idx);
        }
        self.state = State::Ready;
        self.host_entry = host_entry;
        self.fresh = false;
        self.total_valid = false;
    }

    /// Calls the `fn` `name` (`module::name`) with arguments and returns its value (`Value::Unit` for a `fn` without a
    /// return value). While idle or stopped. The VM's state does not change: `fn`s cannot write module variables, and the
    /// random generator is put back as it was. The limits on cost, call depth and value size are counted for this call
    /// alone; when one is exceeded, or on another runtime error in the `fn`, the error is returned and the VM stays as it
    /// was.
    ///
    /// Fails with `NotIdle` (running, paused by the debugger), `Poisoned`, `EntryNotFound`, `EntryNotCallable` (a `fn`
    /// with type parameters), `ArgCount` or `ArgMismatch`.
    pub fn call_fn(&mut self, name: &str, args: Vec<Value>) -> Result<Value, VmError> {
        let Some(f) = find_fn(&self.program, name) else {
            return Err(self.misuse(VmErrorKind::EntryNotFound(name.to_string())));
        };
        self.call_fn_at(f, name, args)
    }

    /// [`Vm::call_fn`] with a name resolved in advance ([`Program::fn_entry`]). `EntryNotFound` if this VM's program
    /// does not hold the `fn` the entry points to (after `reload`, or from another compilation).
    pub fn call_fn_entry(&mut self, f: &FnEntry, args: Vec<Value>) -> Result<Value, VmError> {
        match self.program.fns.get(f.index) {
            Some(code) if Arc::ptr_eq(code, &f.code) => self.call_fn_at(f.index, &f.name, args),
            _ => Err(self.misuse(VmErrorKind::EntryNotFound(f.name.to_string()))),
        }
    }

    /// [`Vm::call_fn`] by the index of the `fn` in the program (computing `const fn` calls while compiling).
    pub(crate) fn call_fn_index(&mut self, f: usize, args: Vec<Value>) -> Result<Value, VmError> {
        let name = self.program.fns[f].name.clone();
        self.call_fn_at(f, &name, args)
    }

    fn call_fn_at(&mut self, f: usize, name: &str, args: Vec<Value>) -> Result<Value, VmError> {
        match self.state {
            State::Poisoned => return Err(self.misuse(VmErrorKind::Poisoned)),
            State::Stopped { .. } => {}
            _ if self.is_idle() => {}
            _ => return Err(self.misuse(VmErrorKind::NotIdle)),
        }
        let program = self.program.clone();
        let args = self.entry_args(name, &program.fn_entries[f], args)?;
        if !self.total_valid {
            self.total = self.recount_total();
            self.total_valid = true;
        }
        let (state, pc, rng, total) = (self.state.clone(), self.pc, self.rng.clone(), self.total);
        let base = self.fn_frames.len();
        let start = self.locals.len();
        let n = args.len();
        self.locals.extend(args);
        let r = match self.enter_fn(
            &program,
            f as u32,
            start as crate::program::Reg,
            n as u16,
            &[],
        ) {
            Ok(()) => {
                self.sync_marks.push(self.fn_frames.len());
                let r = self.exec(None);
                self.sync_marks.pop();
                match r {
                    Ok(Inner::SyncDone) => Ok(self.sync_value.take().unwrap_or(Value::Unit)),
                    Ok(_) => Err(self.err(VmErrorKind::CorruptProgram)),
                    Err(e) => Err(e),
                }
            }
            Err(k) => Err(self.err(k)),
        };
        // On an error the `fn` frames are still there: go back to the caller's locals
        while self.fn_frames.len() > base {
            let fr = self.fn_frames.pop().expect("数えた");
            self.locals = fr.locals;
            self.cur_fn = fr.caller;
        }
        self.cur_fn = None;
        self.sync_value = None;
        if r.is_err() {
            self.sync_cost = self.fibers.spent;
        }
        self.fibers.spent = 0;
        self.fibers.owed = 0;
        self.locals.truncate(start);
        self.pc = pc;
        self.state = state;
        self.rng = rng;
        self.total = total;
        // The `fn` may have made channels or sent to one
        self.total_valid = self.fibers.channels.is_empty();
        // A broken program may have changed what is not put back: the VM cannot go on
        if matches!(&r, Err(e) if e.kind == VmErrorKind::CorruptProgram) {
            self.state = State::Poisoned;
        }
        r
    }

    /// Checks the arguments of `start_label` / `call_fn` against the parameters, filling in trailing defaults.
    pub(in crate::vm) fn entry_args(
        &self,
        name: &str,
        sig: &crate::program::EntrySig,
        mut args: Vec<Value>,
    ) -> Result<Vec<Value>, VmError> {
        if let Some(reason) = sig.blocked {
            return Err(self.misuse(VmErrorKind::EntryNotCallable {
                name: name.to_string(),
                reason: reason.reason(),
            }));
        }
        let count = |given: usize| {
            VmErrorKind::ArgCount(Box::new(ArgCount::new(
                name,
                sig.params.len() as i64,
                given as i64,
            )))
        };
        if args.len() > sig.params.len() {
            return Err(self.misuse(count(args.len())));
        }
        for d in &sig.defaults[args.len()..] {
            match d {
                Some(v) => args.push(v.clone()),
                None => return Err(self.misuse(count(args.len()))),
            }
        }
        let types = &self.program.types;
        for (i, (v, ty)) in args.iter_mut().zip(&sig.params).enumerate() {
            if let Value::Float(x) = v {
                match finite_float(*x) {
                    Some(x) => *v = Value::Float(x),
                    None => return Err(self.misuse(VmErrorKind::NonFiniteFloat)),
                }
            }
            if self.program.made_as(v, ty) {
                continue;
            }
            if !v.depth_within(crate::value::MAX_VALUE_DEPTH) {
                return Err(self.misuse(VmErrorKind::too_deep()));
            }
            if !v.matches_in(ty, types) {
                return Err(
                    self.misuse(VmErrorKind::ArgMismatch(Box::new(ArgMismatch::new(
                        name,
                        i as i64 + 1,
                        ty.name(),
                        v.ty().name(),
                    )))),
                );
            }
        }
        Ok(args)
    }
}

/// A label resolved by name in advance ([`Program::label_entry`]), for [`Vm::start_label_entry`].
#[derive(Debug, Clone)]
pub struct LabelEntry {
    index: usize,
    code: Arc<crate::program::LabelCode>,
    name: Shared<str>,
    params: Shared<[Ty]>,
    required: usize,
}

/// A `fn` resolved by name in advance ([`Program::fn_entry`]), for [`Vm::call_fn_entry`].
#[derive(Debug, Clone)]
pub struct FnEntry {
    index: usize,
    code: Arc<crate::program::FnCode>,
    name: Shared<str>,
    params: Shared<[Ty]>,
    required: usize,
}

macro_rules! entry_params {
    ($t:ty) => {
        impl $t {
            /// The types of the parameters, in order.
            pub fn params(&self) -> &[Ty] {
                &self.params
            }

            /// The number of parameters that cannot be left out (those before the trailing ones with defaults).
            pub fn required(&self) -> usize {
                self.required
            }
        }
    };
}
entry_params!(LabelEntry);
entry_params!(FnEntry);

impl FnEntry {
    /// The index of the `fn` in `program`: the one it points to, or the one of its name if `program` does not hold that
    /// code.
    pub(crate) fn index_in(&self, program: &Program) -> Option<u32> {
        let same = (program.fns.get(self.index)).is_some_and(|c| Arc::ptr_eq(c, &self.code));
        let index = if same {
            Some(self.index)
        } else {
            find_fn(program, &self.name)
        };
        index.and_then(|i| u32::try_from(i).ok())
    }
}

/// The signature of a label the host cannot name (a hidden label): no parameters.
static NO_SIG: crate::program::EntrySig = crate::program::EntrySig {
    params: Vec::new(),
    defaults: Vec::new(),
    blocked: None,
};

fn sig_parts(sig: Option<&crate::program::EntrySig>) -> (Shared<[Ty]>, usize) {
    match sig {
        Some(s) => (
            s.params.clone().into(),
            s.defaults
                .iter()
                .rposition(Option::is_none)
                .map_or(0, |i| i + 1),
        ),
        None => (Shared::from(Vec::new()), 0),
    }
}

impl Program {
    /// Resolves a label by name (`module::label`; with one module, just the label name also works) for
    /// [`Vm::start_label_entry`]. `None` if there is no such label.
    pub fn label_entry(&self, name: &str) -> Option<LabelEntry> {
        let index = find_label(self, name)?;
        let (params, required) = sig_parts(self.label_entries.get(index));
        Some(LabelEntry {
            index,
            code: self.labels[index].clone(),
            name: name.into(),
            params,
            required,
        })
    }

    /// The `#[test]` `fn`s and labels, in the order to run them: by module name, then in declaration order. The tests of
    /// package sources are left out. Each runs without arguments in a new VM without a start label, with its own seed:
    /// a `fn` with [`Vm::call_fn`], a label with [`Vm::start_label`]. A runtime error is a failure. What answers the stop
    /// points of a label is up to the host (`yomi_sketch::play::run_test` runs both kinds).
    pub fn tests(&self) -> &[crate::TestInfo] {
        &self.tests
    }

    /// Resolves a `fn` by name (`module::name`; with one module, just the name also works) for [`Vm::call_fn_entry`].
    /// `None` if there is no such `fn`.
    pub fn fn_entry(&self, name: &str) -> Option<FnEntry> {
        let index = find_fn(self, name)?;
        let (params, required) = sig_parts(self.fn_entries.get(index));
        Some(FnEntry {
            index,
            code: self.fns[index].clone(),
            name: name.into(),
            params,
            required,
        })
    }
}

/// Finds a declared `fn` by `module::name` (if there is one module, just the name also works). Trait methods and hidden
/// `fn`s are not found.
fn find_fn(program: &Program, name: &str) -> Option<usize> {
    let name = &*crate::base::ident::nfc(name);
    let (module, f) = match crate::base::ident::split_last(name) {
        Some((m, f)) => (Some(program.modules.iter().position(|x| x == m)?), f),
        None if program.script_module_count() == 1 => (Some(0), name),
        None => return None,
    };
    program.fn_entries.iter().enumerate().position(|(i, _)| {
        let code = &program.fns[i];
        !code.name.contains('.')
            && code.name == f
            && module.is_none_or(|m| code.module as usize == m)
    })
}
