//! Finds `struct` variables bound from an element of a list (`let b = bs[j]`) that are only read through their fields, so
//! that the fields can be read from the element in place instead of copying it into the variable.
//!
//! The variable `b` qualifies when, in a `fn` body:
//!
//! - it is written once, by a statement `b = bs[j]` where `bs` is a `list` variable and `j` a variable;
//! - every read of it is the base of a field access;
//! - `bs` is never written in the body;
//! - `j` is never written, or only as the variable of one `for` whose body holds the statement that binds `b`.
//!
//! Then `bs` and `j` hold the same values wherever `b` is read (`b` is read only after its statement, within the same pass of
//! the `for`).

use crate::prelude::*;

use crate::base::hash::HashMap;

use crate::ir::{Body, CondTerm, ExprKind, LocalKind, Pat, StmtId, StmtKind};
use crate::program::PlaceRef;

/// `b` → (`bs`, `j`), and the statements that bind them.
pub(super) fn find(body: &Body) -> (HashMap<u32, (u32, u32)>, HashMap<StmtId, u32>) {
    let none = (HashMap::default(), HashMap::default());
    if !body.in_fn {
        return none;
    }
    let ir = &body.ir;
    let n = body.locals as usize;
    let mut writes = vec![0u32; n];
    let mut for_write: Vec<Option<StmtId>> = vec![None; n];
    let mut write = |x: u32, writes: &mut Vec<u32>| {
        if let Some(w) = writes.get_mut(x as usize) {
            *w += 1;
        }
    };
    let pat_writes = |p: &Pat, writes: &mut Vec<u32>, write: &mut dyn FnMut(u32, &mut Vec<u32>)| {
        let mut out = Vec::new();
        p.binds(&mut out);
        out.into_iter().for_each(|x| write(x, writes));
    };
    let mut candidates: Vec<(StmtId, u32, u32, u32)> = Vec::new();
    for (id, stmt) in ir.stmts.iter_enumerated() {
        match &stmt.kind {
            StmtKind::Store {
                place: PlaceRef::Local(b),
                value,
            } => {
                write(*b, &mut writes);
                if let ExprKind::Index { base, index } = ir.exprs[*value].kind
                    && let ExprKind::Var(PlaceRef::Local(bs)) = ir.exprs[base].kind
                    && let ExprKind::Var(PlaceRef::Local(j)) = ir.exprs[index].kind
                {
                    candidates.push((id, *b, bs, j));
                }
            }
            StmtKind::Compound {
                place: PlaceRef::Local(x),
                ..
            }
            | StmtKind::Mutate {
                place: PlaceRef::Local(x),
                ..
            } => write(*x, &mut writes),
            StmtKind::For {
                list,
                idx,
                var,
                key,
                ..
            } => {
                for x in [*list, *idx, *var].into_iter().chain(*key) {
                    write(x, &mut writes);
                    if let Some(f) = for_write.get_mut(x as usize) {
                        *f = Some(id);
                    }
                }
            }
            StmtKind::Match { arms, .. } => {
                for a in arms {
                    pat_writes(&a.pat, &mut writes, &mut write);
                }
            }
            StmtKind::Select(sel) => {
                for a in &sel.arms {
                    if let Some(p) = &a.pat {
                        pat_writes(p, &mut writes, &mut write);
                    }
                }
            }
            StmtKind::IfChain { terms, .. } | StmtKind::WhileChain { terms, .. } => {
                for t in terms {
                    if let CondTerm::Let { pat, .. } = t {
                        pat_writes(pat, &mut writes, &mut write);
                    }
                }
            }
            _ => {}
        }
    }
    // Reads of a local that are not the base of a field
    let mut field_bases = vec![false; ir.exprs.len()];
    let mut other_reads = vec![0u32; n];
    for (_, e) in ir.exprs.iter_enumerated() {
        match &e.kind {
            ExprKind::Field { base, .. } => field_bases[base.index()] = true,
            ExprKind::Match { arms, .. } => {
                for a in arms {
                    pat_writes(&a.pat, &mut writes, &mut write);
                }
            }
            ExprKind::IfChain { terms, .. } => {
                for t in terms {
                    if let CondTerm::Let { pat, .. } = t {
                        pat_writes(pat, &mut writes, &mut write);
                    }
                }
            }
            ExprKind::CallLabel { block: Some(b), .. } => {
                b.params.iter().for_each(|&x| write(x, &mut writes));
            }
            ExprKind::RefArg {
                place: PlaceRef::Local(x),
                ..
            } => write(*x, &mut writes),
            _ => {}
        }
    }
    for (id, e) in ir.exprs.iter_enumerated() {
        if let ExprKind::Var(PlaceRef::Local(x)) = e.kind
            && !field_bases[id.index()]
            && let Some(r) = other_reads.get_mut(x as usize)
        {
            *r += 1;
        }
    }
    let kind = |x: u32| body.kinds.get(x as usize).copied();
    let mut aliases = HashMap::default();
    let mut stores = HashMap::default();
    for (store, b, bs, j) in candidates {
        let (bu, bsu, ju) = (b as usize, bs as usize, j as usize);
        if bu >= n || bsu >= n || ju >= n || b == bs || b == j {
            continue;
        }
        let j_ok = writes[ju] == 0
            || (writes[ju] == 1 && for_write[ju].is_some_and(|f| encloses(body, f, store)));
        if kind(b) == Some(LocalKind::Struct)
            && kind(bs) == Some(LocalKind::List)
            && writes[bu] == 1
            && other_reads[bu] == 0
            && writes[bsu] == 0
            && j_ok
        {
            aliases.insert(b, (bs, j));
            stores.insert(store, b);
        }
    }
    (aliases, stores)
}

/// Whether the body of the `for` statement `f` holds the statement `s` (through nested statement lists).
fn encloses(body: &Body, f: StmtId, s: StmtId) -> bool {
    let StmtKind::For { body: list, .. } = &body.ir.stmts[f].kind else {
        return false;
    };
    holds(body, list, s)
}

fn holds(body: &Body, list: &[StmtId], s: StmtId) -> bool {
    list.iter().any(|&id| {
        id == s
            || match &body.ir.stmts[id].kind {
                StmtKind::If { arms, else_body } => {
                    arms.iter().any(|a| holds(body, &a.body, s)) || holds(body, else_body, s)
                }
                StmtKind::IfChain {
                    body: b, else_body, ..
                } => holds(body, b, s) || holds(body, else_body, s),
                StmtKind::While { body: b, .. }
                | StmtKind::WhileChain { body: b, .. }
                | StmtKind::For { body: b, .. } => holds(body, b, s),
                StmtKind::Match { arms, .. } => arms.iter().any(|a| holds(body, &a.body, s)),
                StmtKind::Select(sel) => {
                    sel.arms.iter().any(|a| holds(body, &a.body, s))
                        || sel.else_body.as_ref().is_some_and(|eb| holds(body, eb, s))
                }
                _ => false,
            }
    })
}
