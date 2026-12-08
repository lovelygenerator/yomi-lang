//! Finds the reads of local variables that can move the value out (the last use of a variable).
//!
//! A read can move when the variable is not read again on any path (a loop going back counts), and no stop point can run
//! after it (a saved frame must hold every variable with its value, unless it is written before that stop). The variable must also be read only once in the
//! expression, because an operand that is only a register of the variable is read when the instruction runs, not when it is
//! evaluated.

use std::collections::{HashMap, HashSet};

use crate::ir::{Body, ExprId, ExprKind, Ir, StmtId, StmtKind, Tail};
use crate::program::PlaceRef;
use crate::syntax::ast::BinOp;

/// A set of local variables.
#[derive(Clone, PartialEq, Eq)]
struct Set(Vec<u64>);

impl Set {
    fn new(n: u32) -> Self {
        Set(vec![0; (n as usize).div_ceil(64)])
    }

    fn insert(&mut self, x: u32) {
        self.0[x as usize / 64] |= 1 << (x % 64);
    }

    fn remove(&mut self, x: u32) {
        self.0[x as usize / 64] &= !(1 << (x % 64));
    }

    fn contains(&self, x: u32) -> bool {
        self.0[x as usize / 64] & (1 << (x % 64)) != 0
    }

    fn fill(&mut self, n: u32) {
        for x in 0..n {
            self.insert(x);
        }
    }

    fn union(&mut self, other: &Set) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a |= *b;
        }
    }
}

/// The state seen from a point of the code.
#[derive(Clone, PartialEq, Eq)]
struct State {
    /// The variables read later.
    live: Set,
    /// The variables that are still the same when a stop point can run later (they are not written before it).
    saved: Set,
}

impl State {
    fn union(&mut self, other: &State) {
        self.live.union(&other.live);
        self.saved.union(&other.saved);
    }

    /// A write to the variable: what it held is not read or saved any more.
    fn kill(&mut self, x: u32) {
        self.live.remove(x);
        self.saved.remove(x);
    }
}

struct LoopState {
    /// The state at `break`.
    exit: State,
    /// The state at `continue`.
    head: State,
}

struct Analysis<'a> {
    ir: &'a Ir,
    locals: u32,
    marking: bool,
    marks: HashSet<ExprId>,
    loops: Vec<LoopState>,
    /// The number of reads of each variable in the expression being analyzed.
    counts: HashMap<u32, u32>,
    /// Variables read by the expressions around the value block, `if` or `match` being analyzed: an instruction outside may
    /// read their registers after it, so they are not moved out inside.
    blocked: Vec<u32>,
    /// The last head state of each loop. The states only grow while the loops around it are being solved, so it is a
    /// lower bound of the next solution; starting from it keeps nested loops from being solved again from scratch on
    /// every pass of the outer loop (which takes time exponential in the depth).
    heads: HashMap<StmtId, State>,
}

/// The reads (`ExprKind::Var` of a local variable) that can move the value out.
pub(super) fn last_uses(body: &Body) -> HashSet<ExprId> {
    if body.ir.movable.is_empty() || matches!(body.tail, Tail::Repl(_)) {
        return HashSet::new();
    }
    let mut a = Analysis {
        ir: &body.ir,
        locals: body.locals,
        marking: true,
        marks: HashSet::new(),
        loops: Vec::new(),
        counts: HashMap::new(),
        blocked: Vec::new(),
        heads: HashMap::new(),
    };
    let end = a.empty();
    a.stmts(&body.stmts, end);
    a.marks
}

