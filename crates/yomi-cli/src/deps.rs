//! The dependencies of the project of this process. Resolving them is in `yomi_resolver::deps`.

use std::sync::OnceLock;

pub use yomi_resolver::deps::*;

static CURRENT: OnceLock<Loaded> = OnceLock::new();

/// Sets the dependencies of this process (once, from `main`).
pub fn set_current(loaded: Loaded) {
    let _ = CURRENT.set(loaded);
}

/// The dependencies of this process, if any.
pub fn current() -> Option<&'static Loaded> {
    CURRENT.get()
}
