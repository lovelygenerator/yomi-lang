//! Loading the fibers of a save: each flow's position is resolved on its own; a fiber whose position cannot be resolved
//! starts again from its label and arguments.

use super::load::{lenient_start, position_lost};
use super::*;
use crate::value::saved::Code;
use crate::value::{ChannelId, FiberId};
use crate::vm::fiber::End;
use crate::vm::fiber::{Flow, Origin, Root, SelectWait, Switch, Wait};
use crate::vm::{BTreeSet, ChoiceBuild};

/// How a fiber other than the one of the save's position was loaded.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FiberLoad {
    /// Its position was found (how).
    Resolved(ResolvedBy),
    /// Its position could not be found; it starts again from the start of the label it was started with, with the saved
    /// arguments (the main flow: from the start of its current label).
    Restarted,
    /// It was cancelled: it could not start again (its label is gone, or its arguments no longer fit), or the flow that
    /// spawned it starts again and would spawn it a second time.
    Cancelled,
}

/// A flow's position, local variables and call stack, restored.
struct Parts {
    label: usize,
    locals: Vec<Value>,
    frames: Vec<Frame>,
    in_block: bool,
    by: ResolvedBy,
    at: At,
}

/// Where a flow waits in its label.
#[derive(Clone, Copy)]
enum At {
    /// The `ordinal`-th stop point.
    Stop(u32),
    /// The call site of a `join`, `recv`, `send` or `select`.
    Call(usize),
}

