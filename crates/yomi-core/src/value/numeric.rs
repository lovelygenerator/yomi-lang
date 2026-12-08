//! The built-in methods of the number types `int`, `float` and `fixed` (`x.abs()`, `x.sqrt()`, …). `float` results are
//! computed with `libm` (the same software implementation on every platform), so they do not depend on the environment.

use crate::value::{Fixed, Ty, Value, finite_float, float_text};

/// A method of a number type. The receiver's type decides which computation runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumMethod {
    Abs,
    Min,
    Max,
    Clamp,
    Pow,
    WrappingAdd,
    WrappingSub,
    WrappingMul,
    CountOnes,
    LeadingZeros,
    TrailingZeros,
    RotateLeft,
    RotateRight,
    WrappingShl,
    WrappingShr,
    UnsignedShr,
    Floor,
    Ceil,
    Round,
    Sqrt,
    Sin,
    Cos,
    Atan2,
    Lerp,
    Powf,
    Tan,
    Asin,
    Acos,
    Atan,
    Exp,
    Ln,
    Hypot,
    ToRadians,
    ToDegrees,
    Remap,
}

/// The type of a parameter or result relative to the receiver.
#[derive(Clone, Copy)]
enum Slot {
    /// The receiver's type.
    Same,
    Int,
    Float,
}

const INT: u8 = 1;
const FLOAT: u8 = 2;
const FIXED: u8 = 4;
const ALL: u8 = INT | FLOAT | FIXED;
const REAL: u8 = FLOAT | FIXED;

/// Name, method, receivers (bits), parameters, result.
const TABLE: &[(&str, NumMethod, u8, &[Slot], Slot)] = {
    use NumMethod::*;
    use Slot::{Float as F, Int as I, Same as S};
    &[
        ("abs", Abs, ALL, &[], S),
        ("min", Min, ALL, &[S], S),
        ("max", Max, ALL, &[S], S),
        ("clamp", Clamp, ALL, &[S, S], S),
        ("pow", Pow, INT, &[I], S),
        ("wrapping_add", WrappingAdd, INT, &[S], S),
        ("wrapping_sub", WrappingSub, INT, &[S], S),
        ("wrapping_mul", WrappingMul, INT, &[S], S),
        ("count_ones", CountOnes, INT, &[], S),
        ("leading_zeros", LeadingZeros, INT, &[], S),
        ("trailing_zeros", TrailingZeros, INT, &[], S),
        ("rotate_left", RotateLeft, INT, &[S], S),
        ("rotate_right", RotateRight, INT, &[S], S),
        ("wrapping_shl", WrappingShl, INT, &[S], S),
        ("wrapping_shr", WrappingShr, INT, &[S], S),
        ("unsigned_shr", UnsignedShr, INT, &[S], S),
        ("floor", Floor, REAL, &[], I),
        ("ceil", Ceil, REAL, &[], I),
        ("round", Round, REAL, &[], I),
        ("sqrt", Sqrt, REAL, &[], S),
        ("sin", Sin, REAL, &[], S),
        ("cos", Cos, REAL, &[], S),
        ("atan2", Atan2, REAL, &[S], S),
        ("lerp", Lerp, REAL, &[S, S], S),
        ("powf", Powf, FLOAT, &[F], S),
        ("tan", Tan, FLOAT, &[], S),
        ("asin", Asin, FLOAT, &[], S),
        ("acos", Acos, FLOAT, &[], S),
        ("atan", Atan, FLOAT, &[], S),
        ("exp", Exp, FLOAT, &[], S),
        ("ln", Ln, FLOAT, &[], S),
        ("hypot", Hypot, FLOAT, &[S], S),
        ("to_radians", ToRadians, FLOAT, &[], S),
        ("to_degrees", ToDegrees, FLOAT, &[], S),
        ("remap", Remap, FLOAT, &[S, S, S, S], S),
    ]
};

fn bit(ty: &Ty) -> u8 {
    match ty {
        Ty::Int => INT,
        Ty::Float => FLOAT,
        Ty::Fixed => FIXED,
        _ => 0,
    }
}

