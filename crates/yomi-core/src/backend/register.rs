//! The register backend: turns the IR into register-based instructions ([`RegOp`]).
//!
//! Registers are the local variables (the first `locals`) followed by temporaries. Temporaries are reset to their starting
//! position for each statement, so they do not live across statements (`call` cannot be written in the middle of an
//! expression, so at a `call` or a stop point, temporaries are no longer in use). Sequences of values such as arguments
//! and elements are placed in consecutive temporaries.

mod access;
mod binary;
mod control;
mod expr;
mod jumps;
mod stmt;
#[cfg(test)]
mod tests;
mod text;

use crate::ir::{
    Body, Builtin, Choice, ExprId, ExprKind, ForKind, Ir, Method, Operand, Pat, StmtId, StmtKind,
    Stop, Tail, TextPiece,
};
use crate::program::{ArithOp, CallSite, PlaceRef, Reg, RegCode, RegOp, StopInfo};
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
            std::collections::HashSet::new()
        } else {
            super::last_use::last_uses(body)
        };
        // Variables read through an alias are read by register, so they are never moved out
        if !aliases.is_empty() {
            let read: std::collections::HashSet<u32> =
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
            hash_counts: std::collections::HashMap::new(),
            in_fn: body.in_fn,
            last_uses,
            locals: body.locals,
            next: body.locals,
            max: body.locals,
            loops: Vec::new(),
        };
        g.body(body);
        if g.max > MAX_REGS {
            return Err(TooManyRegisters);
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
    aliases: std::collections::HashMap<u32, (u32, u32)>,
    /// The statements that bind them (they only check the index).
    alias_stores: std::collections::HashMap<StmtId, u32>,
    out: RegOut,
    /// How many stop points of the body so far have each `hash` (for `StopInfo::nth`).
    hash_counts: std::collections::HashMap<u64, u32>,
    in_fn: bool,
    /// The reads of local variables that move the value out.
    last_uses: std::collections::HashSet<ExprId>,
    /// The number of local variables (registers after these are temporaries).
    locals: u32,
    /// The next temporary register to use.
    next: u32,
    /// The number of registers used.
    max: u32,
    loops: Vec<LoopTargets>,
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
        for &id in ids {
            self.stmt(id);
        }
    }

    // ---- Expressions ----
}