impl Analysis<'_> {
    fn empty(&self) -> State {
        State {
            live: Set::new(self.locals),
            saved: Set::new(self.locals),
        }
    }

    fn stmts(&mut self, list: &[StmtId], mut st: State) -> State {
        for &s in list.iter().rev() {
            st = self.stmt(s, st);
        }
        st
    }

    /// Runs `f` until its result stops changing, without marking, then once more with marking.
    fn fixpoint(
        &mut self,
        id: StmtId,
        init: State,
        mut f: impl FnMut(&mut Self, &State) -> State,
    ) -> State {
        let marking = std::mem::replace(&mut self.marking, false);
        let mut head = init;
        if let Some(last) = self.heads.get(&id) {
            head.union(last);
        }
        loop {
            let mut next = f(self, &head);
            next.union(&head);
            if next == head {
                break;
            }
            head = next;
        }
        self.marking = marking;
        self.heads.insert(id, head.clone());
        if marking {
            f(self, &head);
        }
        head
    }

    fn stmt(&mut self, id: StmtId, st: State) -> State {
        let ir = self.ir;
        match &ir.stmts[id].kind {
            StmtKind::Eval(e) => self.root(*e, st),
            StmtKind::Store { place, value } => {
                let mut st = st;
                if let PlaceRef::Local(x) = place {
                    st.kill(*x);
                }
                self.root(*value, st)
            }
            StmtKind::Compound { place, value, .. } => {
                let mut st = st;
                if let PlaceRef::Local(x) = place {
                    st.live.insert(*x);
                }
                self.root(*value, st)
            }
            StmtKind::Mutate {
                place,
                indices,
                operands,
                ..
            } => {
                let mut st = st;
                if let PlaceRef::Local(x) = place {
                    st.live.insert(*x);
                }
                // The indices are evaluated first, then the operands. They are one expression for counting.
                let all: Vec<ExprId> = indices.iter().chain(operands).copied().collect();
                self.roots(&all, st)
            }
            StmtKind::If { arms, else_body } => {
                let mut next = self.stmts(else_body, st.clone());
                for arm in arms.iter().rev() {
                    let mut merged = self.stmts(&arm.body, st.clone());
                    merged.union(&next);
                    next = self.root(arm.cond, merged);
                }
                next
            }
            StmtKind::IfChain {
                terms,
                body,
                else_body,
            } => {
                let fail = self.stmts(else_body, st.clone());
                let pass = self.stmts(body, st);
                self.terms(terms, pass, fail)
            }
            StmtKind::WhileChain { terms, body } => {
                let after = st;
                let step = |a: &mut Self, head: &State| {
                    a.loops.push(LoopState {
                        exit: after.clone(),
                        head: head.clone(),
                    });
                    let b = a.stmts(body, head.clone());
                    a.loops.pop();
                    a.terms(terms, b, after.clone())
                };
                self.fixpoint(id, after.clone(), step)
            }
            StmtKind::While { cond, body } => {
                let after = st;
                let step = |a: &mut Self, head: &State| {
                    a.loops.push(LoopState {
                        exit: after.clone(),
                        head: head.clone(),
                    });
                    let mut b = a.stmts(body, head.clone());
                    a.loops.pop();
                    b.union(&after);
                    a.root(*cond, b)
                };
                self.fixpoint(id, after.clone(), step)
            }
            StmtKind::For {
                iter,
                var,
                key,
                kind,
                body,
                ..
            } => {
                let after = st;
                let step = |a: &mut Self, head: &State| {
                    a.loops.push(LoopState {
                        exit: after.clone(),
                        head: head.clone(),
                    });
                    let mut b = a.stmts(body, head.clone());
                    a.loops.pop();
                    b.kill(*var);
                    if let Some(k) = key {
                        b.kill(*k);
                    }
                    b.union(&after);
                    b
                };
                let head = self.fixpoint(id, after.clone(), step);
                let mut roots = vec![*iter];
                if let crate::ir::ForKind::Range { end } = kind {
                    roots.push(*end);
                }
                self.roots(&roots, head)
            }
            StmtKind::Match { scrutinee, arms } => {
                let mut merged = st.clone();
                for arm in arms.iter().rev() {
                    let mut b = self.stmts(&arm.body, st.clone());
                    // A failing guard goes on to the later arms, so what they read is still alive at the guard
                    if let Some(g) = arm.guard {
                        b.union(&merged);
                        b = self.root(g, b);
                    }
                    let mut slots = Vec::new();
                    arm.pat.binds(&mut slots);
                    for local in slots {
                        b.kill(local);
                    }
                    merged.union(&b);
                    // The patterns of this arm and of the ones before it read the subject again
                    if let ExprKind::Var(PlaceRef::Local(x)) = ir.exprs[*scrutinee].kind {
                        merged.live.insert(x);
                    }
                }
                self.root(*scrutinee, merged)
            }
            StmtKind::Choice(choice) => {
                let mut merged = st.clone();
                for opt in &choice.options {
                    let b = self.stmts(&opt.body, st.clone());
                    merged.union(&b);
                }
                merged.saved.fill(self.locals);
                for opt in choice.options.iter().rev() {
                    merged = self.root(opt.text, merged);
                    if let Some(c) = opt.cond {
                        merged = self.root(c, merged);
                    }
                }
                merged
            }
            StmtKind::Break => self
                .loops
                .last()
                .map_or_else(|| self.empty(), |l| l.exit.clone()),
            StmtKind::Continue => self
                .loops
                .last()
                .map_or_else(|| self.empty(), |l| l.head.clone()),
            StmtKind::JumpLabel(_) | StmtKind::End => self.empty(),
            // The caller's block runs here and can stop
            StmtKind::Yield { args, .. } => {
                let mut st = st;
                st.saved.fill(self.locals);
                self.roots(args, st)
            }
            StmtKind::Return(e) => {
                let st = self.empty();
                match e {
                    Some(e) => self.root(*e, st),
                    None => st,
                }
            }
        }
    }

    /// Analyzes expressions that are evaluated in this order as one unit.
    fn roots(&mut self, list: &[ExprId], mut st: State) -> State {
        let saved = std::mem::take(&mut self.counts);
        for &e in list {
            self.count(e);
        }
        for &e in list.iter().rev() {
            st = self.expr(e, st);
        }
        self.counts = saved;
        st
    }

    fn root(&mut self, e: ExprId, st: State) -> State {
        self.roots(&[e], st)
    }

    fn count(&mut self, e: ExprId) {
        if let ExprKind::Var(PlaceRef::Local(x)) = &self.ir.exprs[e].kind {
            *self.counts.entry(*x).or_insert(0) += 1;
        }
        for c in children(&self.ir.exprs[e].kind) {
            self.count(c);
        }
    }

    fn expr(&mut self, e: ExprId, mut st: State) -> State {
        let ir = self.ir;
        match &ir.exprs[e].kind {
            ExprKind::Var(PlaceRef::Local(x)) => {
                if self.marking
                    && ir.movable.contains(&e)
                    && !st.saved.contains(*x)
                    && !st.live.contains(*x)
                    && self.counts.get(x) == Some(&1)
                    && !self.blocked.contains(x)
                {
                    self.marks.insert(e);
                }
                st.live.insert(*x);
                st
            }
            ExprKind::Binary {
                op: BinOp::And | BinOp::Or,
                lhs,
                rhs,
                ..
            } => {
                // The right side may be skipped
                let mut r = self.expr(*rhs, st.clone());
                r.union(&st);
                self.expr(*lhs, r)
            }
            // The parts inside are analyzed as expressions of their own
            ExprKind::Block { .. }
            | ExprKind::If { .. }
            | ExprKind::IfChain { .. }
            | ExprKind::Match { .. } => {
                let n = self.blocked.len();
                self.blocked.extend(self.counts.keys().copied());
                let st = self.flow(e, st);
                self.blocked.truncate(n);
                st
            }
            ExprKind::Stop(_) | ExprKind::CallLabel { .. } => {
                st.saved.fill(self.locals);
                // The block of the call runs any number of times during the call; it is analyzed twice so that what it
                // reads in a later run is alive in an earlier one (nothing moves: a stop can follow)
                if let ExprKind::CallLabel { block: Some(b), .. } = &ir.exprs[e].kind {
                    let marking = std::mem::replace(&mut self.marking, false);
                    let once = self.stmts(&b.body, st.clone());
                    let mut again = st.clone();
                    again.union(&once);
                    let twice = self.stmts(&b.body, again);
                    self.marking = marking;
                    st.union(&twice);
                }
                for c in children(&ir.exprs[e].kind).into_iter().rev() {
                    st = self.expr(c, st);
                }
                st
            }
            ExprKind::RefArg { place, indices, .. } => {
                if let PlaceRef::Local(x) = place {
                    st.live.insert(*x);
                }
                for &c in indices.iter().rev() {
                    st = self.expr(c, st);
                }
                st
            }
            kind => {
                // A place passed with `&mut` is used by the call, after every argument
                for c in children(kind) {
                    if let ExprKind::RefArg {
                        place: PlaceRef::Local(x),
                        ..
                    } = ir.exprs[c].kind
                    {
                        st.live.insert(x);
                    }
                }
                for c in children(kind).into_iter().rev() {
                    st = self.expr(c, st);
                }
                st
            }
        }
    }
}

