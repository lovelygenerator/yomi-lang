//! The `rand` package: integers in a range, chances, weighted picks and picks without repeats. Random queries only
//! (`spec/packages/rand.md`), so scripts call them in expressions and in `fn`.
//!
//! [`Rng`] (`rand::Rng`) is a generator held as a value, for `fn`s that keep it in their state; its methods draw the same way
//! as the functions.
//!
//! Every function takes `stream` last: the empty string is the main stream (the one `random` uses), any other name a
//! named stream of the core.

use crate::prelude::*;

use alloc::collections::BTreeSet as HashSet;

use yomi_core::{CommandError, Ctx, DiagArg, Fixed, Package, PackageReg, Rngs, Value, YomiType};

/// The `rand` package.
pub struct Rand;

impl Package for Rand {
    const NAME: &'static str = "rand";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Rng>();
        let stream = || [("stream", Value::Str("".into()))];
        // The generic `fn`s and the methods of `rand::Rng` in the source (`rand.yomi`) call the internal ones: `rand::X`
        // draws from a stream, `rand::rng_X` from a generator held as a value, which it returns advanced.
        macro_rules! draws {
            ($name:literal, $on_value:literal, $draw:ident($($arg:ident: $ty:ty),*)) => {
                reg.query_random(
                    $name,
                    |_: &Ctx<Rand>, rngs: &mut Rngs, $($arg: $ty,)* stream: String| {
                        $draw(|| rngs.main_or_stream(&stream), $($arg),*)
                    },
                )
                .internal();
                draws!(value $on_value, $draw($($arg: $ty),*));
            };
            (value $on_value:literal, $draw:ident($($arg:ident: $ty:ty),*)) => {
                reg.query($on_value, |_: &Ctx<Rand>, rng: Rng, $($arg: $ty),*| {
                    rng.drawing(|r| $draw(|| Ok(r), $($arg),*))
                })
                .internal();
            };
        }
        draws!(
            "rand::between_int",
            "rand::rng_between_int",
            between_int(min: i64, max: i64)
        );
        draws!(
            "rand::between_fixed",
            "rand::rng_between_fixed",
            between_fixed(min: Fixed, max: Fixed)
        );
        draws!(
            "rand::between_float",
            "rand::rng_between_float",
            between_float(min: f64, max: f64)
        );
        draws!("rand::unit_float", "rand::rng_unit_float", unit_float());
        draws!("rand::unit_fixed", "rand::rng_unit_fixed", unit_fixed());
        draws!(
            "rand::normal_float",
            "rand::rng_normal_float",
            normal_float(mean: f64, sd: f64)
        );
        draws!(
            "rand::normal_fixed",
            "rand::rng_normal_fixed",
            normal_fixed(mean: Fixed, sd: Fixed)
        );
        reg.query_random(
            "rand::chance",
            |_: &Ctx<Rand>, rngs: &mut Rngs, p: Fixed, stream: String| {
                chance(|| rngs.main_or_stream(&stream), p)
            },
        )
        .param_names(&["p", "stream"])
        .defaults(&stream());
        draws!(value "rand::rng_chance", chance(p: Fixed));
        reg.query_random(
            "rand::ratio",
            |_: &Ctx<Rand>, rngs: &mut Rngs, n: i64, d: i64, stream: String| {
                ratio(|| rngs.main_or_stream(&stream), n, d)
            },
        )
        .param_names(&["n", "d", "stream"])
        .defaults(&stream());
        draws!(value "rand::rng_ratio", ratio(n: i64, d: i64));
        // The cost of these grows with their lists
        macro_rules! draws_by_size {
            ($name:literal, $on_value:literal, $draw:ident($arg:ident: $ty:ty)) => {
                reg.query_random(
                    $name,
                    |_: &Ctx<Rand>, rngs: &mut Rngs, $arg: $ty, stream: String| {
                        $draw(|| rngs.main_or_stream(&stream), $arg)
                    },
                )
                .charge_by_size()
                .internal();
                reg.query($on_value, |_: &Ctx<Rand>, rng: Rng, $arg: $ty| {
                    rng.drawing(|r| $draw(|| Ok(r), $arg))
                })
                .charge_by_size()
                .internal();
            };
        }
        draws_by_size!(
            "rand::weighted_int",
            "rand::rng_weighted_int",
            weighted_int(weights: Vec<i64>)
        );
        draws_by_size!(
            "rand::weighted_fixed",
            "rand::rng_weighted_fixed",
            weighted_fixed(weights: Vec<Fixed>)
        );
        draws_by_size!(
            "rand::weighted_float",
            "rand::rng_weighted_float",
            weighted_float(weights: Vec<f64>)
        );
        reg.query_random(
            "rand::sample",
            |ctx: &Ctx<Rand>, rngs: &mut Rngs, n: i64, k: i64, stream: String| {
                ctx.charge(sample_cost(k))?;
                sample(|| rngs.main_or_stream(&stream), n, k)
            },
        )
        .charge_by_size()
        .param_names(&["n", "k", "stream"])
        .defaults(&stream());
        reg.query(
            "rand::rng_sample",
            |ctx: &Ctx<Rand>, rng: Rng, n: i64, k: i64| {
                ctx.charge(sample_cost(k))?;
                rng.drawing(|r| sample(|| Ok(r), n, k))
            },
        )
        .charge_by_size()
        .internal();
        reg.query_const("rand::rng_new", Rng::new).internal();
        reg.query("rand::rng_jump", |_: &Ctx<Rand>, mut rng: Rng| {
            rng.jump();
            rng
        })
        .internal();
        reg.query("rand::rng_next_bits", |_: &Ctx<Rand>, rng: Rng| {
            rng.drawing(|r| Ok(r.next_u64().cast_signed()))
        })
        .internal();
        reg.query("rand::rng_split", |_: &Ctx<Rand>, mut rng: Rng| {
            let other = rng.split();
            (rng, other)
        })
        .internal();
        reg.query("rand::key_index", |_: &Ctx<Rand>, key: String, len: i64| {
            if len < 1 {
                return Err(CommandError::with_code(
                    "rand.invalid_len",
                    [("len", len.into())],
                ));
            }
            Ok(key_index(&key, len))
        })
        .param_names(&["key", "len"]);
        reg.source(include_str!("rand.yomi"));
    }
}

