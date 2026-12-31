//! VM settings.

use crate::prelude::*;

use crate::base::clock::{Clock, Timestamp};
use crate::base::host_data::HostData;
use crate::base::step_rate::StepRate;
use crate::vm::InterruptHandle;

/// The default of `VmConfig::seed` (fixed; the same seed gives the same random sequence).
pub const DEFAULT_SEED: u64 = 0x5EED_0000_0000_0001;
/// The default of `VmConfig::max_total_bytes` (64 MiB).
pub const DEFAULT_MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
/// The default of `VmConfig::history_limit`.
pub const DEFAULT_HISTORY_LIMIT: usize = 200;
/// The default of `VmConfig::replay_limit`.
pub const DEFAULT_REPLAY_LIMIT: usize = 10_000;

/// How a load treats variables whose saved type no longer matches the scripts, and flows whose saved position is not
/// found for sure (`spec/host/04-save/`, 4.6).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoadPolicy {
    /// Fails with a `LoadError` (the default). A position is taken only when found by its ID or its hash.
    #[default]
    Strict,
    /// Resets such variables to their declared initial values, takes guessed positions, and starts a flow that lost its
    /// position again from the start of a label.
    Lenient,
}

/// Whether the conditions of the contract attributes (`#[requires]`, `#[ensures]`, `#![invariant]`) are checked
/// (`spec/language/03-items/10-contracts.md`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContractCheck {
    /// Checks them; a false one is a runtime error (the default).
    #[default]
    Check,
    /// Neither checks them nor evaluates `old(…)`. The run is the same as with `Check` while no condition is false.
    Skip,
}

/// VM settings.
#[non_exhaustive]
#[derive(Debug, Clone)]
pub struct VmConfig {
    /// The cost (amount of work) one `run` can do: 1 per instruction, plus amounts that grow with the size of the values
    /// an operation goes through (`spec/host/01-execution/`, 1.9). `None` means no limit.
    pub max_cost_per_run: Option<u64>,
    /// The maximum depth of calls in scripts. Label `call`s (call stack frames) and `fn` calls (including recursion) are
    /// counted together. Trying to go beyond this is a runtime error (`CallDepthExceeded`). The default is 256.
    ///
    /// These calls do not use the host's stack, except functions run from inside an instruction (passed to `map`, `fold` and
    /// the like, or methods of `impl Iterator`, `Display`, `Eq` and `Ord`). Those, and nested iterators, stop at 128 levels
    /// whatever this is, with the same error. Run the VM on a thread with a stack of 1 MiB or more; a debug build needs
    /// about 16 MiB for scripts that recurse that deep.
    pub max_call_depth: u32,
    /// The maximum number of fibers alive at the same time, the main flow included (`spawn` beyond it is the runtime error
    /// `TooManyFibers`). The default is 256.
    pub max_fibers: u32,
    /// Whether the start and the end of fibers are recorded for [`crate::vm::Vm::fiber_events`]. The default is `false`.
    pub record_fibers: bool,
    /// The label to start from. `module.label` (for a program with one module, just the label name also works).
    pub start: String,
    /// The maximum size of one value (bytes). For strings, the length; for `list`, `struct`, `enum` and `Option`, an estimate
    /// of the total of the contents ([`crate::value::Value::approx_bytes`]). Exceeding it is the runtime error
    /// `ValueTooLarge`.
    pub max_value_bytes: usize,
    /// The maximum total size (bytes; the estimate of [`crate::value::Value::approx_bytes`]) of values held in variables.
    /// Counts module variables, host-declared variables and local variables (including call stack frames and `fn` call
    /// frames). Exceeding it is the runtime error `MemoryLimitExceeded`. `None` means no limit. The default is 64 MiB.
    pub max_total_bytes: Option<usize>,
    /// Passed stop points (`module.label#id`). Read by `seen`. Also used when rebuilding the arguments of a stop point on load,
    /// so it is part of the settings passed to `Vm::load`. To replace it later, use [`crate::vm::Vm::set_seen_points`].
    pub seen_points: Vec<String>,
    /// The maximum number of entries kept in the history of stop points ([`crate::vm::Vm::history`]). The oldest are dropped.
    /// 0 means nothing is recorded. The default is 200.
    pub history_limit: usize,
    /// The maximum number of inputs kept after the checkpoint, for saves taken while local variables hold iterators
    /// (`spec/host/04-save/`, 4.3). Beyond it the inputs are dropped, and loading such a save goes back to the checkpoint.
    /// The default is 10000.
    pub replay_limit: usize,
    /// Whether the conditions of the contract attributes are checked. The default is [`ContractCheck::Check`].
    pub contracts: ContractCheck,
    /// The seed of the random generator (`random`). The same seed, script and input give the same sequence. On load, the state
    /// of the random generator in the save is used (the seed is not).
    pub seed: u64,
    /// Persistent data (the bytes returned by [`crate::vm::Vm::save_persistent`]). If present, the values of
    /// `persistent var`s and the passed stop points are put in when creating (loading) the VM. Takes priority over
    /// `seen_points` (passed stop points are replaced by this). When rebuilding the arguments of a stop point on load,
    /// scripts that read `persistent var`s and `seen` get the same arguments as when saved. To pass it later, use
    /// [`crate::vm::Vm::load_persistent`].
    pub persistent: Option<Vec<u8>>,
    /// How loads treat variables whose type no longer matches the scripts. Applies to `Vm::load`, `Vm::new` with
    /// `persistent` and `Vm::load_persistent`. The default is [`LoadPolicy::Strict`].
    pub load_policy: LoadPolicy,
    /// The token that interrupts a `run` from another thread (`spec/host/01-execution/`, 1.9a). If `None`, the VM makes its
    /// own (get it with [`crate::vm::Vm::interrupt_handle`]). Pass one to share it between VMs.
    pub interrupt: Option<InterruptHandle>,
    /// The host's clock. Commands read it with [`crate::Ctx::now`] to put times on records (`log`); it changes neither
    /// what scripts do nor the saves. `None` (the default): commands cannot read the time.
    pub clock: Option<Clock>,
    /// The steps in one second, when `flow::wait` is counted in fixed steps. The core does not count waits: those that do
    /// (the host, [`crate::tools::clock`]) read it with [`crate::Vm::step_rate`]. Not saved. `None` (the default): waits are
    /// counted by the time that passes.
    pub step_rate: Option<StepRate>,
    /// Read-only data that the host lends to commands ([`crate::Ctx::host`]), such as a large map that should not go into
    /// saves. Not saved and not part of any fingerprint. To replace it later, use [`crate::vm::Vm::set_host_data`].
    pub host_data: HostData,
}

