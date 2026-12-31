//! Debugging by source line: line events, a ready-made debugger and inspection of the call stack (`spec/host/09-debug.md`).

use crate::prelude::*;

#[cfg(feature = "dev")]
use crate::base::hash::HashMap;
#[cfg(feature = "dev")]
use alloc::collections::BTreeSet;
#[cfg(feature = "dev")]
use alloc::sync::Arc;
#[cfg(feature = "dev")]
use core::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "dev")]
use super::{Inner, Variable, Yield};
use super::{State, Vm, VmError, VmErrorKind};
use crate::program::Program;

use crate::tooling::source_map::UnitKind;

#[cfg(feature = "dev")]
/// What the hook decides at a line event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookAction {
    /// Run the line.
    Continue,
    /// Pause before running the line.
    Pause,
}

#[cfg(feature = "dev")]
/// A line is about to run (`spec/host/09-debug.md`, 9.2).
#[non_exhaustive]
#[derive(Debug, Clone, Copy)]
pub struct LineEvent<'a> {
    /// The module that has the line.
    pub module: &'a str,
    /// The name of the label or `fn` that has the line (the functions the compiler makes have names starting with `<`).
    pub unit: &'a str,
    /// Whether `unit` is a label or a `fn`.
    pub kind: UnitKind,
    /// The line number, counted from 1.
    pub line: u32,
    /// The nesting of calls (9.3).
    pub depth: usize,
}

#[cfg(feature = "dev")]
/// A label was entered in a debug run (`spec/host/09-debug.md`, 9.2).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnterEvent<'a> {
    /// The module of the label.
    pub module: &'a str,
    /// The name of the label.
    pub label: &'a str,
    /// The nesting of calls after entering (9.3).
    pub depth: usize,
}

#[cfg(feature = "dev")]
/// Decides at each line event whether to pause.
pub trait DebugHook {
    /// Called just before the first instruction of a line runs.
    fn on_line(&mut self, event: &LineEvent<'_>) -> HookAction;

    /// Called when a label is entered (started, `jump`, `call`, `spawn`, or started by the host), before the line event of
    /// its first instruction. Pausing here and going on does not call it again for the same entry.
    fn on_enter(&mut self, event: &EnterEvent<'_>) -> HookAction {
        let _ = event;
        HookAction::Continue
    }
}

#[cfg(feature = "dev")]
/// Why [`Vm::run_debug`] returned.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum DebugYield {
    /// A stop point or the end, as with [`Vm::run`].
    Stop(Yield),
    /// The hook asked to pause. Call [`Vm::run_debug`] or [`Vm::run`] to go on.
    Paused,
}

#[cfg(feature = "dev")]
/// One frame of the call stack ([`Vm::call_stack`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameInfo {
    /// The module of the frame's code.
    pub module: String,
    /// The name of the label or `fn`.
    pub name: String,
    /// Whether `name` is a label or a `fn`.
    pub kind: UnitKind,
    /// The line the frame is running (for outer frames, the line of the call).
    pub line: u32,
}

/// The code and line of an instruction.
#[cfg(feature = "dev")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DbgKey {
    unit: Unit,
    line: u32,
}

#[cfg(feature = "repl")]
/// The module of a frame and its local variables (name, type, value).
type FrameEnv = (String, Vec<(String, crate::value::Ty, crate::value::Value)>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Label(usize),
    Fn(usize),
}