/// A random generator held as a value (`rand::Rng`): xoshiro256++, as the main stream of a VM. The same seed gives the same
/// sequence as [`VmConfig::seed`](yomi_core::VmConfig::seed), on every platform.
///
/// A host converts it from and to its own generator with the four words of the state (`TryFrom<[u64; 4]>`, which rejects the
/// all-zero state, and `From<Rng> for [u64; 4]`), or with [`yomi_core::Rng`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, YomiType)]
#[yomi(namespace = "rand")]
pub struct Rng {
    // Bit patterns of the `u64` words of the state
    s0: i64,
    s1: i64,
    s2: i64,
    s3: i64,
}

/// The state of a generator was all zero, whose sequence would be all zeros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZeroState;

impl core::fmt::Display for ZeroState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the state of a random generator must not be all zero")
    }
}

impl core::error::Error for ZeroState {}

impl TryFrom<[u64; 4]> for Rng {
    type Error = ZeroState;

    fn try_from(state: [u64; 4]) -> Result<Self, ZeroState> {
        if state == [0; 4] {
            return Err(ZeroState);
        }
        let [s0, s1, s2, s3] = state.map(u64::cast_signed);
        Ok(Rng { s0, s1, s2, s3 })
    }
}

impl From<Rng> for [u64; 4] {
    fn from(r: Rng) -> Self {
        [r.s0, r.s1, r.s2, r.s3].map(i64::cast_unsigned)
    }
}

impl From<&yomi_core::Rng> for Rng {
    fn from(r: &yomi_core::Rng) -> Self {
        let [s0, s1, s2, s3] = r.state().map(u64::cast_signed);
        Rng { s0, s1, s2, s3 }
    }
}

impl TryFrom<Rng> for yomi_core::Rng {
    type Error = ZeroState;

    /// `Err` only for a value that did not come from this package (a script value the host built with all zeros).
    fn try_from(r: Rng) -> Result<Self, ZeroState> {
        yomi_core::Rng::from_state(r.into()).ok_or(ZeroState)
    }
}