impl Default for VmConfig {
    fn default() -> Self {
        Self {
            max_cost_per_run: Some(50_000_000),
            max_call_depth: 256,
            max_fibers: 256,
            record_fibers: false,
            start: "start".to_string(),
            max_value_bytes: 16 * 1024 * 1024,
            max_total_bytes: Some(DEFAULT_MAX_TOTAL_BYTES),
            seen_points: Vec::new(),
            history_limit: DEFAULT_HISTORY_LIMIT,
            replay_limit: DEFAULT_REPLAY_LIMIT,
            seed: DEFAULT_SEED,
            contracts: ContractCheck::Check,
            persistent: None,
            load_policy: LoadPolicy::Strict,
            interrupt: None,
            clock: None,
            step_rate: None,
            host_data: HostData::default(),
        }
    }
}

impl VmConfig {
    /// Sets the host's clock (usually `SystemTime::now`, with the feature `std`).
    pub fn clock<T: Into<Timestamp>>(
        mut self,
        now: impl Fn() -> T + Send + Sync + 'static,
    ) -> Self {
        self.clock = Some(Clock::new(now));
        self
    }

    /// Counts `flow::wait` in fixed steps ([`VmConfig::step_rate`]), such as `StepRate::new(60)`. `None` counts by the time that
    /// passes.
    pub fn step_rate(mut self, rate: Option<StepRate>) -> Self {
        self.step_rate = rate;
        self
    }

    /// Lends `data` to commands ([`crate::Ctx::host`]), replacing a value of the same type.
    pub fn host_data<T: core::any::Any + Send + Sync>(mut self, data: alloc::sync::Arc<T>) -> Self {
        self.host_data.insert(data);
        self
    }

    /// Sets how loads treat variables whose type no longer matches the scripts.
    pub fn load_policy(mut self, policy: LoadPolicy) -> Self {
        self.load_policy = policy;
        self
    }

    /// Sets the maximum size of one value (bytes).
    pub fn max_value_bytes(mut self, bytes: usize) -> Self {
        self.max_value_bytes = bytes;
        self
    }

    /// Sets the maximum total size of values held in variables (bytes; `None` means no limit).
    pub fn max_total_bytes(mut self, bytes: Option<usize>) -> Self {
        self.max_total_bytes = bytes;
        self
    }

    /// Sets the label to start from (`module.label`; with one module, just the label name also works).
    pub fn start(mut self, label: &str) -> Self {
        self.start = label.to_string();
        self
    }

    /// Sets the passed stop points (`module.label#id`; as returned by [`crate::vm::Vm::seen_points`]).
    pub fn seen_points<I, S>(mut self, points: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.seen_points = points.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the maximum number of inputs kept for replaying on load ([`VmConfig::replay_limit`]).
    pub fn replay_limit(mut self, limit: usize) -> Self {
        self.replay_limit = limit;
        self
    }

    /// Sets the maximum number of entries in the history of stop points (0 means nothing is recorded).
    pub fn history_limit(mut self, limit: usize) -> Self {
        self.history_limit = limit;
        self
    }

    /// Sets the seed of the random generator.
    pub fn seed(mut self, seed: u64) -> Self {
        self.seed = seed;
        self
    }

    /// Sets the persistent data (the bytes of [`crate::vm::Vm::save_persistent`]).
    pub fn persistent_data(mut self, bytes: Vec<u8>) -> Self {
        self.persistent = Some(bytes);
        self
    }

    /// Sets the maximum depth of calls.
    pub fn max_call_depth(mut self, depth: u32) -> Self {
        self.max_call_depth = depth;
        self
    }

    /// Sets the maximum number of fibers alive at the same time (the main flow included).
    pub fn max_fibers(mut self, n: u32) -> Self {
        self.max_fibers = n;
        self
    }

    /// Sets whether the start and the end of fibers are recorded ([`VmConfig::record_fibers`]).
    pub fn record_fibers(mut self, on: bool) -> Self {
        self.record_fibers = on;
        self
    }

    /// Sets the token that interrupts a `run`.
    pub fn interrupt(mut self, handle: InterruptHandle) -> Self {
        self.interrupt = Some(handle);
        self
    }

    /// Sets the maximum cost of one `run`.
    pub fn max_cost_per_run(mut self, cost: Option<u64>) -> Self {
        self.max_cost_per_run = cost;
        self
    }
}
