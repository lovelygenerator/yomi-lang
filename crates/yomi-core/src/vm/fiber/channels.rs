//! Channels: making them, sending, receiving and closing (from scripts and from the host).

use super::*;

impl Vm<'_> {
    /// Allocates a new `ChannelId` and inserts `ch`. Fails when the numbers ran out (they are never reused).
    fn alloc_channel(&mut self, ch: Channel) -> Result<ChannelId, VmErrorKind> {
        let next = self.fibers.last_channel.checked_add(1);
        self.fibers.last_channel = next.ok_or(VmErrorKind::MemoryLimitExceeded)?;
        let id = ChannelId(self.fibers.last_channel);
        self.fibers.channels.insert(id, ch);
        self.account(0, CHANNEL_BYTES)?;
        Ok(id)
    }

    /// Forgets the channels that no value holds, once enough were made.
    fn forget_channels(&mut self) {
        if self.holds_hidden() {
            return;
        }
        let near =
            (self.cfg.max_total_bytes).is_some_and(|max| self.total + 2 * CHANNEL_BYTES > max);
        if near || self.fibers.channels.len() >= self.fibers.channels_kept.max(ENDS_KEPT) {
            self.look_for_channels();
        }
    }

    /// Forgets the channels that no value holds now, with the values waiting in them.
    fn look_for_channels(&mut self) {
        let held = self.held();
        let mut work = held.work() + self.fibers.channels.len() * 4;
        let mut gone = 0;
        self.fibers.channels.retain(|c, ch| {
            let kept = held.channels.contains(c);
            if !kept {
                gone += ch.bytes();
            }
            kept
        });
        for ch in self.fibers.channels.values_mut() {
            if ch.broadcast {
                work += ch.subscribers.len() * 4;
                ch.subscribers.retain(|s| held.channels.contains(s));
            }
        }
        self.fibers.owe(work);
        self.fibers.channels_kept = self.fibers.channels.len() * 2;
        let _ = self.account(gone, 0);
    }

    /// `channel()` / `channel(cap)` / `broadcast()` / `broadcast(cap)`: a new open channel, as `(Sender, Receiver)`.
    pub(in crate::vm) fn new_channel(
        &mut self,
        cap: Option<i64>,
        broadcast: bool,
        elem_ty: Ty,
    ) -> Result<Value, VmErrorKind> {
        let capacity = match cap {
            None => None,
            Some(n) if (1..=i64::from(u32::MAX)).contains(&n) => Some(n as u32),
            Some(value) => {
                return Err(VmErrorKind::InvalidCount {
                    method: if broadcast { "broadcast" } else { "channel" },
                    value,
                });
            }
        };
        self.forget_channels();
        let (send_id, recv_id) = if broadcast {
            let sub_id = self.alloc_channel(Channel {
                queue: VecDeque::new(),
                closed: false,
                capacity,
                broadcast: false,
                subscribers: Vec::new(),
                elem_ty: Some(elem_ty.clone()),
                lagged: 0,
            })?;
            let id = self.alloc_channel(Channel {
                queue: VecDeque::new(),
                closed: false,
                capacity,
                broadcast: true,
                subscribers: vec![sub_id],
                elem_ty: Some(elem_ty),
                lagged: 0,
            })?;
            (id, sub_id)
        } else {
            let id = self.alloc_channel(Channel {
                queue: VecDeque::new(),
                closed: false,
                capacity,
                broadcast: false,
                subscribers: Vec::new(),
                elem_ty: Some(elem_ty),
                lagged: 0,
            })?;
            (id, id)
        };
        let shape = crate::value::StructShape::tuple(2);
        Ok(Value::Tuple(Shared::new(
            crate::value::StructValue::new_typed(
                shape,
                vec![Value::Sender(send_id), Value::Receiver(recv_id)],
            ),
        )))
    }

    /// Sends `value` into `id` without blocking. Returns `Ok(Ok(()))` on success, `Ok(Err(value))` when a bounded
    /// non-broadcast channel is full, or `Err(kind)` on error (e.g. closed or memory limit).
    pub(super) fn send_to_channel(
        &mut self,
        id: ChannelId,
        value: Value,
    ) -> Result<Result<(), Value>, VmErrorKind> {
        let Some(ch) = self.fibers.channels.get(&id) else {
            return Err(VmErrorKind::ChannelClosed);
        };
        if ch.closed {
            return Err(VmErrorKind::ChannelClosed);
        }
        if ch.broadcast {
            let subs = ch.subscribers.clone();
            self.fibers.owe(subs.len().saturating_mul(4));
            let (mut dropped, mut bytes) = (0, 0);
            for sub_id in subs {
                let Some(sub) = self.fibers.channels.get_mut(&sub_id) else {
                    continue;
                };
                if sub.closed {
                    continue;
                }
                if let Some(cap) = sub.capacity
                    && sub.queue.len() >= cap as usize
                {
                    dropped += sub.queue.pop_front().map_or(0, |v| v.approx_bytes());
                    sub.lagged = sub.lagged.saturating_add(1);
                }
                let v = value.clone();
                bytes += v.approx_bytes();
                sub.queue.push_back(v);
            }
            self.account(dropped, bytes)?;
            return Ok(Ok(()));
        }
        if let Some(cap) = ch.capacity
            && ch.queue.len() >= cap as usize
        {
            return Ok(Err(value));
        }
        let bytes = value.approx_bytes();
        let ch = self.fibers.channels.get_mut(&id).expect("checked above");
        ch.queue.push_back(value);
        self.account(0, bytes)?;
        Ok(Ok(()))
    }

    /// [`Self::send_to_channel`] from a script: what waits in the channels that no value holds does not count against the
    /// limit of the total size.
    fn send_from_script(
        &mut self,
        id: ChannelId,
        value: Value,
    ) -> Result<Result<(), Value>, VmErrorKind> {
        match self.send_to_channel(id, value) {
            // The value is in the channel already
            Err(VmErrorKind::MemoryLimitExceeded) if !self.holds_hidden() => {
                self.look_for_channels();
                self.account(0, 0).map(Ok)
            }
            sent => sent,
        }
    }

    /// Closes channel `id` (and all its subscribers when `id` is a broadcast channel).
    fn close_channel_inner(&mut self, id: ChannelId) {
        let subs = match self.fibers.channels.get_mut(&id) {
            Some(ch) => {
                ch.closed = true;
                if ch.broadcast {
                    ch.subscribers.clone()
                } else {
                    Vec::new()
                }
            }
            None => return,
        };
        self.fibers.owe(subs.len().saturating_mul(4));
        for sub_id in subs {
            if let Some(sub) = self.fibers.channels.get_mut(&sub_id) {
                sub.closed = true;
            }
        }
    }

    /// After a load: closes the channels whose sending handles were all in what the load dropped (the local variables
    /// of a label that starts again, and of the flows it cancelled). Nothing can send to them any more, so a flow
    /// waiting to receive gets `None` instead of waiting for ever. `saved`: the channels with a sending handle in the
    /// save.
    pub(in crate::vm) fn close_lost_channels(&mut self, saved: &BTreeSet<ChannelId>) {
        if saved.is_empty() {
            return;
        }
        let held = self.held().senders;
        for c in saved.difference(&held) {
            self.close_channel_inner(*c);
        }
    }

    /// `tx.send(v)`: returns `Ok(Ok(()))` when sent immediately, or `Ok(Err(Wait::Sending))` when full.
    pub(in crate::vm) fn channel_send(
        &mut self,
        handle: &Value,
        value: Value,
    ) -> Result<Result<(), Wait>, VmErrorKind> {
        let Value::Sender(c) = handle else {
            return Err(VmErrorKind::CorruptProgram);
        };
        match self.send_from_script(*c, value)? {
            Ok(()) => Ok(Ok(())),
            Err(value) => Ok(Err(Wait::Sending { channel: *c, value })),
        }
    }

    /// A method of a channel handle other than `recv` and `send`.
    pub(in crate::vm) fn channel_op(
        &mut self,
        op: crate::program::ChanOp,
        handle: &Value,
        arg: Value,
    ) -> Result<Value, VmErrorKind> {
        use crate::program::ChanOp;
        let (Value::Sender(c) | Value::Receiver(c)) = handle else {
            return Err(VmErrorKind::CorruptProgram);
        };
        match op {
            ChanOp::TrySend => match self.send_from_script(*c, arg)? {
                Ok(()) => Ok(Value::Bool(true)),
                Err(_) => Ok(Value::Bool(false)),
            },
            ChanOp::Subscribe => {
                self.forget_channels();
                let Some(ch) = self.fibers.channels.get(c) else {
                    return Err(VmErrorKind::NotBroadcastChannel);
                };
                if !ch.broadcast {
                    return Err(VmErrorKind::NotBroadcastChannel);
                }
                let (capacity, elem_ty, closed) = (ch.capacity, ch.elem_ty.clone(), ch.closed);
                let sub_id = self.alloc_channel(Channel {
                    queue: VecDeque::new(),
                    closed,
                    capacity,
                    broadcast: false,
                    subscribers: Vec::new(),
                    elem_ty,
                    lagged: 0,
                })?;
                self.fibers
                    .channels
                    .get_mut(c)
                    .expect("checked above")
                    .subscribers
                    .push(sub_id);
                Ok(Value::Receiver(sub_id))
            }
            ChanOp::Close => {
                self.close_channel_inner(*c);
                Ok(Value::Unit)
            }
            ChanOp::Capacity => {
                let cap = self
                    .fibers
                    .channels
                    .get(c)
                    .and_then(|ch| ch.capacity)
                    .map(|n| Value::Int(i64::from(n)));
                Ok(Value::option(cap))
            }
            ChanOp::IsFull => {
                let full = self.fibers.channels.get(c).is_some_and(|ch| {
                    !ch.broadcast
                        && ch
                            .capacity
                            .is_some_and(|cap| ch.queue.len() >= cap as usize)
                });
                Ok(Value::Bool(full))
            }
            ChanOp::IsClosed => {
                let closed = self.fibers.channels.get(c).is_none_or(|ch| ch.closed);
                Ok(Value::Bool(closed))
            }
            ChanOp::TryRecv => {
                let v = self
                    .fibers
                    .channels
                    .get_mut(c)
                    .and_then(|ch| ch.queue.pop_front());
                let _ = self.account(v.as_ref().map_or(0, Value::approx_bytes), 0);
                Ok(Value::option(v))
            }
            ChanOp::Len => {
                let len = self
                    .fibers
                    .channels
                    .get(c)
                    .map_or(0, |ch| ch.queue.len() as i64);
                Ok(Value::Int(len))
            }
            ChanOp::IsEmpty => {
                let empty = self
                    .fibers
                    .channels
                    .get(c)
                    .is_none_or(|ch| ch.queue.is_empty());
                Ok(Value::Bool(empty))
            }
            ChanOp::Lagged => {
                let lagged = self
                    .fibers
                    .channels
                    .get(c)
                    .map_or(0, |ch| ch.lagged.min(i64::MAX as u64) as i64);
                Ok(Value::Int(lagged))
            }
        }
    }

    /// Sends `value` into `channel` from the host without blocking.
    ///
    /// Validates nesting depth, finite floats, and the channel's element type (if known). Returns `ChannelClosed` when
    /// closed or missing, `ChannelFull` when a bounded non-broadcast channel is full, and `BadInput` on type mismatch
    /// without mutating the VM.
    pub fn send_channel(&mut self, channel: ChannelId, value: Value) -> Result<(), VmError> {
        if self.state == State::Poisoned {
            return Err(self.misuse(VmErrorKind::Poisoned));
        }
        if !value.depth_within(crate::value::MAX_VALUE_DEPTH) {
            return Err(self.misuse(VmErrorKind::too_deep()));
        }
        let Some(value) = value.normalized() else {
            return Err(self.misuse(VmErrorKind::NonFiniteFloat));
        };
        let Some(ch) = self.fibers.channels.get(&channel) else {
            return Err(self.misuse(VmErrorKind::ChannelClosed));
        };
        if let Some(expected) = ch.elem_ty.clone()
            && !value.matches_in(&expected, self.program.types())
        {
            return Err(self.misuse(VmErrorKind::BadInput {
                found: Box::new(value.ty()),
                expected: Box::new(expected),
            }));
        }
        if !self.total_valid {
            self.total = self.recount_total();
            self.total_valid = true;
        }
        let recorded = self.replay_on.then(|| value.clone());
        match self.send_to_channel(channel, value) {
            Ok(Ok(())) => {
                if let Some(v) = recorded {
                    self.replay_host_op(crate::vm::save::replay::ReplayHostOp::SendChannel(
                        channel.0, v,
                    ));
                }
                Ok(())
            }
            Ok(Err(_)) => Err(self.misuse(VmErrorKind::ChannelFull)),
            Err(kind) => Err(self.misuse(kind)),
        }
    }

    /// Closes `channel` from the host (including all subscribers for a broadcast channel).
    ///
    /// No-op if the channel is already closed or no longer exists.
    pub fn close_channel(&mut self, channel: ChannelId) -> Result<(), VmError> {
        if self.state == State::Poisoned {
            return Err(self.misuse(VmErrorKind::Poisoned));
        }
        self.close_channel_inner(channel);
        self.replay_host_op(crate::vm::save::replay::ReplayHostOp::CloseChannel(
            channel.0,
        ));
        Ok(())
    }

    /// Receives one value from `channel` without blocking. Returns `Ok(None)` when empty, closed, or missing.
    pub fn try_recv_channel(&mut self, channel: ChannelId) -> Result<Option<Value>, VmError> {
        if self.state == State::Poisoned {
            return Err(self.misuse(VmErrorKind::Poisoned));
        }
        let v = self
            .fibers
            .channels
            .get_mut(&channel)
            .and_then(|ch| ch.queue.pop_front());
        if let Some(ref val) = v {
            self.total = self.total.saturating_sub(val.approx_bytes());
        }
        self.replay_host_op(crate::vm::save::replay::ReplayHostOp::TryRecvChannel(
            channel.0,
        ));
        Ok(v)
    }

    /// Number of queued values in `channel`, or `None` if the channel does not exist.
    pub fn channel_len(&self, channel: ChannelId) -> Option<usize> {
        self.fibers.channels.get(&channel).map(|ch| ch.queue.len())
    }

    /// Capacity of `channel` (`Some(Some(cap))` if bounded, `Some(None)` if unbounded, `None` if missing).
    pub fn channel_capacity(&self, channel: ChannelId) -> Option<Option<u32>> {
        self.fibers.channels.get(&channel).map(|ch| ch.capacity)
    }

    /// Whether `channel` is a bounded non-broadcast channel that is currently full.
    pub fn channel_is_full(&self, channel: ChannelId) -> bool {
        self.fibers.channels.get(&channel).is_some_and(|ch| {
            !ch.broadcast
                && ch
                    .capacity
                    .is_some_and(|cap| ch.queue.len() >= cap as usize)
        })
    }

    /// Whether `channel` is closed (or no longer exists).
    pub fn channel_is_closed(&self, channel: ChannelId) -> bool {
        self.fibers
            .channels
            .get(&channel)
            .is_none_or(|ch| ch.closed)
    }

    /// Total number of oldest values dropped due to overflow on a bounded broadcast subscriber (`0` otherwise).
    #[deprecated(
        since = "0.5.0",
        note = "`broadcast` channels are deprecated and will be removed"
    )]
    pub fn channel_lagged(&self, channel: ChannelId) -> u64 {
        self.fibers.channels.get(&channel).map_or(0, |ch| ch.lagged)
    }
}
