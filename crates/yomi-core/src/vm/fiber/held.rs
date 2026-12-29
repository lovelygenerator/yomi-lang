//! The fiber handles and channels still held by values.

use super::*;

impl Vm<'_> {
    /// The fibers whose handles some flow holds.
    pub(in crate::vm) fn held_handles(&self) -> BTreeSet<FiberId> {
        self.held().fibers
    }

    /// The handles some flow holds, also inside the values waiting in channels.
    pub(in crate::vm) fn held(&self) -> Held {
        let mut held = Held::default();
        let mut scan = |vs: &[Value]| {
            for v in vs {
                collect_handles(v, &mut held);
            }
        };
        scan(&self.locals);
        for (h, v) in self.program.global_holds.iter().zip(&self.globals) {
            if h.handles {
                scan(core::slice::from_ref(v));
            }
        }
        for f in &self.frames {
            scan(&f.locals);
        }
        if let Some(r) = &self.fibers.cur_root {
            scan(&r.args);
        }
        for p in &self.fibers.parked {
            scan(&p.locals);
            for f in &p.frames {
                scan(&f.locals);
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
        held
    }
}

/// Adds the numbers of the fiber handles in `v` to `out`.
/// The handles found in values.
#[derive(Debug, Default)]
pub(in crate::vm) struct Held {
    pub fibers: BTreeSet<FiberId>,
    /// The channels with any handle held.
    pub channels: BTreeSet<ChannelId>,
    /// The channels with a sending handle held, or a flow waiting to send.
    pub senders: BTreeSet<ChannelId>,
}

pub(super) fn collect_handles(v: &Value, out: &mut Held) {
    let mut todo = vec![v];
    while let Some(v) = todo.pop() {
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