impl<'a> Vm<'a> {
    #[cfg(feature = "dev")]
    /// Whether the VM is paused by the debug hook.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn is_paused(&self) -> bool {
        self.state == State::Paused
    }

    #[cfg(any(feature = "dev", feature = "repl"))]
    fn dbg_unit(&self) -> Unit {
        match self.cur_fn {
            Some(f) => Unit::Fn(f),
            None => Unit::Label(self.label),
        }
    }

    #[cfg(any(feature = "dev", feature = "repl"))]
    fn unit_lines(program: &Program, unit: Unit) -> &[u32] {
        match unit {
            Unit::Label(l) => &program.labels[l].lines,
            Unit::Fn(f) => &program.fns[f].lines,
        }
    }

    #[cfg(feature = "dev")]
    /// Like [`Vm::run`], but calls `hook` at each line event, and returns [`DebugYield::Paused`] when it asks to pause.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn run_debug(&mut self, hook: &mut dyn DebugHook) -> Result<DebugYield, VmError> {
        let resuming = match self.state {
            State::Stopped { .. } => return Err(self.misuse(VmErrorKind::AlreadyStopped)),
            State::Ended => return Err(self.misuse(VmErrorKind::Ended)),
            State::Poisoned => return Err(self.misuse(VmErrorKind::Poisoned)),
            State::Paused => true,
            State::Ready => false,
        };
        if self.total_valid {
            debug_assert_eq!(self.total, self.recount_total());
        } else {
            self.total = self.recount_total();
            self.total_valid = true;
        }
        if !resuming {
            self.clear_cues();
            self.replay.ran = true;
            self.first_runnable()?;
        }
        self.fibers.spent = 0;
        self.fibers.owed = 0;
        self.state = State::Ready;
        let program_ref = self.program.clone();
        let program: &Program = &program_ref;
        let limit = self.cfg.max_cost_per_run;
        let mut executed: u64 = 0;
        self.dbg_single = true;
        let result = self.debug_loop(program, hook, limit, &mut executed);
        self.dbg_single = false;
        self.fibers.spent = 0;
        self.fibers.owed = 0;
        result
    }

    #[cfg(feature = "dev")]
    fn debug_loop(
        &mut self,
        program: &Program,
        hook: &mut dyn DebugHook,
        limit: Option<u64>,
        executed: &mut u64,
    ) -> Result<DebugYield, VmError> {
        loop {
            if let Some(label) = self.take_entered() {
                let code = &program.labels[label];
                if !code.name.starts_with('<') {
                    let event = EnterEvent {
                        module: &program.modules[code.module as usize],
                        label: &code.name,
                        depth: self.frames.len() + self.fn_frames.len(),
                    };
                    if hook.on_enter(&event) == HookAction::Pause {
                        self.state = State::Paused;
                        return Ok(DebugYield::Paused);
                    }
                }
            }
            let mut unit = self.dbg_unit();
            let line = Self::unit_lines(program, unit)
                .get(self.pc)
                .copied()
                .unwrap_or(0);
            let mut depth = self.frames.len() + self.fn_frames.len();
            // The body of an expanded `fn` is seen as a call of it
            if let Some(site) = self.reg_code(program).inline_at(self.pc) {
                unit = Unit::Fn(site.f as usize);
                depth += 1;
            }
            if line != 0 {
                let key = DbgKey { unit, line };
                if self.dbg_last != Some(key) {
                    let (module, name, kind) = match unit {
                        Unit::Label(l) => {
                            let c = &program.labels[l];
                            (c.module, c.name.as_str(), UnitKind::Label)
                        }
                        Unit::Fn(f) => {
                            let c = &program.fns[f];
                            (c.module, c.name.as_str(), UnitKind::Fn)
                        }
                    };
                    let event = LineEvent {
                        module: &program.modules[module as usize],
                        unit: name,
                        kind,
                        line,
                        depth,
                    };
                    // Remember the line before pausing, so that going on does not report it again
                    self.dbg_last = Some(key);
                    // The lines of a package's source and of a hidden function of `T::name` are not shown to the
                    // debugger
                    let f = match unit {
                        Unit::Fn(f) => Some(f),
                        Unit::Label(_) => None,
                    };
                    if !program.is_hidden_code(f, module)
                        && hook.on_line(&event) == HookAction::Pause
                    {
                        self.state = State::Paused;
                        return Ok(DebugYield::Paused);
                    }
                }
            }
            *executed += 1;
            if limit.is_some_and(|m| *executed > m) {
                return Err(self.err(VmErrorKind::CostLimitExceeded));
            }
            if self.fail_woken()? {
                if self.state != State::Ready {
                    let y = self.current.clone().expect("止まった流れは停止点を持つ");
                    return Ok(DebugYield::Stop(y));
                }
                continue;
            }
            let inner = match self.exec(None) {
                Ok(inner) => inner,
                Err(e) => {
                    self.fail_flow(e)?;
                    self.dbg_single = true;
                    if self.state != State::Ready {
                        let y = self.current.clone().expect("止まった流れは停止点を持つ");
                        return Ok(DebugYield::Stop(y));
                    }
                    continue;
                }
            };
            let switch = match inner {
                Inner::Yield(y @ Yield::Stop { .. }) if !self.has_fibers() => {
                    return Ok(DebugYield::Stop(y));
                }
                Inner::Yield(Yield::Stop { .. }) => None,
                Inner::Yield(y) => {
                    self.drop_fibers();
                    return Ok(DebugYield::Stop(y));
                }
                Inner::Switch(s) => Some(s),
                Inner::Stepped => continue,
                Inner::SyncDone => return Err(self.err(VmErrorKind::CorruptProgram)),
                Inner::Reached => unreachable!("終点を指定していない"),
                Inner::Loop => unreachable!("exec の中だけ"),
            };
            self.after_flow(switch)?;
            if self.state != State::Ready {
                let y = self.current.clone().expect("止まった流れは停止点を持つ");
                return Ok(DebugYield::Stop(y));
            }
        }
    }

    #[cfg(feature = "dev")]
    /// The label entered and not yet told to the hook: one entered by `jump`, `call` or a start, or the label of a fiber
    /// that runs for the first time.
    fn take_entered(&mut self) -> Option<usize> {
        if let Some(label) = self.dbg_entered.take() {
            return Some(label);
        }
        let cur = self.fibers.cur;
        let i = self.fibers.fresh.iter().position(|&id| id == cur)?;
        self.fibers.fresh.swap_remove(i);
        (self.fn_frames.is_empty() && self.frames.is_empty()).then_some(self.label)
    }

    #[cfg(feature = "dev")]
    /// The call stack, from the innermost frame (index 0, the code running now) to the outermost. Available while paused, at
    /// a stop point, and after a runtime error (frame 0 is then at the line where the error happened).
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn call_stack(&self) -> Result<Vec<FrameInfo>, VmError> {
        Ok(self
            .frame_list()?
            .into_iter()
            .map(|f| {
                let (module, name, kind) = self.unit_names(f.unit);
                FrameInfo {
                    module,
                    name,
                    kind,
                    line: f.line,
                }
            })
            .collect())
    }

    #[cfg(feature = "dev")]
    /// [`Vm::call_stack`] of fiber `fiber` (a fiber other than the one paused or stopped: where it waits, at a stop point
    /// or in `join`, or the start of its label when it has not run yet). `NotStopped` when the VM is not paused or stopped
    /// or the fiber is not live.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn call_stack_of(&mut self, fiber: crate::FiberId) -> Result<Vec<FrameInfo>, VmError> {
        if fiber == self.fibers.cur {
            return self.call_stack();
        }
        let Some(i) = self.fibers.parked.iter().position(|f| f.id == fiber) else {
            return Err(self.misuse(VmErrorKind::NotStopped));
        };
        if !matches!(self.state, State::Stopped { .. } | State::Paused) {
            return Err(self.misuse(VmErrorKind::NotStopped));
        }
        let mut f = self.fibers.parked.remove(i);
        self.swap_fields(&mut f);
        let state = core::mem::replace(&mut self.state, State::Stopped { ordinal: 0 });
        let r = self.call_stack();
        self.state = state;
        self.swap_fields(&mut f);
        self.fibers.parked.insert(i, f);
        r
    }

    #[cfg(feature = "dev")]
    /// The local variables (parameters included) of frame `frame` of [`Vm::call_stack`]. Available while paused, at a stop
    /// point, and after a runtime error. An index out of range gives an empty list.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn frame_variables(&self, frame: usize) -> Result<Vec<Variable>, VmError> {
        let frames = self.frame_list()?;
        let Some(f) = frames.get(frame) else {
            return Ok(Vec::new());
        };
        let (infos, ref_slots): (_, &[u32]) = match f.unit {
            Unit::Label(l) => (&self.program.labels[l].locals, &[]),
            Unit::Fn(i) => (&self.program.fns[i].locals, &self.program.fns[i].refs),
        };
        // A `&mut` parameter shows the value of the place it refers to
        let shown = |slot: usize, v: &crate::value::Value| match ref_slots
            .iter()
            .position(|&s| s as usize == slot)
            .and_then(|k| match f.places.get(k) {
                Some(crate::base::ops::PlaceRef::Local(x)) => {
                    Err(&self.locals[*x as usize]).transpose()
                }
                Some(crate::base::ops::PlaceRef::Ref(j)) => f.refs.get(*j as usize).map(Ok),
                _ => f.refs.get(k).map(Ok),
            }) {
            Some(Err(v)) => v.clone(),
            Some(Ok(t)) => super::run::refs::value_of(
                (&self.fn_frames, &self.locals),
                &self.globals,
                &self.host_vars,
                t,
            )
            .map_or(crate::value::Value::Unit, Clone::clone),
            None => v.clone(),
        };
        Ok(infos
            .iter()
            .zip(f.locals)
            .enumerate()
            .filter(|(_, (l, _))| !l.name.starts_with('$') && !self.program.holds_fn(&l.ty))
            .map(|(slot, (l, v))| Variable {
                module: None,
                name: l.name.clone(),
                value: shown(slot, v),
                local: true,
                persistent: false,
            })
            .collect())
    }

    #[cfg(feature = "dev")]
    /// Writes the local variable `name` (a parameter too) of frame `frame` of [`Vm::call_stack`]. Available while paused or at a
    /// stop point. `NotStopped` otherwise, `UnknownVariable` for a name that is not there (or is not shown by
    /// [`Vm::frame_variables`]), `BadInput` for a value of another type. In every error the VM is unchanged.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn set_frame_variable(
        &mut self,
        frame: usize,
        name: &str,
        value: crate::value::Value,
    ) -> Result<(), VmError> {
        self.check_writable()?;
        let unknown = |vm: &Self| vm.misuse(VmErrorKind::unknown_variable(name));
        let asked = frame;
        if !value.depth_within(crate::value::MAX_VALUE_DEPTH) {
            return Err(self.misuse(VmErrorKind::too_deep()));
        }
        let Some(value) = value.normalized() else {
            return Err(self.misuse(VmErrorKind::NonFiniteFloat));
        };
        enum Target {
            Current,
            FnFrame(usize),
            Entry(usize),
        }
        let top = self.dbg_unit();
        // The frame of an expanded `fn` body is part of the current registers
        let site = self
            .frame_site()
            .map(|s| (s.f as usize, s.base as usize, s.places.clone()));
        let mut frame = frame;
        let mut offset = 0;
        let mut places = Vec::new();
        let (unit, target) = if let Some((f, base, p)) = &site
            && frame == 0
        {
            offset = *base;
            places = p.clone();
            let f = *f;
            (Unit::Fn(f), Target::Current)
        } else if site.is_some() && frame == 1 || site.is_none() && frame == 0 {
            (top, Target::Current)
        } else {
            if site.is_some() {
                frame -= 1;
            }
            let nf = self.fn_frames.len();
            let i = frame - 1;
            if i < nf {
                let fr = &self.fn_frames[nf - 1 - i];
                let unit = match fr.caller {
                    Some(f) => Unit::Fn(f),
                    None => Unit::Label(self.label),
                };
                (unit, Target::FnFrame(nf - 1 - i))
            } else if i - nf < self.frames.len() {
                let k = self.frames.len() - 1 - (i - nf);
                (
                    Unit::Label(self.frames[k].label),
                    Target::Entry(self.block_holder(k)),
                )
            } else {
                return Err(self.misuse(VmErrorKind::UnknownFrame { frame: asked }));
            }
        };
        let infos = match unit {
            Unit::Label(l) => &self.program.labels[l].locals,
            Unit::Fn(f) => &self.program.fns[f].locals,
        };
        let Some((index, info)) = infos.iter().enumerate().find(|(_, l)| {
            l.name == name && !l.name.starts_with('$') && !self.program.holds_fn(&l.ty)
        }) else {
            return Err(unknown(self));
        };
        if !self.program.fits(&value, &info.ty) {
            let expected = info.ty.clone();
            return Err(self.misuse(VmErrorKind::BadInput {
                found: Box::new(value.ty()),
                expected: Box::new(expected),
            }));
        }
        // A `&mut` parameter writes the place it refers to
        let place = match (unit, &target) {
            (Unit::Fn(f), Target::Current | Target::FnFrame(_)) => self.program.fns[f]
                .refs
                .iter()
                .position(|&r| r as usize == index)
                .and_then(|k| match (&target, places.get(k)) {
                    (Target::FnFrame(j), _) => self.fn_frames[*j].refs.get(k).cloned().map(Ok),
                    (_, Some(crate::base::ops::PlaceRef::Local(x))) => Some(Err(*x)),
                    (_, Some(crate::base::ops::PlaceRef::Ref(j))) => {
                        self.refs.get(*j as usize).cloned().map(Ok)
                    }
                    _ => self.refs.get(k).cloned().map(Ok),
                }),
            _ => None,
        };
        if let Some(Err(x)) = place {
            self.locals[x as usize] = value;
            self.total_valid = false;
            return Ok(());
        }
        if let Some(Ok(t)) = place {
            self.refs.push(t);
            let k = (self.refs.len() - 1) as u32;
            let result = self.mutate_with(
                crate::base::ops::PlaceRef::Ref(k),
                (&[], crate::base::ops::Action::Set),
                &[],
                None,
                Some(value),
            );
            self.refs.pop();
            self.total_valid = false;
            return result.map(|_| ()).map_err(|e| self.misuse(e));
        }
        let locals = match target {
            Target::Current => &mut self.locals,
            Target::FnFrame(j) => &mut self.fn_frames[j].locals,
            Target::Entry(k) => self.entry_locals_mut(k),
        };
        locals[offset + index] = value;
        Ok(())
    }

    #[cfg(feature = "dev")]
    /// Writes the module variable `name` of `module` (a `persistent var` too). Available while paused or at a stop point.
    /// The errors are those of [`Vm::set_frame_variable`].
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn set_module_variable(
        &mut self,
        module: &str,
        name: &str,
        value: crate::value::Value,
    ) -> Result<(), VmError> {
        self.check_writable()?;
        if !value.depth_within(crate::value::MAX_VALUE_DEPTH) {
            return Err(self.misuse(VmErrorKind::too_deep()));
        }
        let Some(value) = value.normalized() else {
            return Err(self.misuse(VmErrorKind::NonFiniteFloat));
        };
        let Some(index) = self
            .program
            .globals
            .iter()
            .position(|g| g.name == name && self.program.modules[g.module as usize] == module)
        else {
            return Err(self.misuse(VmErrorKind::unknown_variable(name)));
        };
        let expected = self.program.globals[index].ty.clone();
        if !self.program.fits(&value, &expected) {
            return Err(self.misuse(VmErrorKind::BadInput {
                found: Box::new(value.ty()),
                expected: Box::new(expected),
            }));
        }
        self.persistent_rev += 1;
        self.globals[index] = value;
        Ok(())
    }

    #[cfg(feature = "repl")]
    /// The module of frame `frame` and its local variables with their types (the REPL variables of an expression).
    pub(crate) fn frame_env(&self, frame: usize) -> Result<FrameEnv, VmError> {
        let frames = self.frame_list()?;
        let Some(f) = frames.get(frame) else {
            return Err(self.misuse(VmErrorKind::UnknownFrame { frame }));
        };
        let infos = match f.unit {
            Unit::Label(l) => &self.program.labels[l].locals,
            Unit::Fn(i) => &self.program.fns[i].locals,
        };
        let mut locals: Vec<(String, crate::value::Ty, crate::value::Value)> = Vec::new();
        for (l, v) in infos.iter().zip(f.locals) {
            if l.name.starts_with('$') || self.program.holds_fn(&l.ty) {
                continue;
            }
            let entry = (l.name.clone(), l.ty.clone(), v.clone());
            match locals.iter_mut().find(|(n, _, _)| *n == l.name) {
                Some(slot) => *slot = entry,
                None => locals.push(entry),
            }
        }
        Ok((self.unit_names(f.unit).0, locals))
    }

    #[cfg(any(feature = "dev", feature = "repl"))]
    fn unit_names(&self, unit: Unit) -> (String, String, UnitKind) {
        match unit {
            Unit::Label(l) => {
                let c = &self.program.labels[l];
                (
                    self.program.modules[c.module as usize].clone(),
                    crate::program::written_label(&c.name).to_string(),
                    UnitKind::Label,
                )
            }
            Unit::Fn(f) => {
                let c = &self.program.fns[f];
                (
                    self.program.modules[c.module as usize].clone(),
                    c.name.clone(),
                    UnitKind::Fn,
                )
            }
        }
    }

    #[cfg(feature = "dev")]
    /// Variables can be written while paused or at a stop point; not after a runtime error (the VM cannot go on).
    fn check_writable(&self) -> Result<(), VmError> {
        match self.state {
            State::Paused | State::Stopped { .. } => Ok(()),
            State::Poisoned => Err(self.misuse(VmErrorKind::Poisoned)),
            _ => Err(self.misuse(VmErrorKind::NotStopped)),
        }
    }

    #[cfg(feature = "dev")]
    /// The expanded `fn` body that the innermost frame is in (where [`Vm::frame_list`] looks).
    fn frame_site(&self) -> Option<&crate::program::InlineSite> {
        let at = match self.state {
            #[cfg(feature = "dev")]
            State::Paused => self.pc,
            State::Stopped { .. } | State::Poisoned => {
                self.reg_code(&self.program).last_run(self.pc)
            }
            _ => return None,
        };
        self.reg_code(&self.program).inline_at(at)
    }

    #[cfg(any(feature = "dev", feature = "repl"))]
    fn frame_list(&self) -> Result<Vec<RawFrame<'_>>, VmError> {
        let current_line = match self.state {
            #[cfg(feature = "dev")]
            State::Paused => Some(self.pc),
            // After a runtime error `pc` is past the instruction that failed (as for the error's own line)
            State::Stopped { .. } | State::Poisoned => {
                Some(self.reg_code(&self.program).last_run(self.pc))
            }
            _ => None,
        };
        let Some(at) = current_line else {
            return Err(self.misuse(VmErrorKind::NotStopped));
        };
        let line_of = |unit: Unit, i: usize| {
            Self::unit_lines(&self.program, unit)
                .get(i)
                .copied()
                .unwrap_or(0)
        };
        let unit = self.dbg_unit();
        let mut out = Vec::new();
        let mut line = line_of(unit, at);
        if let Some(site) = self.reg_code(&self.program).inline_at(at) {
            let base = site.base as usize;
            let n = self.program.fns[site.f as usize].locals.len();
            out.push(RawFrame {
                unit: Unit::Fn(site.f as usize),
                line,
                locals: &self.locals[base..base + n],
                refs: &self.refs,
                places: &site.places,
            });
            line = line_of(unit, site.call as usize);
        }
        out.push(RawFrame {
            unit,
            line,
            locals: &self.locals,
            refs: &self.refs,
            places: &[],
        });
        for fr in self.fn_frames.iter().rev() {
            let unit = match fr.caller {
                Some(f) => Unit::Fn(f),
                None => Unit::Label(self.label),
            };
            out.push(RawFrame {
                unit,
                line: line_of(unit, fr.ret_pc.saturating_sub(1)),
                locals: &fr.locals,
                refs: &fr.refs,
                places: &[],
            });
        }
        for (k, f) in self.frames.iter().enumerate().rev() {
            let unit = Unit::Label(f.label);
            out.push(RawFrame {
                unit,
                line: line_of(unit, f.ret_pc.saturating_sub(1)),
                locals: self.entry_locals(self.block_holder(k)),
                refs: &[],
                places: &[],
            });
        }
        Ok(out)
    }

    #[cfg(any(feature = "dev", feature = "repl"))]
    /// The entry of the call stack (`frames.len()` for the label running now) that holds the locals the frame `k` uses: a
    /// block and the label that wrote it share them, and the topmost of them holds them.
    fn block_holder(&self, k: usize) -> usize {
        let n = self.frames.len();
        let in_block = |i: usize| {
            if i == n {
                self.in_block
            } else {
                self.frames[i].in_block
            }
        };
        let owner = super::save::block_owner(in_block, k);
        (0..=n)
            .rev()
            .find(|&i| super::save::block_owner(in_block, i) == owner)
            .unwrap_or(k)
    }

    #[cfg(any(feature = "dev", feature = "repl"))]
    /// The locals of an entry of the call stack (for the label running now, those of the label even while a `fn` runs).
    fn entry_locals(&self, k: usize) -> &[crate::value::Value] {
        if k < self.frames.len() {
            &self.frames[k].locals
        } else if self.cur_fn.is_none() {
            &self.locals
        } else {
            self.fn_frames
                .iter()
                .find(|f| f.caller.is_none())
                .map_or(&self.locals, |f| &f.locals)
        }
    }

    #[cfg(feature = "dev")]
    fn entry_locals_mut(&mut self, k: usize) -> &mut Vec<crate::value::Value> {
        if k < self.frames.len() {
            &mut self.frames[k].locals
        } else if self.cur_fn.is_none() {
            &mut self.locals
        } else {
            match self.fn_frames.iter_mut().find(|f| f.caller.is_none()) {
                Some(f) => &mut f.locals,
                None => &mut self.locals,
            }
        }
    }
}