impl Vm<'_> {
    /// Puts in the numbering of the fibers and the fiber of the save's position (before its position is restored).
    pub(super) fn load_fiber_head(
        &mut self,
        program: &Program,
        b: &FibersBody,
        compat: &Compat<'_>,
    ) {
        let f = &mut self.fibers;
        f.cur = FiberId(b.cur);
        f.cur_seq = b.cur_seq;
        f.cur_origin = b.cur_origin.map(origin);
        f.cur_from = b.cur_from;
        f.last = b.last;
        f.seq = b.seq;
        f.waited = b
            .waited
            .iter()
            .map(|w| (FiberId(w.fiber), w.seq, w.time))
            .collect();
        f.last_channel = b.last_channel;
        f.cur_scopes = b
            .cur_scopes
            .iter()
            .map(|s| s.iter().map(|&id| FiberId(id)).collect())
            .collect();
        f.channels = b
            .channels
            .iter()
            .map(|c| {
                let find = |key: Code<&str>, captures: &[Value]| find_fn(program, key, captures);
                let queue = c
                    .queue
                    .iter()
                    .map(|v| v.decode_named(&find).unwrap_or(Value::Unit))
                    .collect();
                (
                    crate::value::ChannelId(c.id),
                    crate::vm::fiber::Channel {
                        queue,
                        closed: c.closed,
                        capacity: c.capacity,
                        broadcast: c.broadcast,
                        subscribers: c
                            .subscribers
                            .iter()
                            .map(|&s| crate::value::ChannelId(s))
                            .collect(),
                        elem_ty: c.elem.clone(),
                        lagged: c.lagged,
                    },
                )
            })
            .collect();
        f.cur_root = b.cur_root.as_ref().and_then(|r| root(program, r, compat));
        f.ends = b
            .ends
            .iter()
            .map(|e| {
                let find = |key: Code<&str>, captures: &[Value]| find_fn(program, key, captures);
                let end = match &e.end {
                    SavedEnd::Returned(v) => {
                        v.decode_named(&find).map_or(End::Cancelled, End::Returned)
                    }
                    SavedEnd::Cancelled => End::Cancelled,
                    SavedEnd::Failed(code) => End::Failed(code.clone()),
                };
                (FiberId(e.fiber), end)
            })
            .collect();
        f.ends_bytes = f.ends.values().map(End::bytes).sum();
    }

    /// Goes back to the start of the label of the save's position: a fiber starts again from the label it was started
    /// with.
    pub(super) fn restart_front(&mut self, program: &Program, code: &LabelCode) {
        self.frames.clear();
        self.in_block = false;
        self.fibers.cur_scopes.clear();
        match self.fibers.cur_root.clone() {
            Some(r) => {
                self.label = r.label;
                self.loop_miss = [usize::MAX; 4];
                self.locals = root_locals(program, &r);
                self.pc = 0;
                self.state = State::Ready;
            }
            None => self.restart_label(program, code),
        }
    }

    /// The last step of placing the flows: cancels those that a flow starting its label again would spawn again, and the flow
    /// in front when it is one of them or cannot start again itself (its label is gone, or the saved arguments do not fit);
    /// then another flow takes its place. `by`: how the flow in front was placed. Returns how the flow then in front was
    /// placed, with the report of the others.
    pub(super) fn settle_flows(
        &mut self,
        program: &Program,
        body: &SaveBody,
        by: ResolvedBy,
        mut report: Vec<(FiberId, FiberLoad)>,
    ) -> Result<(ResolvedBy, Vec<(FiberId, FiberLoad)>), LoadError> {
        let cur = self.fibers.cur;
        // The main flow may start again from a caller of its saved label
        let main_from = if cur == FiberId::MAIN {
            Some(self.fibers.cur_from)
        } else {
            let main = self.fibers.parked.iter().find(|f| f.id == FiberId::MAIN);
            main.map(|f| f.from)
        };
        let mut gone = Self::spawned_again(&body.fibers, by, &report, main_from);
        if gone.contains(&cur) {
            self.state = State::Ready;
        } else if by == ResolvedBy::LabelStart
            && cur != FiberId::MAIN
            && self.fibers.cur_root.is_none()
        {
            gone.insert(cur);
        }
        for &id in gone.iter().filter(|&&id| id != cur) {
            self.fibers.parked.retain(|f| f.id != id);
            self.fibers.ends.insert(id, End::Cancelled);
            if let Some((_, load)) = report.iter_mut().find(|(i, _)| *i == id) {
                *load = FiberLoad::Cancelled;
            }
        }
        for (id, _) in report.iter().filter(|(_, l)| *l == FiberLoad::Cancelled) {
            let from = body.fibers.flows.iter().find(|f| f.id == id.get());
            self.fibers
                .adopt(*id, from.and_then(|f| f.origin.map(origin)));
        }
        self.total_valid = false;
        if !gone.contains(&cur) {
            return Ok((by, report));
        }
        report.push((cur, FiberLoad::Cancelled));
        if self.after_flow(Some(Switch::Done(None))).is_err() {
            // Nothing can go on: the main flow starts its label again
            let Some(at) = self
                .fibers
                .parked
                .iter()
                .position(|f| f.id == FiberId::MAIN)
            else {
                return fail(LoadErrorKind::Corrupt);
            };
            self.replace_with(at);
            let saved = body
                .fibers
                .flows
                .iter()
                .find(|f| f.id == FiberId::MAIN.get());
            let kept = saved
                .is_some_and(|f| f.blocks.is_empty())
                .then(|| core::mem::take(&mut self.frames));
            let frames = saved.map_or(&[][..], |f| &f.frames[..]);
            self.restart_lenient(program, self.label, frames, kept)?;
        }
        let front = self.fibers.cur;
        let mut by = ResolvedBy::LabelStart;
        if let Some((_, load)) = report.iter_mut().find(|(id, _)| *id == front) {
            match load {
                FiberLoad::Resolved(r) if self.is_stopped() => by = *r,
                _ if self.pc == 0 => *load = FiberLoad::Restarted,
                _ => {}
            }
        }
        Ok((by, report))
    }

    /// The live flows spawned after the start of a label that starts again (they would run twice), with the flows they spawned.
    fn spawned_again(
        body: &FibersBody,
        by: ResolvedBy,
        report: &[(FiberId, FiberLoad)],
        main_from: Option<u32>,
    ) -> BTreeSet<FiberId> {
        let again = |id: u32| {
            if id == body.cur {
                by == ResolvedBy::LabelStart
            } else {
                report.contains(&(FiberId(id), FiberLoad::Restarted))
            }
        };
        let flows: Vec<_> = body
            .flows
            .iter()
            .map(|p| (p.id, p.origin, p.from))
            .chain([(body.cur, body.cur_origin, body.cur_from)])
            .map(|p| match main_from {
                Some(from) if p.0 == FiberId::MAIN.get() => (p.0, p.1, from),
                _ => p,
            })
            .collect();
        let mut gone = BTreeSet::new();
        loop {
            let before = gone.len();
            for &(id, origin, _) in &flows {
                let Some(SavedOrigin { parent, via, .. }) = origin else {
                    continue;
                };
                // Only the main flow has labels before the one that starts again
                let from = flows.iter().find(|p| p.0 == parent).map_or(0, |p| p.2);
                let after = parent != FiberId::MAIN.get() || via > from;
                if gone.contains(&FiberId(parent)) || again(parent) && after {
                    gone.insert(FiberId(id));
                }
            }
            if gone.len() == before {
                return gone;
            }
        }
    }

    /// Parks the fibers other than the one of the save's position where they were, without the arguments of their stop points
    /// ([`Vm::stop_flows`] makes them). `trust`: the positions may be resolved (no type of a variable changed).
    pub(super) fn place_flows(
        &mut self,
        program: &Program,
        body: &SaveBody,
        compat: &Compat<'_>,
        trust: bool,
        lost: &mut LostLocals,
    ) -> Result<Vec<FiberLoad>, LoadError> {
        let mut placed = Vec::with_capacity(body.fibers.flows.len());
        for fb in &body.fibers.flows {
            let Some(args_rng) = RngSet::from_parts(fb.rng, body.rng_seed, &fb.rng_streams) else {
                return fail(LoadErrorKind::Corrupt);
            };
            let mut flow = Flow {
                id: FiberId(fb.id),
                wait: Wait::Ready,
                label: 0,
                pc: 0,
                locals: Vec::new(),
                in_block: false,
                frames: Vec::new(),
                current: None,
                cur_src: None,
                entry: None,
                choice: ChoiceBuild::default(),
                args_rng,
                seq: fb.seq,
                root: fb.root.as_ref().and_then(|r| root(program, r, compat)),
                scopes: fb
                    .scopes
                    .iter()
                    .map(|s| s.iter().map(|&id| FiberId(id)).collect())
                    .collect(),
                origin: fb.origin.map(origin),
                from: fb.from,
            };
            let parts = if trust {
                restore_parts(program, fb, compat, lost)?
            } else {
                None
            };
            let load = match parts.and_then(|p| place_flow(program, fb, p, &mut flow)) {
                Some(by) => {
                    self.fibers.park(flow);
                    FiberLoad::Resolved(by)
                }
                None => self.restart_flow(program, fb, flow, compat)?,
            };
            placed.push(load);
        }
        Ok(placed)
    }

    /// Parks `flow` to start again from the start of its label, or cancels it.
    fn restart_flow(
        &mut self,
        program: &Program,
        fb: &FlowBody,
        mut flow: Flow,
        compat: &Compat<'_>,
    ) -> Result<FiberLoad, LoadError> {
        flow.frames.clear();
        flow.scopes.clear();
        flow.in_block = false;
        flow.current = None;
        flow.cur_src = None;
        flow.wait = Wait::Ready;
        flow.pc = 0;
        match (&flow.root, fb.root.is_some()) {
            (Some(r), _) => {
                flow.label = r.label;
                flow.locals = root_locals(program, r);
            }
            (None, false) => {
                // The main flow: the start of its current label
                let Some(l) = find_label(program, &fb.position.module, &fb.position.label) else {
                    return fail(LoadErrorKind::LabelNotFound(fb.position.label.clone()));
                };
                let kept = fb
                    .blocks
                    .is_empty()
                    .then(|| {
                        let in_block = vec![false; fb.frames.len() + 1];
                        let lost = &mut LostLocals::default();
                        restore_frames(program, &fb.frames, (l, None), &in_block, compat, lost)
                    })
                    .flatten()
                    .map(|(frames, _)| frames);
                let Some(start) = lenient_start(program, l, &fb.frames, kept) else {
                    return fail(position_lost(program, l));
                };
                flow.label = start.label;
                flow.locals = start.locals;
                flow.frames = start.frames;
                if let Some(from) = start.from {
                    flow.from = from;
                }
            }
            (None, true) => {
                self.fibers.ends.insert(flow.id, End::Cancelled);
                return Ok(FiberLoad::Cancelled);
            }
        }
        self.visited.insert(flow.label as u32);
        self.fibers.park(flow);
        Ok(FiberLoad::Restarted)
    }

    /// Makes the arguments of the stop points of the flows placed by [`Vm::place_flows`], and puts back the random generator.
    /// A flow whose arguments cannot be made starts again.
    pub(super) fn stop_flows(
        &mut self,
        program: &Program,
        body: &SaveBody,
        placed: Vec<FiberLoad>,
        compat: &Compat<'_>,
    ) -> Result<Vec<(FiberId, FiberLoad)>, LoadError> {
        let mut report = Vec::with_capacity(placed.len());
        for (fb, mut load) in body.fibers.flows.iter().zip(placed) {
            let id = FiberId(fb.id);
            if matches!(load, FiberLoad::Resolved(_)) {
                let at = self.flow_index(id);
                if let Wait::Stopped { ordinal } = self.fibers.parked[at].wait
                    && !self.stop_flow(program, at, ordinal)?
                {
                    let flow = self.fibers.parked.remove(at);
                    load = self.restart_flow(program, fb, flow, compat)?;
                } else {
                    let flow = &self.fibers.parked[at];
                    for l in flow.frames.iter().map(|f| f.label).chain([flow.label]) {
                        self.visited.insert(l as u32);
                    }
                }
            }
            report.push((id, load));
        }
        if let Some((main, streams)) = &body.fibers.rng_now {
            let Some(rng) = RngSet::from_parts(*main, body.rng_seed, streams) else {
                return fail(LoadErrorKind::Corrupt);
            };
            self.rng = rng;
        }
        Ok(report)
    }

    fn flow_index(&self, id: FiberId) -> usize {
        let at = self.fibers.parked.iter().position(|f| f.id == id);
        at.expect("戻した流れは待っている")
    }

    /// Makes the arguments of the stop point where the parked flow `at` waits, with the flow in the fields of the VM (the
    /// flow that was there takes its place meanwhile). `false` when they cannot be made.
    fn stop_flow(&mut self, program: &Program, at: usize, ordinal: u32) -> Result<bool, LoadError> {
        let cap = core::mem::take(&mut self.cap);
        self.swap_parked(at);
        let code = &program.labels[self.label];
        let stop = &code.stops[ordinal as usize];
        let rebuilt = if stop.fn_args {
            self.yield_from_record(code, stop, ordinal)
        } else {
            self.rebuild_yield(ordinal)?
        };
        let ok = rebuilt.is_some();
        if let Some(y) = rebuilt {
            self.install_current(y, ordinal);
            self.sync_current_record();
        }
        self.stack.clear();
        self.swap_parked(at);
        self.cap = cap;
        Ok(ok)
    }

    /// Exchanges the flow in the fields of the VM with the parked flow `at`, which stays at the same place in the list.
    fn swap_parked(&mut self, at: usize) {
        let empty = self.empty_flow();
        let mut flow = core::mem::replace(&mut self.fibers.parked[at], empty);
        self.swap_flow(&mut flow);
        self.fibers.parked[at] = flow;
    }
}

