//! The fixed-point number of scripts (`fixed`): a 64-bit integer with 16 fractional bits.

#[cfg_attr(feature = "std", expect(unused_imports))]
use crate::base::float::FloatExt as _;

use serde::{Deserialize, Serialize};

/// A `fixed` value: `bits / 65536`, from `-2^47` to just under `2^47` in steps of `1/65536`.
///
/// Arithmetic is exact except for `*` and `/`, which round toward zero. The text form ([`Fixed`]'s `Display`) is the exact
/// decimal (`1.5`, `-0.25`, `3.0`).
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Fixed(i64);

/// `10^16 / 2^16`: one fractional step written with 16 decimal places.
const STEP_DECIMAL: u128 = 152_587_890_625;

impl Fixed {
    /// The number of fractional bits.
    pub const FRAC_BITS: u32 = 16;
    /// The value 1.
    pub const ONE: Fixed = Fixed(1 << 16);
    /// The value 0.
    pub const ZERO: Fixed = Fixed(0);
    /// The smallest value (`-2^47`).
    pub const MIN: Fixed = Fixed(i64::MIN);
    /// The largest value (`2^47 - 1/65536`).
    pub const MAX: Fixed = Fixed(i64::MAX);

    /// The value whose internal integer is `bits` (`bits / 65536`).
    pub const fn from_bits(bits: i64) -> Self {
        Fixed(bits)
    }

    /// The internal integer (`value * 65536`).
    pub const fn to_bits(self) -> i64 {
        self.0
    }

    /// The integer `n`, or `None` out of range.
    pub fn from_int(n: i64) -> Option<Self> {
        n.checked_mul(1 << 16).map(Fixed)
    }

    /// The nearest value to `x` (ties to the even internal integer), or `None` if `x` is not finite or out of range.
    pub fn from_f64(x: f64) -> Option<Self> {
        if !x.is_finite() {
            return None;
        }
        let scaled = x * 65536.0;
        let r = scaled.round_ties_even();
        // `i64::MAX as f64` is 2^63, which is out of range
        if !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&r) {
            return None;
        }
        Some(Fixed(r as i64))
    }

    /// The nearest `f64`.
    pub fn to_f64(self) -> f64 {
        self.0 as f64 / 65536.0
    }

    /// The integer part, rounded toward zero.
    pub const fn to_int(self) -> i64 {
        self.0 / (1 << 16)
    }

    /// The largest integer not above the value.
    pub const fn floor(self) -> i64 {
        self.0 >> 16
    }

    /// The smallest integer not below the value.
    pub const fn ceil(self) -> i64 {
        ((self.0 as i128 + 0xFFFF) >> 16) as i64
    }

    /// The nearest integer, halves away from zero.
    pub const fn round(self) -> i64 {
        let half = 1i128 << 15;
        let b = self.0 as i128;
        if b >= 0 {
            ((b + half) >> 16) as i64
        } else {
            -((-b + half) >> 16) as i64
        }
    }

    /// `self + rhs`, or `None` on overflow.
    pub fn checked_add(self, rhs: Fixed) -> Option<Fixed> {
        self.0.checked_add(rhs.0).map(Fixed)
    }

    /// `self - rhs`, or `None` on overflow.
    pub fn checked_sub(self, rhs: Fixed) -> Option<Fixed> {
        self.0.checked_sub(rhs.0).map(Fixed)
    }

    /// `self * rhs` rounded toward zero, or `None` on overflow.
    pub fn checked_mul(self, rhs: Fixed) -> Option<Fixed> {
        let p = (self.0 as i128 * rhs.0 as i128) / (1 << 16);
        i64::try_from(p).ok().map(Fixed)
    }

    /// `self / rhs` rounded toward zero, or `None` if `rhs` is 0 or on overflow.
    pub fn checked_div(self, rhs: Fixed) -> Option<Fixed> {
        if rhs.0 == 0 {
            return None;
        }
        let q = ((self.0 as i128) << 16) / rhs.0 as i128;
        i64::try_from(q).ok().map(Fixed)
    }

    /// The remainder of `self / rhs` (the sign of `self`), or `None` if `rhs` is 0.
    pub fn checked_rem(self, rhs: Fixed) -> Option<Fixed> {
        self.0.checked_rem(rhs.0).map(Fixed)
    }

    /// `-self`, or `None` for [`Fixed::MIN`].
    pub fn checked_neg(self) -> Option<Fixed> {
        self.0.checked_neg().map(Fixed)
    }

    /// `self + (other - self) * x` computed exactly and rounded to the nearest value (halves away from zero), as the
    /// scripts' `a.lerp(b, x)`. `None` if `x` is not finite or the result is out of range.
    pub fn checked_lerp(self, other: Fixed, x: f64) -> Option<Fixed> {
        checked_lerp_int(self.0, other.0, x).map(Fixed)
    }

    /// Reads a decimal (`1.5`, `-3`, `0.0001`), rounding to the nearest value (ties to the even internal integer). `None` if
    /// it is not a decimal or is out of range.
    pub fn parse_decimal(text: &str) -> Option<Fixed> {
        let (neg, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let magnitude = i128::from(decimal_bits(digits)?);
        let bits = if neg { -magnitude } else { magnitude };
        i64::try_from(bits).ok().map(Fixed)
    }
}

