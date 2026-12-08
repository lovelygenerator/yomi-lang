//! The host's clock.

use std::sync::Arc;
use std::time::SystemTime;

/// The host's clock, given with [`crate::VmConfig::clock`] (`spec/host/01-execution.md`, 1.9). Commands read it with
/// [`crate::Ctx::now`]; the core and the scripts never do.
#[derive(Clone)]
pub struct Clock(Arc<dyn Fn() -> SystemTime + Send + Sync>);

impl Clock {
    /// A clock that calls `f`.
    pub fn new(f: impl Fn() -> SystemTime + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }

    /// The time now.
    pub fn now(&self) -> SystemTime {
        (self.0)()
    }
}

impl std::fmt::Debug for Clock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Clock")
    }
}
