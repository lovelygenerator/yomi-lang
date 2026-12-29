//! Packages: units that group commands and the state slices they use (`spec/host/03-packages.md`).
//!
//! - `Package`: the declaration of a package (name, version, dependencies, state types, command registration, `migrate`).
//! - `Ctx`: the entry to the state that effect and query command functions receive.
//! - `CommandError`: a runtime error returned by a command function.
//!
//! The core does not interpret the contents of state slices. The VM holds type-erased containers (with functions for
//! cloning and serialization), and only the functions made at registration (captured by `Registry::package`) know the
//! types.

use crate::prelude::*;

use core::any::Any;
use core::marker::PhantomData;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::base::rng::Rng;
use crate::diag::DiagArg;
use crate::host::registry::{
    FromArgs, FromValue, IntoValue, Kind, Registry, RegistryError, VarHandle, YomiArgs, YomiType,
};
use crate::value::{Ty, Value};

mod ctx;
mod error;
mod functions;
mod reg;
mod slice;

pub use crate::value::TypeArg;
pub use ctx::*;
pub use error::*;
pub use functions::*;
pub use reg::*;
pub(crate) use slice::*;

/// The cues of a package ([`Package::Cues`]).
pub trait Cues: Clone + Default + Send + Sync + 'static {
    /// The number of cues. The VM compares it before and after a command and records the increase in the order the cues
    /// were written ([`Vm::cue_order`](crate::Vm::cue_order)), so cues are only appended.
    fn len(&self) -> usize;

    /// Whether there are no cues.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Cues for () {
    fn len(&self) -> usize {
        0
    }
}

impl<T: Clone + Send + Sync + 'static> Cues for Vec<T> {
    fn len(&self) -> usize {
        Vec::len(self)
    }
}

/// A package. A unit that groups commands and the state slices they use (per save, and shared by all saves).
///
/// ```
/// use serde::{Deserialize, Serialize};
/// use yomi_core::{Ctx, Package, PackageReg, Registry};
///
/// #[derive(Clone, Default, Serialize, Deserialize)]
/// struct Count(i64);
///
/// struct Counter;
/// impl Package for Counter {
///     const NAME: &'static str = "counter";
///     type State = Count;
///     type Persistent = ();
///     type Cues = ();
///     fn register(reg: &mut PackageReg<'_, Self>) {
///         reg.effect("counter::inc", |ctx: &mut Ctx<Counter>, n: i64| {
///             ctx.state_mut().0 += n;
///         });
///         reg.query("counter::get", |ctx: &Ctx<Counter>| -> i64 { ctx.state().0 });
///     }
/// }
///
/// let mut reg = Registry::new();
/// reg.package::<Counter>().unwrap();
/// ```
pub trait Package: Sized + 'static {
    /// The name. It becomes the first half of command names (`counter` in `counter::inc`) and the key of the state slice.
    const NAME: &'static str;
    /// The version of the state slice (`State`). Increase it when its shape changes.
    const VERSION: u32 = 1;
    /// Whether this is a standard package. If so, scripts write `use std::name` (`std` cannot be used as a module name).
    /// Packages made by the host keep the default `false` (`use name`).
    const STD: bool = false;
    /// The namespace written before the name in `use` (`Some("sketch")` makes scripts write `use sketch::name`).
    /// `STD = true` means the same as `Some("std")`. A namespace cannot be used as the first word of a module name.
    /// Packages made by the host usually keep the default `None` (`use name`).
    const NAMESPACE: Option<&'static str> = None;
    /// The names of the packages whose state this reads. They must be registered first.
    const DEPENDS: &'static [&'static str] = &[];
    /// The per-save state. `()` if there is none. Requires `Send + Sync` so the VM can run on other threads.
    type State: Clone + Serialize + DeserializeOwned + Default + Send + Sync + 'static;
    /// The version of the persistent slice (`Persistent`).
    const PERSISTENT_VERSION: u32 = 1;
    /// The version of the rules that determine command results (for example, how characters are counted). Separately from
    /// the shape of the state, increase it when a fix changes the result for the same arguments. Packages without state can
    /// use it too.
    ///
    /// It is recorded in saves, and if it differs from the current value on load, it appears in
    /// [`LoadReport::changed_rules`](crate::LoadReport::changed_rules) (the load continues; `migrate` is not called).
    const RULES_VERSION: u32 = 1;
    /// State shared by all saves (it goes into persistent data and is not undone by rollback). `()` if there is none.
    /// Requires `Send + Sync`.
    type Persistent: Clone + Serialize + DeserializeOwned + Default + Send + Sync + 'static;
    /// The cues: one-time events the commands add for the host (`spec/host/03-packages.md`, 3.6). `()` if there are none.
    ///
    /// They are kept apart from the state: they never go into saves or snapshots, and the VM empties them (back to
    /// `Default`) at the start of `run` and `resume` and right after loading or restoring. The host reads them with
    /// [`Vm::package_cues`](crate::Vm::package_cues) at a stop point, before the next `resume`.
    type Cues: Cues;

    /// Registers commands and variables. The first half of command and variable names must be `NAME`.
    fn register(reg: &mut PackageReg<'_, Self>);

    /// Makes the current `State` from the bytes of a save with an older version. Not called when the versions are the same.
    /// By default, returns `Err`, treating older versions as unreadable.
    fn migrate(old_version: u32, raw: &[u8]) -> Result<Self::State, MigrateError> {
        let _ = raw;
        Err(MigrateError::unsupported_version(old_version))
    }

    /// Makes the current `Persistent` from the bytes of a persistent slice with an older version. `Err` by default.
    fn migrate_persistent(old_version: u32, raw: &[u8]) -> Result<Self::Persistent, MigrateError> {
        let _ = raw;
        Err(MigrateError::unsupported_version(old_version))
    }
}
