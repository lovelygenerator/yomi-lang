//! The host's clock and the time it gives.

use alloc::sync::Arc;

use serde::{Deserialize, Serialize};

const NANOS_PER_SEC: u32 = 1_000_000_000;

/// A point in time: the time since the UNIX epoch (1970-01-01T00:00:00Z), in seconds and nanoseconds
/// (`spec/host/01-execution/`, 1.9). Times before the epoch have negative seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "RawTimestamp")]
pub struct Timestamp {
    secs: i64,
    // Always below `NANOS_PER_SEC`, so the derived order is the order in time.
    nanos: u32,
}

#[derive(Deserialize)]
struct RawTimestamp {
    secs: i64,
    nanos: u32,
}

impl TryFrom<RawTimestamp> for Timestamp {
    type Error = &'static str;

    fn try_from(r: RawTimestamp) -> Result<Self, Self::Error> {
        Timestamp::from_unix(r.secs, r.nanos).ok_or("nanos must be below 1,000,000,000")
    }
}

impl Timestamp {
    /// The UNIX epoch (1970-01-01T00:00:00Z).
    pub const UNIX_EPOCH: Timestamp = Timestamp { secs: 0, nanos: 0 };

    /// The time `secs` seconds and `nanos` nanoseconds after the epoch. `None` if `nanos` is not below 1,000,000,000.
    pub fn from_unix(secs: i64, nanos: u32) -> Option<Timestamp> {
        (nanos < NANOS_PER_SEC).then_some(Timestamp { secs, nanos })
    }

    /// The time `millis` milliseconds after the epoch.
    pub fn from_unix_millis(millis: i64) -> Timestamp {
        Timestamp {
            secs: millis.div_euclid(1000),
            nanos: (millis.rem_euclid(1000) as u32) * 1_000_000,
        }
    }

    /// The whole seconds since the epoch (rounded down, so negative before the epoch).
    pub fn unix_secs(&self) -> i64 {
        self.secs
    }

    /// The nanoseconds after [`Timestamp::unix_secs`] (below 1,000,000,000).
    pub fn subsec_nanos(&self) -> u32 {
        self.nanos
    }

    /// The milliseconds since the epoch (rounded down; saturates at the limits of `i64`).
    pub fn unix_millis(&self) -> i64 {
        self.secs
            .saturating_mul(1000)
            .saturating_add(i64::from(self.nanos / 1_000_000))
    }
}

#[cfg(feature = "std")]
impl From<std::time::SystemTime> for Timestamp {
    fn from(t: std::time::SystemTime) -> Timestamp {
        let sat = |s: u64| i64::try_from(s).unwrap_or(i64::MAX);
        match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => Timestamp {
                secs: sat(d.as_secs()),
                nanos: d.subsec_nanos(),
            },
            Err(e) => {
                let d = e.duration();
                let secs = sat(d.as_secs()).saturating_neg();
                match d.subsec_nanos() {
                    0 => Timestamp { secs, nanos: 0 },
                    n => Timestamp {
                        secs: secs.saturating_sub(1),
                        nanos: NANOS_PER_SEC - n,
                    },
                }
            }
        }
    }
}

/// Panics if the time cannot be held by `SystemTime` on this platform.
#[cfg(feature = "std")]
impl From<Timestamp> for std::time::SystemTime {
    fn from(t: Timestamp) -> std::time::SystemTime {
        use std::time::{Duration, UNIX_EPOCH};
        let nanos = Duration::from_nanos(u64::from(t.nanos));
        if t.secs >= 0 {
            UNIX_EPOCH + Duration::from_secs(t.secs as u64) + nanos
        } else {
            UNIX_EPOCH - Duration::from_secs(t.secs.unsigned_abs()) + nanos
        }
    }
}

/// The host's clock, given with [`crate::VmConfig::clock`] (`spec/host/01-execution/`, 1.9). Commands read it with
/// [`crate::Ctx::now`]; the core and the scripts never do.
#[derive(Clone)]
pub struct Clock(Arc<dyn Fn() -> Timestamp + Send + Sync>);

impl Clock {
    /// A clock that calls `f` (with the feature `std`, `SystemTime::now` works).
    pub fn new<T: Into<Timestamp>>(f: impl Fn() -> T + Send + Sync + 'static) -> Self {
        Self(Arc::new(move || f().into()))
    }

    /// The time now.
    pub fn now(&self) -> Timestamp {
        (self.0)()
    }
}

impl core::fmt::Debug for Clock {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Clock")
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[test]
    fn system_time_round_trips_on_both_sides_of_the_epoch() {
        for t in [
            UNIX_EPOCH,
            UNIX_EPOCH + Duration::new(1_765_000_000, 123_456_789),
            UNIX_EPOCH - Duration::new(3, 250_000_000),
            UNIX_EPOCH - Duration::from_secs(10),
        ] {
            assert_eq!(SystemTime::from(Timestamp::from(t)), t);
        }
        let before = Timestamp::from(UNIX_EPOCH - Duration::new(3, 250_000_000));
        assert_eq!(
            (before.unix_secs(), before.subsec_nanos()),
            (-4, 750_000_000)
        );
        assert_eq!(before.unix_millis(), -3250);
    }

    #[test]
    fn millis_round_down() {
        assert_eq!(
            Timestamp::from_unix_millis(-1),
            Timestamp::from_unix(-1, 999_000_000).unwrap()
        );
        assert_eq!(Timestamp::from_unix_millis(1500).unix_millis(), 1500);
        assert!(Timestamp::from_unix(0, 1_000_000_000).is_none());
        assert!(Timestamp::from_unix_millis(-1) < Timestamp::UNIX_EPOCH);
    }
}
