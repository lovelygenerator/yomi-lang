//! The register backend: turns the IR into register-based instructions ([`RegOp`]).
//!
//! Registers are the local variables (the first `locals`) followed by temporaries. Temporaries are reset to their starting
//! position for each statement, so they do not live across statements (`call` cannot be written in the middle of an
//! expression, so at a `call` or a stop point, temporaries are no longer in use). Sequences of values such as arguments
//! and elements are placed in consecutive temporaries.

use crate::prelude::*;

mod access;
mod binary;
mod control;
mod expr;
mod jumps;
mod order;
mod stmt;
#[cfg(test)]
mod tests;
mod text;

use crate::ir::{
    Body, Builtin, Choice, ExprId, ExprKind, ForKind, Ir, Method, Operand, Pat, StmtId, StmtKind,
    Stop, Tail, TextPiece,
};
use crate::program::{
    ArithOp, CallSite, DeferRange, FreeAt, PlaceRef, Reg, RegCode, RegOp, StopInfo,
};
use crate::syntax::ast::{BinOp, UnOp};
use crate::value::Value;

/// The maximum number of registers in one frame (numbers are `u16`).
pub(crate) const MAX_REGS: u32 = 1 << 16;

/// The register backend.
pub(crate) struct RegBackend {
    /// Does not move values out of local variables.
    pub keep_variables: bool,
}

/// The register-based code of one body, and the information tied to instruction positions.
pub(crate) struct RegOut {
    pub code: RegCode,
    pub lines: Vec<u32>,
    pub stops: Vec<StopInfo>,
    pub calls: Vec<CallSite>,
}

/// The number of registers exceeded the limit ([`MAX_REGS`]).
#[derive(Debug)]
pub(crate) struct TooManyRegisters;

impl super::Backend for RegBackend {
    type Code = RegOut;
    type Error = TooManyRegisters;

    fn lower(&mut self, body: &Body) -> Result<RegOut, TooManyRegisters> {
        let (aliases, alias_stores) = if self.keep_variables {
            Default::default()
        } else {
            super::alias::find(body)
        };
        let mut last_uses = if self.keep_variables {
            crate::base::hash::HashSet::default()
        } else {
            super::last_use::last_uses(body)
        };
        // Variables read through an alias are read by register, so they are never moved out
        if !aliases.is_empty() {
            let read: crate::base::hash::HashSet<u32> =
                aliases.values().flat_map(|&(bs, j)| [bs, j]).collect();
            last_uses.retain(|&e| {
                !matches!(body.ir.exprs[e].kind, crate::ir::ExprKind::Var(PlaceRef::Local(x)) if read.contains(&x))
            });
        }
        let mut g = RegGen {
            ir: &body.ir,
            kinds: &body.kinds,
            aliases,
            alias_stores,
            out: RegOut {
                code: RegCode::default(),
                lines: Vec::new(),
                stops: Vec::new(),
                calls: Vec::new(),
            },
            hash_counts: crate::base::hash::HashMap::default(),
            in_fn: body.in_fn,
            last_uses,
            locals: body.locals,
            next: body.locals,
            max: body.locals,
            loops: Vec::new(),
            looped: false,
            defers: Vec::new(),
            open_defers: Vec::new(),
            defer_runs: Vec::new(),
            landed: 0,
            never: Vec::new(),
            fn_end: None,
        };
        g.body(body);
        g.defer_pads();
        if g.max > MAX_REGS {
            return Err(TooManyRegisters);
        }
        // Only the typed form of the loops of a label reads them
        if g.in_fn || !g.looped {
            g.out.code.frees = Vec::new();
        }
        g.out.code.regs = g.max;
        g.out.code.vars = body.locals;
        Ok(g.out)
    }
}

/// The targets of `break` and `continue` for one loop.
struct LoopTargets {
    top: u32,
    breaks: Vec<usize>,
}