fn origin(o: SavedOrigin) -> Origin {
    let SavedOrigin {
        parent,
        via,
        spawner,
    } = o;
    Origin {
        parent: FiberId(parent),
        via: FiberId(via),
        spawner: FiberId(spawner),
    }
}

/// Puts the restored parts in `flow` at its saved stop point or `join`. `None` when the position cannot be found
/// or what it waits with (a value to send) is gone.
fn place_flow(program: &Program, fb: &FlowBody, p: Parts, flow: &mut Flow) -> Option<ResolvedBy> {
    let code = &program.labels[p.label];
    flow.label = p.label;
    flow.locals = p.locals;
    flow.frames = p.frames;
    flow.in_block = p.in_block;
    let find = |key: Code<&str>, captures: &[Value]| find_fn(program, key, captures);
    let waits = if !fb.selecting.is_empty() {
        Some(Wait::Selecting(
            fb.selecting
                .iter()
                .map(|w| {
                    Some(match w {
                        SavedSelectWait::Join(t) => SelectWait::Join(FiberId(*t)),
                        SavedSelectWait::JoinNext(ts) => {
                            SelectWait::JoinNext(ts.iter().map(|t| FiberId(*t)).collect())
                        }
                        SavedSelectWait::Command(t) => SelectWait::Command(FiberId(*t)),
                        SavedSelectWait::Recv(c) => SelectWait::Recv(ChannelId(*c)),
                        SavedSelectWait::Send(c, v) => SelectWait::Send {
                            channel: ChannelId(*c),
                            value: v.decode_named(&find)?,
                        },
                        SavedSelectWait::Disabled => SelectWait::Disabled,
                    })
                })
                .collect::<Option<_>>()?,
        ))
    } else if let Some((c, v)) = &fb.sending {
        Some(Wait::Sending {
            channel: ChannelId(*c),
            value: v.decode_named(&find)?,
        })
    } else {
        match (fb.joining, fb.receiving) {
            (Some(t), _) => Some(Wait::Joining(FiberId(t))),
            (None, Some(c)) => Some(Wait::Receiving(ChannelId(c))),
            (None, None) => None,
        }
    };
    match (p.at, waits) {
        (At::Call(site), Some(w)) => {
            flow.pc = code.calls[site].pc as usize + 1;
            flow.wait = w;
        }
        (At::Stop(ordinal), _) => flow.wait = Wait::Stopped { ordinal },
        (At::Call(_), None) => return None,
    }
    Some(p.by)
}

