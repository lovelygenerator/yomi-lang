//! The `noise` package: Perlin gradient noise in 1 to 3 dimensions and its fractal sums (`spec/packages/noise.md`).
//!
//! Every function is a query: the value depends only on the arguments (the coordinates and `seed`), so it is the same in
//! every environment and uses no random stream. Values are from −1 to 1, and 0 at the lattice points.

// Only `floor` without `std`
#[allow(unused_imports)]
use crate::prelude::*;

use yomi_core::{CommandError, Ctx, DiagArg, Fixed, Package, PackageReg, Value};

/// The `noise` package.
pub struct Noise;

/// The most octaves `fbm` takes.
pub const MAX_OCTAVES: i64 = 16;

impl Package for Noise {
    const NAME: &'static str = "noise";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        // The functions are generic `fn`s of the source (`noise.yomi`) over the trait `noise::Coord`, which call these
        reg.query_const("noise::perlin_float", |x: f64, seed: i64| perlin(x, seed))
            .internal();
        reg.query_const("noise::perlin2_float", |x: f64, y: f64, seed: i64| {
            perlin2(x, y, seed)
        })
        .internal();
        reg.query_const(
            "noise::perlin3_float",
            |x: f64, y: f64, z: f64, seed: i64| perlin3(x, y, z, seed),
        )
        .internal();
        reg.query(
            "noise::fbm_float",
            |ctx: &Ctx<Noise>, x: f64, octaves: i64, lacunarity: f64, gain: f64, seed: i64| {
                let f = Fbm::new("noise::fbm", ctx, octaves, lacunarity, gain, seed)?;
                f.sum(|k, s| Ok(perlin(scaled(x, k)?, s)))
            },
        )
        .internal();
        reg.query(
            "noise::fbm2_float",
            |ctx: &Ctx<Noise>,
             x: f64,
             y: f64,
             octaves: i64,
             lacunarity: f64,
             gain: f64,
             seed: i64| {
                let f = Fbm::new("noise::fbm2", ctx, octaves, lacunarity, gain, seed)?;
                f.sum(|k, s| Ok(perlin2(scaled(x, k)?, scaled(y, k)?, s)))
            },
        )
        .internal();
        reg.query(
            "noise::fbm3_float",
            |ctx: &Ctx<Noise>,
             x: f64,
             y: f64,
             z: f64,
             octaves: i64,
             lacunarity: f64,
             gain: f64,
             seed: i64| {
                let f = Fbm::new("noise::fbm3", ctx, octaves, lacunarity, gain, seed)?;
                f.sum(|k, s| Ok(perlin3(scaled(x, k)?, scaled(y, k)?, scaled(z, k)?, s)))
            },
        )
        .internal();
        register_fixed(reg);
        reg.source(include_str!("noise.yomi"));
    }
}

fn register_fixed(reg: &mut PackageReg<'_, Noise>) {
    reg.query_const("noise::perlin_fixed", |x: Fixed, seed: i64| {
        Fixed::from_bits(perlin_fx(x.to_bits(), seed))
    })
    .internal();
    reg.query_const("noise::perlin2_fixed", |x: Fixed, y: Fixed, seed: i64| {
        Fixed::from_bits(perlin2_fx(x.to_bits(), y.to_bits(), seed))
    })
    .internal();
    reg.query_const(
        "noise::perlin3_fixed",
        |x: Fixed, y: Fixed, z: Fixed, seed: i64| {
            Fixed::from_bits(perlin3_fx(x.to_bits(), y.to_bits(), z.to_bits(), seed))
        },
    )
    .internal();
    reg.query(
        "noise::fbm_fixed",
        |ctx: &Ctx<Noise>, x: Fixed, octaves: i64, lacunarity: Fixed, gain: Fixed, seed: i64| {
            let f = FbmFx::new("noise::fbm", ctx, octaves, lacunarity, gain, seed)?;
            f.sum(|k, s| Ok(perlin_fx(scaled_fx(x, k)?, s)))
        },
    )
    .internal();
    reg.query(
        "noise::fbm2_fixed",
        |ctx: &Ctx<Noise>,
         x: Fixed,
         y: Fixed,
         octaves: i64,
         lacunarity: Fixed,
         gain: Fixed,
         seed: i64| {
            let f = FbmFx::new("noise::fbm2", ctx, octaves, lacunarity, gain, seed)?;
            f.sum(|k, s| Ok(perlin2_fx(scaled_fx(x, k)?, scaled_fx(y, k)?, s)))
        },
    )
    .internal();
    reg.query(
        "noise::fbm3_fixed",
        |ctx: &Ctx<Noise>,
         x: Fixed,
         y: Fixed,
         z: Fixed,
         octaves: i64,
         lacunarity: Fixed,
         gain: Fixed,
         seed: i64| {
            let f = FbmFx::new("noise::fbm3", ctx, octaves, lacunarity, gain, seed)?;
            f.sum(|k, s| {
                Ok(perlin3_fx(
                    scaled_fx(x, k)?,
                    scaled_fx(y, k)?,
                    scaled_fx(z, k)?,
                    s,
                ))
            })
        },
    )
    .internal();
}