struct RegGen<'a> {
    ir: &'a Ir,
    kinds: &'a [crate::ir::LocalKind],
    /// Local `struct` variables that are read through the element of a list they were bound from (`alias.rs`).
    aliases: crate::base::hash::HashMap<u32, (u32, u32)>,
    /// The statements that bind them (they only check the index).
    alias_stores: crate::base::hash::HashMap<StmtId, u32>,
    out: RegOut,
    /// How many stop points of the body so far have each `hash` (for `StopInfo::nth`).
    hash_counts: crate::base::hash::HashMap<u64, u32>,
    in_fn: bool,
    /// The reads of local variables that move the value out.
    last_uses: crate::base::hash::HashSet<ExprId>,
    /// The number of local variables (registers after these are temporaries).
    locals: u32,
    /// The next temporary register to use.
    next: u32,
    /// The number of registers used.
    max: u32,
    loops: Vec<LoopTargets>,
    /// The body has a loop.
    looped: bool,
    /// The `defer`s of the body, in the order written.
    defers: Vec<DeferRegion>,
    /// The `defer`s whose statement list is being emitted, innermost last.
    open_defers: Vec<usize>,
    /// Where the body of a `defer` (the last number) has begun to run on a way out, from the first position to the second.
    defer_runs: Vec<(u32, u32, usize)>,
    /// The last position that a jump so far goes to. The instructions around it cannot be made into one.
    landed: u32,
    /// Jumps of a `fn` that are never taken. They go to the `return` at its end.
    never: Vec<usize>,
    /// Where that `return` is. Only the bodies of `defer`s come after it.
    fn_end: Option<u32>,
}

/// Where a `defer` is in effect.
struct DeferRegion {
    start: u32,
    end: u32,
    body: Vec<StmtId>,
    /// The `defer` in effect where this one is written.
    parent: Option<usize>,
    line: u32,
}

/// Turns a number into a register number. Numbers over the limit are truncated (code that exceeds the limit is not used).
fn r(x: u32) -> Reg {
    x as Reg
}

