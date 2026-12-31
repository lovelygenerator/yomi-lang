//! Keeps many sleeping runs of [Yomi](https://github.com/lovelygenerator/yomi-lang) scripts in a store, and resumes them
//! when events arrive or time limits pass.
//!
//! Production flows wait for agents' reports, people's decisions and timers for a long time. [`Runs`] saves each run
//! whenever it stops, keeps the index of what each run waits for (with the arguments, so that tools outside the host can
//! read it as a task board), and loads and resumes the runs an answer, an event or a time limit wakes up.
//!
//! - `event::wait` and `flow::wait` (yomi-std) are handled by [`Runs`]. Other stop commands go to a [`Handler`], which
//!   answers at once, puts the run to sleep (answered later with [`Runs::resume`]), or makes it fail.
//! - Time limits are absolute times computed when a run starts to wait ([`Clock`]); saves and scripts do not change.
//! - A run has a name the host gives ([`RunId`]) and a number [`Runs`] gives ([`RunKey`]: a group and a sequence
//!   number), so stores can be moved or merged without collisions.
//! - A save that cannot be loaded after the script changed is quarantined ([`Runs::retry`]); a run that failed can go
//!   back to its wait ([`Runs::revive`]). Other runs go on.
//! - The persistent data of the script is shared by all runs.
//! - With [`Runs::with_journal`], each run keeps a journal of where it stopped and what it was answered;
//!   [`Runs::replay`] runs the current program with those answers and tells whether it stops at the same places.
//!
//! ```
//! use std::sync::Arc;
//! use yomi_core::{CompileOptions, Registry, Source, Value, VmConfig, compile};
//! use yomi_runs::{MemoryStore, Reply, RunId, RunState, Runs, Stop};
//!
//! let mut reg = Registry::new();
//! yomi_std::register_all(&mut reg)?;
//! let source = "use std::event\nlabel start {\n    let r = @event::wait([\"approved\"])\n}\n";
//! let (program, _) = compile(&[Source::core("main", source)], &reg, &CompileOptions::default())
//!     .map_err(|d| format!("{d:?}"))?;
//! let program = Arc::new(program);
//! let handler = |_: &RunId, _: &Stop<'_>| Reply::Return(Value::Unit);
//! let mut runs = Runs::new(program, Arc::new(reg), VmConfig::default(), MemoryStore::new()?, handler)?;
//!
//! let id = RunId::new("req-1")?;
//! runs.start(id.clone(), None)?;
//! assert_eq!(runs.waiting_for("approved"), vec![&id]);
//! let steps = runs.deliver("approved", "{}", None)?;
//! assert_eq!(steps[0].state, RunState::Ended);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]

mod clock;
mod dir;
mod error;
mod journal;
mod observer;
mod runs;
mod store;
mod types;

pub use clock::{Clock, ManualClock, SystemClock};
pub use dir::DirStore;
pub use error::RunsError;
pub use observer::{Observer, RunCounts, StepKind, StepStart};
pub use runs::{Handler, Reply, Runs, Stop};
pub use store::{MemoryStore, Store};
pub use types::{
    FiberWait, Group, Replay, RunId, RunKey, RunMeta, RunState, Step, Timestamp, Wait,
};
