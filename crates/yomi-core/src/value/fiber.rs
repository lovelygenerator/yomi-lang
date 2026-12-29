//! The number of a fiber (the handle values of `Fiber<T>`).

use serde::{Deserialize, Serialize};

/// The number of a fiber: the flow the host started is [`FiberId::MAIN`]; fibers started with `spawn` are numbered from 1 in
/// the order they were started, and numbers are never reused.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct FiberId(pub(crate) u32);

impl FiberId {
    /// The flow the host started (`run`, `start_label`).
    pub const MAIN: FiberId = FiberId(0);
    /// What a variable has before its handle is put in.
    pub(crate) const UNSET: FiberId = FiberId(u32::MAX);

    /// The fiber numbered `n` (for hosts that keep numbers, such as in their own stores).
    pub const fn new(n: u32) -> FiberId {
        FiberId(n)
    }

    /// The number.
    pub fn get(self) -> u32 {
        self.0
    }
}

/// The number of a channel (the handle values of `Sender<T>` and `Receiver<T>`), numbered from 1 in the order `channel()`
/// made them.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct ChannelId(pub(crate) u32);

impl ChannelId {
    /// The number.
    pub fn get(self) -> u32 {
        self.0
    }
}

impl core::fmt::Display for FiberId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.0)
    }
}