/// Finds where a flow waited in its label.
fn waiting_at(code: &LabelCode, fb: &FlowBody) -> Option<(At, ResolvedBy)> {
    let stopped = fb.joining.is_none()
        && fb.receiving.is_none()
        && fb.sending.is_none()
        && fb.selecting.is_empty();
    if stopped {
        let (ordinal, by) = resolve(code, &fb.position, &fb.prints);
        return Some((At::Stop(ordinal?), by));
    }
    let (site, by) = resolve_call(code, &fb.position, &fb.calls)?;
    // The items are those of the arms: another `select` does not take them
    let same = fb.selecting.is_empty() || by == ResolvedBy::Hash;
    (same && code.calls[site].target == crate::program::JOIN_SITE).then_some((At::Call(site), by))
}

/// The label and arguments a fiber was started with, if the label still exists and the arguments still fit.
fn root(program: &Program, r: &RootBody, compat: &Compat<'_>) -> Option<Root> {
    let label = find_label(program, &r.module, &r.label)?;
    let code = &program.labels[label];
    let n = code.params as usize;
    if r.args.len() != n {
        return None;
    }
    let find = |key: Code<&str>, captures: &[Value]| find_fn(program, key, captures);
    let mut args = Vec::with_capacity(n);
    for (v, l) in r.args.iter().zip(&code.locals) {
        let v = v.decode_named(&find)?;
        if !compat.ok(&v, &l.ty) {
            return None;
        }
        args.push(v);
    }
    Some(Root { label, args })
}

