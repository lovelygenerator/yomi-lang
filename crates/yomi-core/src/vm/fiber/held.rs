//! The fiber handles and channels still held by values.

use super::*;

impl Vm<'_> {
    /// The handles some flow holds, also inside the values waiting in channels and those returned by the fibers held. Not
    /// complete while an instruction runs `fn`s of its own ([`Self::holds_hidden`]).
    pub(in crate::vm) fn held(&self) -> Held {
        self.held_in(false)
    }

    /// [`Self::held`] by variables only (of flows that all wait), not by what is left in temporaries (`spawn f()` whose
    /// handle is not used): what a save keeps, which has no temporaries.
    pub(in crate::vm) fn held_in_variables(&self) -> Held {
        self.held_in(true)
    }

    fn held_in(&self, variables: bool) -> Held {
        let mut held = Held::default();
        let mut scan = |vs: &[Value]| {
            for v in vs {
                collect_handles(v, &mut held);
            }
        };
        let labels = &self.program.labels;
        let of = |label: usize, locals: &[Value]| -> usize {
            match labels.get(label) {
                Some(code) if variables => code.locals.len().min(locals.len()),
                _ => locals.len(),
            }
        };
        scan(&self.locals[..of(self.label, &self.locals)]);
        scan(&self.stack);
        scan(&self.yielded);
        if let Some((_, args)) = &self.fibers.entering {
            scan(args);
        }
        for (h, v) in self.program.global_holds.iter().zip(&self.globals) {
            if h.handles {
                scan(core::slice::from_ref(v));
            }
        }
        for f in &self.frames {
            scan(&f.locals[..of(f.label, &f.locals)]);
        }
        for f in &self.fn_frames {
            scan(&f.locals);
        }
        if let Some(r) = &self.fibers.cur_root {
            scan(&r.args);
        }
        for p in &self.fibers.parked {
            scan(&p.locals[..of(p.label, &p.locals)]);
            for f in &p.frames {
                scan(&f.locals[..of(f.label, &f.locals)]);
            }
            if let Some(r) = &p.root {
                scan(&r.args);
            }
        }
        // `Fiber::parent()` gives them
        let origins = (self.fibers.parked.iter()).map(|p| p.origin);
        (held.fibers).extend(
            origins
                .chain([self.fibers.cur_origin])
                .flatten()
                .map(|o| o.spawner),
        );
        for p in &self.fibers.parked {
            match &p.wait {
                Wait::Joining(t) => {
                    held.fibers.insert(*t);
                }
                Wait::Receiving(c) => {
                    held.channels.insert(*c);
                }
                Wait::Sending { channel, value } => {
                    held.channels.insert(*channel);
                    held.senders.insert(*channel);
                    collect_handles(value, &mut held);
                }
                Wait::Selecting(items) => {
                    for w in items {
                        match w {
                            SelectWait::Join(t) | SelectWait::Command(t) => {
                                held.fibers.insert(*t);
                            }
                            SelectWait::JoinNext(ts) => held.fibers.extend(ts),
                            SelectWait::Recv(c) => {
                                held.channels.insert(*c);
                            }
                            SelectWait::Send { channel, value } => {
                                held.channels.insert(*channel);
                                held.senders.insert(*channel);
                                collect_handles(value, &mut held);
                            }
                            SelectWait::Disabled => {}
                        }
                    }
                }
                Wait::Ready | Wait::Stopped { .. } => {}
            }
        }
        for ch in self.fibers.channels.values() {
            for v in &ch.queue {
                collect_handles(v, &mut held);
            }
        }
        // A fiber may return handles, also of other ended ones
        let mut todo: Vec<FiberId> = held.fibers.iter().copied().collect();
        while let Some(id) = todo.pop() {
            if let Some(End::Returned(v)) = self.fibers.ends.get(&id) {
                let mut inner = Held::default();
                collect_handles(v, &mut inner);
                held.looked += inner.looked;
                held.channels.append(&mut inner.channels);
                held.senders.append(&mut inner.senders);
                todo.extend(inner.fibers.into_iter().filter(|f| held.fibers.insert(*f)));
            }
        }
        held
    }

    /// Whether values may be held where [`Self::held`] does not see them: an instruction (such as `map`) runs a `fn`.
    pub(super) fn holds_hidden(&self) -> bool {
        !self.sync_marks.is_empty() || !self.kept_frames.is_empty()
    }
}

/// The handles found in values.
#[derive(Debug, Default)]
pub(in crate::vm) struct Held {
    pub fibers: BTreeSet<FiberId>,
    /// The channels with any handle held.
    pub channels: BTreeSet<ChannelId>,
    /// The channels with a sending handle held, or a flow waiting to send.
    pub senders: BTreeSet<ChannelId>,
    /// How many values were looked at.
    looked: usize,
}

impl Held {
    /// The work of finding them.
    pub(super) fn work(&self) -> usize {
        self.looked / 2 + (self.fibers.len() + self.channels.len() + self.senders.len()) * 8
    }
}

/// Adds the handles in `v` to `out`.
pub(in crate::vm) fn collect_handles(v: &Value, out: &mut Held) {
    let mut todo = vec![v];
    while let Some(v) = todo.pop() {
        out.looked += 1;
        match v {
            Value::Fiber(id) => {
                out.fibers.insert(*id);
            }
            Value::Sender(c) => {
                out.channels.insert(*c);
                out.senders.insert(*c);
            }
            Value::Receiver(c) => {
                out.channels.insert(*c);
            }
            Value::Fn(fv) => todo.extend(fv.captures.iter()),
            Value::List(items) => todo.extend(items.as_slice().iter()),
            Value::Map(entries) => {
                for (k, v) in entries {
                    todo.push(k);
                    todo.push(v);
                }
            }
            Value::Option(OptionValue(Some(inner))) => todo.push(inner),
            Value::Result(r) => match r.get() {
                Ok(v) | Err(v) => todo.push(v),
            },
            Value::Struct(st) | Value::Tuple(st) => todo.extend(st.values().iter()),
            Value::Enum(e) => todo.extend(e.args().iter()),
            _ => {}
        }
    }
}
