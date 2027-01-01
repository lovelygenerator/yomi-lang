//! The built-in methods of the number types `int`, `float` and `fixed` (`x.abs()`, `x.sqrt()`, …). `float` results are
//! computed with `libm` (the same software implementation on every platform), so they do not depend on the environment.

use crate::prelude::*;
use crate::value::OptionValue;

use crate::value::{Fixed, Ty, Value, finite_float, float_text};

/// A method of a number type. The receiver's type decides which computation runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    UnsignedRem,
    Floor,
    Ceil,
    Round,
    Sqrt,
    Sin,
    Cos,
    Atan2,
    Lerp,
    LerpFx,
    Powf,
    Powi,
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
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    CheckedDiv,
    CheckedRem,
    CheckedPow,
    SaturatingAdd,
    SaturatingSub,
    SaturatingMul,
    SaturatingPow,
    DivEuclid,
    RemEuclid,
    Signum,
    Trunc,
    Fract,
    Log2,
    Log10,
    Log,
    Cbrt,
    ToBits,
    RoundToBits,
    /// `fixed::from_bits(n)`: the receiver is the `int`. Not a method of any type, so it is not in the table.
    FromBits,
    // Added after `FromBits` so that the numbers of the earlier ones in compiled programs stay the same
    MoveTowards,
    // The methods of `char` (named as in Rust)
    IsAlphabetic,
    IsNumeric,
    IsAlphanumeric,
    IsWhitespace,
    IsUppercase,
    IsLowercase,
    IsControl,
    IsAscii,
    IsAsciiAlphabetic,
    IsAsciiDigit,
    IsAsciiAlphanumeric,
    IsAsciiWhitespace,
    IsAsciiUppercase,
    IsAsciiLowercase,
    IsAsciiPunctuation,
    IsAsciiHexdigit,
    IsAsciiGraphic,
    IsAsciiControl,
    IsDigit,
    ToDigit,
    ToAsciiUppercase,
    ToAsciiLowercase,
    /// `c.to_uppercase()`: the `char`s as a `list<char>` (the compiler wraps it into an `Iter<char>`).
    ToUppercase,
    ToLowercase,
    LenUtf8,
    LenUtf16,
    EqIgnoreAsciiCase,
    /// `char::from_u32(n)`: the receiver is the `int`. Not in the table, like `FromBits`.
    CharFromU32,
    /// `char::from_digit(n, radix)`: the receiver is the `int`.
    CharFromDigit,
}

/// The type of a parameter or result relative to the receiver.
#[derive(Clone, Copy)]
enum Slot {
    /// The receiver's type.
    Same,
    Int,
    Float,
    /// `Option` of the receiver's type.
    OptionSame,
    Bool,
    OptionInt,
    /// `list<char>` (an `Iter<char>` to scripts).
    Chars,
}

const INT: u8 = 1;
const FLOAT: u8 = 2;
const FIXED: u8 = 4;
const CHAR: u8 = 8;
const ALL: u8 = INT | FLOAT | FIXED;
const REAL: u8 = FLOAT | FIXED;