impl RegGen<'_> {
    fn emit(&mut self, op: RegOp, line: u32) -> usize {
        self.out.code.ops.push(op);
        self.out.lines.push(line);
        self.out.code.ops.len() - 1
    }

    fn here(&self) -> u32 {
        self.out.code.ops.len() as u32
    }

    /// Sets the target of the jump instruction at position `at` to `to`.
    fn patch(&mut self, at: usize, to: u32) {
        self.landed = self.landed.max(to);
        match &mut self.out.code.ops[at] {
            RegOp::Jump { to: t }
            | RegOp::JumpIfFalse { to: t, .. }
            | RegOp::JumpIfTrue { to: t, .. }
            | RegOp::JumpUnlessLtI { to: t, .. }
            | RegOp::JumpUnlessLeI { to: t, .. }
            | RegOp::JumpUnlessLtIK { to: t, .. }
            | RegOp::JumpUnlessLeIK { to: t, .. }
            | RegOp::JumpUnlessGtIK { to: t, .. }
            | RegOp::JumpUnlessGeIK { to: t, .. }
            | RegOp::JumpUnlessEqIK { to: t, .. }
            | RegOp::JumpUnlessNeIK { to: t, .. }
            | RegOp::ForNext { end: t, .. }
            | RegOp::ForNextAt { end: t, .. }
            | RegOp::ForIter { end: t, .. }
            | RegOp::ForMapNext { end: t, .. }
            | RegOp::ForRange { end: t, .. }
            | RegOp::MatchLit { next: t, .. }
            | RegOp::MatchSome { next: t, .. }
            | RegOp::MatchNone { next: t, .. }
            | RegOp::MatchResult { next: t, .. }
            | RegOp::MatchVariant { next: t, .. }
            | RegOp::MatchKind { next: t, .. } => *t = to,
            other => unreachable!("移り先を直せない命令: {other:?}"),
        }
    }

    fn temps(&mut self, n: usize) -> u32 {
        let first = self.next;
        self.next += n as u32;
        self.max = self.max.max(self.next);
        first
    }

    fn temp(&mut self) -> u32 {
        self.temps(1)
    }

    /// Where to put the value (a new temporary if not specified).
    fn dst(&mut self, want: Option<u32>) -> u32 {
        want.unwrap_or_else(|| self.temp())
    }

    fn konst(&mut self, v: Value) -> crate::base::pool::Idx<Value> {
        self.out.code.consts.push(v)
    }

    // ---- Bodies and statements ----

    fn body(&mut self, body: &Body) {
        self.block(&body.stmts);
        let line = body.line;
        match &body.tail {
            Tail::Return if self.in_fn => {
                let end = self.here();
                for j in core::mem::take(&mut self.never) {
                    self.patch(j, end);
                }
                self.fn_end = Some(end);
                self.emit(RegOp::ReturnFn { src: None }, line);
            }
            Tail::Return => {
                self.emit(RegOp::Return { src: None }, line);
            }
            Tail::End => {
                self.emit(RegOp::End, line);
            }
            Tail::Repl(expr) => {
                let src = expr.map(|e| r(self.expr(e, None)));
                self.emit(RegOp::ReplDone { src }, line);
            }
        }
    }

    fn block(&mut self, ids: &[StmtId]) {
        let open = self.open_defers.len();
        for (i, &id) in ids.iter().enumerate() {
            if !self.open_defers.is_empty() && self.defer_of(id).is_some() {
                self.way_out(&ids[i..]);
                break;
            }
            self.stmt(id);
        }
        if self.open_defers.len() > open {
            self.close_defers(open);
        }
    }

    /// The `defer` in effect that the statement is of the body of.
    fn defer_of(&self, id: StmtId) -> Option<usize> {
        self.open_defers
            .iter()
            .rev()
            .copied()
            .find(|&d| self.defers[d].body.contains(&id))
    }

    /// The rest of a statement list from where the bodies of its `defer`s run: once a body has begun, a flow that ends
    /// goes on to the next `defer`, not to that body again.
    #[inline(never)]
    fn way_out(&mut self, ids: &[StmtId]) {
        let mut run: Option<(u32, usize)> = None;
        for &id in ids {
            if let Some(d) = self.defer_of(id)
                && run.is_none_or(|(_, r)| r != d)
            {
                self.end_run(run);
                run = Some((self.here(), d));
            }
            self.stmt(id);
        }
        self.end_run(run);
    }

    fn end_run(&mut self, run: Option<(u32, usize)>) {
        let end = self.here();
        if let Some((start, d)) = run
            && start < end
        {
            self.defer_runs.push((start, end, d));
        }
    }

    /// The end of the statement list whose `defer`s are those open from `open` (kept out of `block`, which nests deeply).
    #[inline(never)]
    fn close_defers(&mut self, open: usize) {
        let end = self.here();
        for d in self.open_defers.drain(open..) {
            self.defers[d].end = end;
        }
    }

    /// `defer`: its region starts here (the front end puts its body before each way out).
    fn defer_mark(&mut self, body: &[StmtId], line: u32) {
        let parent = self.open_defers.last().copied();
        self.open_defers.push(self.defers.len());
        self.defers.push(DeferRegion {
            start: self.here(),
            end: 0,
            body: body.to_vec(),
            parent,
            line,
        });
    }

    /// The pads that run the `defer`s of a flow that is cancelled or fails, after the code of the body.
    fn defer_pads(&mut self) {
        let Some(last) = self.defers.last() else {
            return;
        };
        // Where a flow goes on when no `defer` of the frame is left
        let none = self.emit(RegOp::DeferEnd, last.line) as u32;
        let mut pads: Vec<u32> = Vec::with_capacity(self.defers.len());
        let mut runs = core::mem::take(&mut self.defer_runs);
        for i in 0..self.defers.len() {
            let start = self.here();
            pads.push(start);
            let body = core::mem::take(&mut self.defers[i].body);
            self.block(&body);
            let to = self.defers[i].parent.map_or(none, |p| pads[p]);
            self.emit(RegOp::Jump { to }, self.defers[i].line);
            runs.push((start, self.here(), i));
        }
        let ranges = &mut self.out.code.defers;
        for (d, &pad) in self.defers.iter().zip(&pads) {
            ranges.push(DeferRange {
                start: d.start,
                end: d.end,
                pad,
            });
        }
        // After the `defer`s: of the ranges that start at one position, the last counts
        for (start, end, d) in runs {
            let pad = self.defers[d].parent.map_or(none, |p| pads[p]);
            ranges.push(DeferRange { start, end, pad });
        }
    }

    // ---- Expressions ----
}