impl Analysis<'_> {
    /// The state before the terms of a condition, given the state where it passes and where it fails (any term can fail).
    fn terms(&mut self, terms: &[crate::ir::CondTerm], pass: State, fail: State) -> State {
        let ir = self.ir;
        let mut next = pass;
        for t in terms.iter().rev() {
            next = match t {
                crate::ir::CondTerm::Bool(c) => {
                    next.union(&fail);
                    self.root(*c, next)
                }
                crate::ir::CondTerm::Let { scrutinee, pat } => {
                    let mut slots = Vec::new();
                    pat.binds(&mut slots);
                    for local in slots {
                        next.kill(local);
                    }
                    next.union(&fail);
                    // The pattern reads the subject
                    if let ExprKind::Var(PlaceRef::Local(x)) = ir.exprs[*scrutinee].kind {
                        next.live.insert(x);
                    }
                    self.root(*scrutinee, next)
                }
            };
        }
        next
    }

    fn flow(&mut self, e: ExprId, st: State) -> State {
        let ir = self.ir;
        match &ir.exprs[e].kind {
            ExprKind::Block { stmts, value } => {
                let st = self.root(*value, st);
                self.stmts(stmts, st)
            }
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => {
                let mut t = self.root(*then, st.clone());
                let o = self.root(*otherwise, st);
                t.union(&o);
                self.root(*cond, t)
            }
            ExprKind::IfChain {
                terms,
                then,
                otherwise,
            } => {
                let t = self.root(*then, st.clone());
                let o = self.root(*otherwise, st);
                self.terms(terms, t, o)
            }
            ExprKind::Match { scrutinee, arms } => {
                let mut merged = st.clone();
                for arm in arms.iter().rev() {
                    let mut b = self.root(arm.value, st.clone());
                    if let Some(g) = arm.guard {
                        b.union(&merged);
                        b = self.root(g, b);
                    }
                    let mut slots = Vec::new();
                    arm.pat.binds(&mut slots);
                    for local in slots {
                        b.kill(local);
                    }
                    merged.union(&b);
                    // The patterns of this arm and of the ones before it read the subject again
                    if let ExprKind::Var(PlaceRef::Local(x)) = ir.exprs[*scrutinee].kind {
                        merged.live.insert(x);
                    }
                }
                self.root(*scrutinee, merged)
            }
            _ => st,
        }
    }
}