/// Name, method, receivers (bits), parameters, result.
const TABLE: &[(&str, NumMethod, u8, &[Slot], Slot)] = {
    use NumMethod::*;
    use Slot::{Bool as B, Float as F, Int as I, OptionSame as O, Same as S};
    &[
        ("abs", Abs, ALL, &[], S),
        ("min", Min, ALL | CHAR, &[S], S),
        ("max", Max, ALL | CHAR, &[S], S),
        ("clamp", Clamp, ALL | CHAR, &[S, S], S),
        ("pow", Pow, INT | FIXED, &[I], S),
        ("wrapping_add", WrappingAdd, INT | FIXED, &[S], S),
        ("wrapping_sub", WrappingSub, INT | FIXED, &[S], S),
        ("wrapping_mul", WrappingMul, INT | FIXED, &[S], S),
        ("count_ones", CountOnes, INT, &[], S),
        ("leading_zeros", LeadingZeros, INT, &[], S),
        ("trailing_zeros", TrailingZeros, INT, &[], S),
        ("rotate_left", RotateLeft, INT, &[S], S),
        ("rotate_right", RotateRight, INT, &[S], S),
        ("wrapping_shl", WrappingShl, INT, &[S], S),
        ("wrapping_shr", WrappingShr, INT, &[S], S),
        ("unsigned_shr", UnsignedShr, INT, &[S], S),
        ("unsigned_rem", UnsignedRem, INT, &[S], S),
        ("floor", Floor, REAL, &[], I),
        ("ceil", Ceil, REAL, &[], I),
        ("round", Round, REAL, &[], I),
        ("sqrt", Sqrt, REAL, &[], S),
        ("sin", Sin, REAL, &[], S),
        ("cos", Cos, REAL, &[], S),
        ("atan2", Atan2, REAL, &[S], S),
        ("lerp", Lerp, ALL, &[S, F], S),
        ("powf", Powf, REAL, &[S], S),
        ("powi", Powi, REAL, &[I], S),
        ("tan", Tan, REAL, &[], S),
        ("asin", Asin, REAL, &[], S),
        ("acos", Acos, REAL, &[], S),
        ("atan", Atan, REAL, &[], S),
        ("exp", Exp, REAL, &[], S),
        ("ln", Ln, REAL, &[], S),
        ("hypot", Hypot, REAL, &[S], S),
        ("to_radians", ToRadians, REAL, &[], S),
        ("to_degrees", ToDegrees, REAL, &[], S),
        ("remap", Remap, REAL, &[S, S, S, S], S),
        ("checked_add", CheckedAdd, INT | FIXED, &[S], O),
        ("checked_sub", CheckedSub, INT | FIXED, &[S], O),
        ("checked_mul", CheckedMul, INT | FIXED, &[S], O),
        ("checked_div", CheckedDiv, INT | FIXED, &[S], O),
        ("checked_rem", CheckedRem, INT | FIXED, &[S], O),
        ("checked_pow", CheckedPow, INT | FIXED, &[I], O),
        ("saturating_add", SaturatingAdd, INT | FIXED, &[S], S),
        ("saturating_sub", SaturatingSub, INT | FIXED, &[S], S),
        ("saturating_mul", SaturatingMul, INT | FIXED, &[S], S),
        ("saturating_pow", SaturatingPow, INT | FIXED, &[I], S),
        ("div_euclid", DivEuclid, INT | FIXED, &[S], S),
        ("rem_euclid", RemEuclid, INT | FIXED, &[S], S),
        ("signum", Signum, INT | FIXED, &[], S),
        ("trunc", Trunc, REAL, &[], I),
        ("fract", Fract, REAL, &[], S),
        ("log2", Log2, REAL, &[], S),
        ("log10", Log10, REAL, &[], S),
        ("log", Log, REAL, &[S], S),
        ("cbrt", Cbrt, REAL, &[], S),
        ("to_bits", ToBits, FIXED, &[], I),
        ("round_to_bits", RoundToBits, FIXED, &[I], S),
        ("move_towards", MoveTowards, ALL, &[S, S], S),
        ("is_alphabetic", IsAlphabetic, CHAR, &[], B),
        ("is_numeric", IsNumeric, CHAR, &[], B),
        ("is_alphanumeric", IsAlphanumeric, CHAR, &[], B),
        ("is_whitespace", IsWhitespace, CHAR, &[], B),
        ("is_uppercase", IsUppercase, CHAR, &[], B),
        ("is_lowercase", IsLowercase, CHAR, &[], B),
        ("is_control", IsControl, CHAR, &[], B),
        ("is_ascii", IsAscii, CHAR, &[], B),
        ("is_ascii_alphabetic", IsAsciiAlphabetic, CHAR, &[], B),
        ("is_ascii_digit", IsAsciiDigit, CHAR, &[], B),
        ("is_ascii_alphanumeric", IsAsciiAlphanumeric, CHAR, &[], B),
        ("is_ascii_whitespace", IsAsciiWhitespace, CHAR, &[], B),
        ("is_ascii_uppercase", IsAsciiUppercase, CHAR, &[], B),
        ("is_ascii_lowercase", IsAsciiLowercase, CHAR, &[], B),
        ("is_ascii_punctuation", IsAsciiPunctuation, CHAR, &[], B),
        ("is_ascii_hexdigit", IsAsciiHexdigit, CHAR, &[], B),
        ("is_ascii_graphic", IsAsciiGraphic, CHAR, &[], B),
        ("is_ascii_control", IsAsciiControl, CHAR, &[], B),
        ("is_digit", IsDigit, CHAR, &[I], B),
        ("to_digit", ToDigit, CHAR, &[I], Slot::OptionInt),
        ("to_ascii_uppercase", ToAsciiUppercase, CHAR, &[], S),
        ("to_ascii_lowercase", ToAsciiLowercase, CHAR, &[], S),
        ("to_uppercase", ToUppercase, CHAR, &[], Slot::Chars),
        ("to_lowercase", ToLowercase, CHAR, &[], Slot::Chars),
        ("len_utf8", LenUtf8, CHAR, &[], I),
        ("len_utf16", LenUtf16, CHAR, &[], I),
        ("eq_ignore_ascii_case", EqIgnoreAsciiCase, CHAR, &[S], B),
    ]
};

fn bit(ty: &Ty) -> u8 {
    match ty {
        Ty::Int => INT,
        Ty::Float => FLOAT,
        Ty::Fixed => FIXED,
        Ty::Char => CHAR,
        _ => 0,
    }
}

