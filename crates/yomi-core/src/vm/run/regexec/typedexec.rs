//! VM: the execution loop of the typed form of `fn`s ([`crate::program::typed`]).
//!
//! The frame of a `fn` that only has numbers and rows of numbers is in the words alone. Any other `fn` has its ordinary frame too, with the
//! values that are not numbers ([`crate::program::typed::TypedCode::real`]); the numbers in it are out of date while this
//! loop runs.
//!
//! An instruction on words reports no error by itself. Before an instruction that would fail, or when the cost limit or an
//! interrupt is due, this loop puts the frames back in the ordinary form and leaves: the ordinary loop runs that instruction,
//! and gives the error with its position and the call stack. An instruction run as in the ordinary form, or one that may
//! have changed a value already, gives its error itself.

mod values;

use values::*;

use super::*;
use crate::base::ops::ArithOp;
use crate::program::typed::{
    CallRows, FRAME, Kind, OPT, RowType, RowVar, Store, TypedCode, TypedOp, row_bytes, row_grow,
};
use crate::program::{Reg, RegCode};
use crate::value::{Fixed, finite_float};

/// The number of instructions between checks of the interrupt token.
pub(super) const INTERRUPT_CHECK_INTERVAL: u64 = 1024;

/// The registers and the callers of the running typed code.
#[derive(Debug, Clone, Default)]
pub(in crate::vm) struct TypedStack {
    words: Vec<i64>,
    callers: Vec<Caller>,
}

/// A frame that waits for a call.
#[derive(Debug, Clone, Copy)]
struct Caller {
    f: u32,
    /// The instruction after the call.
    pc: u32,
    base: u32,
    /// Of a row, that of its mark if the call made no ordinary frame.
    dst: u8,
    /// The call made an ordinary frame.
    real: bool,
}

/// How typed code ended.
enum End {
    /// The first frame returned this word, or the row whose mark is in this register.
    Done(i64),
    /// The ordinary loop goes on from the frames now in the VM.
    Left,
    /// The same, with an error of the instruction before the position.
    Failed(VmErrorKind),
}

/// Whether labels and `fn`s share the loops that run typed code ([`Vm::run_typed`]). Without `std` the size of the program
/// matters more than the time of the look for a label at each call and `return`.
const SMALL: bool = !cfg!(feature = "std");

/// The running frame.
struct Running {
    f: u32,
    pc: usize,
    base: usize,
    /// The first frame is already the running one of the VM, and its `return` is left to the ordinary loop.
    framed: bool,
}

fn float(word: i64) -> f64 {
    f64::from_bits(word as u64)
}

/// The word of the result of a `float` operation (`None` if it is not finite).
#[inline(always)]
fn float_word(x: f64) -> Option<i64> {
    finite_float(x).map(|x| x.to_bits() as i64)
}

#[inline(always)]
fn float_arith(op: ArithOp, a: f64, b: f64) -> Option<i64> {
    float_word(match op {
        ArithOp::Add => a + b,
        ArithOp::Sub => a - b,
        ArithOp::Mul => a * b,
        ArithOp::Div | ArithOp::Rem if b == 0.0 => return None,
        ArithOp::Div => a / b,
        ArithOp::Rem => float_rem(a, b),
    })
}

fn fixed_arith(op: ArithOp, a: Fixed, b: Fixed) -> Option<i64> {
    match op {
        ArithOp::Add => a.checked_add(b),
        ArithOp::Sub => a.checked_sub(b),
        ArithOp::Mul => a.checked_mul(b),
        ArithOp::Div | ArithOp::Rem if b == Fixed::ZERO => None,
        ArithOp::Div => a.checked_div(b),
        ArithOp::Rem => a.checked_rem(b),
    }
    .map(Fixed::to_bits)
}