#[cfg(any(feature = "dev", feature = "repl"))]
#[cfg_attr(not(feature = "dev"), allow(dead_code))]
struct RawFrame<'v> {
    unit: Unit,
    line: u32,
    locals: &'v [crate::value::Value],
    /// The places the frame's `&mut` parameters refer to.
    refs: &'v [super::run::refs::RefTarget],
    /// For an expanded body: where each `&mut` parameter's place is in the caller (a variable, or one of `refs`).
    places: &'v [crate::base::ops::PlaceRef],
}

#[cfg(feature = "dev")]
/// How the [`Debugger`] goes on after a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepMode {
    /// Run until a breakpoint or a pause request.
    Continue,
    /// Pause at the next line.
    In,
    /// Pause at the next line that is not deeper than where it paused.
    Over,
    /// Pause at the next line that is shallower than where it paused.
    Out,
}

#[cfg(feature = "dev")]
/// Asks a [`Debugger`] to pause at the next line, from any thread.
#[derive(Debug, Clone)]
pub struct PauseHandle(Arc<AtomicBool>);

#[cfg(feature = "dev")]
impl PauseHandle {
    /// Asks for a pause. The request is cleared when the debugger pauses.
    pub fn request(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

#[cfg(feature = "dev")]
type TraceFn = Box<dyn FnMut(&LineEvent<'_>) + Send>;

#[cfg(feature = "dev")]
/// A ready-made hook: breakpoints, stepping, pause requests and a trace function (`spec/host/09-debug.md`, 9.6).
pub struct Debugger {
    breakpoints: HashMap<String, BTreeSet<u32>>,
    mode: StepMode,
    /// The depth where it paused last; `usize::MAX` before the first pause (so that `Over` and `Out` act as `In`).
    base_depth: usize,
    pause: Arc<AtomicBool>,
    trace: Option<TraceFn>,
}

#[cfg(feature = "dev")]
impl Default for Debugger {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(feature = "dev")]
impl core::fmt::Debug for Debugger {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Debugger")
            .field("breakpoints", &self.breakpoints)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

#[cfg(feature = "dev")]
impl Debugger {
    /// A debugger with no breakpoints that runs without pausing.
    pub fn new() -> Self {
        Self {
            breakpoints: HashMap::default(),
            mode: StepMode::Continue,
            base_depth: usize::MAX,
            pause: Arc::new(AtomicBool::new(false)),
            trace: None,
        }
    }

    /// Replaces the breakpoints of `module` (an empty list removes them).
    pub fn set_breakpoints(&mut self, module: &str, lines: &[u32]) {
        if lines.is_empty() {
            self.breakpoints.remove(module);
        } else {
            self.breakpoints
                .insert(module.to_string(), lines.iter().copied().collect());
        }
    }

    /// How to go on from the next [`Vm::run_debug`].
    pub fn set_mode(&mut self, mode: StepMode) {
        self.mode = mode;
    }

    /// A handle to ask this debugger to pause from another thread.
    pub fn pause_handle(&self) -> PauseHandle {
        PauseHandle(Arc::clone(&self.pause))
    }

    /// Sets the function called at every line event (also when not pausing). `None` removes it.
    pub fn set_trace(&mut self, f: Option<TraceFn>) {
        self.trace = f;
    }

    /// The lines of `module` that have instructions to run (labels and `fn`s), in ascending order.
    pub fn breakable_lines(program: &Program, module: &str) -> Vec<u32> {
        let Some(m) = program.modules.iter().position(|n| n == module) else {
            return Vec::new();
        };
        let m = m as u32;
        let mut lines: BTreeSet<u32> = BTreeSet::new();
        // The bodies of expanded `fn`s are counted with those `fn`s
        for c in &program.labels {
            if c.module == m {
                let own = &c.lines[..c.reg.own_len().min(c.lines.len())];
                lines.extend(own.iter().copied().filter(|&l| l != 0));
            }
        }
        for c in &program.fns {
            if c.module == m {
                let own = &c.lines[..c.reg.own_len().min(c.lines.len())];
                lines.extend(own.iter().copied().filter(|&l| l != 0));
            }
        }
        lines.into_iter().collect()
    }
}

#[cfg(feature = "dev")]
impl DebugHook for Debugger {
    fn on_line(&mut self, event: &LineEvent<'_>) -> HookAction {
        if let Some(trace) = &mut self.trace {
            trace(event);
        }
        let hit = self.pause.swap(false, Ordering::Relaxed)
            || self
                .breakpoints
                .get(event.module)
                .is_some_and(|lines| lines.contains(&event.line))
            || match self.mode {
                StepMode::Continue => false,
                StepMode::In => true,
                StepMode::Over => event.depth <= self.base_depth,
                StepMode::Out => event.depth < self.base_depth,
            };
        if hit {
            self.base_depth = event.depth;
            self.mode = StepMode::Continue;
            HookAction::Pause
        } else {
            HookAction::Continue
        }
    }
}
