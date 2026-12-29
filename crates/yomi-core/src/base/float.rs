//! The `f64` methods that only the standard library has, computed with `libm` so that they work without it.

/// Rounding of `f64` (`std` has them as inherent methods, which win when it is linked; the results are the
/// same, as these operations are exact).
#[cfg_attr(feature = "std", allow(dead_code))]
pub(crate) trait FloatExt {
    fn floor(self) -> f64;
    fn ceil(self) -> f64;
    fn round(self) -> f64;
    fn round_ties_even(self) -> f64;
    fn trunc(self) -> f64;
}

impl FloatExt for f64 {
    fn floor(self) -> f64 {
        libm::floor(self)
    }
    fn ceil(self) -> f64 {
        libm::ceil(self)
    }
    fn round(self) -> f64 {
        libm::round(self)
    }
    fn round_ties_even(self) -> f64 {
        libm::rint(self)
    }
    fn trunc(self) -> f64 {
        libm::trunc(self)
    }
}