fn slot_ty(s: Slot, recv: &Ty) -> Ty {
    match s {
        Slot::Same => recv.clone(),
        Slot::Int => Ty::Int,
        Slot::Float => Ty::Float,
    }
}

/// A method signature for a receiver: the method, parameter types and result type.
pub(crate) struct NumSig {
    pub(crate) method: NumMethod,
    pub(crate) params: Vec<Ty>,
    pub(crate) ret: Ty,
}

impl NumMethod {
    /// The method `name` of values of `recv` (`None` if `recv` is not a number type or has no such method).
    pub(crate) fn lookup(recv: &Ty, name: &str) -> Option<NumSig> {
        let b = bit(recv);
        TABLE
            .iter()
            .find(|(n, _, on, ..)| *n == name && on & b != 0)
            .map(|(_, m, _, ps, r)| NumSig {
                method: *m,
                params: ps.iter().map(|p| slot_ty(*p, recv)).collect(),
                ret: slot_ty(*r, recv),
            })
    }

    /// The names of the methods of a number type (empty for other types).
    pub(crate) fn names(recv: &Ty) -> Vec<&'static str> {
        let b = bit(recv);
        TABLE
            .iter()
            .filter(|(_, _, on, ..)| on & b != 0)
            .map(|(n, ..)| *n)
            .collect()
    }
}

/// A failure of a method (the VM turns it into the runtime error of the same name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NumError {
    IntegerOverflow,
    NonFiniteFloat,
    FloatOutOfRange,
    FixedOverflow,
    InvalidClampRange { lo: String, hi: String },
    NegativeExponent { exp: i64 },
    NegativeSqrt { x: String },
    EmptyRemapRange { from: String },
    InvalidShift { amount: i64 },
}

/// The number of parameters of a method (without the receiver).
pub(crate) fn arity(m: NumMethod) -> usize {
    TABLE
        .iter()
        .find(|(_, x, ..)| *x == m)
        .map_or(0, |(_, _, _, ps, _)| ps.len())
}

/// The functions of the package `math` that became methods, with the new form (for `legacy_math_function`).
const LEGACY_MATH: &[(&[&str], &str)] = &[
    (&["abs", "abs_f", "abs_fx"], "x.abs()"),
    (&["min", "min_f", "min_fx"], "a.min(b)"),
    (&["max", "max_f", "max_fx"], "a.max(b)"),
    (&["clamp", "clamp_f", "clamp_fx"], "x.clamp(lo, hi)"),
    (&["pow"], "base.pow(exp)"),
    (&["pow_f"], "base.powf(exp)"),
    (&["wrapping_add"], "a.wrapping_add(b)"),
    (&["wrapping_sub"], "a.wrapping_sub(b)"),
    (&["wrapping_mul"], "a.wrapping_mul(b)"),
    (&["floor", "floor_fx"], "x.floor()"),
    (&["ceil", "ceil_fx"], "x.ceil()"),
    (&["round", "round_fx"], "x.round()"),
    (&["sqrt", "sqrt_fx"], "x.sqrt()"),
    (&["hypot"], "x.hypot(y)"),
    (&["sin", "sin_fx"], "x.sin()"),
    (&["cos", "cos_fx"], "x.cos()"),
    (&["tan"], "x.tan()"),
    (&["asin"], "x.asin()"),
    (&["acos"], "x.acos()"),
    (&["atan"], "x.atan()"),
    (&["atan2", "atan2_fx"], "y.atan2(x)"),
    (&["exp"], "x.exp()"),
    (&["ln"], "x.ln()"),
    (&["radians"], "x.to_radians()"),
    (&["degrees"], "x.to_degrees()"),
    (&["lerp_f", "lerp_fx"], "a.lerp(b, t)"),
    (&["remap_f"], "x.remap(from_lo, from_hi, to_lo, to_hi)"),
];

