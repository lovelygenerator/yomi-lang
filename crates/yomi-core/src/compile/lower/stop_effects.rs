//! Marks the stop points whose arguments change a module variable, a channel or a flow while they are computed
//! (`StopInfo::fn_args`): a load must not compute them again. Changes of local variables are found while compiling
//! (`Compiler::stmt_rewrites`).

use crate::prelude::*;

use alloc::sync::Arc;

use crate::program::{ChanOp, FnCode, PlaceRef, Program, RegCode, RegOp};
use crate::value::Value;

/// Runs before the calls of small `fn`s are expanded, so that the instructions of the arguments are in one range.
pub(in crate::compile) fn mark(program: &mut Program) {
    let effects = fns_with_effects(program);
    let dispatch = &program.trait_dispatch;
    for label in &mut program.labels {
        let changes: Vec<bool> = label
            .stops
            .iter()
            .map(|s| {
                let ops = &label.reg.ops[s.args_pc as usize..s.pc as usize];
                ops.iter()
                    .any(|op| changes(op, &label.reg, &effects, dispatch))
            })
            .collect();
        if changes.contains(&true) {
            for (s, c) in Arc::make_mut(label).stops.iter_mut().zip(changes) {
                s.fn_args |= c;
            }
        }
    }
}

/// For each `fn`, whether calling it changes a channel or a flow (a `fn` cannot assign module variables).
fn fns_with_effects(program: &Program) -> Vec<bool> {
    let mut effects = vec![false; program.fns.len()];
    let has = |f: &FnCode, effects: &[bool]| {
        f.reg
            .ops
            .iter()
            .any(|op| changes(op, &f.reg, effects, &program.trait_dispatch))
    };
    loop {
        let mut more = false;
        for (i, f) in program.fns.iter().enumerate() {
            if !effects[i] && has(f, &effects) {
                effects[i] = true;
                more = true;
            }
        }
        if !more {
            return effects;
        }
    }
}

fn changes(
    op: &RegOp,
    code: &RegCode,
    effects: &[bool],
    dispatch: &[crate::base::hash::HashMap<String, u32>],
) -> bool {
    match op {
        RegOp::StoreGlobal { .. }
        | RegOp::StoreHost { .. }
        | RegOp::Mutate {
            place: PlaceRef::Global(_) | PlaceRef::Host(_),
            ..
        }
        | RegOp::PushRef {
            place: PlaceRef::Global(_) | PlaceRef::Host(_),
            ..
        }
        | RegOp::ChannelNew { .. }
        | RegOp::FiberCancel { .. }
        | RegOp::ChannelOp {
            op: ChanOp::TrySend | ChanOp::Subscribe | ChanOp::Close | ChanOp::TryRecv,
            ..
        } => true,
        RegOp::CallFn { f, .. } | RegOp::MakeFn { f, .. } => effects[*f as usize],
        RegOp::CallTrait { slot, .. } => dispatch[(*slot & !crate::program::BY_SELF) as usize]
            .values()
            .any(|f| effects[*f as usize]),
        RegOp::Const { k, .. } => {
            matches!(&code.consts[*k], Value::Fn(f) if effects[f.f as usize])
        }
        _ => false,
    }
}