/// The local variables a fiber starts with.
fn root_locals(program: &Program, r: &Root) -> Vec<Value> {
    let code = &program.labels[r.label];
    let mut locals = default_locals(program, code);
    for (slot, v) in locals.iter_mut().zip(&r.args) {
        *slot = v.clone();
    }
    locals
}

/// Restores a parked flow's local variables and call stack. `None` if its label, local variables or call stack no
/// longer fit the scripts.
fn restore_parts(
    program: &Program,
    fb: &FlowBody,
    compat: &Compat<'_>,
    lost: &mut LostLocals,
) -> Result<Option<Parts>, LoadError> {
    let Some(label) = find_label(program, &fb.position.module, &fb.position.label) else {
        return Ok(None);
    };
    let code = &program.labels[label];
    let n = fb.frames.len();
    let mut in_block = vec![false; n + 1];
    for &BlockEntry { entry, .. } in &fb.blocks {
        match in_block.get_mut(entry as usize) {
            Some(b) => *b = true,
            None => return fail(LoadErrorKind::Corrupt),
        }
    }
    for &BlockEntry { entry, owner } in &fb.blocks {
        if block_owner(|i| in_block[i], entry as usize) != owner as usize
            || owner == entry
            || in_block[owner as usize]
        {
            return fail(LoadErrorKind::Corrupt);
        }
    }
    let Some((at, at_by)) = waiting_at(code, fb) else {
        return Ok(None);
    };
    let site = match at {
        At::Stop(ordinal) => &code.stops[ordinal as usize].locals,
        At::Call(i) => &code.calls[i].locals,
    };
    let locals = if in_block[n] {
        Some(Vec::new())
    } else {
        restore_locals(program, code, site, &fb.locals, compat, lost)
    };
    let top = (label, Some(site));
    let frames = restore_frames(program, &fb.frames, top, &in_block, compat, lost);
    let (Some(mut locals), Some((mut frames, by))) = (locals, frames) else {
        return Ok(None);
    };
    let label_of = |frames: &[Frame], i: usize| frames.get(i).map_or(label, |f| f.label);
    if !fb
        .blocks
        .iter()
        .all(|b| label_of(&frames, b.entry as usize) == label_of(&frames, b.owner as usize))
    {
        return Ok(None);
    }
    for &BlockEntry { entry, owner } in &fb.blocks {
        let is_top = !fb
            .blocks
            .iter()
            .any(|b| b.owner == owner && b.entry > entry);
        if is_top {
            let held = core::mem::take(&mut frames[owner as usize].locals);
            if entry as usize == n {
                locals = held;
            } else {
                frames[entry as usize].locals = held;
            }
        }
    }
    Ok(Some(Parts {
        label,
        locals,
        frames,
        in_block: in_block[n],
        by: weakest(at_by, by),
        at,
    }))
}