/// The operands of an expression, in the order they are evaluated (not those of a value block, `if` or `match`, which
/// [`Analysis::flow`] follows).
fn children(kind: &ExprKind) -> Vec<ExprId> {
    use crate::ir::TextPiece;
    match kind {
        ExprKind::Error
        | ExprKind::Const(_)
        | ExprKind::Var(_)
        | ExprKind::Taken
        | ExprKind::Block { .. }
        | ExprKind::If { .. }
        | ExprKind::IfChain { .. }
        | ExprKind::Match { .. } => Vec::new(),
        ExprKind::Field { base, .. }
        | ExprKind::IdField { base, .. }
        | ExprKind::MapField { list: base, .. } => vec![*base],
        ExprKind::Unary { operand, .. } => vec![*operand],
        ExprKind::Binary { lhs, rhs, .. } => vec![*lhs, *rhs],
        ExprKind::List(v) | ExprKind::Tuple(v) => v.clone(),
        ExprKind::Map(pairs) => pairs.iter().flat_map(|&(k, v)| [k, v]).collect(),
        ExprKind::Some(e)
        | ExprKind::Try(e)
        | ExprKind::TryResult(e)
        | ExprKind::Result { value: e, .. }
        | ExprKind::CheckDepth { expr: e, .. } => vec![*e],
        ExprKind::Struct { fields, base, .. } => fields.iter().copied().chain(*base).collect(),
        ExprKind::Enum { args, .. }
        | ExprKind::Builtin { args, .. }
        | ExprKind::CallFn { args, .. }
        | ExprKind::CallTrait { args, .. }
        | ExprKind::CallLabel { args, .. }
        | ExprKind::CallQuery { args, .. }
        | ExprKind::CallEffect { args, .. } => args.clone(),
        ExprKind::Index { base, index } => vec![*base, *index],
        ExprKind::Method { base, args, .. } => {
            std::iter::once(*base).chain(args.iter().copied()).collect()
        }
        ExprKind::Text { parts, .. } => parts
            .iter()
            .filter_map(|p| match p {
                TextPiece::Interp { expr, .. } => Some(*expr),
                TextPiece::Lit(_) => None,
            })
            .collect(),
        ExprKind::CallValue { callee, args } => std::iter::once(*callee)
            .chain(args.iter().copied())
            .collect(),
        ExprKind::MakeFn { captures, .. } => captures.clone(),
        ExprKind::Stop(stop) => stop.args.iter().map(|a| a.expr).collect(),
        ExprKind::RefArg { indices, .. } => indices.clone(),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Registry, compile_modules};

    #[test]
    fn deeply_nested_loops_compile_in_reasonable_time() {
        // Solving each loop again for every pass of the loops around it took time exponential in the depth
        let mut src = String::from("label start {\n  let s = \"a\"\n  let i = 0\n");
        for d in 0..60 {
            if d % 2 == 0 {
                src.push_str(&format!("  for v{d} in [1] {{\n"));
            } else {
                src.push_str("  while i < 1 {\n");
            }
        }
        src.push_str("  let t = s\n  i = i + 1\n  let u = t\n");
        src.push_str(&"  }\n".repeat(60));
        src.push_str("}\n");
        let start = std::time::Instant::now();
        assert!(compile_modules(&[("main", &src)], &Registry::new()).is_ok());
        assert!(start.elapsed() < std::time::Duration::from_secs(10));
    }
}
