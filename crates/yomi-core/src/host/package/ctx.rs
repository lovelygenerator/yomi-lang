//! The entry to state that command functions receive.

use super::*;
use crate::base::interrupt::InterruptHandle;
use crate::base::rng::{RngSet, StreamError};

/// The type-erased entry that the VM passes to functions (the material for making a `Ctx`).
pub(crate) struct Env<'a> {
    pub index: usize,
    pub packages: &'a [PackageEntry],
    pub before: &'a [SliceBox],
    pub own: &'a mut SliceBox,
    pub after: &'a [SliceBox],
    pub persistent: &'a mut SliceBox,
    /// Set when the command asks for its persistent slice to write it ([`Ctx::persistent_mut`]).
    pub persistent_touched: &'a mut bool,
    pub rng: &'a mut RngSet,
    pub interrupt: &'a InterruptHandle,
    pub cost: &'a CostMeter,
    pub caller: Caller<'a>,
    pub clock: Option<&'a crate::base::clock::Clock>,
    pub host_data: &'a crate::base::host_data::HostData,
    pub cues: &'a mut CueBox,
    pub warnings: &'a mut Vec<(String, Vec<(&'static str, DiagArg)>)>,
    pub max_value_bytes: usize,
}

/// Where in the scripts a command was called ([`Ctx::caller`]).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caller<'a> {
    /// The module.
    pub module: &'a str,
    /// The label, or the `fn`, that called the command (inside the block of a `call`, the label that wrote the block).
    pub function: &'a str,
    /// The line (from 1; 0 if unknown).
    pub line: u32,
}

/// The cost a command adds while it runs ([`Ctx::charge`]), and how much is left before the limit of the run.
#[derive(Debug)]
pub(crate) struct CostMeter {
    pub room: u64,
    pub used: core::cell::Cell<u64>,
}

impl CostMeter {
    pub(crate) fn new(room: u64) -> Self {
        Self {
            room,
            used: core::cell::Cell::new(0),
        }
    }

    /// Adds `units`. `Err` when the total goes over the room left.
    pub(crate) fn charge(&self, units: u64) -> Result<(), CommandError> {
        let used = self.used.get().saturating_add(units);
        self.used.set(used);
        if used > self.room {
            return Err(CommandError::cost_limit_exceeded());
        }
        Ok(())
    }
}

/// The entry to state that command functions receive.
///
/// Effect commands get `&mut Ctx<P>`, query commands and random queries get `&Ctx<P>` (random queries also get [`Rngs`]). They can read and write only the state slice and
/// persistent slice of their own package `P`, and can read the state of other packages only for those declared in
/// `P::DEPENDS` ([`Ctx::dep`]). There are no files, and the time is only for records ([`Ctx::now`]).
pub struct Ctx<'a, P: Package> {
    pub(super) state: &'a mut P::State,
    pub(super) persistent: &'a mut P::Persistent,
    pub(super) persistent_touched: &'a mut bool,
    pub(super) before: &'a [SliceBox],
    pub(super) after: &'a [SliceBox],
    pub(super) index: usize,
    pub(super) packages: &'a [PackageEntry],
    /// `None` while a random query holds the generators as [`Rngs`] (it gets `&Ctx`, so `rng` is unreachable then).
    pub(super) rng: Option<&'a mut RngSet>,
    pub(super) interrupt: &'a InterruptHandle,
    pub(super) cost: &'a CostMeter,
    pub(super) caller: Caller<'a>,
    pub(super) clock: Option<&'a crate::base::clock::Clock>,
    pub(super) host_data: &'a crate::base::host_data::HostData,
    pub(super) cues: &'a mut P::Cues,
    pub(super) warnings: &'a mut Vec<(String, Vec<(&'static str, DiagArg)>)>,
    pub(super) max_value_bytes: usize,
}