/// The internal integer of the unsigned decimal `digits` (`1.5`, `3`), rounded to the nearest (ties to even), or `None`
/// if it is not such a decimal or does not fit in `u64`.
/// Whether the unsigned decimal `digits` is exactly a `fixed` value (a multiple of `1/65536`; not checked for range).
pub(crate) fn decimal_exact(digits: &str) -> bool {
    let frac = digits
        .split_once('.')
        .map_or("", |(_, f)| f)
        .trim_end_matches('0');
    // A multiple of 1/65536 has at most 16 fractional digits
    if frac.len() > 16 {
        return false;
    }
    let num: u128 = if frac.is_empty() {
        0
    } else {
        match frac.parse() {
            Ok(n) => n,
            Err(_) => return false,
        }
    };
    (num * 65536).is_multiple_of(10u128.pow(frac.len() as u32))
}

pub(crate) fn decimal_bits(digits: &str) -> Option<u64> {
    {
        let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
        if int.is_empty() || !int.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        if !frac.bytes().all(|b| b.is_ascii_digit()) || (digits.contains('.') && frac.is_empty()) {
            return None;
        }
        let int: u128 = int.parse().ok().filter(|n| *n < 1 << 64)?;
        // Ties have at most 17 fractional digits, so 32 digits and whether anything nonzero follows decide the rounding
        // exactly, and `num * 65536 * 2` stays within `u128`
        let sticky = frac.len() > 32 && frac.bytes().skip(32).any(|b| b != b'0');
        let frac = &frac[..frac.len().min(32)];
        let scale = 10u128.pow(frac.len() as u32);
        let num: u128 = if frac.is_empty() {
            0
        } else {
            frac.parse().ok()?
        };
        // frac_bits = num * 65536 / scale, rounded half to even
        let wide = num * 65536;
        let (q, r) = (wide / scale, wide % scale);
        let q = match (r * 2).cmp(&scale) {
            core::cmp::Ordering::Greater => q + 1,
            core::cmp::Ordering::Equal if sticky || q % 2 == 1 => q + 1,
            _ => q,
        };
        u64::try_from((int << 16) + q).ok()
    }
}

impl core::fmt::Display for Fixed {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mag = self.0.unsigned_abs();
        let (int, frac) = (mag >> 16, u128::from(mag & 0xFFFF));
        if self.0 < 0 {
            f.write_str("-")?;
        }
        let digits = format!("{:016}", frac * STEP_DECIMAL);
        let digits = digits.trim_end_matches('0');
        write!(f, "{int}.{}", if digits.is_empty() { "0" } else { digits })
    }
}

