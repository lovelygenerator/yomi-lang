//! Number formatting (`format_int`, `format_float`, `format_fixed`): exact decimal values rounded half away from zero.

use crate::prelude::*;

use yomi_core::{CommandError, Fixed};

/// The largest `digits` of `format_float` and of `format_fixed`.
pub(super) const FLOAT_DIGITS: i64 = 20;
pub(super) const FIXED_DIGITS: i64 = 16;

pub(super) fn out_of_range(command: &'static str, arg: &'static str, value: i64) -> CommandError {
    CommandError::with_code(
        "text.out_of_range",
        [
            ("command", command.into()),
            ("arg", arg.into()),
            ("value", value.into()),
        ],
    )
}

pub(super) fn format_int(n: i64, sep: &str, group: i64) -> Result<String, CommandError> {
    if group < 1 {
        return Err(out_of_range("text::format_int", "group", group));
    }
    let digits = n.unsigned_abs().to_string();
    let grouped = group_digits(&digits, sep, group as usize);
    Ok(if n < 0 {
        format!("-{grouped}")
    } else {
        grouped
    })
}

pub(super) fn format_float(x: f64, digits: i64, sep: &str) -> Result<String, CommandError> {
    if !(0..=FLOAT_DIGITS).contains(&digits) {
        return Err(out_of_range("text::format_float", "digits", digits));
    }
    // A precision beyond the longest exact expansion of an `f64` (1074 fractional digits) prints the exact value
    let exact = format!("{:.1100}", x.abs());
    let (int, frac) = exact
        .split_once('.')
        .expect("a precision always prints a point");
    Ok(round(x.is_sign_negative(), int, frac, digits as usize, sep))
}

pub(super) fn format_fixed(x: Fixed, digits: i64, sep: &str) -> Result<String, CommandError> {
    if !(0..=FIXED_DIGITS).contains(&digits) {
        return Err(out_of_range("text::format_fixed", "digits", digits));
    }
    let bits = x.to_bits();
    let abs = bits.unsigned_abs();
    // `10^16 / 2^16` is an integer, so 16 fractional digits are exact
    let frac = u128::from(abs & 0xffff) * 152_587_890_625;
    Ok(round(
        bits < 0,
        &(abs >> 16).to_string(),
        &format!("{frac:016}"),
        digits as usize,
        sep,
    ))
}

/// Rounds the exact decimal `int.frac` to `digits` fractional digits, half away from zero.
fn round(negative: bool, int: &str, frac: &str, digits: usize, sep: &str) -> String {
    let mut kept: Vec<u8> = int
        .bytes()
        .chain(frac.bytes().chain(core::iter::repeat(b'0')).take(digits))
        .collect();
    if frac.as_bytes().get(digits).is_some_and(|&d| d >= b'5') {
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    let split = kept.len() - digits;
    let int_part = core::str::from_utf8(&kept[..split]).expect("ASCII digits");
    let frac_part = core::str::from_utf8(&kept[split..]).expect("ASCII digits");
    let zero = kept.iter().all(|&d| d == b'0');
    let sign = if negative && !zero { "-" } else { "" };
    let int_part = if sep.is_empty() {
        int_part.to_string()
    } else {
        group_digits(int_part, sep, 3)
    };
    if digits == 0 {
        format!("{sign}{int_part}")
    } else {
        format!("{sign}{int_part}.{frac_part}")
    }
}

fn group_digits(digits: &str, sep: &str, group: usize) -> String {
    let mut out = String::with_capacity(digits.len() + digits.len() / group * sep.len());
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(group) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integers_are_grouped_from_the_right() {
        assert_eq!(format_int(-1234567, ",", 3).unwrap(), "-1,234,567");
        assert_eq!(format_int(123, ",", 3).unwrap(), "123");
        assert_eq!(
            format_int(i64::MIN, "_", 4).unwrap(),
            "-922_3372_0368_5477_5808"
        );
        assert_eq!(format_int(12345, "", 3).unwrap(), "12345");
        assert_eq!(
            format_int(1, ",", 0).unwrap_err().code(),
            "text.out_of_range"
        );
    }

    // @spec: pkg-text.format-number.exact
    #[test]
    fn floats_round_their_exact_value_half_away_from_zero() {
        assert_eq!(format_float(2.675, 2, "").unwrap(), "2.67");
        assert_eq!(format_float(0.5, 0, "").unwrap(), "1");
        assert_eq!(format_float(-2.5, 0, "").unwrap(), "-3");
        assert_eq!(format_float(9.996, 2, "").unwrap(), "10.00");
        assert_eq!(format_float(-0.001, 2, "").unwrap(), "0.00");
        assert_eq!(format_float(1234.5, 1, ",").unwrap(), "1,234.5");
        assert_eq!(format_float(1e20, 0, "").unwrap(), "100000000000000000000");
        assert_eq!(format_float(0.1, 20, "").unwrap(), "0.10000000000000000555");
        assert_eq!(
            format_float(1.0, 21, "").unwrap_err().code(),
            "text.out_of_range"
        );
    }

    #[test]
    fn fixed_values_use_the_same_rules() {
        assert_eq!(
            format_fixed(Fixed::from_bits(3 << 15), 1, "").unwrap(),
            "1.5"
        );
        assert_eq!(
            format_fixed(Fixed::from_bits(-(3 << 15)), 0, "").unwrap(),
            "-2"
        );
        assert_eq!(
            format_fixed(Fixed::from_bits(1), 16, "").unwrap(),
            "0.0000152587890625"
        );
        assert_eq!(format_fixed(Fixed::from_bits(1), 4, "").unwrap(), "0.0000");
        assert_eq!(
            format_fixed(Fixed::from_bits(1000 << 16), 0, ",").unwrap(),
            "1,000"
        );
    }
}