/// The new form of an old function of `math` (`abs_f` → `x.abs()`). `None` if `name` was not such a function. With
/// `as_method`, also `None` for names that are methods of some number type (`x.sqrt()` on an `int` is just unknown).
pub(crate) fn legacy_math(name: &str, as_method: bool) -> Option<&'static str> {
    if as_method && TABLE.iter().any(|(n, ..)| *n == name) {
        return None;
    }
    LEGACY_MATH
        .iter()
        .find(|(old, _)| old.contains(&name))
        .map(|(_, new)| *new)
}

fn finite(x: f64) -> Result<Value, NumError> {
    finite_float(x)
        .map(Value::Float)
        .ok_or(NumError::NonFiniteFloat)
}

fn fixed(v: Option<Fixed>) -> Result<Value, NumError> {
    v.map(Value::Fixed).ok_or(NumError::FixedOverflow)
}

/// The nearest `fixed` to the result of the same computation on `float`s.
fn fixed_of(x: f64) -> Result<Value, NumError> {
    fixed(Fixed::from_f64(x))
}

fn to_int(x: f64) -> Result<Value, NumError> {
    // 2^63 is `i64::MAX + 1` and is exactly representable as `f64`. `-2^63` is `i64::MIN`
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    if (-LIMIT..LIMIT).contains(&x) {
        Ok(Value::Int(x as i64))
    } else {
        Err(NumError::FloatOutOfRange)
    }
}

/// The text of a number for error arguments (the `${}` form).
fn text(v: &Value) -> String {
    match v {
        Value::Int(n) => n.to_string(),
        Value::Float(x) => float_text(*x),
        Value::Fixed(x) => x.to_string(),
        other => format!("{other:?}"),
    }
}

/// Integer power. `exp < 0` and overflow are runtime errors.
fn pow_int(base: i64, exp: i64) -> Result<i64, NumError> {
    if exp < 0 {
        return Err(NumError::NegativeExponent { exp });
    }
    match u32::try_from(exp) {
        Ok(e) => base.checked_pow(e).ok_or(NumError::IntegerOverflow),
        // When the exponent does not fit in `u32`, the result fits only when the base is 0, 1 or -1
        Err(_) => match base {
            0 | 1 => Ok(base),
            -1 => Ok(if exp % 2 == 0 { 1 } else { -1 }),
            _ => Err(NumError::IntegerOverflow),
        },
    }
}

/// The integer square root (the floor).
fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    // Newton's method from a value at or above the root
    let mut x = 1u128 << (n.ilog2() / 2 + 1);
    loop {
        let y = (x + n / x) / 2;
        if y >= x {
            return x;
        }
        x = y;
    }
}

