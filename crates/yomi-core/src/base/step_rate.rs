//! Counting waits in fixed steps (`spec/packages/flow.md`).

use core::num::NonZeroU32;
use core::time::Duration;

const NANOS_PER_SEC: u128 = 1_000_000_000;

/// The number of steps in one second, for a host that counts `flow::wait` in fixed steps instead of adding up the time of
/// each frame: a wait of the same seconds then always ends after the same number of steps. Given with
/// [`crate::VmConfig::step_rate`].
///
/// ```
/// use core::time::Duration;
/// use yomi_core::StepRate;
///
/// let rate = StepRate::new(60).unwrap();
/// assert_eq!(rate.steps(1.0), 60);
/// assert_eq!(rate.steps(0.01), 1); // rounded up
/// // The time waited (`Vm::waited`) is in seconds, so a save made at 30 steps a second goes on at 60
/// let waited = StepRate::new(30).unwrap().duration(10);
/// assert_eq!(rate.steps_left(1.0, waited), 40);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StepRate(NonZeroU32);

impl StepRate {
    /// `per_second` steps in one second; `None` for 0.
    pub const fn new(per_second: u32) -> Option<Self> {
        match NonZeroU32::new(per_second) {
            Some(n) => Some(Self(n)),
            None => None,
        }
    }

    /// The steps in one second.
    pub const fn per_second(self) -> u32 {
        self.0.get()
    }

    /// The length of `steps` steps, to the nearest nanosecond.
    pub fn duration(self, steps: u64) -> Duration {
        let rate = u128::from(self.per_second());
        let nanos = (u128::from(steps) * NANOS_PER_SEC + rate / 2) / rate;
        // At most `u64::MAX` seconds, as the rate is at least 1
        Duration::new(
            (nanos / NANOS_PER_SEC) as u64,
            (nanos % NANOS_PER_SEC) as u32,
        )
    }

    /// The steps a wait of `seconds` takes, rounded up (0 for 0 or less).
    pub fn steps(self, seconds: f64) -> u64 {
        // `1.1 * 60.0` is a little over 66
        const ROUNDING: f64 = 1e-6;
        libm::ceil(seconds * f64::from(self.per_second()) - ROUNDING) as u64
    }

    /// The whole steps in the time waited `waited`. Less than a thousandth of a step short of a whole step counts as one,
    /// as the time is in nanoseconds.
    pub fn steps_done(self, waited: Duration) -> u64 {
        const ROUNDING: f64 = 1e-3;
        libm::floor(waited.as_secs_f64() * f64::from(self.per_second()) + ROUNDING) as u64
    }

    /// The steps left of a wait of `seconds` that has waited `waited`.
    pub fn steps_left(self, seconds: f64, waited: Duration) -> u64 {
        self.steps(seconds).saturating_sub(self.steps_done(waited))
    }

    /// `waited`, without the error of the nanoseconds when it is a whole number of steps, so that the errors of many frames
    /// do not add up.
    pub(crate) fn settle(self, waited: Duration) -> Duration {
        let whole = self.duration(self.steps_done(waited));
        let step = Duration::from_secs(1) / self.per_second();
        if waited.abs_diff(whole) <= step / 1000 {
            whole
        } else {
            waited
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // @spec: pkg-flow.step-rate.type
    #[test]
    fn a_wait_of_whole_steps_is_not_rounded_up_by_the_error_of_the_product() {
        for per_second in [24, 30, 50, 60, 64, 120, 144] {
            let rate = StepRate::new(per_second).unwrap();
            for steps in 0..5000 {
                let seconds = steps as f64 / f64::from(per_second);
                assert_eq!(rate.steps(seconds), steps, "{steps} at {per_second}");
                assert_eq!(rate.steps_done(rate.duration(steps)), steps);
            }
        }
        let rate = StepRate::new(60).unwrap();
        assert_eq!(rate.steps(1.1), 66);
        assert_eq!(rate.steps(0.001), 1);
        assert_eq!(rate.steps(0.0), 0);
        assert_eq!(rate.steps(f64::INFINITY), u64::MAX);
        assert_eq!(
            StepRate::new(1).unwrap().duration(u64::MAX),
            Duration::from_secs(u64::MAX)
        );
    }

    #[test]
    fn the_time_waited_counts_only_whole_steps_at_another_rate() {
        let rate = StepRate::new(30).unwrap();
        let waited = StepRate::new(60).unwrap().duration(21);
        assert_eq!(rate.steps_left(1.0, waited), 20);
    }

    // @spec: pkg-flow.step-rate.frame-length
    #[test]
    fn the_errors_of_many_frames_do_not_add_up() {
        for per_second in [30, 60] {
            let rate = StepRate::new(per_second).unwrap();
            let mut waited = Duration::ZERO;
            for _ in 0..600_000 {
                waited = rate.settle(waited + Duration::from_nanos(16_666_666));
            }
            assert_eq!(waited, Duration::from_secs(10_000), "{per_second}");
        }
    }

    // @spec: pkg-flow.step-rate.type
    #[test]
    fn zero_steps_a_second_is_refused() {
        assert_eq!(StepRate::new(0), None);
    }
}