/// `a + (b - a) * x` computed exactly and rounded to the nearest integer (halves away from zero), as the scripts'
/// `a.lerp(b, x)` of `int`. `None` if `x` is not finite or the result is out of range.
pub fn checked_lerp_int(a: i64, b: i64, x: f64) -> Option<i64> {
    if !x.is_finite() {
        return None;
    }
    crate::value::numeric::lerp_exact(a, b, x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    #[test]
    fn text_is_the_exact_decimal() {
        assert_eq!(Fixed::ONE.to_string(), "1.0");
        assert_eq!(Fixed::from_bits(0x18000).to_string(), "1.5");
        assert_eq!(Fixed::from_bits(-0x4000).to_string(), "-0.25");
        assert_eq!(Fixed::from_bits(1).to_string(), "0.0000152587890625");
        assert_eq!(Fixed::ZERO.to_string(), "0.0");
        assert_eq!(Fixed::MIN.to_string(), "-140737488355328.0");
    }

    #[test]
    fn decimals_round_to_the_nearest_value() {
        assert_eq!(Fixed::parse_decimal("1.5"), Some(Fixed::from_bits(0x18000)));
        assert_eq!(Fixed::parse_decimal("-3"), Some(Fixed::from_bits(-3 << 16)));
        assert_eq!(Fixed::parse_decimal("0.1"), Some(Fixed::from_bits(6554)));
        // Exactly half a step: to the even internal integer
        assert_eq!(
            Fixed::parse_decimal("0.00000762939453125"),
            Some(Fixed::ZERO)
        );
        assert_eq!(
            Fixed::parse_decimal("0.0000228881835937500"),
            Some(Fixed::from_bits(2))
        );
        assert_eq!(Fixed::parse_decimal("140737488355328"), None);
        assert_eq!(Fixed::parse_decimal("-140737488355328"), Some(Fixed::MIN));
        assert_eq!(Fixed::parse_decimal("1."), None);
        assert_eq!(Fixed::parse_decimal("x"), None);
        // Just above half a step, beyond the digits used for the comparison
        assert_eq!(
            Fixed::parse_decimal("0.0000076293945312500000000000000000000001"),
            Some(Fixed::from_bits(1))
        );
        // Long fractions do not overflow
        assert_eq!(
            Fixed::parse_decimal(&format!("0.{}", "9".repeat(60))),
            Some(Fixed::ONE)
        );
        // A tie in a value that an `f64` cannot hold exactly
        assert_eq!(
            Fixed::parse_decimal("100000000000.00000762939453125"),
            Some(Fixed::from_bits(100_000_000_000 << 16))
        );
        assert_eq!(
            Fixed::parse_decimal("1000000000000.0000152587890625"),
            Some(Fixed::from_bits((1_000_000_000_000 << 16) + 1))
        );
        for t in ["1.5", "-0.25", "0.0000152587890625", "3.0"] {
            assert_eq!(Fixed::parse_decimal(t).unwrap().to_string(), t);
        }
    }

    #[test]
    fn arithmetic_rounds_toward_zero_and_reports_overflow() {
        let f = |x: f64| Fixed::from_f64(x).unwrap();
        assert_eq!(f(1.5).checked_mul(f(2.0)), Some(f(3.0)));
        assert_eq!(f(1.0).checked_div(f(3.0)), Some(Fixed::from_bits(21845)));
        assert_eq!(f(-1.0).checked_div(f(3.0)), Some(Fixed::from_bits(-21845)));
        assert_eq!(f(1.0).checked_div(Fixed::ZERO), None);
        assert_eq!(Fixed::MAX.checked_add(Fixed::from_bits(1)), None);
        assert_eq!(Fixed::MAX.checked_mul(f(2.0)), None);
        assert_eq!(f(5.5).checked_rem(f(2.0)), Some(f(1.5)));
        assert_eq!(f(-2.5).floor(), -3);
        assert_eq!(f(-2.5).ceil(), -2);
        assert_eq!(f(-2.5).round(), -3);
        assert_eq!(f(2.5).round(), 3);
        assert_eq!(f(-2.5).to_int(), -2);
        assert_eq!(Fixed::from_f64(f64::NAN), None);
        assert_eq!(Fixed::from_f64(1e15), None);
    }
}

#[cfg(feature = "fixed")]
impl From<fixed::types::I48F16> for Fixed {
    /// The same value: both are 64-bit integers with 16 fractional bits.
    fn from(x: fixed::types::I48F16) -> Self {
        Fixed(x.to_bits())
    }
}

#[cfg(feature = "fixed")]
impl From<Fixed> for fixed::types::I48F16 {
    /// The same value: both are 64-bit integers with 16 fractional bits.
    fn from(x: Fixed) -> Self {
        fixed::types::I48F16::from_bits(x.0)
    }
}

#[cfg(all(test, feature = "fixed"))]
mod fixed_crate_tests {
    use super::Fixed;
    use fixed::types::I48F16;

    #[test]
    fn converts_to_and_from_i48f16_without_loss() {
        for bits in [0, 1, -1, 98304, -98304, i64::MIN, i64::MAX] {
            let ours = Fixed::from_bits(bits);
            let theirs = I48F16::from(ours);
            assert_eq!(theirs.to_bits(), bits);
            assert_eq!(Fixed::from(theirs), ours);
        }
        assert_eq!(
            I48F16::from(Fixed::from_int(3).unwrap()),
            I48F16::from_num(3)
        );
    }
}
