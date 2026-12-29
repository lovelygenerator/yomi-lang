//! Process-wide counters that hand out a new number on each call, on targets with and without 64-bit atomics.

#[cfg(target_has_atomic = "64")]
pub(crate) struct Counter(core::sync::atomic::AtomicU64);

#[cfg(target_has_atomic = "64")]
impl Counter {
    pub(crate) const fn new() -> Self {
        Self(core::sync::atomic::AtomicU64::new(1))
    }

    pub(crate) fn next(&self) -> u64 {
        self.0.fetch_add(1, core::sync::atomic::Ordering::Relaxed)
    }
}

// Without 64-bit atomics the numbers wrap after 2^32 calls, far more than a small device makes.
#[cfg(not(target_has_atomic = "64"))]
pub(crate) struct Counter(core::sync::atomic::AtomicU32);

#[cfg(not(target_has_atomic = "64"))]
impl Counter {
    pub(crate) const fn new() -> Self {
        Self(core::sync::atomic::AtomicU32::new(1))
    }

    pub(crate) fn next(&self) -> u64 {
        u64::from(self.0.fetch_add(1, core::sync::atomic::Ordering::Relaxed))
    }
}
