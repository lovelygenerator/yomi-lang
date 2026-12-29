//! The `f64` methods that only the standard library has, computed with `libm` so that they work without it.

/// Rounding and remainders of `f64` (`std` has them as inherent methods, which win when it is linked; the results are the
/// same, as these operations are exact).
#[allow(dead_code)]
pub(crate) trait FloatExt {
    fn floor(self) -> f64;
    fn round(self) -> f64;
    fn trunc(self) -> f64;
    fn fract(self) -> f64;
    fn rem_euclid(self, rhs: f64) -> f64;
}

impl FloatExt for f64 {
    fn floor(self) -> f64 {
        libm::floor(self)
    }
    fn round(self) -> f64 {
        libm::round(self)
    }
    fn trunc(self) -> f64 {
        libm::trunc(self)
    }
    fn fract(self) -> f64 {
        self - libm::trunc(self)
    }
    fn rem_euclid(self, rhs: f64) -> f64 {
        let r = self % rhs;
        if r < 0.0 { r + rhs.abs() } else { r }
    }
}