/// The finalizer of splitmix64.
fn mix(z: u64) -> u64 {
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn hash1(seed: i64, i: i64) -> u64 {
    mix(mix(seed as u64) ^ i as u64)
}

fn hash2(seed: i64, i: i64, j: i64) -> u64 {
    mix(hash1(seed, i) ^ j as u64)
}

fn hash3(seed: i64, i: i64, j: i64, k: i64) -> u64 {
    mix(hash2(seed, i, j) ^ k as u64)
}

/// The lattice cell of a coordinate and the position inside it (`0 <= f < 1`). `as` saturates outside `int`.
fn cell(x: f64) -> (i64, f64) {
    let fl = x.floor();
    (fl as i64, x - fl)
}

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn grad1(h: u64) -> f64 {
    (h >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0) * 2.0 - 1.0
}

const DIAG: f64 = core::f64::consts::FRAC_1_SQRT_2;
const GRAD2: [(f64, f64); 8] = [
    (1.0, 0.0),
    (DIAG, DIAG),
    (0.0, 1.0),
    (-DIAG, DIAG),
    (-1.0, 0.0),
    (-DIAG, -DIAG),
    (0.0, -1.0),
    (DIAG, -DIAG),
];
const GRAD3: [(f64, f64, f64); 12] = [
    (1.0, 1.0, 0.0),
    (-1.0, 1.0, 0.0),
    (1.0, -1.0, 0.0),
    (-1.0, -1.0, 0.0),
    (1.0, 0.0, 1.0),
    (-1.0, 0.0, 1.0),
    (1.0, 0.0, -1.0),
    (-1.0, 0.0, -1.0),
    (0.0, 1.0, 1.0),
    (0.0, -1.0, 1.0),
    (0.0, 1.0, -1.0),
    (0.0, -1.0, -1.0),
];

fn dot2(h: u64, x: f64, y: f64) -> f64 {
    let (gx, gy) = GRAD2[(h >> 61) as usize];
    gx * x + gy * y
}

fn dot3(h: u64, x: f64, y: f64, z: f64) -> f64 {
    let (gx, gy, gz) = GRAD3[((h >> 32) % 12) as usize];
    gx * x + gy * y + gz * z
}

/// Scales the raw value by the bound of its dimension so that it is in −1..=1.
fn finish(v: f64, scale: f64) -> f64 {
    (v * scale).clamp(-1.0, 1.0)
}

/// One-dimensional noise (`noise::perlin`).
pub fn perlin(x: f64, seed: i64) -> f64 {
    let (i, f) = cell(x);
    let a = grad1(hash1(seed, i)) * f;
    let b = grad1(hash1(seed, i.wrapping_add(1))) * (f - 1.0);
    finish(lerp(a, b, fade(f)), 2.0)
}

/// Two-dimensional noise (`noise::perlin2`).
pub fn perlin2(x: f64, y: f64, seed: i64) -> f64 {
    let (i, fx) = cell(x);
    let (j, fy) = cell(y);
    let (i1, j1) = (i.wrapping_add(1), j.wrapping_add(1));
    let (u, v) = (fade(fx), fade(fy));
    let n00 = dot2(hash2(seed, i, j), fx, fy);
    let n10 = dot2(hash2(seed, i1, j), fx - 1.0, fy);
    let n01 = dot2(hash2(seed, i, j1), fx, fy - 1.0);
    let n11 = dot2(hash2(seed, i1, j1), fx - 1.0, fy - 1.0);
    let v = lerp(lerp(n00, n10, u), lerp(n01, n11, u), v);
    finish(v, core::f64::consts::SQRT_2)
}

/// Three-dimensional noise (`noise::perlin3`).
pub fn perlin3(x: f64, y: f64, z: f64, seed: i64) -> f64 {
    let (i, fx) = cell(x);
    let (j, fy) = cell(y);
    let (k, fz) = cell(z);
    let (i1, j1, k1) = (i.wrapping_add(1), j.wrapping_add(1), k.wrapping_add(1));
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    let n =
        |a: i64, b: i64, c: i64, dx: f64, dy: f64, dz: f64| dot3(hash3(seed, a, b, c), dx, dy, dz);
    let x00 = lerp(n(i, j, k, fx, fy, fz), n(i1, j, k, fx - 1.0, fy, fz), u);
    let x10 = lerp(
        n(i, j1, k, fx, fy - 1.0, fz),
        n(i1, j1, k, fx - 1.0, fy - 1.0, fz),
        u,
    );
    let x01 = lerp(
        n(i, j, k1, fx, fy, fz - 1.0),
        n(i1, j, k1, fx - 1.0, fy, fz - 1.0),
        u,
    );
    let x11 = lerp(
        n(i, j1, k1, fx, fy - 1.0, fz - 1.0),
        n(i1, j1, k1, fx - 1.0, fy - 1.0, fz - 1.0),
        u,
    );
    let v = lerp(lerp(x00, x10, v), lerp(x01, x11, v), w);
    finish(v, 0.816_496_580_927_726)
}

/// A coordinate times the frequency of an octave; a coordinate that is no longer finite is an error.
fn scaled(x: f64, freq: f64) -> Result<f64, CommandError> {
    let v = x * freq;
    if v.is_finite() {
        Ok(v)
    } else {
        Err(CommandError::non_finite_float())
    }
}

/// The checked arguments of `fbm`.
struct Fbm {
    octaves: i64,
    lacunarity: f64,
    gain: f64,
    seed: i64,
}

impl Fbm {
    fn new(
        command: &str,
        ctx: &Ctx<Noise>,
        octaves: i64,
        lacunarity: f64,
        gain: f64,
        seed: i64,
    ) -> Result<Fbm, CommandError> {
        if !(1..=MAX_OCTAVES).contains(&octaves) {
            return Err(CommandError::with_code(
                "noise.bad_octaves",
                [("command", command.into()), ("octaves", octaves.into())],
            ));
        }
        if lacunarity <= 0.0 {
            return Err(out_of_range(
                command,
                "lacunarity",
                Value::Float(lacunarity),
            ));
        }
        if gain < 0.0 {
            return Err(out_of_range(command, "gain", Value::Float(gain)));
        }
        ctx.charge(octaves as u64)?;
        Ok(Fbm {
            octaves,
            lacunarity,
            gain,
            seed,
        })
    }

    /// The sum of `octave(frequency, seed)` weighted by the amplitudes, divided by the sum of the amplitudes.
    fn sum(
        &self,
        octave: impl Fn(f64, i64) -> Result<f64, CommandError>,
    ) -> Result<f64, CommandError> {
        let (mut total, mut amps, mut amp, mut freq) = (0.0, 0.0, 1.0, 1.0);
        for o in 0..self.octaves {
            total += amp * octave(freq, self.seed.wrapping_add(o))?;
            amps += amp;
            amp *= self.gain;
            freq *= self.lacunarity;
        }
        Ok((total / amps).clamp(-1.0, 1.0))
    }
}

// The `fixed` versions: the same steps on the internal integers of `fixed` (65536 times the value). Products of two
// such values carry 2^32, and every shift is arithmetic.

const ONE_FX: i64 = 1 << 16;
const DIAG_FX: i64 = 46341;

/// The lattice cell and the position inside it (`0 <= f < 65536`).
fn cell_fx(x: i64) -> (i64, i64) {
    (x >> 16, x & 0xFFFF)
}

/// The fade weight of `f`, 65536 times the value, rounded down. Exact in `i128`: the second factor is always positive.
fn fade_fx(f: i64) -> i64 {
    let f = i128::from(f);
    let one = i128::from(ONE_FX);
    let v = f * f * f * (6 * f * f - 15 * one * f + 10 * one * one);
    (v >> 64) as i64
}

fn lerp_fx(a: i64, b: i64, w: i64) -> i64 {
    a + (((b - a) * w) >> 16)
}

fn grad1_fx(h: u64) -> i64 {
    (h >> 47) as i64 - ONE_FX
}

const GRAD2_FX: [(i64, i64); 8] = [
    (ONE_FX, 0),
    (DIAG_FX, DIAG_FX),
    (0, ONE_FX),
    (-DIAG_FX, DIAG_FX),
    (-ONE_FX, 0),
    (-DIAG_FX, -DIAG_FX),
    (0, -ONE_FX),
    (DIAG_FX, -DIAG_FX),
];

fn dot2_fx(h: u64, x: i64, y: i64) -> i64 {
    let (gx, gy) = GRAD2_FX[(h >> 61) as usize];
    gx * x + gy * y
}

fn dot3_fx(h: u64, x: i64, y: i64, z: i64) -> i64 {
    let (gx, gy, gz) = GRAD3[((h >> 32) % 12) as usize];
    // The float table holds only 0 and ±1
    let c = |g: f64| g as i64 * ONE_FX;
    c(gx) * x + c(gy) * y + c(gz) * z
}

/// Brings a value carrying 2^32 to 65536 times the value, scaled by `num >> shift`, within −1..=1.
fn finish_fx(v: i64, num: i64, shift: u32) -> i64 {
    ((v * num) >> shift).clamp(-ONE_FX, ONE_FX)
}

/// `noise::perlin` with a `fixed` coordinate, on the internal integer of `fixed`.
pub fn perlin_fx(x: i64, seed: i64) -> i64 {
    let (i, f) = cell_fx(x);
    let a = grad1_fx(hash1(seed, i)) * f;
    let b = grad1_fx(hash1(seed, i.wrapping_add(1))) * (f - ONE_FX);
    finish_fx(lerp_fx(a, b, fade_fx(f)), 2, 16)
}

/// `noise::perlin2` with `fixed` coordinates, on the internal integers of `fixed`.
pub fn perlin2_fx(x: i64, y: i64, seed: i64) -> i64 {
    let (i, fx) = cell_fx(x);
    let (j, fy) = cell_fx(y);
    let (i1, j1) = (i.wrapping_add(1), j.wrapping_add(1));
    let (u, v) = (fade_fx(fx), fade_fx(fy));
    let n00 = dot2_fx(hash2(seed, i, j), fx, fy);
    let n10 = dot2_fx(hash2(seed, i1, j), fx - ONE_FX, fy);
    let n01 = dot2_fx(hash2(seed, i, j1), fx, fy - ONE_FX);
    let n11 = dot2_fx(hash2(seed, i1, j1), fx - ONE_FX, fy - ONE_FX);
    let v = lerp_fx(lerp_fx(n00, n10, u), lerp_fx(n01, n11, u), v);
    finish_fx(v, 92682, 32)
}

/// `noise::perlin3` with `fixed` coordinates, on the internal integers of `fixed`.
pub fn perlin3_fx(x: i64, y: i64, z: i64, seed: i64) -> i64 {
    let (i, fx) = cell_fx(x);
    let (j, fy) = cell_fx(y);
    let (k, fz) = cell_fx(z);
    let (i1, j1, k1) = (i.wrapping_add(1), j.wrapping_add(1), k.wrapping_add(1));
    let (u, v, w) = (fade_fx(fx), fade_fx(fy), fade_fx(fz));
    let (gx, gy, gz) = (fx - ONE_FX, fy - ONE_FX, fz - ONE_FX);
    let n = |a: i64, b: i64, c: i64, dx: i64, dy: i64, dz: i64| {
        dot3_fx(hash3(seed, a, b, c), dx, dy, dz)
    };
    let x00 = lerp_fx(n(i, j, k, fx, fy, fz), n(i1, j, k, gx, fy, fz), u);
    let x10 = lerp_fx(n(i, j1, k, fx, gy, fz), n(i1, j1, k, gx, gy, fz), u);
    let x01 = lerp_fx(n(i, j, k1, fx, fy, gz), n(i1, j, k1, gx, fy, gz), u);
    let x11 = lerp_fx(n(i, j1, k1, fx, gy, gz), n(i1, j1, k1, gx, gy, gz), u);
    let v = lerp_fx(lerp_fx(x00, x10, v), lerp_fx(x01, x11, v), w);
    finish_fx(v, 53509, 32)
}

/// A coordinate times the frequency of an octave, as the internal integer.
fn scaled_fx(x: Fixed, freq: Fixed) -> Result<i64, CommandError> {
    x.checked_mul(freq)
        .map(Fixed::to_bits)
        .ok_or_else(CommandError::fixed_overflow)
}

/// The checked arguments of the `fbm` functions on `fixed`.
struct FbmFx {
    octaves: i64,
    lacunarity: Fixed,
    gain: Fixed,
    seed: i64,
}

impl FbmFx {
    fn new(
        command: &str,
        ctx: &Ctx<Noise>,
        octaves: i64,
        lacunarity: Fixed,
        gain: Fixed,
        seed: i64,
    ) -> Result<FbmFx, CommandError> {
        if !(1..=MAX_OCTAVES).contains(&octaves) {
            return Err(CommandError::with_code(
                "noise.bad_octaves",
                [("command", command.into()), ("octaves", octaves.into())],
            ));
        }
        if lacunarity <= Fixed::ZERO {
            return Err(out_of_range(
                command,
                "lacunarity",
                Value::Fixed(lacunarity),
            ));
        }
        if gain < Fixed::ZERO {
            return Err(out_of_range(command, "gain", Value::Fixed(gain)));
        }
        ctx.charge(octaves as u64)?;
        Ok(FbmFx {
            octaves,
            lacunarity,
            gain,
            seed,
        })
    }

    /// The sum of `octave(frequency, seed)` weighted by the amplitudes, divided by the sum of the amplitudes.
    /// The frequency and the amplitude of an octave are not computed past the last one, so they cannot overflow there.
    fn sum(
        &self,
        octave: impl Fn(Fixed, i64) -> Result<i64, CommandError>,
    ) -> Result<Fixed, CommandError> {
        let overflow = CommandError::fixed_overflow;
        let (mut total, mut amps) = (0i128, 0i128);
        let (mut amp, mut freq) = (Fixed::ONE, Fixed::ONE);
        for o in 0..self.octaves {
            if o > 0 {
                amp = amp.checked_mul(self.gain).ok_or_else(overflow)?;
                freq = freq.checked_mul(self.lacunarity).ok_or_else(overflow)?;
            }
            let n = octave(freq, self.seed.wrapping_add(o))?;
            total += i128::from(n) * i128::from(amp.to_bits());
            amps += i128::from(amp.to_bits());
        }
        // `amps` holds the first amplitude, 1; the quotient is a weighted mean of values in −1..=1
        Ok(Fixed::from_bits((total / amps) as i64))
    }
}

fn out_of_range(command: &str, arg: &str, value: Value) -> CommandError {
    let value: DiagArg = value.to_text().into();
    CommandError::with_code(
        "noise.out_of_range",
        [
            ("command", command.into()),
            ("arg", arg.into()),
            ("value", value),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // @spec: pkg-noise.range
    #[test]
    fn values_are_zero_at_lattice_points_and_within_bounds() {
        for seed in [0, 1, -7, i64::MAX] {
            for i in -3..=3 {
                let x = i as f64;
                assert_eq!(perlin(x, seed), 0.0);
                assert_eq!(perlin2(x, 2.0 * x, seed), 0.0);
                assert_eq!(perlin3(x, -x, 5.0, seed), 0.0);
            }
            for n in 0..2000 {
                let t = n as f64 * 0.0137 - 9.0;
                for v in [
                    perlin(t, seed),
                    perlin2(t, t * 0.7 + 1.3, seed),
                    perlin3(t, 1.1 - t, t * 0.3, seed),
                ] {
                    assert!((-1.0..=1.0).contains(&v), "{v}");
                }
            }
        }
    }

    // @spec: pkg-noise.deterministic
    #[test]
    fn nearby_points_give_nearby_values_and_seeds_change_the_pattern() {
        let a = perlin2(3.3, 4.4, 1);
        let b = perlin2(3.3001, 4.4, 1);
        assert!((a - b).abs() < 0.01);
        let differs = (0..50).any(|n| {
            let t = n as f64 * 0.37 + 0.11;
            perlin2(t, t, 1) != perlin2(t, t, 2)
        });
        assert!(differs);
    }

    // @spec: pkg-noise.float.value pkg-noise.float.hash
    #[test]
    fn values_are_fixed_across_platforms() {
        // Pins the hash and the gradients: a change here changes every saved pattern
        assert_eq!(mix(1), 0x5692_161d_100b_05e5);
        assert_eq!(perlin2(0.5, 0.25, 3).to_bits(), 0xbfbe_9dc2_61a9_0626);
    }

    fn bits(x: f64) -> i64 {
        (x * 65536.0).round() as i64
    }

    #[test]
    fn fixed_versions_follow_the_float_pattern_within_bounds() {
        for seed in [0, 1, -7, i64::MAX] {
            for i in -3..=3 {
                let x = i << 16;
                assert_eq!(perlin_fx(x, seed), 0);
                assert_eq!(perlin2_fx(x, 2 * x, seed), 0);
                assert_eq!(perlin3_fx(x, -x, 5 << 16, seed), 0);
            }
            for n in 0..2000 {
                let t = n as f64 * 0.0137 - 9.0;
                let pairs = [
                    (
                        perlin_fx(bits(t), seed),
                        perlin(bits(t) as f64 / 65536.0, seed),
                    ),
                    (
                        perlin2_fx(bits(t), bits(t * 0.7 + 1.3), seed),
                        perlin2(
                            bits(t) as f64 / 65536.0,
                            bits(t * 0.7 + 1.3) as f64 / 65536.0,
                            seed,
                        ),
                    ),
                    (
                        perlin3_fx(bits(t), bits(1.1 - t), bits(t * 0.3), seed),
                        perlin3(
                            bits(t) as f64 / 65536.0,
                            bits(1.1 - t) as f64 / 65536.0,
                            bits(t * 0.3) as f64 / 65536.0,
                            seed,
                        ),
                    ),
                ];
                for (fx, fl) in pairs {
                    assert!((-ONE_FX..=ONE_FX).contains(&fx), "{fx}");
                    assert!((fx as f64 / 65536.0 - fl).abs() < 0.001, "{fx} {fl}");
                }
            }
        }
    }

    // @spec: pkg-noise.fixed.gradient pkg-noise.fixed.fade
    #[test]
    fn fixed_values_are_pinned() {
        // A change here changes every pattern made with `fixed` coordinates
        assert_eq!(fade_fx(1 << 15), 1 << 15);
        assert_eq!(fade_fx(65535), 65535);
        assert_eq!(
            [
                perlin_fx(bits(0.5), 3),
                perlin2_fx(bits(0.5), bits(0.25), 3),
                perlin3_fx(bits(0.5), bits(0.25), bits(-1.75), 3),
            ],
            [9558, -7838, -3084]
        );
    }
}
