//! Finds the reads of local variables that can move the value out (the last use of a variable).
//!
//! A read can move when the variable is not read again on any path (a loop going back counts), and no stop point can run
//! after it (a saved frame must hold every variable with its value, unless it is written before that stop). The variable must also be read only once in the
//! expression, because an operand that is only a register of the variable is read when the instruction runs, not when it is
//! evaluated.

use crate::prelude::*;

use crate::base::hash::{HashMap, HashSet};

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
    /// What to look at besides the moves ([`live_after_writes`]).
    watch: Option<Watch<'a>>,
    /// What to look at for the places where a flow can wait ([`live_at_stops`]).
    stops: Option<Stops>,
}

/// The result of [`live_at_stops`], and what is needed for it.
#[derive(Default)]
struct Stops {
    /// By number (`StopInfo::fn_seq`, `CallSite::fn_seq`).
    found: HashMap<u32, Set>,
    /// What the `defer`s in effect read, innermost last (each with those around it): a flow that is waiting can be cancelled.
    defers: Vec<Set>,
}

/// The variables that get a new meaning when an expression has been evaluated, or when another variable is written.
#[derive(Clone, Copy)]
pub(crate) struct Renewed<'a> {
    pub(crate) by_expr: &'a HashMap<ExprId, Vec<u32>>,
    pub(crate) by_var: &'a HashMap<u32, Vec<u32>>,
}

/// The input and the result of [`live_after_writes`].
struct Watch<'a> {
    /// Variables of which a change in place is not a read.
    copies: &'a HashSet<u32>,
    renewed: Renewed<'a>,
    found: HashMap<Write, Set>,
}

/// A write to a place: a statement, or an argument passed with `&mut`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Write {
    Stmt(StmtId),
    Arg(ExprId),
}

/// For each write of a body, the variables that may be read after it (of those in `among`).
pub(crate) fn live_after_writes(
    ir: &Ir,
    (stmts, last): (&[StmtId], Option<ExprId>),
    locals: u32,
    among: &[u32],
    copies: &HashSet<u32>,
    renewed: Renewed<'_>,
) -> Vec<(Write, Vec<u32>)> {
    let mut a = Analysis {
        ir,
        locals,
        marking: false,
        marks: HashSet::default(),
        loops: Vec::new(),
        counts: HashMap::default(),
        blocked: Vec::new(),
        heads: HashMap::default(),
        watch: Some(Watch {
            copies,
            renewed,
            found: HashMap::default(),
        }),
        stops: None,
    };
    let mut end = a.empty();
    if let Some(e) = last {
        end = a.root(e, end);
    }
    a.stmts(stmts, end);
    let mut out: Vec<(Write, Vec<u32>)> = a
        .watch
        .map(|w| w.found)
        .unwrap_or_default()
        .into_iter()
        .map(|(w, live)| {
            (
                w,
                among
                    .iter()
                    .copied()
                    .filter(|x| live.contains(*x))
                    .collect(),
            )
        })
        .collect();
    out.sort_by_key(|(w, _)| match w {
        Write::Stmt(id) => (0, id.index()),
        Write::Arg(id) => (1, id.index()),
    });
    out
}

/// The reads (`ExprKind::Var` of a local variable) that can move the value out.
pub(super) fn last_uses(body: &Body) -> HashSet<ExprId> {
    if body.ir.movable.is_empty() || matches!(body.tail, Tail::Repl(_)) {
        return HashSet::default();
    }
    let mut a = Analysis {
        ir: &body.ir,
        locals: body.locals,
        marking: true,
        marks: HashSet::default(),
        loops: Vec::new(),
        counts: HashMap::default(),
        blocked: Vec::new(),
        heads: HashMap::default(),
        watch: None,
        stops: None,
    };
    let end = a.empty();
    a.stmts(&body.stmts, end);
    a.marks
}