impl Rng {
    /// The generator of a seed (`rand::Rng::new`).
    pub fn new(seed: i64) -> Self {
        Self::from(&yomi_core::Rng::from_seed(seed.cast_unsigned()))
    }

    /// A generator of another sequence, seeded with the next 64 bits of this one (`split` in scripts).
    pub fn split(&mut self) -> Self {
        let mut r = yomi_core::Rng::from_state((*self).into()).expect("checked when made");
        let other = Self::from(&yomi_core::Rng::from_seed(r.next_u64()));
        *self = Self::from(&r);
        other
    }

    /// Goes on by 2^128 draws at once (`jump` in scripts): `Rng::new(seed)` jumped `i` times is the `i`-th of sequences that do
    /// not overlap.
    pub fn jump(&mut self) {
        let mut r = yomi_core::Rng::from_state((*self).into()).expect("checked when made");
        r.jump();
        *self = Self::from(&r);
    }

    /// Draws with `f`, giving the advanced generator and the value.
    fn drawing<T>(
        self,
        f: impl FnOnce(&mut yomi_core::Rng) -> Result<T, CommandError>,
    ) -> Result<(Rng, T), CommandError> {
        let mut r = yomi_core::Rng::try_from(self)
            .map_err(|_| CommandError::with_code("rand.invalid_state", []))?;
        let v = f(&mut r)?;
        Ok((Self::from(&r), v))
    }
}

/// Where a function draws from. Called only after the arguments are checked, so an error neither advances a generator nor
/// makes a named stream.
trait Source<'a>: FnOnce() -> Result<&'a mut yomi_core::Rng, CommandError> {}
impl<'a, F: FnOnce() -> Result<&'a mut yomi_core::Rng, CommandError>> Source<'a> for F {}

fn check_bounds<T: PartialOrd>(
    min: T,
    max: T,
    shown: impl Fn(T) -> DiagArg,
) -> Result<(), CommandError> {
    if min > max {
        return Err(CommandError::with_code(
            "rand.bounds_reversed",
            [("min", shown(min)), ("max", shown(max))],
        ));
    }
    Ok(())
}

fn finite(v: f64) -> Result<f64, CommandError> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(CommandError::non_finite_float())
    }
}

fn fixed_text(v: Fixed) -> DiagArg {
    Value::Fixed(v).to_text().into()
}

fn float_text(v: f64) -> DiagArg {
    Value::Float(v).to_text().into()
}

fn between_int<'a>(rng: impl Source<'a>, min: i64, max: i64) -> Result<i64, CommandError> {
    check_bounds(min, max, DiagArg::from)?;
    Ok(rng()?.range_inclusive(min, max))
}

fn between_fixed<'a>(rng: impl Source<'a>, min: Fixed, max: Fixed) -> Result<Fixed, CommandError> {
    check_bounds(min, max, fixed_text)?;
    let bits = rng()?.range_inclusive(min.to_bits(), max.to_bits());
    Ok(Fixed::from_bits(bits))
}

fn between_float<'a>(rng: impl Source<'a>, min: f64, max: f64) -> Result<f64, CommandError> {
    check_bounds(min, max, float_text)?;
    // rounding can reach `max`, never beyond it
    finite(min + (max - min) * rng()?.unit_f64()).map(|v| v.min(max))
}

fn unit_float<'a>(rng: impl Source<'a>) -> Result<f64, CommandError> {
    Ok(rng()?.unit_f64())
}

fn unit_fixed<'a>(rng: impl Source<'a>) -> Result<Fixed, CommandError> {
    Ok(Fixed::from_bits((rng()?.next_u64() >> 48) as i64))
}

fn chance<'a>(rng: impl Source<'a>, p: Fixed) -> Result<bool, CommandError> {
    if p < Fixed::ZERO || p > Fixed::ONE {
        return Err(CommandError::with_code(
            "rand.invalid_probability",
            [("p", fixed_text(p))],
        ));
    }
    Ok(unit_fixed(rng)? < p)
}