fn slot_ty(s: Slot, recv: &Ty) -> Ty {
    match s {
        Slot::Same => recv.clone(),
        Slot::Int => Ty::Int,
        Slot::Float => Ty::Float,
        Slot::OptionSame => Ty::option(recv.clone()),
        Slot::Bool => Ty::Bool,
        Slot::OptionInt => Ty::option(Ty::Int),
        Slot::Chars => Ty::list(Ty::Char),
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
    InvalidClampRange {
        lo: String,
        hi: String,
    },
    NegativeExponent {
        exp: i64,
    },
    NegativeSqrt {
        x: String,
    },
    EmptyRemapRange {
        from: String,
    },
    InvalidShift {
        amount: i64,
    },
    DivisionByZero,
    NegativeDivisor {
        n: i64,
    },
    InvalidRadix {
        radix: i64,
    },
    /// An argument of another type than the method takes (a broken program read from bytes; `corrupt_program`).
    Corrupt,
}

/// The number of parameters of a method (without the receiver).
pub(crate) fn arity(m: NumMethod) -> usize {
    // `lerp` with a `fixed` ratio has the name of `lerp`, so it is not in the table
    if m == NumMethod::LerpFx {
        return 2;
    }
    if m == NumMethod::CharFromDigit {
        return 1;
    }
    TABLE
        .iter()
        .find(|(_, x, ..)| *x == m)
        .map_or(0, |(_, _, _, ps, _)| ps.len())
}

/// The result type of a method called with arguments of the types `args`, the receiver first (`None` for a type that is not
/// known). `None` if they do not decide it.
pub(crate) fn result_type(m: NumMethod, args: &[Option<Ty>]) -> Option<Ty> {
    let (.., params, ret) = TABLE.iter().find(|(_, x, ..)| *x == m)?;
    let recv = args.first()?.as_ref().or_else(|| {
        (params.iter().zip(&args[1..]))
            .filter(|(p, _)| matches!(p, Slot::Same))
            .find_map(|(_, t)| t.as_ref())
    });
    match ret {
        Slot::Same | Slot::OptionSame => Some(slot_ty(*ret, recv?)),
        _ => Some(slot_ty(*ret, &Ty::Int)),
    }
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

/// The constants of the package `math` that became associated constants of the number types (only called, never
/// methods).
const LEGACY_MATH_CONSTS: &[(&str, &str)] = &[
    ("pi", "float::PI"),
    ("tau", "float::TAU"),
    ("pi_fx", "fixed::PI"),
];

/// The new form of an old function of `math` (`abs_f` → `x.abs()`). `None` if `name` was not such a function. With
/// `as_method`, also `None` for names that are methods of some number type (`x.sqrt()` on an `int` is just unknown).
pub(crate) fn legacy_math(name: &str, as_method: bool) -> Option<&'static str> {
    if as_method && TABLE.iter().any(|(n, ..)| *n == name) {
        return None;
    }
    if !as_method && let Some((_, new)) = LEGACY_MATH_CONSTS.iter().find(|(old, _)| *old == name) {
        return Some(new);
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

/// The text of a number or a `char` for error arguments (the `${}` form).
fn text(v: &Value) -> String {
    match v {
        Value::Int(n) => n.to_string(),
        Value::Float(x) => float_text(*x),
        Value::Fixed(x) => x.to_string(),
        Value::Char(c) => c.to_string(),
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

/// `base` to the power `exp`, from the highest bit of `exp`: `v = v * v`, then `v = v * base` if the bit is set (`*` of
/// `fixed`, rounding toward zero each time). `FixedOverflow` if a product is out of range.
fn pow_fixed(base: Fixed, exp: i64) -> Result<Fixed, NumError> {
    if exp < 0 {
        return Err(NumError::NegativeExponent { exp });
    }
    let mut v = Fixed::ONE;
    for i in (0..64 - exp.leading_zeros()).rev() {
        v = v.checked_mul(v).ok_or(NumError::FixedOverflow)?;
        if (exp >> i) & 1 == 1 {
            v = v.checked_mul(base).ok_or(NumError::FixedOverflow)?;
        }
    }
    Ok(v)
}

/// `x` moved toward `target` by at most `max` (exactly, on integers).
fn move_towards_int(x: i64, target: i64, max: i64) -> i64 {
    if max <= 0 {
        return x;
    }
    let diff = i128::from(target) - i128::from(x);
    if diff.unsigned_abs() <= max as u128 {
        target
    } else if diff > 0 {
        x + max
    } else {
        x - max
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

/// `a + prod / unit` rounded to the nearest integer (halves away from zero); `None` out of range. The sum is rounded, not
/// `prod / unit`: the two differ for a half when `a` and `prod` have opposite signs (`3 - 1.5`).
fn add_rounded(a: i64, prod: i128, unit: i128) -> Option<i64> {
    let floor = i128::from(a) + prod.div_euclid(unit);
    let twice = prod.rem_euclid(unit) * 2;
    let up = twice > unit || (twice == unit && floor >= 0);
    i64::try_from(floor + i128::from(up)).ok()
}

/// `a + (b - a) * t` exactly, rounded to the nearest integer (halves away from zero); `None` out of range.
pub(crate) fn lerp_fixed(a: i64, b: i64, t: Fixed) -> Option<i64> {
    let prod = (i128::from(b) - i128::from(a)).checked_mul(i128::from(t.to_bits()))?;
    add_rounded(a, prod, 65536)
}

/// `a + (b - a) * x` computed exactly, rounded to the nearest integer (halves away from zero). `None` if out of range.
/// `x` is a finite `f64`, so it is `mantissa * 2^exp` exactly.
pub(crate) fn lerp_exact(a: i64, b: i64, x: f64) -> Option<i64> {
    let d = i128::from(b) - i128::from(a);
    if d == 0 || x == 0.0 {
        return Some(a);
    }
    let bits = x.to_bits();
    let neg = bits >> 63 == 1;
    let raw_exp = ((bits >> 52) & 0x7ff) as i32;
    let frac = (bits & ((1u64 << 52) - 1)) as i128;
    let (mant, exp) = if raw_exp == 0 {
        (frac, -1074)
    } else {
        (frac | (1i128 << 52), raw_exp - 1075)
    };
    let prod = d * if neg { -mant } else { mant };
    if exp >= 0 {
        if exp > 64 {
            return None;
        }
        return add_rounded(a, prod.checked_mul(1i128 << exp)?, 1);
    }
    let k = -exp as u32;
    // Less than a half
    if k >= 120 {
        return Some(a);
    }
    add_rounded(a, prod, 1i128 << k)
}

/// `a * b / c` computed exactly and rounded toward zero. `None` if `c` is 0 or the result does not fit. `a` and `b` are
/// differences of two `i64`s, so their product fits in `u128`.
fn mul_div(a: i128, b: i128, c: i128) -> Option<i128> {
    if c == 0 {
        return None;
    }
    let q = a.unsigned_abs().checked_mul(b.unsigned_abs())? / c.unsigned_abs();
    let q = i128::try_from(q).ok()?;
    Some(if (a < 0) ^ (b < 0) ^ (c < 0) { -q } else { q })
}

/// `x` rounded to a step of `2^-n` (`n` bits below the point; halves away from zero). `n` of 16 or more is `x` itself.
/// `None` if the rounded value is out of range.
fn round_to_bits(x: Fixed, n: i64) -> Option<Fixed> {
    if n >= 16 {
        return Some(x);
    }
    let k = 16 - n as u32;
    let half = 1i128 << (k - 1);
    let b = i128::from(x.to_bits());
    let r = if b >= 0 {
        ((b + half) >> k) << k
    } else {
        -(((-b + half) >> k) << k)
    };
    i64::try_from(r).ok().map(Fixed::from_bits)
}

/// Runs a method. `args[0]` is the receiver; the arguments have the types the compiler checked.
pub(crate) fn apply(m: NumMethod, args: &[Value]) -> Result<Value, NumError> {
    use NumMethod as M;
    use Value::{Fixed as X, Float as F, Int as I};
    let a = |i: usize| args.get(i).unwrap_or(&Value::Unit);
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
                (Value::Char(p), Value::Char(q)) => p.cmp(q),
                _ => return Err(NumError::Corrupt),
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
        (M::Clamp, Value::Char(x)) => match (a(1), a(2)) {
            (Value::Char(lo), Value::Char(hi)) if lo <= hi => Value::Char((*x).clamp(*lo, *hi)),
            _ => return Err(clamp_err()),
        },
        (_, Value::Char(c)) => return char_method(m, *c, args),
        (M::CharFromU32, I(n)) => Value::Option(OptionValue(
            u32::try_from(*n)
                .ok()
                .and_then(char::from_u32)
                .map(|c| Shared::new(Value::Char(c))),
        )),
        (M::CharFromDigit, I(n)) => {
            let r = radix(a(1))?;
            Value::Option(OptionValue(
                u32::try_from(*n)
                    .ok()
                    .and_then(|n| char::from_digit(n, r))
                    .map(|c| Shared::new(Value::Char(c))),
            ))
        }
        (M::Pow, I(x)) => match a(1) {
            I(e) => I(pow_int(*x, *e)?),
            _ => return Err(NumError::Corrupt),
        },
        (M::Pow, X(x)) => match a(1) {
            I(e) => X(pow_fixed(*x, *e)?),
            _ => return Err(NumError::Corrupt),
        },
        (M::CheckedPow, X(x)) => {
            let I(e) = a(1) else {
                return Err(NumError::Corrupt);
            };
            match pow_fixed(*x, *e) {
                Ok(n) => Value::some(X(n)),
                Err(NumError::FixedOverflow) => Value::Option(OptionValue(None)),
                Err(err) => return Err(err),
            }
        }
        (M::SaturatingPow, X(x)) => {
            let I(e) = a(1) else {
                return Err(NumError::Corrupt);
            };
            match pow_fixed(*x, *e) {
                Ok(n) => X(n),
                Err(NumError::FixedOverflow) => X(if *x < Fixed::ZERO && e % 2 == 1 {
                    Fixed::MIN
                } else {
                    Fixed::MAX
                }),
                Err(err) => return Err(err),
            }
        }
        (M::MoveTowards, I(x)) => match (a(1), a(2)) {
            (I(t), I(d)) => I(move_towards_int(*x, *t, *d)),
            _ => return Err(NumError::Corrupt),
        },
        (M::MoveTowards, X(x)) => match (a(1), a(2)) {
            (X(t), X(d)) => X(Fixed::from_bits(move_towards_int(
                x.to_bits(),
                t.to_bits(),
                d.to_bits(),
            ))),
            _ => return Err(NumError::Corrupt),
        },
        (M::MoveTowards, F(x)) => match (a(1), a(2)) {
            (F(t), F(d)) => {
                let (x, t, d) = (*x, *t, *d);
                if d <= 0.0 || x == t {
                    F(x)
                } else if t > x {
                    let r = x + d;
                    if r >= t { F(t) } else { finite(r)? }
                } else {
                    let r = x - d;
                    if r <= t { F(t) } else { finite(r)? }
                }
            }
            _ => return Err(NumError::Corrupt),
        },
        (M::WrappingAdd | M::WrappingSub | M::WrappingMul, I(x)) => {
            let I(y) = a(1) else {
                return Err(NumError::Corrupt);
            };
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
            let I(n) = a(1) else {
                return Err(NumError::Corrupt);
            };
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
        (M::UnsignedRem, I(x)) => match a(1) {
            I(0) => return Err(NumError::DivisionByZero),
            I(n) => {
                let by = u64::try_from(*n).map_err(|_| NumError::NegativeDivisor { n: *n })?;
                // Less than `by`, which is at most `i64::MAX`
                I((x.cast_unsigned() % by).cast_signed())
            }
            _ => return Err(NumError::Corrupt),
        },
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
            _ => return Err(NumError::Corrupt),
        },
        (M::Atan2, X(y)) => match a(1) {
            X(x) => fixed_of(libm::atan2(y.to_f64(), x.to_f64()))?,
            _ => return Err(NumError::Corrupt),
        },
        (M::Lerp, F(p)) => match (a(1), a(2)) {
            (F(q), F(t)) => finite(p + (q - p) * t)?,
            _ => return Err(NumError::Corrupt),
        },
        (M::Lerp, I(p)) => match (a(1), a(2)) {
            (I(q), F(t)) => I(lerp_exact(*p, *q, *t).ok_or(NumError::IntegerOverflow)?),
            _ => return Err(NumError::Corrupt),
        },
        (M::Lerp, X(p)) => match (a(1), a(2)) {
            (X(q), F(t)) => X(Fixed::from_bits(
                lerp_exact(p.to_bits(), q.to_bits(), *t).ok_or(NumError::FixedOverflow)?,
            )),
            _ => return Err(NumError::Corrupt),
        },
        (M::LerpFx, I(p)) => match (a(1), a(2)) {
            (I(q), X(t)) => I(lerp_fixed(*p, *q, *t).ok_or(NumError::IntegerOverflow)?),
            _ => return Err(NumError::Corrupt),
        },
        (M::LerpFx, X(p)) => match (a(1), a(2)) {
            (X(q), X(t)) => X(Fixed::from_bits(
                lerp_fixed(p.to_bits(), q.to_bits(), *t).ok_or(NumError::FixedOverflow)?,
            )),
            _ => return Err(NumError::Corrupt),
        },
        (M::Powf, X(x)) => match a(1) {
            X(e) => fixed_of(libm::pow(x.to_f64(), e.to_f64()))?,
            _ => return Err(NumError::Corrupt),
        },
        (M::Powf, F(x)) => match a(1) {
            F(e) => finite(libm::pow(*x, *e))?,
            _ => return Err(NumError::Corrupt),
        },
        // Through `pow`, which gives the same result on every platform (`f64::powi` does not)
        (M::Powi, F(x)) => match a(1) {
            I(e) => finite(libm::pow(*x, *e as f64))?,
            _ => return Err(NumError::Corrupt),
        },
        (M::Tan, F(x)) => finite(libm::tan(*x))?,
        (M::Asin, F(x)) => finite(libm::asin(*x))?,
        (M::Acos, F(x)) => finite(libm::acos(*x))?,
        (M::Atan, F(x)) => finite(libm::atan(*x))?,
        (M::Exp, F(x)) => finite(libm::exp(*x))?,
        (M::Ln, F(x)) => finite(libm::log(*x))?,
        (M::Hypot, F(x)) => match a(1) {
            F(y) => finite(libm::hypot(*x, *y))?,
            _ => return Err(NumError::Corrupt),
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
            _ => return Err(NumError::Corrupt),
        },
        (
            M::CheckedAdd
            | M::CheckedSub
            | M::CheckedMul
            | M::CheckedDiv
            | M::CheckedRem
            | M::SaturatingAdd
            | M::SaturatingSub
            | M::SaturatingMul
            | M::DivEuclid
            | M::RemEuclid,
            I(x),
        ) => {
            let I(y) = a(1) else {
                return Err(NumError::Corrupt);
            };
            let (x, y) = (*x, *y);
            let opt = |v: Option<i64>| Value::Option(OptionValue(v.map(|n| Shared::new(I(n)))));
            match m {
                M::CheckedAdd => opt(x.checked_add(y)),
                M::CheckedSub => opt(x.checked_sub(y)),
                M::CheckedMul => opt(x.checked_mul(y)),
                M::CheckedDiv => opt(x.checked_div(y)),
                M::CheckedRem => opt(x.checked_rem(y)),
                M::SaturatingAdd => I(x.saturating_add(y)),
                M::SaturatingSub => I(x.saturating_sub(y)),
                M::SaturatingMul => I(x.saturating_mul(y)),
                _ if y == 0 => return Err(NumError::DivisionByZero),
                M::DivEuclid => I(x.checked_div_euclid(y).ok_or(NumError::IntegerOverflow)?),
                _ => I(x.checked_rem_euclid(y).ok_or(NumError::IntegerOverflow)?),
            }
        }
        (M::CheckedPow, I(x)) => {
            let I(e) = a(1) else {
                return Err(NumError::Corrupt);
            };
            match pow_int(*x, *e) {
                Ok(n) => Value::some(I(n)),
                Err(NumError::IntegerOverflow) => Value::Option(OptionValue(None)),
                Err(err) => return Err(err),
            }
        }
        (M::SaturatingPow, I(x)) => {
            let I(e) = a(1) else {
                return Err(NumError::Corrupt);
            };
            match pow_int(*x, *e) {
                Ok(n) => I(n),
                // Only a negative base with an odd exponent overflows downward
                Err(NumError::IntegerOverflow) => I(if *x < 0 && e % 2 == 1 {
                    i64::MIN
                } else {
                    i64::MAX
                }),
                Err(err) => return Err(err),
            }
        }
        (M::Signum, I(x)) => I(x.signum()),
        (M::Signum, X(x)) => X(Fixed::from_bits(x.to_bits().signum() << 16)),
        (M::Trunc, F(x)) => to_int(x.trunc())?,
        (M::Trunc, X(x)) => I(x.to_int()),
        (M::Fract, F(x)) => finite(x - x.trunc())?,
        // The bits below the point, with the sign of the value (`to_int` rounds toward zero)
        (M::Fract, X(x)) => X(Fixed::from_bits(x.to_bits() - (x.to_int() << 16))),
        (M::Log2, F(x)) => finite(libm::log2(*x))?,
        (M::Log10, F(x)) => finite(libm::log10(*x))?,
        (M::Log, F(x)) => match a(1) {
            // Dividing by the infinite logarithm of 0 would give 0
            F(base) if *base <= 0.0 => return Err(NumError::NonFiniteFloat),
            F(base) => finite(libm::log(*x) / libm::log(*base))?,
            _ => return Err(NumError::Corrupt),
        },
        (M::Cbrt, F(x)) => finite(libm::cbrt(*x))?,
        (
            M::Tan
            | M::Asin
            | M::Acos
            | M::Atan
            | M::Exp
            | M::Ln
            | M::Log2
            | M::Log10
            | M::Cbrt
            | M::ToRadians
            | M::ToDegrees,
            X(x),
        ) => {
            let v = x.to_f64();
            fixed_of(match m {
                M::Tan => libm::tan(v),
                M::Asin => libm::asin(v),
                M::Acos => libm::acos(v),
                M::Atan => libm::atan(v),
                M::Exp => libm::exp(v),
                M::Ln => libm::log(v),
                M::Log2 => libm::log2(v),
                M::Log10 => libm::log10(v),
                M::Cbrt => libm::cbrt(v),
                M::ToRadians => v.to_radians(),
                _ => v.to_degrees(),
            })?
        }
        (M::Log, X(x)) => match a(1) {
            X(base) if *base <= Fixed::ZERO => return Err(NumError::FixedOverflow),
            X(base) => fixed_of(libm::log(x.to_f64()) / libm::log(base.to_f64()))?,
            _ => return Err(NumError::Corrupt),
        },
        (M::Powi, X(x)) => match a(1) {
            I(e) => fixed_of(libm::pow(x.to_f64(), *e as f64))?,
            _ => return Err(NumError::Corrupt),
        },
        (M::Hypot, X(x)) => match a(1) {
            // floor(sqrt(xb² + yb²)) of the integers inside is the floor of the exact length, in steps of 1/65536
            X(y) => {
                let sq = |v: &Fixed| {
                    let m = u128::from(v.to_bits().unsigned_abs());
                    m * m
                };
                fixed(
                    i64::try_from(isqrt(sq(x) + sq(y)))
                        .ok()
                        .map(Fixed::from_bits),
                )?
            }
            _ => return Err(NumError::Corrupt),
        },
        (M::Remap, X(x)) => match (a(1), a(2), a(3), a(4)) {
            (X(from_lo), X(from_hi), X(to_lo), X(to_hi)) => {
                if from_lo == from_hi {
                    return Err(NumError::EmptyRemapRange { from: text(a(1)) });
                }
                let b = |v: &Fixed| i128::from(v.to_bits());
                let delta = mul_div(
                    b(x) - b(from_lo),
                    b(to_hi) - b(to_lo),
                    b(from_hi) - b(from_lo),
                )
                .ok_or(NumError::FixedOverflow)?;
                fixed(
                    b(to_lo)
                        .checked_add(delta)
                        .and_then(|n| i64::try_from(n).ok())
                        .map(Fixed::from_bits),
                )?
            }
            _ => return Err(NumError::Corrupt),
        },
        (
            M::CheckedAdd
            | M::CheckedSub
            | M::CheckedMul
            | M::CheckedDiv
            | M::CheckedRem
            | M::SaturatingAdd
            | M::SaturatingSub
            | M::SaturatingMul
            | M::WrappingAdd
            | M::WrappingSub
            | M::WrappingMul
            | M::DivEuclid
            | M::RemEuclid,
            X(x),
        ) => {
            let X(y) = a(1) else {
                return Err(NumError::Corrupt);
            };
            let (x, y) = (*x, *y);
            let (p, q) = (x.to_bits(), y.to_bits());
            let opt = |v: Option<Fixed>| Value::Option(OptionValue(v.map(|n| Shared::new(X(n)))));
            let bits = |n: i64| X(Fixed::from_bits(n));
            // The exact product of the values, rounded toward zero to a step of 1/65536 (as `*`)
            let product = || i128::from(p) * i128::from(q) / (1 << 16);
            match m {
                M::CheckedAdd => opt(x.checked_add(y)),
                M::CheckedSub => opt(x.checked_sub(y)),
                M::CheckedMul => opt(x.checked_mul(y)),
                M::CheckedDiv => opt(x.checked_div(y)),
                M::CheckedRem => opt(x.checked_rem(y)),
                M::SaturatingAdd => bits(p.saturating_add(q)),
                M::SaturatingSub => bits(p.saturating_sub(q)),
                M::SaturatingMul => {
                    bits(product().clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
                }
                M::WrappingAdd => bits(p.wrapping_add(q)),
                M::WrappingSub => bits(p.wrapping_sub(q)),
                // The low 64 bits of the product
                M::WrappingMul => bits(product() as i64),
                _ if q == 0 => return Err(NumError::DivisionByZero),
                // The ratio of the integers inside is the ratio of the values, so the quotient is the integer part
                M::DivEuclid => fixed(
                    p.checked_div_euclid(q)
                        .and_then(|n| n.checked_mul(1 << 16))
                        .map(Fixed::from_bits),
                )?,
                // `MIN % -1` is 0 (`wrapping_rem_euclid` gives it without overflow)
                _ => bits(p.wrapping_rem_euclid(q)),
            }
        }
        (M::ToBits, X(x)) => I(x.to_bits()),
        (M::FromBits, I(n)) => X(Fixed::from_bits(*n)),
        (M::RoundToBits, X(x)) => {
            let I(n) = a(1) else {
                return Err(NumError::Corrupt);
            };
            if *n < 0 {
                return Err(NumError::InvalidShift { amount: *n });
            }
            fixed(round_to_bits(*x, *n))?
        }
        _ => return Err(NumError::Corrupt),
    })
}

/// A radix of `is_digit`, `to_digit` and `char::from_digit`: 2 to 36 (Rust panics outside it; here it is
/// `invalid_radix`).
fn radix(v: &Value) -> Result<u32, NumError> {
    let Value::Int(r) = v else {
        return Err(NumError::Corrupt);
    };
    u32::try_from(*r)
        .ok()
        .filter(|r| (2..=36).contains(r))
        .ok_or(NumError::InvalidRadix { radix: *r })
}

/// A method of `char` (the same as Rust's).
fn char_method(m: NumMethod, c: char, args: &[Value]) -> Result<Value, NumError> {
    use NumMethod as M;
    let b = Value::Bool;
    let chars = |it: &mut dyn Iterator<Item = char>| {
        Value::List(it.map(Value::Char).collect::<crate::value::ListData>())
    };
    Ok(match m {
        M::IsAlphabetic => b(c.is_alphabetic()),
        M::IsNumeric => b(c.is_numeric()),
        M::IsAlphanumeric => b(c.is_alphanumeric()),
        M::IsWhitespace => b(c.is_whitespace()),
        M::IsUppercase => b(c.is_uppercase()),
        M::IsLowercase => b(c.is_lowercase()),
        M::IsControl => b(c.is_control()),
        M::IsAscii => b(c.is_ascii()),
        M::IsAsciiAlphabetic => b(c.is_ascii_alphabetic()),
        M::IsAsciiDigit => b(c.is_ascii_digit()),
        M::IsAsciiAlphanumeric => b(c.is_ascii_alphanumeric()),
        M::IsAsciiWhitespace => b(c.is_ascii_whitespace()),
        M::IsAsciiUppercase => b(c.is_ascii_uppercase()),
        M::IsAsciiLowercase => b(c.is_ascii_lowercase()),
        M::IsAsciiPunctuation => b(c.is_ascii_punctuation()),
        M::IsAsciiHexdigit => b(c.is_ascii_hexdigit()),
        M::IsAsciiGraphic => b(c.is_ascii_graphic()),
        M::IsAsciiControl => b(c.is_ascii_control()),
        M::IsDigit => b(c.is_digit(radix(args.get(1).unwrap_or(&Value::Unit))?)),
        M::ToDigit => Value::Option(OptionValue(
            c.to_digit(radix(args.get(1).unwrap_or(&Value::Unit))?)
                .map(|d| Shared::new(Value::Int(i64::from(d)))),
        )),
        M::ToAsciiUppercase => Value::Char(c.to_ascii_uppercase()),
        M::ToAsciiLowercase => Value::Char(c.to_ascii_lowercase()),
        M::ToUppercase => chars(&mut c.to_uppercase()),
        M::ToLowercase => chars(&mut c.to_lowercase()),
        M::LenUtf8 => Value::Int(c.len_utf8() as i64),
        M::LenUtf16 => Value::Int(c.len_utf16() as i64),
        M::EqIgnoreAsciiCase => match args.get(1).unwrap_or(&Value::Unit) {
            Value::Char(d) => b(c.eq_ignore_ascii_case(d)),
            _ => return Err(NumError::Corrupt),
        },
        _ => return Err(NumError::Corrupt),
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
        assert!(NumMethod::lookup(&Ty::Float, "signum").is_none());
        assert!(NumMethod::lookup(&Ty::Fixed, "signum").is_some());
    }

    fn int(n: i64) -> Value {
        Value::Int(n)
    }

    fn some(n: i64) -> Value {
        Value::some(int(n))
    }

    #[test]
    fn euclidean_division_keeps_the_remainder_non_negative() {
        assert_eq!(apply(NumMethod::RemEuclid, &[int(-7), int(3)]), Ok(int(2)));
        assert_eq!(apply(NumMethod::DivEuclid, &[int(-7), int(3)]), Ok(int(-3)));
        assert_eq!(apply(NumMethod::RemEuclid, &[int(7), int(-3)]), Ok(int(1)));
        assert_eq!(
            apply(NumMethod::RemEuclid, &[int(1), int(0)]),
            Err(NumError::DivisionByZero)
        );
        assert_eq!(
            apply(NumMethod::DivEuclid, &[int(i64::MIN), int(-1)]),
            Err(NumError::IntegerOverflow)
        );
    }

    #[test]
    fn checked_and_saturating_methods_do_not_fail_on_overflow() {
        assert_eq!(
            apply(NumMethod::CheckedAdd, &[int(i64::MAX), int(1)]),
            Ok(Value::Option(OptionValue(None)))
        );
        assert_eq!(apply(NumMethod::CheckedAdd, &[int(1), int(2)]), Ok(some(3)));
        assert_eq!(
            apply(NumMethod::CheckedDiv, &[int(1), int(0)]),
            Ok(Value::Option(OptionValue(None)))
        );
        assert_eq!(
            apply(NumMethod::CheckedPow, &[int(2), int(64)]),
            Ok(Value::Option(OptionValue(None)))
        );
        assert_eq!(
            apply(NumMethod::CheckedPow, &[int(2), int(-1)]),
            Err(NumError::NegativeExponent { exp: -1 })
        );
        assert_eq!(
            apply(NumMethod::SaturatingSub, &[int(i64::MIN), int(1)]),
            Ok(int(i64::MIN))
        );
        assert_eq!(
            apply(NumMethod::SaturatingPow, &[int(-2), int(63)]),
            Ok(int(i64::MIN))
        );
        assert_eq!(
            apply(NumMethod::SaturatingPow, &[int(-2), int(64)]),
            Ok(int(i64::MAX))
        );
    }

    #[test]
    fn trunc_and_fract_split_toward_zero() {
        let fx = |t: &str| Value::Fixed(Fixed::parse_decimal(t).unwrap());
        assert_eq!(apply(NumMethod::Trunc, &[Value::Float(-2.5)]), Ok(int(-2)));
        assert_eq!(
            apply(NumMethod::Fract, &[Value::Float(-2.5)]),
            Ok(Value::Float(-0.5))
        );
        assert_eq!(apply(NumMethod::Trunc, &[fx("-2.5")]), Ok(int(-2)));
        assert_eq!(apply(NumMethod::Fract, &[fx("-2.5")]), Ok(fx("-0.5")));
        assert_eq!(apply(NumMethod::Signum, &[fx("-0.25")]), Ok(fx("-1")));
        assert_eq!(apply(NumMethod::Signum, &[fx("0")]), Ok(fx("0")));
    }

    #[test]
    fn logarithms_of_non_positive_numbers_are_non_finite() {
        assert_eq!(
            apply(NumMethod::Log2, &[Value::Float(8.0)]),
            Ok(Value::Float(3.0))
        );
        assert_eq!(
            apply(NumMethod::Cbrt, &[Value::Float(-8.0)]),
            Ok(Value::Float(-2.0))
        );
        assert_eq!(
            apply(NumMethod::Log10, &[Value::Float(0.0)]),
            Err(NumError::NonFiniteFloat)
        );
        assert_eq!(
            apply(NumMethod::Log, &[Value::Float(8.0), Value::Float(2.0)]),
            Ok(Value::Float(3.0))
        );
        for (x, base) in [
            (8.0, 1.0),
            (2.0, 0.0),
            (1.0, 0.0),
            (2.0, -1.0),
            (0.0, 0.0),
            (0.0, 2.0),
        ] {
            let float = [x, base].map(Value::Float);
            assert_eq!(
                apply(NumMethod::Log, &float),
                Err(NumError::NonFiniteFloat),
                "{x}.log({base})"
            );
            let fixed = [x, base].map(|x| Value::Fixed(Fixed::from_f64(x).unwrap()));
            assert_eq!(
                apply(NumMethod::Log, &fixed),
                Err(NumError::FixedOverflow),
                "{x}fx.log({base}fx)"
            );
        }
    }

    #[test]
    fn fixed_helpers_are_exact_at_the_edges() {
        let max = i128::from(i64::MAX) - i128::from(i64::MIN);
        // The largest product of two differences of `i64`s still fits
        assert_eq!(mul_div(max, max, max), Some(max));
        assert_eq!(mul_div(-7, 3, 2), Some(-10));
        assert_eq!(mul_div(7, -3, -2), Some(10));
        assert_eq!(mul_div(1, 1, 0), None);
        let fx = |b: i64| Fixed::from_bits(b);
        assert_eq!(round_to_bits(fx(i64::MAX), 0), None);
        assert_eq!(round_to_bits(fx(i64::MIN), 0), Some(fx(i64::MIN)));
        assert_eq!(round_to_bits(fx(0x18000), 0), Some(fx(0x20000)));
        assert_eq!(round_to_bits(fx(-0x18000), 0), Some(fx(-0x20000)));
        assert_eq!(round_to_bits(fx(12345), 99), Some(fx(12345)));
        let hyp = apply(
            NumMethod::Hypot,
            &[Value::Fixed(fx(i64::MIN)), Value::Fixed(fx(0))],
        );
        assert_eq!(hyp, Err(NumError::FixedOverflow));
        let wrap = apply(
            NumMethod::RemEuclid,
            &[Value::Fixed(fx(i64::MIN)), Value::Fixed(fx(-1))],
        );
        assert_eq!(wrap, Ok(Value::Fixed(fx(0))));
    }
}