/// For each stop point and call site of a body (`StopInfo::fn_seq`, `CallSite::fn_seq`), the local variables that may be read
/// before they are written when a flow goes on from there: from the arguments on for a stop point (a load computes them
/// again), after the call for the others.
pub(crate) fn live_at_stops(body: &Body) -> HashMap<u32, Vec<u32>> {
    let mut a = Analysis {
        ir: &body.ir,
        locals: body.locals,
        marking: false,
        marks: HashSet::default(),
        loops: Vec::new(),
        counts: HashMap::default(),
        blocked: Vec::new(),
        heads: HashMap::default(),
        watch: None,
        stops: Some(Stops::default()),
    };
    let mut end = a.empty();
    if let Tail::Repl(Some(e)) = body.tail {
        end = a.root(e, end);
    }
    a.stmts(&body.stmts, end);
    let slots = |s: Set| (0..body.locals).filter(|x| s.contains(*x)).collect();
    let found = a.stops.unwrap_or_default().found;
    found.into_iter().map(|(k, s)| (k, slots(s))).collect()
}

impl Analysis<'_> {
    fn note_stop(&mut self, seq: u32, st: &State) {
        if let Some(stops) = &mut self.stops {
            let none = Set::new(self.locals);
            let at = stops.found.entry(seq).or_insert(none);
            at.union(&st.live);
            if let Some(d) = stops.defers.last() {
                at.union(d);
            }
        }
    }

    /// [`Analysis::stmts`] of a list with `defer`s, when looking for the places where a flow can wait.
    fn stmts_with_defers(&mut self, list: &[StmtId], mut st: State) -> State {
        let ir = self.ir;
        let around = self.stops.as_ref().map_or(0, |s| s.defers.len());
        for &s in list {
            if let StmtKind::Defer(body) = &ir.stmts[s].kind {
                let mut out = self.empty();
                if let Some(d) = self.stops.as_ref().and_then(|s| s.defers.last()) {
                    out.live = d.clone();
                }
                let read = self.stmts(body, out).live;
                self.stops.as_mut().expect("調べている").defers.push(read);
            }
        }
        for &s in list.iter().rev() {
            if let StmtKind::Defer(_) = &ir.stmts[s].kind {
                self.stops.as_mut().expect("調べている").defers.pop();
            }
            st = self.stmt(s, st);
        }
        debug_assert_eq!(self.stops.as_ref().map_or(0, |s| s.defers.len()), around);
        st
    }

    fn empty(&self) -> State {
        State {
            live: Set::new(self.locals),
            saved: Set::new(self.locals),
        }
    }

    /// Records what is alive after a write.
    fn note_write(&mut self, w: Write, st: &State) {
        if let Some(watch) = &mut self.watch {
            watch
                .found
                .entry(w)
                .and_modify(|s| s.union(&st.live))
                .or_insert_with(|| st.live.clone());
        }
    }

    /// A change in place reads the variable, unless it is a copy being watched.
    fn change(&self, x: u32, st: &mut State) {
        if !self.watch.as_ref().is_some_and(|w| w.copies.contains(&x)) {
            st.live.insert(x);
        }
    }

    /// A write to the whole of a variable, and to the names that depend on it.
    fn kill_var(&self, x: u32, st: &mut State) {
        st.kill(x);
        if let Some(names) = self.watch.as_ref().and_then(|w| w.renewed.by_var.get(&x)) {
            names.iter().for_each(|n| st.kill(*n));
        }
    }

    fn stmts(&mut self, list: &[StmtId], mut st: State) -> State {
        let is_defer = |s: &StmtId| matches!(self.ir.stmts[*s].kind, StmtKind::Defer(_));
        if self.stops.is_some() && list.iter().any(is_defer) {
            return self.stmts_with_defers(list, st);
        }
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
        let marking = core::mem::replace(&mut self.marking, false);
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
        let kind = &ir.stmts[id].kind;
        if matches!(
            kind,
            StmtKind::Store { .. } | StmtKind::Compound { .. } | StmtKind::Mutate { .. }
        ) {
            self.note_write(Write::Stmt(id), &st);
        }
        match kind {
            StmtKind::Eval(e) => self.root(*e, st),
            StmtKind::Store { place, value } => {
                let mut st = st;
                if let PlaceRef::Local(x) = place {
                    self.kill_var(*x, &mut st);
                }
                self.root(*value, st)
            }
            StmtKind::Compound { place, value, .. } => {
                let mut st = st;
                if let PlaceRef::Local(x) = place {
                    self.change(*x, &mut st);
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
                    self.change(*x, &mut st);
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
                list,
                idx,
            } => {
                let after = st;
                let step = |a: &mut Self, head: &State| {
                    let mut head = head.clone();
                    // The loop itself reads them to go on
                    if a.stops.is_some() {
                        head.live.insert(*list);
                        head.live.insert(*idx);
                    }
                    a.loops.push(LoopState {
                        exit: after.clone(),
                        head: head.clone(),
                    });
                    let mut b = a.stmts(body, head.clone());
                    a.loops.pop();
                    a.kill_var(*var, &mut b);
                    if let Some(k) = key {
                        b.kill(*k);
                    }
                    b.union(&after);
                    b
                };
                let mut head = self.fixpoint(id, after.clone(), step);
                head.live.remove(*list);
                head.live.remove(*idx);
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
            StmtKind::Select(sel) => {
                let mut merged = st.clone();
                if let Some(eb) = &sel.else_body {
                    merged.union(&self.stmts(eb, st.clone()));
                }
                for arm in &sel.arms {
                    let mut b = self.stmts(&arm.body, st.clone());
                    if let Some(pat) = &arm.pat {
                        let mut slots = Vec::new();
                        pat.binds(&mut slots);
                        for local in slots {
                            b.kill(local);
                        }
                    }
                    merged.union(&b);
                }
                merged.saved.fill(self.locals);
                self.note_stop(sel.fn_seq, &merged);
                self.roots(&sel.targets, merged)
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
                self.note_stop(choice.info.fn_seq, &merged);
                merged
            }
            StmtKind::Break(outer) => self
                .loops
                .len()
                .checked_sub(1 + *outer as usize)
                .and_then(|i| self.loops.get(i))
                .map_or_else(|| self.empty(), |l| l.exit.clone()),
            StmtKind::Continue(outer) => self
                .loops
                .len()
                .checked_sub(1 + *outer as usize)
                .and_then(|i| self.loops.get(i))
                .map_or_else(|| self.empty(), |l| l.head.clone()),
            StmtKind::JumpLabel(_) | StmtKind::End => self.empty(),
            // Emits nothing here (its body is put again at each way out)
            StmtKind::Defer(_) | StmtKind::ScopeEnter | StmtKind::ScopeExit => st,
            // The caller's block runs here and can stop
            StmtKind::Yield { args, fn_seq, .. } => {
                let mut st = st;
                st.saved.fill(self.locals);
                self.note_stop(*fn_seq, &st);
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
        let saved = core::mem::take(&mut self.counts);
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
        if let Some(names) = self.watch.as_ref().and_then(|w| w.renewed.by_expr.get(&e)) {
            names.iter().for_each(|n| st.kill(*n));
        }
        // What a `?` runs before it returns
        if (self.watch.is_some() || self.stops.is_some())
            && let Some(body) = ir.try_defers.get(&e)
        {
            let end = self.empty();
            let early = self.stmts(body, end);
            st.union(&early);
        }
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
            ExprKind::Block { .. }
            | ExprKind::If { .. }
            | ExprKind::IfChain { .. }
            | ExprKind::Match { .. }
            | ExprKind::Stop(_)
            | ExprKind::CallLabel { .. }
            | ExprKind::Join { .. }
            | ExprKind::ChannelSend { .. }
            | ExprKind::JoinNext { .. }
            | ExprKind::RefArg { .. } => self.flow_or_stop(e, st),
            kind => {
                // A place passed with `&mut` is used by the call, after every argument
                if self.watch.is_some() {
                    for c in children(kind) {
                        if matches!(ir.exprs[c].kind, ExprKind::RefArg { .. }) {
                            self.note_write(Write::Arg(c), &st);
                        }
                    }
                }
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

    /// The kinds that are not operands in a row. Apart from `expr`, which is on the stack once per nesting level.
    #[inline(never)]
    fn flow_or_stop(&mut self, e: ExprId, mut st: State) -> State {
        let ir = self.ir;
        match &ir.exprs[e].kind {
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
            ExprKind::Stop(_)
            | ExprKind::CallLabel { .. }
            | ExprKind::Join { .. }
            | ExprKind::ChannelSend { .. }
            | ExprKind::JoinNext { .. } => {
                st.saved.fill(self.locals);
                // The block of the call runs any number of times during the call; it is analyzed twice so that what it
                // reads in a later run is alive in an earlier one (nothing moves: a stop can follow)
                if let ExprKind::CallLabel { block: Some(b), .. } = &ir.exprs[e].kind {
                    let marking = core::mem::replace(&mut self.marking, false);
                    let once = self.stmts(&b.body, st.clone());
                    let mut again = st.clone();
                    again.union(&once);
                    let twice = self.stmts(&b.body, again);
                    self.marking = marking;
                    st.union(&twice);
                }
                if let ExprKind::CallLabel { fn_seq, .. }
                | ExprKind::Join { fn_seq, .. }
                | ExprKind::JoinNext { fn_seq, .. }
                | ExprKind::ChannelSend { fn_seq, .. } = &ir.exprs[e].kind
                {
                    self.note_stop(*fn_seq, &st);
                }
                for c in children(&ir.exprs[e].kind).into_iter().rev() {
                    st = self.expr(c, st);
                }
                if let ExprKind::Stop(s) = &ir.exprs[e].kind {
                    self.note_stop(s.info.fn_seq, &st);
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
            _ => unreachable!("expr が振り分ける"),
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
pub(super) fn children(kind: &ExprKind) -> Vec<ExprId> {
    use crate::ir::TextPiece;
    match kind {
        ExprKind::Error
        | ExprKind::ContractsOn
        | ExprKind::ContractRng { .. }
        | ExprKind::Const(_)
        | ExprKind::Var(_)
        | ExprKind::Taken
        | ExprKind::Block { .. }
        | ExprKind::If { .. }
        | ExprKind::IfChain { .. }
        | ExprKind::Match { .. } => Vec::new(),
        ExprKind::Field { base, .. }
        | ExprKind::Payload { base, .. }
        | ExprKind::IdField { base, .. }
        | ExprKind::MapField { list: base, .. } => vec![*base],
        ExprKind::Unary { operand, .. } => vec![*operand],
        ExprKind::Todo { message } => message.iter().copied().collect(),
        ExprKind::AssertFail {
            values, message, ..
        } => values.iter().chain(message).copied().collect(),
        ExprKind::ContractFail { values, .. } => values.iter().copied().collect(),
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
        | ExprKind::CallOp { args, .. }
        | ExprKind::CallQuery { args, .. }
        | ExprKind::CallEffect { args, .. } => args.clone(),
        ExprKind::Index { base, index } => vec![*base, *index],
        ExprKind::Method { base, args, .. } => core::iter::once(*base)
            .chain(args.iter().copied())
            .collect(),
        ExprKind::Text { parts, .. } => parts
            .iter()
            .filter_map(|p| match p {
                TextPiece::Interp { expr, .. } => Some(*expr),
                TextPiece::Lit(_) => None,
            })
            .collect(),
        ExprKind::CallLabel { label, args, .. } | ExprKind::Spawn { label, args } => {
            let value = match label {
                crate::ir::LabelCallee::Value { value, .. } => Some(*value),
                crate::ir::LabelCallee::Label(_) => None,
            };
            value.into_iter().chain(args.iter().copied()).collect()
        }
        ExprKind::CallValue { callee, args } => core::iter::once(*callee)
            .chain(args.iter().copied())
            .collect(),
        ExprKind::MakeFn { captures, .. } => captures.clone(),
        ExprKind::JoinNext { items, .. } => items.to_vec(),
        ExprKind::Join { fiber, .. } | ExprKind::FiberOp { fiber, .. } => vec![*fiber],
        ExprKind::FiberSelf { .. } => Vec::new(),
        ExprKind::DropOk(e) => vec![*e],
        ExprKind::ChannelNew { cap, .. } => cap.iter().copied().collect(),
        ExprKind::ChannelSend { chan, value, .. } => vec![*chan, *value],
        ExprKind::ChannelOp { chan, arg, .. } => core::iter::once(*chan).chain(*arg).collect(),
        ExprKind::Stop(stop) => stop.args.iter().map(|a| a.expr).collect(),
        ExprKind::RefArg { indices, .. } => indices.clone(),
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use crate::{Registry, compile_modules};

    #[test]
    fn deeply_nested_loops_compile_in_reasonable_time() {
        // Solving each loop again for every pass of the loops around it took time exponential in the depth
        let mut src = String::from("label start {\n  let s = \"a\"\n  let mut i = 0\n");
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