impl<'a, P: Package> Ctx<'a, P> {
    /// Makes a context from the environment of running a command. `Err` if the state types do not match.
    pub(crate) fn new(env: Env<'a>) -> Result<Self, CommandError> {
        let state = env.own.downcast_mut::<P::State>().ok_or_else(|| {
            CommandError::with_code("core.state_type_mismatch", [("package", P::NAME.into())])
        })?;
        let persistent = env
            .persistent
            .downcast_mut::<P::Persistent>()
            .ok_or_else(|| {
                CommandError::with_code(
                    "core.persistent_type_mismatch",
                    [("package", P::NAME.into())],
                )
            })?;
        let cues = env.cues.downcast_mut::<P::Cues>().ok_or_else(|| {
            CommandError::with_code("core.state_type_mismatch", [("package", P::NAME.into())])
        })?;
        Ok(Self {
            state,
            cues,
            warnings: env.warnings,
            persistent,
            persistent_touched: env.persistent_touched,
            before: env.before,
            after: env.after,
            index: env.index,
            packages: env.packages,
            rng: Some(env.rng),
            interrupt: env.interrupt,
            cost: env.cost,
            caller: env.caller,
            clock: env.clock,
            host_data: env.host_data,
            max_value_bytes: env.max_value_bytes,
        })
    }

    /// Makes a context and lends the random generators separately (for random queries).
    pub(crate) fn with_rngs(env: Env<'a>) -> Result<(Self, Rngs<'a>), CommandError> {
        let mut ctx = Self::new(env)?;
        let set = ctx.rng.take().expect("new always fills rng");
        Ok((ctx, Rngs { set }))
    }

    /// The largest size of one value (`VmConfig::max_value_bytes`, `spec/host/01-execution/`, 1.9). A command that
    /// builds a large value can check it first and fail in its own way; a larger value it returns is a runtime error.
    pub fn max_value_bytes(&self) -> usize {
        self.max_value_bytes
    }

    /// Whether an interrupt is requested for the running VM (`spec/host/01-execution/`, 1.9a). A long command checks this
    /// now and then, and returns [`CommandError::interrupted`] if it is `true`.
    pub fn interrupted(&self) -> bool {
        self.interrupt.is_interrupted()
    }

    /// Adds `units` to the cost of the run (`spec/host/01-execution/`, 1.9) for work done inside the command. `Err` when
    /// the cost goes over the limit of the run; return it (`?`) and the run stops with `CostLimitExceeded`. A command
    /// adds the expected amount before doing large work, so that it does not start work that the limit does not allow. The
    /// sizes of the arguments and the result are added without it; work that grows faster than they do (comparing pairs,
    /// searching the state) is not. One unit is about 10 ns of work.
    pub fn charge(&self, units: u64) -> Result<(), CommandError> {
        self.cost.charge(units)
    }