fn ratio<'a>(rng: impl Source<'a>, n: i64, d: i64) -> Result<bool, CommandError> {
    if d <= 0 || n < 0 || n > d {
        return Err(CommandError::with_code(
            "rand.invalid_ratio",
            [("n", n.into()), ("d", d.into())],
        ));
    }
    Ok(rng()?.range_inclusive(0, d - 1) < n)
}

fn weighted_int<'a>(rng: impl Source<'a>, weights: Vec<i64>) -> Result<i64, CommandError> {
    let total = total_weight(&weights, DiagArg::from)?;
    let r = rng()?.range_inclusive(0, total - 1);
    Ok(pick_weighted(&weights, r))
}

fn weighted_fixed<'a>(rng: impl Source<'a>, weights: Vec<Fixed>) -> Result<i64, CommandError> {
    let bits: Vec<i64> = weights.iter().map(|w| w.to_bits()).collect();
    let total = total_weight(&bits, |w| fixed_text(Fixed::from_bits(w)))?;
    let r = rng()?.range_inclusive(0, total - 1);
    Ok(pick_weighted(&bits, r))
}

fn weighted_float<'a>(rng: impl Source<'a>, weights: Vec<f64>) -> Result<i64, CommandError> {
    let total = total_weight_f64(&weights)?;
    let r = rng()?.unit_f64() * total;
    Ok(pick_weighted_f64(&weights, r))
}

fn normal_float<'a>(rng: impl Source<'a>, mean: f64, sd: f64) -> Result<f64, CommandError> {
    if sd < 0.0 {
        return Err(CommandError::with_code(
            "rand.negative_sd",
            [("sd", float_text(sd))],
        ));
    }
    finite(normal(rng()?, mean, sd))
}

fn normal_fixed<'a>(rng: impl Source<'a>, mean: Fixed, sd: Fixed) -> Result<Fixed, CommandError> {
    if sd < Fixed::ZERO {
        return Err(CommandError::with_code(
            "rand.negative_sd",
            [("sd", fixed_text(sd))],
        ));
    }
    let v = normal(rng()?, mean.to_f64(), sd.to_f64());
    Fixed::from_f64(v).ok_or_else(CommandError::fixed_overflow)
}

/// Box–Muller: `u1` is in `(0, 1]` so that its logarithm is finite.
fn normal(rng: &mut yomi_core::Rng, mean: f64, sd: f64) -> f64 {
    let u1 = 1.0 - rng.unit_f64();
    let u2 = rng.unit_f64();
    let r = libm::sqrt(-2.0 * libm::log(u1));
    mean + sd * r * libm::cos(core::f64::consts::TAU * u2)
}

/// FNV-1a (64-bit) of the UTF-8 bytes, mixed by the finalizer of splitmix64, scaled to `0..len` (`len >= 1`).
pub fn key_index(key: &str, len: i64) -> i64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    let h = h ^ (h >> 31);
    ((u128::from(h) * len as u128) >> 64) as i64
}

/// The sum of the weights, checked: no negative weight, at least one positive, and it fits in `int`.
fn total_weight(weights: &[i64], shown: impl Fn(i64) -> DiagArg) -> Result<i64, CommandError> {
    let len = || ("len", (weights.len() as i64).into());
    let mut total: i64 = 0;
    for (i, &w) in weights.iter().enumerate() {
        if w < 0 {
            return Err(CommandError::with_code(
                "rand.negative_weight",
                [("index", (i as i64).into()), ("weight", shown(w))],
            ));
        }
        total = total
            .checked_add(w)
            .ok_or_else(|| CommandError::with_code("rand.weights_too_large", [len()]))?;
    }
    if total == 0 {
        return Err(CommandError::with_code("rand.no_weight", [len()]));
    }
    Ok(total)
}

/// The first index where the running sum of the weights goes past `r` (`0 <= r < total`).
fn pick_weighted(weights: &[i64], r: i64) -> i64 {
    let mut sum = 0;
    for (i, &w) in weights.iter().enumerate() {
        sum += w;
        if sum > r {
            return i as i64;
        }
    }
    unreachable!("r is below the total of the weights")
}