/// Runs a method. `args[0]` is the receiver; the arguments have the types the compiler checked.
pub(crate) fn apply(m: NumMethod, args: &[Value]) -> Result<Value, NumError> {
    use NumMethod as M;
    use Value::{Fixed as X, Float as F, Int as I};
    let a = |i: usize| &args[i];
    let clamp_err = || NumError::InvalidClampRange {
        lo: text(a(1)),
        hi: text(a(2)),
    };
    Ok(match (m, a(0)) {
        (M::Abs, I(x)) => I(x.checked_abs().ok_or(NumError::IntegerOverflow)?),
        (M::Abs, F(x)) => F(x.abs()),
        (M::Abs, X(x)) => fixed(if *x < Fixed::ZERO {
            x.checked_neg()
        } else {
            Some(*x)
        })?,
        (M::Min | M::Max, x) => {
            let y = a(1);
            let order = match (x, y) {
                (I(p), I(q)) => p.cmp(q),
                (F(p), F(q)) => p.total_cmp(q),
                (X(p), X(q)) => p.cmp(q),
                _ => unreachable!("同じ型の数のはず"),
            };
            let take_y = if m == M::Min {
                order.is_gt()
            } else {
                order.is_lt()
            };
            if take_y { y.clone() } else { x.clone() }
        }
        (M::Clamp, I(x)) => match (a(1), a(2)) {
            (I(lo), I(hi)) if lo <= hi => I((*x).clamp(*lo, *hi)),
            _ => return Err(clamp_err()),
        },
        (M::Clamp, F(x)) => match (a(1), a(2)) {
            (F(lo), F(hi)) if lo <= hi => F(x.clamp(*lo, *hi)),
            _ => return Err(clamp_err()),
        },
        (M::Clamp, X(x)) => match (a(1), a(2)) {
            (X(lo), X(hi)) if lo <= hi => X((*x).clamp(*lo, *hi)),
            _ => return Err(clamp_err()),
        },
        (M::Pow, I(x)) => match a(1) {
            I(e) => I(pow_int(*x, *e)?),
            _ => unreachable!(),
        },
        (M::WrappingAdd | M::WrappingSub | M::WrappingMul, I(x)) => {
            let I(y) = a(1) else { unreachable!() };
            I(match m {
                M::WrappingAdd => x.wrapping_add(*y),
                M::WrappingSub => x.wrapping_sub(*y),
                _ => x.wrapping_mul(*y),
            })
        }
        (M::CountOnes, I(x)) => I(i64::from(x.count_ones())),
        (M::LeadingZeros, I(x)) => I(i64::from(x.leading_zeros())),
        (M::TrailingZeros, I(x)) => I(i64::from(x.trailing_zeros())),
        (
            M::RotateLeft | M::RotateRight | M::WrappingShl | M::WrappingShr | M::UnsignedShr,
            I(x),
        ) => {
            let I(n) = a(1) else { unreachable!() };
            let n = *n;
            let invalid = || NumError::InvalidShift { amount: n };
            I(match m {
                M::RotateLeft | M::RotateRight => {
                    let k = u32::try_from(n.rem_euclid(64)).map_err(|_| invalid())?;
                    if n < 0 {
                        return Err(invalid());
                    }
                    if m == M::RotateLeft {
                        x.rotate_left(k)
                    } else {
                        x.rotate_right(k)
                    }
                }
                // Only the low 6 bits of the amount (as Rust's `wrapping_shl`)
                M::WrappingShl => x.wrapping_shl(n as u32),
                M::WrappingShr => x.wrapping_shr(n as u32),
                _ => {
                    let k = crate::base::ops::shift_amount(n).ok_or_else(invalid)?;
                    ((*x as u64) >> k) as i64
                }
            })
        }
        (M::Floor, F(x)) => to_int(x.floor())?,
        (M::Ceil, F(x)) => to_int(x.ceil())?,
        // `f64::round` rounds halves away from 0
        (M::Round, F(x)) => to_int(x.round())?,
        (M::Floor, X(x)) => I(x.floor()),
        (M::Ceil, X(x)) => I(x.ceil()),
        (M::Round, X(x)) => I(x.round()),
        (M::Sqrt, F(x)) if *x < 0.0 => return Err(NumError::NegativeSqrt { x: text(a(0)) }),
        (M::Sqrt, F(x)) => finite(libm::sqrt(*x))?,
        (M::Sqrt, X(x)) if *x < Fixed::ZERO => {
            return Err(NumError::NegativeSqrt { x: text(a(0)) });
        }
        (M::Sqrt, X(x)) => {
            // floor(sqrt(bits * 65536)) is the floor of the exact square root, in steps of 1/65536
            let wide = (x.to_bits() as u128) << 16;
            X(Fixed::from_bits(isqrt(wide) as i64))
        }
        (M::Sin, F(x)) => finite(libm::sin(*x))?,
        (M::Cos, F(x)) => finite(libm::cos(*x))?,
        (M::Sin, X(x)) => fixed_of(libm::sin(x.to_f64()))?,
        (M::Cos, X(x)) => fixed_of(libm::cos(x.to_f64()))?,
        (M::Atan2, F(y)) => match a(1) {
            F(x) => finite(libm::atan2(*y, *x))?,
            _ => unreachable!(),
        },
        (M::Atan2, X(y)) => match a(1) {
            X(x) => fixed_of(libm::atan2(y.to_f64(), x.to_f64()))?,
            _ => unreachable!(),
        },
        (M::Lerp, F(p)) => match (a(1), a(2)) {
            (F(q), F(t)) => finite(p + (q - p) * t)?,
            _ => unreachable!(),
        },
        (M::Lerp, X(p)) => match (a(1), a(2)) {
            (X(q), X(t)) => fixed(
                q.checked_sub(*p)
                    .and_then(|d| d.checked_mul(*t))
                    .and_then(|d| p.checked_add(d)),
            )?,
            _ => unreachable!(),
        },
        (M::Powf, F(x)) => match a(1) {
            F(e) => finite(libm::pow(*x, *e))?,
            _ => unreachable!(),
        },
        (M::Tan, F(x)) => finite(libm::tan(*x))?,
        (M::Asin, F(x)) => finite(libm::asin(*x))?,
        (M::Acos, F(x)) => finite(libm::acos(*x))?,
        (M::Atan, F(x)) => finite(libm::atan(*x))?,
        (M::Exp, F(x)) => finite(libm::exp(*x))?,
        (M::Ln, F(x)) => finite(libm::log(*x))?,
        (M::Hypot, F(x)) => match a(1) {
            F(y) => finite(libm::hypot(*x, *y))?,
            _ => unreachable!(),
        },
        (M::ToRadians, F(x)) => finite(x.to_radians())?,
        (M::ToDegrees, F(x)) => finite(x.to_degrees())?,
        (M::Remap, F(x)) => match (a(1), a(2), a(3), a(4)) {
            (F(from_lo), F(from_hi), F(to_lo), F(to_hi)) => {
                if from_lo == from_hi {
                    return Err(NumError::EmptyRemapRange { from: text(a(1)) });
                }
                finite(to_lo + (x - from_lo) * (to_hi - to_lo) / (from_hi - from_lo))?
            }
            _ => unreachable!(),
        },
        (m, v) => unreachable!("型を検査した呼び出しのはず: {m:?} {v:?}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_pow_makes_negative_exponents_and_overflow_runtime_errors() {
        assert_eq!(pow_int(2, 10), Ok(1024));
        assert_eq!(pow_int(-2, 3), Ok(-8));
        assert_eq!(pow_int(0, 0), Ok(1));
        assert_eq!(pow_int(2, 63), Err(NumError::IntegerOverflow));
        assert_eq!(pow_int(2, 62), Ok(1 << 62));
        assert_eq!(pow_int(2, -1), Err(NumError::NegativeExponent { exp: -1 }));
    }

    #[test]
    fn exponent_beyond_u32_computes_for_bases_0_1_and_minus_1() {
        assert_eq!(pow_int(1, i64::MAX), Ok(1));
        assert_eq!(pow_int(0, i64::MAX), Ok(0));
        assert_eq!(pow_int(-1, i64::MAX), Ok(-1));
        assert_eq!(pow_int(-1, i64::MAX - 1), Ok(1));
        assert_eq!(pow_int(2, i64::MAX), Err(NumError::IntegerOverflow));
    }

    #[test]
    fn float_to_int_distinguishes_range_edges_and_outside() {
        assert_eq!(
            to_int(-9_223_372_036_854_775_808.0),
            Ok(Value::Int(i64::MIN))
        );
        assert_eq!(
            to_int(9_223_372_036_854_775_808.0),
            Err(NumError::FloatOutOfRange)
        );
    }

    #[test]
    fn every_method_is_found_only_on_its_receivers() {
        assert!(NumMethod::lookup(&Ty::Int, "pow").is_some());
        assert!(NumMethod::lookup(&Ty::Float, "pow").is_none());
        assert!(NumMethod::lookup(&Ty::Fixed, "sqrt").is_some());
        assert!(NumMethod::lookup(&Ty::Int, "sqrt").is_none());
        assert!(NumMethod::lookup(&Ty::Str, "abs").is_none());
        let s = NumMethod::lookup(&Ty::Fixed, "floor").unwrap();
        assert_eq!(s.ret, Ty::Int);
    }
}