    /// Where in the scripts the command was called (`spec/host/03-packages.md`, 3.3).
    pub fn caller(&self) -> Caller<'_> {
        self.caller
    }

    /// The time now by the host's clock ([`crate::VmConfig::clock`]; `spec/host/03-packages.md`, 3.3), `None` if the host
    /// gave none. Only for putting times on records: what a command does must not depend on it.
    pub fn now(&self) -> Option<crate::Timestamp> {
        self.clock.map(crate::base::clock::Clock::now)
    }

    /// The read-only data of type `T` that the host lent ([`crate::VmConfig::host_data`], [`crate::Vm::set_host_data`];
    /// `spec/host/03-packages.md`, 3.3), `None` if it lent none. It is not saved: a command that reads it must give the same
    /// result after a load only if the host lends the same data again.
    pub fn host<T: core::any::Any + Send + Sync>(&self) -> Option<&T> {
        self.host_data.get()
    }

    /// The cues of its own package (read; `spec/host/03-packages.md`, 3.6).
    pub fn cues(&self) -> &P::Cues {
        self.cues
    }

    /// The cues of its own package (write; effect commands only). Append only: the VM records the new ones in the order
    /// they were written.
    pub fn cues_mut(&mut self) -> &mut P::Cues {
        self.cues
    }

    /// The state slice and the cues of its own package, both writable (effect commands only), for a command that changes
    /// the state and adds a cue.
    pub fn state_and_cues_mut(&mut self) -> (&mut P::State, &mut P::Cues) {
        (self.state, self.cues)
    }

    /// Leaves a warning for the writer of the script without stopping it (effect commands only; `spec/host/03-packages.md`,
    /// 3.3): the host reads it with [`Vm::command_warnings`](crate::Vm::command_warnings), and `yomi test` fails on it. The
    /// code and the arguments are as in [`CommandError::with_code`].
    ///
    /// Only for a command without a return value whose arguments are right but whose target is not there now. It then
    /// changes nothing and returns `Ok`. The warnings of a call that returns `Err` are dropped.
    pub fn warn<I>(&mut self, code: impl Into<String>, args: I)
    where
        I: IntoIterator<Item = (&'static str, DiagArg)>,
    {
        self.warnings
            .push((code.into(), args.into_iter().collect()));
    }

    /// The state slice of its own package (read).
    pub fn state(&self) -> &P::State {
        self.state
    }

    /// The state slice of its own package (write). Only effect commands receive `&mut Ctx`.
    pub fn state_mut(&mut self) -> &mut P::State {
        self.state
    }

    /// The persistent slice of its own package (read).
    pub fn persistent(&self) -> &P::Persistent {
        self.persistent
    }

    /// The persistent slice of its own package (write). Not undone by rollback. Calling it counts as a change of persistent
    /// data ([`Vm::persistent_revision`](crate::Vm::persistent_revision)).
    pub fn persistent_mut(&mut self) -> &mut P::Persistent {
        *self.persistent_touched = true;
        self.persistent
    }

    /// The main stream of the core's random generator (the same sequence as `random` in scripts). Needs `&mut`, so only
    /// effect commands can use it (random queries get [`Rngs`]).
    pub fn rng(&mut self) -> &mut Rng {
        &mut self
            .rng
            .as_deref_mut()
            .expect("effect commands always have the generators")
            .main
    }

    /// The named random stream `name` (`spec/host/03-packages.md`, 3.3), made on first use. `Err` when the name is not 1 to
    /// 64 bytes, or when a 65th stream would be made; return it (`?`) and the run stops with `InvalidRandomStream` or
    /// `TooManyRandomStreams`.
    pub fn rng_stream(&mut self, name: &str) -> Result<&mut Rng, CommandError> {
        self.rng
            .as_deref_mut()
            .expect("effect commands always have the generators")
            .stream(name)
            .map_err(CommandError::from)
    }

    /// The state slice of dependency package `Q` (read only).
    ///
    /// `Err` if `Q` is not in `P::DEPENDS` or is not registered (becomes a runtime error).
    pub fn dep<Q: Package>(&self) -> Result<&Q::State, CommandError> {
        if !P::DEPENDS.contains(&Q::NAME) {
            return Err(CommandError::with_code(
                "core.dep_not_declared",
                [("package", P::NAME.into()), ("dep", Q::NAME.into())],
            ));
        }
        let j = self
            .packages
            .iter()
            .position(|e| e.name == Q::NAME)
            .ok_or_else(|| {
                CommandError::with_code("core.dep_not_registered", [("dep", Q::NAME.into())])
            })?;
        let slot = match j.cmp(&self.index) {
            core::cmp::Ordering::Less => &self.before[j],
            core::cmp::Ordering::Greater => &self.after[j - self.index - 1],
            core::cmp::Ordering::Equal => {
                return Err(CommandError::with_code(
                    "core.dep_is_self",
                    [("package", P::NAME.into())],
                ));
            }
        };
        slot.downcast_ref::<Q::State>().ok_or_else(|| {
            CommandError::with_code("core.state_type_mismatch", [("package", Q::NAME.into())])
        })
    }
}

/// The random generators lent to a random query (`spec/host/03-packages.md`, 3.3): the main stream and the named streams.
pub struct Rngs<'a> {
    set: &'a mut RngSet,
}

impl Rngs<'_> {
    /// The main stream (the same sequence as `random` in scripts).
    pub fn main(&mut self) -> &mut Rng {
        &mut self.set.main
    }

    /// The named stream `name`, made on first use. `Err` as in [`Ctx::rng_stream`].
    pub fn stream(&mut self, name: &str) -> Result<&mut Rng, CommandError> {
        self.set.stream(name).map_err(CommandError::from)
    }

    /// The main stream if `name` is empty, otherwise the named stream (the `stream` parameter of `std::rand`).
    pub fn main_or_stream(&mut self, name: &str) -> Result<&mut Rng, CommandError> {
        if name.is_empty() {
            Ok(self.main())
        } else {
            self.stream(name)
        }
    }
}

impl From<StreamError> for CommandError {
    fn from(e: StreamError) -> Self {
        match e {
            StreamError::InvalidName(name) => CommandError::invalid_random_stream(name),
            StreamError::TooMany => CommandError::too_many_random_streams(),
        }
    }
}