fn total_weight_f64(weights: &[f64]) -> Result<f64, CommandError> {
    let len = || ("len", (weights.len() as i64).into());
    let mut total = 0.0;
    for (i, &w) in weights.iter().enumerate() {
        if w < 0.0 {
            return Err(CommandError::with_code(
                "rand.negative_weight",
                [
                    ("index", (i as i64).into()),
                    ("weight", Value::Float(w).to_text().into()),
                ],
            ));
        }
        total += w;
    }
    if !total.is_finite() {
        return Err(CommandError::with_code("rand.weights_too_large", [len()]));
    }
    if total == 0.0 {
        return Err(CommandError::with_code("rand.no_weight", [len()]));
    }
    Ok(total)
}

/// The first index where the running sum (left to right) goes past `r` (`0 <= r < total`);
/// when rounding leaves `r` at or above the last sum, the last index with a positive weight.
fn pick_weighted_f64(weights: &[f64], r: f64) -> i64 {
    let mut sum = 0.0;
    let mut last = 0;
    for (i, &w) in weights.iter().enumerate() {
        if w > 0.0 {
            last = i;
        }
        sum += w;
        if sum > r && w > 0.0 {
            return i as i64;
        }
    }
    last as i64
}

/// The most values `rand::sample` draws.
const MAX_SAMPLE: i64 = 1 << 20;

/// The cost of drawing `k` values, each looked up among those drawn before.
fn sample_cost(k: i64) -> u64 {
    k.clamp(0, MAX_SAMPLE) as u64 / 4
}

/// Floyd's method: `k` distinct values in `0..n`, in the order drawn.
fn sample<'a>(rng: impl Source<'a>, n: i64, k: i64) -> Result<Vec<i64>, CommandError> {
    if n < 0 || k < 0 || k > n || k > MAX_SAMPLE {
        return Err(CommandError::with_code(
            "rand.invalid_sample",
            [("n", n.into()), ("k", k.into())],
        ));
    }
    if k == 0 {
        return Ok(Vec::new());
    }
    let rng = rng()?;
    let mut picked = Vec::with_capacity(k as usize);
    let mut seen = HashSet::new();
    for j in n - k..n {
        let t = rng.range_inclusive(0, j);
        let v = if seen.contains(&t) { j } else { t };
        seen.insert(v);
        picked.push(v);
    }
    Ok(picked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_pick_follows_running_sums_and_skips_zero_weights() {
        let ws = [0, 3, 0, 2];
        let picks: Vec<i64> = (0..5).map(|r| pick_weighted(&ws, r)).collect();
        assert_eq!(picks, [1, 1, 1, 3, 3]);
    }

    #[test]
    fn total_weight_rejects_bad_weights() {
        assert_eq!(total_weight(&[1, 2], DiagArg::from), Ok(3));
        assert_eq!(
            total_weight(&[], DiagArg::from).unwrap_err().code(),
            "rand.no_weight"
        );
        assert_eq!(
            total_weight(&[0, 0], DiagArg::from).unwrap_err().code(),
            "rand.no_weight"
        );
        assert_eq!(
            total_weight(&[1, -1], DiagArg::from).unwrap_err().code(),
            "rand.negative_weight"
        );
        assert_eq!(
            total_weight(&[i64::MAX, 1], DiagArg::from)
                .unwrap_err()
                .code(),
            "rand.weights_too_large"
        );
    }

    #[test]
    fn float_weights_pick_by_running_sum() {
        assert_eq!(total_weight_f64(&[0.5, 1.5]), Ok(2.0));
        assert_eq!(
            total_weight_f64(&[0.0]).unwrap_err().code(),
            "rand.no_weight"
        );
        assert_eq!(
            total_weight_f64(&[1.0, -0.5]).unwrap_err().code(),
            "rand.negative_weight"
        );
        assert_eq!(
            total_weight_f64(&[f64::MAX, f64::MAX]).unwrap_err().code(),
            "rand.weights_too_large"
        );
        assert_eq!(pick_weighted_f64(&[0.5, 0.0, 1.5], 0.4), 0);
        assert_eq!(pick_weighted_f64(&[0.5, 0.0, 1.5], 0.5), 2);
        assert_eq!(pick_weighted_f64(&[0.5, 1.5, 0.0], 2.0), 1);
    }
}