impl Vm<'_> {
    /// Runs [`RegOp::CallFn`]. `None` if the `fn` already returned. If the running frame changed instead, the number of
    /// its registers that hold variables ([`Vm::vars_of`]).
    #[inline(never)]
    pub(super) fn call_fn_op(
        &mut self,
        program: &Program,
        m: &mut Meter,
        (dst, f, start, n): (Reg, u32, Reg, u16),
    ) -> Result<Option<usize>, VmErrorKind> {
        let code = match self.cfg.max_value_bytes {
            // The typed form makes rows without looking at their size
            max if max < RowType::MAX_BYTES => None,
            _ => program.typed.get(f as usize).and_then(Option::as_deref),
        };
        let done = match code {
            Some(code) if !code.real => self.call_typed(program, m, code, (f, start))?,
            _ => None,
        };
        match done {
            Some(Some(v)) => {
                put(&mut self.locals[dst as usize], v);
                return Ok(None);
            }
            Some(None) => {}
            None => {
                self.enter_fn(program, f, start, n, &[])?;
                match code {
                    Some(code) if code.long && code.real && !self.dbg_single => {
                        self.enter_long(program, code, f, m)?;
                    }
                    _ => return Ok(Some(program.fns[f as usize].reg.vars as usize)),
                }
            }
        }
        Ok(Some(self.vars_of(program, self.reg_code(program))))
    }

    /// Calls the `fn` `f` in its typed form, with the arguments in the registers from `start`. The value if it returned,
    /// and `Some(None)` if the ordinary loop goes on from the frames now in the VM. `None`, with nothing changed, if it
    /// call itself fails.
    fn call_typed(
        &mut self,
        program: &Program,
        m: &mut Meter,
        code: &TypedCode,
        (f, start): (u32, Reg),
    ) -> Result<Option<Option<Value>>, VmErrorKind> {
        if self.dbg_single
            || self.frames.len() + self.fn_frames.len() >= self.cfg.max_call_depth as usize
            || !self.fits(code.bytes)
        {
            return Ok(None);
        }
        let mut stack = core::mem::take(&mut self.typed_stack);
        stack.reserve(0);
        let args = &mut self.locals[start as usize..];
        let n = code.params.len();
        for ((slot, kind), v) in stack.words.iter_mut().zip(&code.params).zip(&*args) {
            let Some(word) = kind.encode(v) else {
                if let (Kind::Row(_), Value::Struct(_) | Value::Option(_)) = (kind, v) {
                    continue;
                }
                self.typed_stack = stack;
                return Ok(None);
            };
            *slot = word;
        }
        stack.words[n..code.declared as usize].fill(0);
        if !code.row_vars.is_empty() {
            let rows = code.row_vars.iter();
            for v in rows.clone().take_while(|v| usize::from(v.reg) < n) {
                let row = &mut stack.words[usize::from(v.slot.at)..];
                let ty = &code.rows[v.slot.t as usize];
                if ty.load(row, &args[v.reg as usize]).is_none() {
                    self.typed_stack = stack;
                    return Ok(None);
                }
            }
            for v in rows.take_while(|v| usize::from(v.reg) < n) {
                args[v.reg as usize] = Value::Unit;
            }
            clear_rows(&mut stack.words, &code.row_vars, n);
        }
        self.total += code.bytes;
        let at = Running {
            f,
            pc: 0,
            base: 0,
            framed: false,
        };
        let end = if code.full {
            self.run_typed::<true, SMALL>(program, &mut stack, at, m)
        } else {
            self.run_typed::<false, SMALL>(program, &mut stack, at, m)
        };
        let row = match (&end, code.ret) {
            (End::Done(at), Kind::Row(t)) => {
                let row = &stack.words[*at as usize..];
                Some(code.rows[t as usize].value(program, row).ok_or(Corrupt)?)
            }
            _ => None,
        };
        self.typed_stack = stack;
        match end {
            End::Done(word) => Ok(Some(Some(row.unwrap_or_else(|| code.ret.decode(word))))),
            End::Left => Ok(Some(None)),
            End::Failed(kind) => Err(kind),
        }
    }

    /// Goes on with the running `fn`, at its start, in its typed form, and returns the cost after that. It comes back to
    /// the ordinary form for its `return` at the latest. Does nothing if the `fn` has no typed form or is too short to
    /// gain from it.
    #[inline]
    pub(super) fn enter_typed(&mut self, steps: u64) -> Result<u64, VmError> {
        let typed = |f: usize| self.program.typed.get(f)?.as_ref();
        match self.cur_fn {
            Some(f)
                if typed(f).is_some_and(|code| code.long)
                    && self.cfg.max_value_bytes >= RowType::MAX_BYTES =>
            {
                self.enter_first(f, steps)
            }
            _ => Ok(steps),
        }
    }

    #[inline(never)]
    fn enter_first(&mut self, f: usize, steps: u64) -> Result<u64, VmError> {
        let program = self.program.clone();
        let mut m = Meter {
            steps,
            limit_at: self.cost_end(),
        };
        let Some(code) = &program.typed[f] else {
            return Ok(steps);
        };
        match self.enter_long(&program, code, f as u32, &mut m) {
            Ok(()) => Ok(m.steps),
            Err(kind) => Err(self.failed_at(kind, m.steps)),
        }
    }

    /// Whether a loop of the running label that has a typed form starts at the next instruction, and that form may run.
    #[inline(never)]
    pub(super) fn at_typed_loop(&mut self) -> bool {
        let program = self.program.clone();
        let marked = (program.labels.get(self.label)).is_some_and(|lc| lc.reg.typed_loops.get());
        let form = if marked {
            program.label_form(self.label)
        } else {
            None
        };
        let loops = form.and_then(|c| c.loops.as_deref());
        let head = loops.and_then(|l| {
            let head = (l.heads).binary_search_by_key(&(self.pc as u32), |h| h.pc);
            Some((l, head.ok()?))
        });
        let Some((loops, head)) = head else {
            self.loop_miss[self.pc & 3] = self.pc;
            return false;
        };
        let crate::program::typed::Head { free, end, .. } = loops.heads[head];
        let free = (self.locals).get(free as usize..free.max(end) as usize);
        !self.dbg_single
            && self.cfg.max_value_bytes >= RowType::MAX_BYTES
            // A write that does not grow anything fails in the ordinary form when the size is over the limit already
            && self.fits(0)
            // The ordinary form drops what a temporary holds when it writes a number there, and typed code does not
            && free.is_some_and(|free| free.iter().all(is_scalar))
    }

    /// Goes on with the running label in its typed form, from the loop at the next instruction ([`Vm::at_typed_loop`]). It
    /// comes back to the ordinary form at the first instruction without a typed form.
    pub(super) fn enter_loop(
        &mut self,
        program: &Program,
        m: &mut Meter,
    ) -> Result<(), VmErrorKind> {
        let f = program.fns.len() + self.label;
        let code = program.label_form(self.label);
        let head = code.and_then(|c| {
            let heads = &c.loops.as_ref()?.heads;
            let head = heads
                .binary_search_by_key(&(self.pc as u32), |h| h.pc)
                .ok()?;
            Some((c, heads[head].full))
        });
        match head {
            Some((code, full)) => self.enter_at(program, code, (f as u32, self.pc, full), m),
            None => Ok(()),
        }
    }

    /// Runs the `fn` `f`, whose frame was just made, in its typed form.
    fn enter_long(
        &mut self,
        program: &Program,
        code: &TypedCode,
        f: u32,
        m: &mut Meter,
    ) -> Result<(), VmErrorKind> {
        self.enter_at(program, code, (f, 0, true), m)
    }

    /// Runs the code `f` from `pc` in its typed form, on the running frame. `full`: see [`Vm::run_typed`]; the `return` of
    /// a `fn` needs it.
    fn enter_at(
        &mut self,
        program: &Program,
        code: &TypedCode,
        (f, pc, full): (u32, usize, bool),
        m: &mut Meter,
    ) -> Result<(), VmErrorKind> {
        let mut stack = core::mem::take(&mut self.typed_stack);
        stack.reserve(0);
        let end = if load(&mut stack.words, code, &self.locals) {
            let at = Running {
                f,
                pc,
                base: 0,
                framed: true,
            };
            match (code.loops.is_some(), full) {
                (false, _) => self.run_typed::<true, SMALL>(program, &mut stack, at, m),
                (true, true) => self.run_typed::<true, true>(program, &mut stack, at, m),
                (true, false) => self.run_typed::<false, true>(program, &mut stack, at, m),
            }
        } else {
            End::Left
        };
        self.typed_stack = stack;
        match end {
            End::Failed(kind) => Err(kind),
            _ => Ok(()),
        }
    }

    /// Whether the size of the variables stays within the limit when it grows by `bytes`.
    #[inline(always)]
    fn fits(&self, bytes: usize) -> bool {
        self.cfg
            .max_total_bytes
            .is_none_or(|max| self.total + bytes <= max)
    }

    /// Counts the size of a variable that is a row of `n` fields, or empty. `None`, with nothing changed, if it does not fit.
    #[inline(always)]
    fn resize_row(&mut self, old: bool, new: bool, n: u8) -> Option<()> {
        let change = row_grow(n);
        match (old, new) {
            (true, false) => self.total = self.total.saturating_sub(change),
            (false, true) if !self.fits(change) => return None,
            (false, true) => self.total += change,
            _ => {}
        }
        Some(())
    }

    /// Takes the row that a `fn` with an ordinary frame returned: from the words at `row`, or else from the register `dst`.
    #[inline(never)]
    fn take_row(
        &self,
        stack: &mut TypedStack,
        ty: &RowType,
        row: Option<usize>,
        (to, dst): (usize, u8),
    ) -> Option<()> {
        match row {
            Some(from) => stack.copy_row(to, from, ty.kinds.len() as u8),
            None => ty.load(&mut stack.words[to..], &self.locals[dst as usize])?,
        }
        Some(())
    }

    /// Makes the variables of the ordinary frame that are rows count what the rows do, for a `return`.
    #[inline(never)]
    fn sync_rows(&mut self, program: &Program, code: &TypedCode, w: &[i64; FRAME]) -> Option<()> {
        for v in code.row_vars.iter().filter(|v| v.counted) {
            let row = &w[v.slot.at as usize..];
            let slot = &mut self.locals[v.reg as usize];
            if v.opt || (row[0] == 0) != matches!(slot, Value::Unit) {
                *slot = code.rows[v.slot.t as usize].value(program, row)?;
            }
        }
        Some(())
    }

    /// Runs an instruction on rows, and returns where it jumps. `None`, with nothing changed, if it would fail. Not inlined,
    /// since it would slow down the instructions on words.
    #[inline(never)]
    #[allow(clippy::option_option)]
    fn row_op(
        &mut self,
        code: &TypedCode,
        op: &TypedOp,
        w: &mut [i64; FRAME],
    ) -> Option<Option<u32>> {
        match op {
            TypedOp::RowSet { dst, src, n } => {
                let (old, new) = (w[*dst as usize] != 0, w[*src as usize] != 0);
                self.resize_row(old, new, *n)?;
                copy_row(w, *dst, *src, *n & !OPT);
            }
            TypedOp::RowTake {
                dst,
                src,
                n,
                counted,
            } => {
                if *counted {
                    self.resize_row(w[*src as usize] != 0, false, *n)?;
                }
                copy_row(w, *dst, *src, *n & !OPT);
                w[*src as usize] = 0;
                if *n & OPT != 0 {
                    w[*src as usize + 1] = 1;
                }
            }
            TypedOp::RowItem {
                dst,
                list,
                index,
                t,
            } => {
                let items = items_of(&self.locals[*list as usize])?;
                let v = items.row(usize::try_from(w[*index as usize]).ok()?)?;
                code.rows[*t as usize].load_fields(&mut w[*dst as usize..], v)?;
            }
            TypedOp::RowNext {
                list,
                idx,
                var,
                key,
                t,
                back,
                to,
            } => {
                let items = items_of(&self.locals[*list as usize])?;
                let i = w[*idx as usize];
                let Some(v) = items.row(usize::try_from(i).ok()?) else {
                    return Some((!*back).then_some(*to));
                };
                let ty = &code.rows[*t as usize];
                if w[*var as usize] == 0 {
                    let grow = row_bytes(ty.kinds.len()) - 8;
                    if !self.fits(grow) {
                        return None;
                    }
                    self.total += grow;
                }
                ty.load_fields(&mut w[*var as usize..], v)?;
                w[*key as usize] = i;
                w[*idx as usize] = i + 1;
                return Some(back.then_some(*to));
            }
            _ => return None,
        }
        Some(None)
    }

    /// Runs the instructions from `pc` that are on an element of a `list` that holds rows, at most `left` of them, and
    /// returns the next one and what is left. `None`, with nothing changed, if there is none or the first would fail.
    #[inline(never)]
    fn item_ops(
        &mut self,
        ops: &[TypedOp],
        pc: usize,
        w: &mut [i64; FRAME],
        left: u64,
    ) -> Option<(usize, u64)> {
        let (mut at, mut rest) = (pc, left);
        // Those of one element follow each other, and going back to the loop takes longer than one of them
        while rest > 0
            && let Some(op) = ops.get(at)
            && let Some(to) = self.item_op(op, w)
        {
            at = to.map_or(at + 1, |to| to as usize);
            rest -= 1;
        }
        (rest < left).then_some((at, rest))
    }

    /// Runs one instruction of [`Self::item_ops`], and returns where it jumps to. `None`, with nothing changed, if it is
    /// another instruction or would fail.
    #[inline(always)]
    fn item_op(&mut self, op: &TypedOp, w: &mut [i64; FRAME]) -> Option<Option<u32>> {
        let field = |list: u8, index: u8, f: u16| {
            let items = items_of(&self.locals[list as usize])?;
            items.row_field(usize::try_from(w[index as usize]).ok()?, f as usize)
        };
        match op {
            TypedOp::CheckItem { list, index } => {
                field(*list, *index, 0)?;
            }
            TypedOp::ItemField {
                dst,
                list,
                index,
                kind,
                field: f,
            } => w[*dst as usize] = kind.encode(field(*list, *index, *f)?)?,
            TypedOp::ItemArith {
                op,
                dst,
                list,
                i,
                j,
                a,
                b,
            } => {
                let items = items_of(&self.locals[*list as usize])?;
                let field = |i: u8, f: u16| {
                    items.row_field(usize::try_from(w[i as usize]).ok()?, f as usize)
                };
                let (x, y) = (int_operand(field(*i, *a)?)?, int_operand(field(*j, *b)?)?);
                w[*dst as usize] = int_word(*op, x, y)?;
            }
            TypedOp::Next {
                list,
                idx,
                var,
                back,
                to,
                ..
            } => {
                let i = w[*idx as usize];
                let found = self.next_row(*list, i, *var)?;
                if found {
                    w[*idx as usize] = i + 1;
                }
                if found == *back {
                    return Some(Some(*to));
                }
            }
            _ => return None,
        }
        Some(None)
    }

    /// Runs typed code until the first frame returns or the ordinary loop has to go on. `FULL`: it may have the
    /// instructions on values and rows ([`TypedCode::full`]). Those on words alone are run by a loop of their own, which
    /// the others would slow down. `LABEL`: the first frame may be the one of a label, which the loops of the `fn`s do
    /// not look for (see [`SMALL`]).
    #[inline(never)]
    fn run_typed<const FULL: bool, const LABEL: bool>(
        &mut self,
        program: &Program,
        stack: &mut TypedStack,
        at: Running,
        m: &mut Meter,
    ) -> End {
        let typed = |f: u32| -> Option<&TypedCode> { program.typed.get(f as usize)?.as_deref() };
        let mut failed = None;
        let Running {
            mut f,
            mut pc,
            mut base,
            framed,
        } = at;
        // Only the first frame can be a label
        let back = |f: u32| {
            if LABEL {
                program.typed_code(f as usize)
            } else {
                typed(f)
            }
        };
        let Some(mut code) = back(f) else {
            return End::Left;
        };
        // The cost at which the limit and the interrupt are checked next, and how many instructions run before that
        let mut check_at = m.steps;
        let mut left = 0;
        // The number of frames, as an ordinary call counts them
        let mut depth = self.frames.len() + self.fn_frames.len() + usize::from(!framed);
        let max_depth = self.cfg.max_call_depth as usize;

        'frame: loop {
            let Some(w) = stack.words[base..].first_chunk_mut::<FRAME>() else {
                unreachable!("the frame was reserved")
            };
            let ops = code.ops.as_slice();
            // Runs until a call or a return changes the frame, or an instruction is left to the ordinary loop
            let mut next;
            'leave: {
                macro_rules! get {
                    ($r:expr) => {
                        w[*$r as usize]
                    };
                }
                macro_rules! put {
                    ($dst:expr, $word:expr) => {{
                        let word: i64 = $word;
                        w[*$dst as usize] = word;
                    }};
                }
                macro_rules! some {
                    ($e:expr) => {
                        match $e {
                            Some(v) => v,
                            None => break 'leave,
                        }
                    };
                }
                macro_rules! test {
                    ($dst:expr, $e:expr) => {{
                        let v: bool = $e;
                        put!($dst, i64::from(v))
                    }};
                }
                macro_rules! jump_if {
                    ($e:expr, $to:expr) => {
                        if $e {
                            next = *$to as usize;
                        }
                    };
                }
                loop {
                    if left == 0 {
                        // The ordinary loop checks again
                        if check_at.saturating_add(1) >= m.limit_at
                            || self.interrupt.is_interrupted()
                        {
                            break 'leave;
                        }
                        left = (m.limit_at - check_at - 1).min(INTERRUPT_CHECK_INTERVAL);
                        check_at += left;
                    }
                    // `pc` and `left` stay those of the instruction until it is done, for leaving before it
                    let Some(op) = ops.get(pc) else {
                        break 'leave;
                    };
                    next = pc + 1;
                    match op {
                        TypedOp::Word { dst, word } => put!(dst, *word),
                        TypedOp::Copy { dst, src } => put!(dst, get!(src)),
                        TypedOp::Add { dst, a, b } => {
                            put!(dst, some!(get!(a).checked_add(get!(b))))
                        }
                        TypedOp::Sub { dst, a, b } => {
                            put!(dst, some!(get!(a).checked_sub(get!(b))))
                        }
                        TypedOp::Mul { dst, a, b } => {
                            put!(dst, some!(get!(a).checked_mul(get!(b))))
                        }
                        TypedOp::Div { dst, a, b } => {
                            put!(dst, some!(get!(a).checked_div(get!(b))))
                        }
                        TypedOp::Rem { dst, a, b } => {
                            put!(dst, some!(get!(a).checked_rem(get!(b))))
                        }
                        TypedOp::AddK { dst, a, k } => put!(dst, some!(get!(a).checked_add(*k))),
                        TypedOp::SubK { dst, a, k } => put!(dst, some!(get!(a).checked_sub(*k))),
                        TypedOp::MulK { dst, a, k } => put!(dst, some!(get!(a).checked_mul(*k))),
                        TypedOp::DivK { dst, a, k } => put!(dst, some!(get!(a).checked_div(*k))),
                        TypedOp::RemK { dst, a, k } => put!(dst, some!(get!(a).checked_rem(*k))),
                        TypedOp::Lt { dst, a, b } => test!(dst, get!(a) < get!(b)),
                        TypedOp::Le { dst, a, b } => test!(dst, get!(a) <= get!(b)),
                        TypedOp::LtK { dst, a, k } => test!(dst, get!(a) < *k),
                        TypedOp::LeK { dst, a, k } => test!(dst, get!(a) <= *k),
                        TypedOp::GtK { dst, a, k } => test!(dst, get!(a) > *k),
                        TypedOp::GeK { dst, a, k } => test!(dst, get!(a) >= *k),
                        TypedOp::EqK { dst, a, k } => test!(dst, get!(a) == *k),
                        TypedOp::NeK { dst, a, k } => test!(dst, get!(a) != *k),
                        TypedOp::Eq { dst, a, b } => test!(dst, get!(a) == get!(b)),
                        TypedOp::Ne { dst, a, b } => test!(dst, get!(a) != get!(b)),
                        TypedOp::ArithF { op, dst, a, b } => {
                            put!(dst, some!(float_arith(*op, float(get!(a)), float(get!(b)))))
                        }
                        TypedOp::LtF { dst, a, b } => {
                            test!(dst, float(get!(a)) < float(get!(b)))
                        }
                        TypedOp::LeF { dst, a, b } => {
                            test!(dst, float(get!(a)) <= float(get!(b)))
                        }
                        TypedOp::ArithX { op, dst, a, b } => {
                            let (a, b) = (Fixed::from_bits(get!(a)), Fixed::from_bits(get!(b)));
                            put!(dst, some!(fixed_arith(*op, a, b)))
                        }
                        TypedOp::Neg { dst, a } => put!(dst, some!(get!(a).checked_neg())),
                        TypedOp::NegF { dst, a } => {
                            put!(dst, some!(float_word(-float(get!(a)))))
                        }
                        TypedOp::And { dst, a, b } => put!(dst, get!(a) & get!(b)),
                        TypedOp::Or { dst, a, b } => put!(dst, get!(a) | get!(b)),
                        TypedOp::Xor { dst, a, b } => put!(dst, get!(a) ^ get!(b)),
                        TypedOp::Shl { dst, a, b } => {
                            put!(
                                dst,
                                get!(a) << some!(crate::base::ops::shift_amount(get!(b)))
                            )
                        }
                        TypedOp::Shr { dst, a, b } => {
                            put!(
                                dst,
                                get!(a) >> some!(crate::base::ops::shift_amount(get!(b)))
                            )
                        }
                        TypedOp::BitNot { dst, a } => put!(dst, !get!(a)),
                        TypedOp::Not { dst, a } => put!(dst, get!(a) ^ 1),
                        TypedOp::FloatToInt { dst, a } => {
                            let x = float(get!(a));
                            // As the ordinary instruction
                            if !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0)
                                .contains(&x)
                            {
                                break 'leave;
                            }
                            put!(dst, x.trunc() as i64)
                        }
                        TypedOp::FixedToInt { dst, a } => {
                            put!(dst, Fixed::from_bits(get!(a)).to_int())
                        }
                        TypedOp::IntToFloat { dst, a } => {
                            put!(dst, some!(float_word(get!(a) as f64)))
                        }
                        TypedOp::FixedToFloat { dst, a } => {
                            put!(dst, some!(float_word(Fixed::from_bits(get!(a)).to_f64())))
                        }
                        TypedOp::IntToFixed { dst, a } => {
                            put!(dst, some!(Fixed::from_int(get!(a))).to_bits())
                        }
                        TypedOp::FloatToFixed { dst, a } => {
                            put!(dst, some!(Fixed::from_f64(float(get!(a)))).to_bits())
                        }
                        TypedOp::Jump { to } => next = *to as usize,
                        TypedOp::JumpIfFalse { cond, to } => jump_if!(get!(cond) == 0, to),
                        TypedOp::JumpIfTrue { cond, to } => jump_if!(get!(cond) != 0, to),
                        TypedOp::JumpUnlessLt { a, b, to } => jump_if!(get!(a) >= get!(b), to),
                        TypedOp::JumpUnlessLe { a, b, to } => jump_if!(get!(a) > get!(b), to),
                        TypedOp::JumpUnlessLtK { a, to, k } => jump_if!(get!(a) >= *k, to),
                        TypedOp::JumpUnlessLeK { a, to, k } => jump_if!(get!(a) > *k, to),
                        TypedOp::JumpUnlessGtK { a, to, k } => jump_if!(get!(a) <= *k, to),
                        TypedOp::JumpUnlessGeK { a, to, k } => jump_if!(get!(a) < *k, to),
                        TypedOp::JumpUnlessEqK { a, to, k } => jump_if!(get!(a) != *k, to),
                        TypedOp::JumpUnlessNeK { a, to, k } => jump_if!(get!(a) == *k, to),
                        TypedOp::ForRange {
                            idx,
                            limit,
                            var,
                            end,
                        } => {
                            let i = get!(idx);
                            if i < get!(limit) {
                                put!(var, i);
                                // Since `i < limit`, it does not overflow
                                put!(idx, i + 1);
                            } else {
                                next = *end as usize;
                            }
                        }
                        TypedOp::ForRangeBack {
                            idx,
                            limit,
                            var,
                            body,
                        } => {
                            let i = get!(idx);
                            if i < get!(limit) {
                                put!(var, i);
                                put!(idx, i + 1);
                                next = *body as usize;
                            }
                        }
                        TypedOp::RowCall {
                            dst,
                            start,
                            rows,
                            f: callee,
                        } if FULL => {
                            let to = some!(typed(*callee));
                            if depth >= max_depth || !self.fits(to.bytes) {
                                break 'leave;
                            }
                            self.total += to.bytes;
                            depth += 1;
                            let rows = code.call_rows(*rows);
                            stack.callers.push(Caller {
                                f,
                                pc: next as u32,
                                base: base as u32,
                                dst: rows.and_then(|c| c.ret).map_or(*dst, |to| to.at),
                                real: false,
                            });
                            let from = base;
                            base += code.regs as usize;
                            stack.enter_rows(to, rows, (from, *start), base);
                            (f, code, pc) = (*callee, to, 0);
                            left -= 1;
                            continue 'frame;
                        }
                        TypedOp::Call {
                            dst,
                            start,
                            f: callee,
                            ..
                        } => {
                            let to = some!(typed(*callee));
                            if depth >= max_depth || !self.fits(to.bytes) {
                                break 'leave;
                            }
                            self.total += to.bytes;
                            depth += 1;
                            stack.callers.push(Caller {
                                f,
                                pc: next as u32,
                                base: base as u32,
                                dst: *dst,
                                real: false,
                            });
                            let args = base + *start as usize;
                            base += code.regs as usize;
                            stack.enter(to, args, base);
                            (f, code, pc) = (*callee, to, 0);
                            left -= 1;
                            continue 'frame;
                        }
                        TypedOp::CallReal {
                            dst,
                            start,
                            rows,
                            f: callee,
                        } if FULL => {
                            let to = some!(typed(*callee));
                            let args = *start as usize;
                            for (i, k) in to.params.iter().enumerate() {
                                if k.is_word() {
                                    let v = k.decode(w[args + i]);
                                    put(&mut self.locals[args + i], v);
                                }
                            }
                            let given = code.call_rows(*rows).map_or(&[][..], |c| &c.args[..]);
                            for a in given {
                                let row = &w[a.slot.at as usize..];
                                let v = match to.params[a.reg as usize - args] {
                                    // Its words are copied below
                                    Kind::Row(t) if row[0] != 0 => to.rows[t as usize].zero.clone(),
                                    _ => some!(code.rows[a.slot.t as usize].value(program, row)),
                                };
                                put(&mut self.locals[a.reg as usize], v);
                            }
                            self.pc = next;
                            let n = to.params.len() as u16;
                            let frames = self.fn_frames.len();
                            let entered =
                                self.enter_fn(program, *callee, Reg::from(*start), n, &[]);
                            if self.fn_frames.len() > frames {
                                stack.callers.push(Caller {
                                    f,
                                    pc: next as u32,
                                    base: base as u32,
                                    dst: *dst,
                                    real: true,
                                });
                                let from = base;
                                base += code.regs as usize;
                                stack.reserve(base);
                                let loaded = load(&mut stack.words[base..], to, &self.locals);
                                for a in given {
                                    let i = a.reg as usize - args;
                                    let mut vars = to.row_vars.iter();
                                    if let Some(v) = vars.find(|v| v.reg as usize == i) {
                                        let from = from + a.slot.at as usize;
                                        stack.copy_row(base + v.slot.at as usize, from, v.n);
                                    }
                                }
                                (f, code, next) = (*callee, to, 0);
                                pc = 0;
                                if !loaded {
                                    break 'leave;
                                }
                            }
                            if let Err(kind) = entered {
                                failed = Some((kind, next));
                                break 'leave;
                            }
                            depth += 1;
                            left -= 1;
                            continue 'frame;
                        }
                        TypedOp::Dup { dst, src } if FULL => {
                            let v = self.locals[*src as usize].clone();
                            put(&mut self.locals[*dst as usize], v);
                        }
                        TypedOp::CallValue { i } if FULL => {
                            let call = &code.values[*i as usize];
                            let Value::Fn(fv) = &self.locals[call.callee as usize] else {
                                break 'leave;
                            };
                            let callee = fv.f;
                            // The ordinary loop calls one without a typed form
                            let to = some!(typed(callee));
                            if depth >= max_depth {
                                break 'leave;
                            }
                            let caller = Caller {
                                f,
                                pc: next as u32,
                                base: base as u32,
                                dst: call.rows.ret.map_or(call.dst, |to| to.at),
                                real: false,
                            };
                            let entered = match self.enter_words(stack, code, call, to, caller) {
                                true => Entered::Typed,
                                false => self.enter_real(program, stack, code, call, to, caller),
                            };
                            if let Entered::Not = entered {
                                break 'leave;
                            }
                            base += code.regs as usize;
                            (f, code, pc) = (callee, to, 0);
                            if let Entered::Leaving(e) = entered {
                                failed = e.map(|kind| (kind, 0));
                                break 'leave;
                            }
                            depth += 1;
                            left -= 1;
                            continue 'frame;
                        }
                        TypedOp::Return { src, word: is_word }
                        | TypedOp::RowReturn {
                            src, word: is_word, ..
                        } if FULL && stack.callers.last().map_or(framed, |c| c.real) => {
                            let row = match op {
                                TypedOp::RowReturn { row, .. } => *row,
                                _ => None,
                            };
                            let word = get!(src);
                            if *is_word && code.ret != Kind::Unit {
                                put(&mut self.locals[*src as usize], code.ret.decode(word));
                            }
                            if !code.row_vars.is_empty() {
                                some!(self.sync_rows(program, code, w));
                            }
                            let Some(caller) = stack.callers.last().copied() else {
                                if let Some(row) = row {
                                    let ty = &code.rows[row.t as usize];
                                    let v = some!(ty.value(program, &w[row.at as usize..]));
                                    put(&mut self.locals[*src as usize], v);
                                }
                                // Its `return` reads only this register (a number left in another has the same size)
                                self.pc = pc;
                                m.steps = check_at - left;
                                return End::Left;
                            };
                            self.pc = next;
                            let src = (code.ret != Kind::Unit && row.is_none())
                                .then_some(Reg::from(*src));
                            if self.return_fn(program, src).is_err() {
                                failed = Some((VmErrorKind::CorruptProgram, next));
                                break 'leave;
                            }
                            let (from, done) = (base, code);
                            stack.callers.pop();
                            depth -= 1;
                            (f, pc, base) = (caller.f, caller.pc as usize, caller.base as usize);
                            code = some!(back(f));
                            if let TypedOp::CallValue { i } = &code.ops[pc - 1]
                                && row.is_none()
                            {
                                let other = &code.values[*i as usize].other;
                                let w = &mut stack.words[base..];
                                some!(self.load_after(code, other, w).ok());
                            } else if done.ret.is_word() {
                                let v = &self.locals[caller.dst as usize];
                                stack.words[base + caller.dst as usize] = some!(done.ret.encode(v));
                            } else {
                                let to = match code.ops[pc - 1] {
                                    TypedOp::CallReal { rows, .. } => code.call_rows(rows),
                                    TypedOp::CallValue { i } => Some(&code.values[i as usize].rows),
                                    _ => None,
                                };
                                if let Some(to) = to.and_then(|c| c.ret) {
                                    let row = row.map(|row| from + row.at as usize);
                                    let at = base + to.at as usize;
                                    some!(self.take_row(
                                        stack,
                                        &code.rows[to.t as usize],
                                        row,
                                        (at, caller.dst)
                                    ));
                                } else if let Some(row) = row {
                                    let ty = &done.rows[row.t as usize];
                                    let row = &stack.words[from + row.at as usize..];
                                    self.locals[caller.dst as usize] =
                                        some!(ty.value(program, row));
                                }
                            }
                            left -= 1;
                            continue 'frame;
                        }
                        TypedOp::Return { src, .. } => {
                            let word = get!(src);
                            self.total = self.total.saturating_sub(code.bytes);
                            let Some(caller) = stack.callers.pop() else {
                                m.steps = check_at - left + 1;
                                return End::Done(word);
                            };
                            depth -= 1;
                            // Recursion needs no look-up
                            if caller.f != f {
                                f = caller.f;
                                code = some!(back(f));
                            }
                            (pc, base) = (caller.pc as usize, caller.base as usize);
                            stack.words[base + caller.dst as usize] = word;
                            left -= 1;
                            continue 'frame;
                        }
                        TypedOp::RowReturn { src, row, .. } if FULL => {
                            let word = get!(src);
                            let gone = held_bytes(code.bytes, w, &code.row_vars);
                            self.total = self.total.saturating_sub(gone);
                            let Some(caller) = stack.callers.pop() else {
                                m.steps = check_at - left + 1;
                                return End::Done(row.map_or(word, |row| row.at.into()));
                            };
                            depth -= 1;
                            let row = row.map(|row| {
                                let n = code.rows[row.t as usize].kinds.len() as u8;
                                (base + row.at as usize, n)
                            });
                            (f, pc, base) = (caller.f, caller.pc as usize, caller.base as usize);
                            code = some!(back(f));
                            let to = base + caller.dst as usize;
                            match row {
                                Some((from, n)) => stack.copy_row(to, from, n),
                                None => stack.words[to] = word,
                            }
                            left -= 1;
                            continue 'frame;
                        }
                        TypedOp::Field {
                            dst,
                            src,
                            kind,
                            field,
                        } if FULL => {
                            let v = some!(field_of(&self.locals[*src as usize], *field));
                            put!(dst, some!(kind.encode(v)))
                        }
                        TypedOp::FieldArith { op, dst, src, a, b } if FULL => {
                            let v = &self.locals[*src as usize];
                            let x = some!(int_operand(some!(field_of(v, *a))));
                            let y = some!(int_operand(some!(field_of(v, *b))));
                            put!(dst, some!(int_word(*op, x, y)))
                        }
                        TypedOp::CheckItem { list, index } if FULL => {
                            let items = some!(items_of(&self.locals[*list as usize]));
                            some!(item_at(items, get!(index)));
                        }
                        TypedOp::Item {
                            dst,
                            list,
                            index,
                            kind,
                        } if FULL => {
                            let items = some!(items_of(&self.locals[*list as usize]));
                            match some!(item_at(items, get!(index))) {
                                // The most common kind, which needs no look at `kind` (it is another only in a broken
                                // program, and any word can be read as any kind)
                                Value::Int(n) => put!(dst, *n),
                                v => put!(dst, some!(kind.encode(v))),
                            }
                        }
                        TypedOp::ItemField {
                            dst,
                            list,
                            index,
                            kind,
                            field,
                        } if FULL => {
                            let items = some!(items_of(&self.locals[*list as usize]));
                            let v = some!(field_of(some!(item_at(items, get!(index))), *field));
                            put!(dst, some!(kind.encode(v)))
                        }
                        TypedOp::ItemArith {
                            op,
                            dst,
                            list,
                            i,
                            j,
                            a,
                            b,
                        } if FULL => {
                            let items = some!(items_of(&self.locals[*list as usize]));
                            let x = some!(field_of(some!(item_at(items, get!(i))), *a));
                            let y = some!(field_of(some!(item_at(items, get!(j))), *b));
                            let (x, y) = (some!(int_operand(x)), some!(int_operand(y)));
                            put!(dst, some!(int_word(*op, x, y)))
                        }
                        TypedOp::Len { dst, a } if FULL => {
                            let n = match &self.locals[*a as usize] {
                                Value::List(items) => items.len(),
                                Value::Map(entries) => entries.len(),
                                _ => break 'leave,
                            };
                            put!(dst, n as i64)
                        }
                        TypedOp::Push { list, src, .. } | TypedOp::RowPush { list, src, .. }
                            if FULL =>
                        {
                            let pushed = match op {
                                TypedOp::RowPush { t, whole, .. } => {
                                    let row = &w[*src as usize..];
                                    let ty = &code.rows[*t as usize];
                                    self.push_row(program, *list, (ty, *whole), row)
                                }
                                TypedOp::Push { kind, .. } => {
                                    let word = kind.map(|k| k.kind().decode(get!(src)));
                                    self.push_item(*list, *src, word)
                                }
                                _ => None,
                            };
                            let (copied, grow) = some!(pushed);
                            if copied > 0 {
                                // The limit is checked before the next instruction
                                let mut meter = Meter {
                                    steps: check_at - left + 1,
                                    limit_at: m.limit_at,
                                };
                                let charged = meter.charge(copied);
                                check_at = meter.steps;
                                left = 1;
                                if let Err(kind) = charged {
                                    failed = Some((kind, next));
                                    break 'leave;
                                }
                            }
                            // As in the ordinary form, not counted if the cost of the copy failed
                            self.total += grow;
                        }
                        TypedOp::Quick { i } if FULL => {
                            self.pc = next;
                            // The ordinary form makes the error
                            if !self.run_quick(code, *i, w) {
                                break 'leave;
                            }
                            next = self.pc;
                        }
                        TypedOp::Other { i } if FULL && (SMALL || !LABEL) => {
                            let steps = check_at - left + 1;
                            let mut meter = Meter {
                                steps,
                                limit_at: m.limit_at,
                            };
                            let at = (f, pc, *i);
                            self.pc = next;
                            match self.run_other(program, code, at, &mut meter, w) {
                                Ok(()) => next = self.pc,
                                Err(kind) => {
                                    failed = Some((kind, self.pc));
                                    break 'leave;
                                }
                            }
                            if meter.steps > steps {
                                // The limit is checked before the next instruction
                                check_at = meter.steps;
                                left = 1;
                            }
                        }
                        TypedOp::InlineCall { site } => {
                            let site = &code.inlines[*site as usize];
                            if depth >= max_depth || !self.fits(site.bytes) {
                                break 'leave;
                            }
                            self.total += site.bytes;
                            let (args, to, n) =
                                (site.args as usize, site.base as usize, site.n as usize);
                            w.copy_within(args..args + n, to);
                            w[to + n..to + site.declared as usize].fill(0);
                            next = site.start as usize;
                        }
                        TypedOp::InlineReturn { site, src } => {
                            let site = &code.inlines[*site as usize];
                            self.total = self.total.saturating_sub(site.bytes);
                            w[site.dst as usize] = get!(src);
                            next = site.ret as usize;
                        }
                        TypedOp::Next {
                            list,
                            idx,
                            var,
                            kind,
                            back,
                            to,
                        } if FULL => {
                            let items = some!(items_of(&self.locals[*list as usize]));
                            let i = get!(idx);
                            let found = item_at(items, i);
                            if let Some(v) = found {
                                match kind {
                                    Some(kind) => put!(var, some!(kind.encode(v))),
                                    None => {
                                        let v = v.clone();
                                        let slot = &mut self.locals[*var as usize];
                                        let total = (self.total + v.approx_bytes())
                                            .saturating_sub(slot.approx_bytes());
                                        if self.cfg.max_total_bytes.is_some_and(|max| total > max) {
                                            break 'leave;
                                        }
                                        *slot = v;
                                        self.total = total;
                                    }
                                }
                                put!(idx, i + 1);
                                if *back {
                                    next = *to as usize;
                                }
                            } else if items.has_rows() {
                                break 'leave;
                            } else if !*back {
                                next = *to as usize;
                            }
                        }
                        TypedOp::Make { dst, i } if FULL => {
                            let make = &code.makes[*i as usize];
                            let locals = &mut self.locals;
                            let values = make.items.iter().map(|&(r, k, own)| {
                                let r = r as usize;
                                match k {
                                    Kind::Int => Value::Int(w[r]),
                                    k if k.is_word() => k.decode(w[r]),
                                    _ if own => take_value(&mut locals[r]),
                                    _ => locals[r].clone(),
                                }
                            });
                            let reg = if LABEL {
                                program.typed_reg(f as usize)
                            } else {
                                &program.fns[f as usize].reg
                            };
                            let order = &reg.orders[make.order];
                            let made = crate::vm::run::build::make_struct_from(
                                program, make.ty, order, values,
                            )
                            .map_err(VmErrorKind::from)
                            .and_then(|v| self.put_checked(Reg::from(*dst), v));
                            if let Err(kind) = made {
                                failed = Some((kind, next));
                                break 'leave;
                            }
                        }
                        TypedOp::Load { dst, i } if FULL => {
                            some!(self.load_word(&code.loads[*i as usize], *dst, w))
                        }
                        TypedOp::PushRef { i } if FULL => {
                            some!(self.take_place(&code.takes[*i as usize], w))
                        }
                        TypedOp::Store { i } if FULL => {
                            let store = &code.stores[*i as usize];
                            if self.store_in_place(store, w).is_some() {
                                pc = next;
                                left -= 1;
                                continue;
                            }
                            crate::value::take_copied();
                            let result = self.store_word(store, w);
                            let copied = crate::value::take_copied() / 16;
                            if copied > 0 && store.charged {
                                // The limit is checked before the next instruction
                                let mut meter = Meter {
                                    steps: check_at - left + 1,
                                    limit_at: m.limit_at,
                                };
                                let charged = meter.charge(copied);
                                check_at = meter.steps;
                                left = 1;
                                if let Err(kind) = charged {
                                    failed = Some((kind, next));
                                    break 'leave;
                                }
                            }
                            if let Err(kind) = result {
                                failed = Some((kind, next));
                                break 'leave;
                            }
                        }
                        TypedOp::InlineCallReal { site } if FULL => {
                            let site = &code.inlines[*site as usize];
                            let counted: usize = (site.values.iter())
                                .filter(|(_, _, counted)| *counted)
                                .map(|(from, ..)| self.locals[*from as usize].approx_bytes())
                                .sum();
                            let bytes = site.bytes + counted;
                            if depth >= max_depth || !self.fits(bytes) {
                                break 'leave;
                            }
                            self.total += bytes;
                            if site.refs.is_some() && !self.pending_refs.is_empty() {
                                self.refs.append(&mut self.pending_refs);
                            }
                            for (from, to, _) in &site.values {
                                let v = take_value(&mut self.locals[*from as usize]);
                                put(&mut self.locals[*to as usize], v);
                            }
                            let (args, to, n) =
                                (site.args as usize, site.base as usize, site.n as usize);
                            w.copy_within(args..args + n, to);
                            w[to + n..to + site.declared as usize].fill(0);
                            for &(from, to, n) in &site.row_args {
                                copy_row(w, to, from, n);
                            }
                            clear_rows(w, &site.row_vars[site.row_args.len()..], 0);
                            next = site.start as usize;
                        }
                        TypedOp::InlineReturnReal {
                            site,
                            src,
                            word,
                            to,
                            n,
                        } if FULL => {
                            let site = &code.inlines[*site as usize];
                            let counted: usize = (site.values.iter())
                                .filter(|(_, _, counted)| *counted)
                                .map(|(_, to, _)| self.locals[*to as usize].approx_bytes())
                                .sum();
                            let bytes = held_bytes(site.bytes, w, &site.row_vars);
                            self.total = self.total.saturating_sub(bytes + counted);
                            if *word {
                                w[site.dst as usize] = get!(src);
                            } else if *n > 0 {
                                copy_row(w, *to, *src, *n);
                            } else {
                                let v = take_value(&mut self.locals[*src as usize]);
                                put(&mut self.locals[site.dst as usize], v);
                            }
                            if let Some(refs) = site.refs {
                                self.drop_refs(refs as usize);
                            }
                            for r in &site.clear {
                                put(&mut self.locals[*r as usize], Value::Unit);
                            }
                            next = site.ret as usize;
                        }
                        TypedOp::RowCopy { dst, src, n } if FULL => copy_row(w, *dst, *src, *n),
                        TypedOp::RowNone { dst } if FULL => {
                            w[*dst as usize] = 0;
                            w[*dst as usize + 1] = 0;
                        }
                        TypedOp::RowMake { i } if FULL => {
                            let make = &code.row_makes[*i as usize];
                            w[make.dst as usize] = 1;
                            for (to, from) in &make.words {
                                w[*to as usize] = w[*from as usize];
                            }
                        }
                        TypedOp::RowSet { .. }
                        | TypedOp::RowTake { .. }
                        | TypedOp::RowItem { .. }
                        | TypedOp::RowNext { .. }
                            if FULL =>
                        {
                            if let Some(to) = some!(self.row_op(code, op, w)) {
                                next = to as usize;
                            }
                        }
                        // Only in a `fn` that is run with `FULL`
                        _ => break 'leave,
                    }
                    pc = next;
                    left -= 1;
                }
            }
            // The loop above reads only the `list`s that hold values. Looking for rows here does not slow it down
            if FULL
                && failed.is_none()
                && let Some(w) = stack.words[base..].first_chunk_mut::<FRAME>()
                && let Some((to, rest)) = self.item_ops(ops, pc, w, left)
            {
                (pc, left) = (to, rest);
                continue;
            }
            break;
        }
        // An instruction that failed is counted
        m.steps = check_at - left + u64::from(failed.is_some());
        let at = Running {
            f,
            pc,
            base,
            framed,
        };
        self.leave_typed::<LABEL>(program, stack, &at);
        match failed {
            Some((kind, pc)) => {
                self.pc = pc;
                End::Failed(kind)
            }
            None => End::Left,
        }
    }

    /// Puts the frames of typed code in the ordinary form, with the instruction at `at` to run next.
    #[cold]
    fn leave_typed<const LABEL: bool>(
        &mut self,
        program: &Program,
        stack: &mut TypedStack,
        at: &Running,
    ) {
        let callers = core::mem::take(&mut stack.callers);
        // The ordinary frames there already are, the last of them the running one
        let real = usize::from(at.framed) + callers.iter().filter(|c| c.real).count();
        let below = self.fn_frames.len() + 1 - real.max(1);
        // Kept for the next frame, which in a recursion is of the same `fn`
        let mut known: Option<(u32, _)> = None;
        for (i, (f, pc, base, call)) in callers
            .into_iter()
            // A caller is after its call, which was the last instruction it ran
            .map(|c| (c.f, c.pc as usize, c.base as usize, c.pc as usize - 1))
            .chain([(at.f, at.pc, at.base, at.pc)])
            .enumerate()
        {
            // A label: its frame is the first, and the running one of the VM when typed code was entered
            let label = if LABEL && i == 0 {
                program.typed_code(f as usize)
            } else {
                None
            };
            if let Some(loops) = label.and_then(|c| c.loops.as_deref()) {
                let locals = match self.fn_frames.get_mut(below + i) {
                    Some(frame) => &mut frame.locals,
                    None => &mut self.locals,
                };
                let words = loops.at(call).iter().zip(&stack.words[base..]);
                for (slot, (k, w)) in locals.iter_mut().zip(words) {
                    if let Some(k) = k {
                        put(slot, k.kind().decode(*w));
                    }
                }
                self.pc = pc;
                continue;
            }
            let (_, states) = match known.take() {
                Some(k) if k.0 == f => known.insert(k),
                _ => known.insert((f, program.typed_states(f as usize))),
            };
            let kinds = states.as_ref().and_then(|s| s.at(call));
            let words = kinds.unwrap_or_default().iter().zip(&stack.words[base..]);
            let row = |r: usize, k: Kind| {
                let Kind::Row(t) = k else { return None };
                let (row, ty) = states.as_ref()?.row(r, t)?;
                ty.value(program, &stack.words[base + row.slot.at as usize..])
            };
            if i < real {
                let locals = match self.fn_frames.get_mut(below + i) {
                    Some(frame) => &mut frame.locals,
                    None => &mut self.locals,
                };
                for (r, (slot, (k, w))) in locals.iter_mut().zip(words).enumerate() {
                    if k.is_off_frame() {
                        put(slot, row(r, *k).unwrap_or_else(|| k.decode(*w)));
                    }
                }
            } else {
                let locals = words
                    .enumerate()
                    .map(|(r, (k, w))| row(r, *k).unwrap_or_else(|| k.decode(*w)))
                    .collect();
                self.fn_frames.push(FnFrame {
                    caller: self.cur_fn,
                    ret_pc: self.pc,
                    locals: core::mem::replace(&mut self.locals, locals),
                    refs: core::mem::take(&mut self.refs),
                });
                self.cur_fn = Some(f as usize);
            }
            self.pc = pc;
        }
    }
}

/// Takes the words of the local variables of a frame just made. False if one is not of its kind.
fn load(words: &mut [i64], code: &TypedCode, locals: &[Value]) -> bool {
    for ((slot, k), v) in words.iter_mut().zip(&code.locals).zip(locals) {
        match k {
            // Not read, but it has to be as small as a word
            Kind::Unknown if is_scalar(v) => {}
            k if k.is_word() => match k.encode(v) {
                Some(word) => *slot = word,
                None => return false,
            },
            _ => {}
        }
    }
    code.row_vars.iter().all(|v| {
        let row = &mut words[v.slot.at as usize..];
        let ty = &code.rows[v.slot.t as usize];
        ty.load(row, &locals[v.reg as usize]).is_some()
    })
}

/// Copies the row of `n` fields.
#[inline(always)]
fn copy_row(w: &mut [i64; FRAME], dst: u8, src: u8, n: u8) {
    for i in 0..=n {
        w[dst.wrapping_add(i) as usize] = w[src.wrapping_add(i) as usize];
    }
}

/// Gives the variables past the first `params` that are rows their default values.
#[inline(always)]
fn clear_rows(words: &mut [i64], vars: &[RowVar], params: usize) {
    for v in vars.iter().filter(|v| usize::from(v.reg) >= params) {
        let at = v.slot.at as usize;
        for slot in &mut words[at..=at + v.n as usize] {
            *slot = 0;
        }
        // An `Option` starts as `None`
        words[at] = i64::from(!v.opt);
    }
}

/// What the variables count, given what they count when a call starts (`bytes`, [`TypedCode::bytes`]): less for a
/// `struct` moved out of its variable, and more for an `Option` that is `Some`.
#[inline(never)]
fn held_bytes(mut bytes: usize, w: &[i64; FRAME], vars: &[RowVar]) -> usize {
    for v in vars.iter().filter(|v| v.counted) {
        match (v.opt, w[v.slot.at as usize] != 0) {
            (true, true) => bytes += row_grow(OPT),
            (false, false) => bytes -= row_grow(v.n),
            _ => {}
        }
    }
    bytes
}

impl TypedStack {
    /// Whether no frame waits for a call.
    #[cfg(test)]
    pub(in crate::vm) fn is_empty(&self) -> bool {
        self.callers.is_empty()
    }

    /// Makes a frame at `base` for a call with its arguments from `args`.
    #[inline(always)]
    fn enter(&mut self, to: &TypedCode, args: usize, base: usize) {
        self.reserve(base);
        let n = to.params.len();
        // Loops, since the calls to copy and fill cost more than the few words
        for i in 0..n {
            self.words[base + i] = self.words[args + i];
        }
        for slot in &mut self.words[base + n..base + to.declared as usize] {
            *slot = 0;
        }
    }

    /// [`TypedStack::enter`] for a `fn` that takes or has rows, called from the frame at `from`.
    #[inline(never)]
    fn enter_rows(
        &mut self,
        to: &TypedCode,
        rows: Option<&CallRows>,
        (from, start): (usize, u8),
        base: usize,
    ) {
        self.enter(to, from + start as usize, base);
        let given = rows.map_or(&[][..], |c| &c.args[..]);
        for (a, v) in given.iter().zip(&to.row_vars) {
            self.copy_row(base + v.slot.at as usize, from + a.slot.at as usize, v.n);
        }
        clear_rows(&mut self.words[base..], &to.row_vars, to.params.len());
    }

    /// Copies the row of `n` fields between frames.
    #[inline(never)]
    fn copy_row(&mut self, to: usize, from: usize, n: u8) {
        for i in 0..=n as usize {
            self.words[to + i] = self.words[from + i];
        }
    }

    /// Makes room for a frame at `base`.
    #[inline(always)]
    fn reserve(&mut self, base: usize) {
        if self.words.len() < base + FRAME {
            // More than one frame at a time, so that a deep recursion does not grow it at each call
            self.words.resize((base + FRAME) * 2, 0);
        }
    }
}
