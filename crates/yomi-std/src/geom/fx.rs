//! The `fixed` types of `geom`: `FxVec2`, `FxRect`, `Angle` and `FxAffine` (`spec/packages/geom.md`).
//!
//! Every result is computed with integers only, so it is the same on every platform, except `FxVec2::angle` and
//! `Angle::from_rad`, `Angle::to_rad`, which go through `libm` and IEEE 754 like `float`. `*` and `/` round toward zero
//! like `fixed`'s own operators; a result out of the range of `fixed` is the runtime error `fixed_overflow`.

use crate::prelude::*;

use yomi_core::{BinaryOp, CommandError, Ctx, Fixed, PackageReg, Rngs, UnaryOp, Value, YomiType};

use super::{Affine, Geom, Rect, Vec2};

/// A vector or point with `fixed` components (`geom::FxVec2`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, YomiType, serde::Serialize, serde::Deserialize,
)]
#[yomi(namespace = "geom")]
pub struct FxVec2 {
    /// The x component.
    pub x: Fixed,
    /// The y component.
    pub y: Fixed,
}

/// An axis-aligned rectangle with `fixed` components (`geom::FxRect`): the top-left corner and the size.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, YomiType, serde::Serialize, serde::Deserialize,
)]
#[yomi(namespace = "geom")]
pub struct FxRect {
    /// The left edge.
    pub x: Fixed,
    /// The top edge.
    pub y: Fixed,
    /// The width (not negative).
    pub w: Fixed,
    /// The height (not negative).
    pub h: Fixed,
}

/// An angle in steps of one 65536th of a turn (`geom::Angle`), from 0 to 65535. Adding and subtracting wrap around the
/// turn exactly.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, YomiType, serde::Serialize, serde::Deserialize,
)]
#[yomi(namespace = "geom")]
#[serde(try_from = "i64", into = "i64")]
pub struct Angle {
    #[yomi(private)]
    steps: i64,
}

/// A 2D affine transform with `fixed` components (`geom::FxAffine`): it moves `(x, y)` to `(a·x + c·y + tx, b·x + d·y +
/// ty)`, like `geom::Affine`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, YomiType, serde::Serialize, serde::Deserialize,
)]
#[yomi(namespace = "geom")]
pub struct FxAffine {
    /// The x of the image of the x axis.
    pub a: Fixed,
    /// The y of the image of the x axis.
    pub b: Fixed,
    /// The x of the image of the y axis.
    pub c: Fixed,
    /// The y of the image of the y axis.
    pub d: Fixed,
    /// The x of the translation.
    pub tx: Fixed,
    /// The y of the translation.
    pub ty: Fixed,
}

/// The number of steps in one turn.
pub const STEPS_PER_TURN: i64 = 65536;
const QUARTER: i64 = STEPS_PER_TURN / 4;
/// One step in radians (`2π / 65536`; dividing by a power of 2 is exact).
const STEP_RAD: f64 = core::f64::consts::TAU / STEPS_PER_TURN as f64;

impl TryFrom<i64> for Angle {
    type Error = String;

    fn try_from(steps: i64) -> Result<Self, Self::Error> {
        if (0..STEPS_PER_TURN).contains(&steps) {
            Ok(Angle { steps })
        } else {
            Err(alloc::format!("angle steps out of range: {steps}"))
        }
    }
}

impl From<Angle> for i64 {
    fn from(a: Angle) -> i64 {
        a.steps
    }
}

impl Angle {
    /// The angle of `steps` 65536ths of a turn, wrapped into one turn.
    pub fn from_steps(steps: i64) -> Self {
        Angle {
            steps: steps.rem_euclid(STEPS_PER_TURN),
        }
    }

    /// The steps from 0 to 65535.
    pub fn steps(self) -> i64 {
        self.steps
    }

    /// The nearest angle to `deg` degrees (halves away from zero), wrapped into one turn. One step is exactly
    /// `360 / 65536` degrees, which is 360 in the internal integer of `fixed`.
    pub fn from_deg(deg: Fixed) -> Self {
        let b = deg.to_bits() as i128;
        let q = if b >= 0 {
            (b + 180) / 360
        } else {
            (b - 180) / 360
        };
        Angle {
            steps: q.rem_euclid(STEPS_PER_TURN as i128) as i64,
        }
    }

    /// The degrees from 0 up to 360 (exact).
    pub fn to_deg(self) -> Fixed {
        Fixed::from_bits(self.steps * 360)
    }

    /// The nearest angle to `rad` radians (halves to even), wrapped into one turn.
    pub fn from_rad(rad: Fixed) -> Self {
        let steps = libm::rint(rad.to_f64() / STEP_RAD) as i64;
        Angle::from_steps(steps)
    }

    /// The radians from 0 up to 2π, rounded to the nearest `fixed`.
    pub fn to_rad(self) -> Fixed {
        Fixed::from_f64(self.steps as f64 * STEP_RAD).unwrap_or(Fixed::ZERO)
    }

    /// The sine: the `fixed` nearest to the exact value.
    pub fn sin(self) -> Fixed {
        let (quadrant, r) = (self.steps / QUARTER, self.steps % QUARTER);
        let bits = match quadrant {
            0 => quarter_sin(r),
            1 => quarter_sin(QUARTER - r),
            2 => -quarter_sin(r),
            _ => -quarter_sin(QUARTER - r),
        };
        Fixed::from_bits(bits)
    }

    /// The cosine: the `fixed` nearest to the exact value.
    pub fn cos(self) -> Fixed {
        self.add(Angle { steps: QUARTER }).sin()
    }

    /// The angle turned `k` times, wrapped into one turn.
    pub fn times(self, k: i64) -> Angle {
        let steps = (self.steps as i128 * k as i128).rem_euclid(STEPS_PER_TURN as i128);
        Angle {
            steps: steps as i64,
        }
    }

    /// The angle times `k`, rounded toward zero to a step like `fixed`'s `*`, then wrapped into one turn.
    pub fn times_fixed(self, k: Fixed) -> Angle {
        let steps = (self.steps as i128 * bits(k) / 65536).rem_euclid(STEPS_PER_TURN as i128);
        Angle {
            steps: steps as i64,
        }
    }

    /// The steps (0 to 65535) divided by `k`, rounded toward zero like `int`'s `/`, then wrapped into one turn.
    pub fn divided(self, k: i64) -> Result<Angle, CommandError> {
        if k == 0 {
            return Err(CommandError::division_by_zero());
        }
        let steps = (self.steps as i128 / k as i128).rem_euclid(STEPS_PER_TURN as i128);
        Ok(Angle {
            steps: steps as i64,
        })
    }

    /// The steps divided by `k`, rounded toward zero to a step like `fixed`'s `/`, then wrapped into one turn.
    pub fn divided_fixed(self, k: Fixed) -> Result<Angle, CommandError> {
        if k == Fixed::ZERO {
            return Err(CommandError::division_by_zero());
        }
        let steps = (self.steps as i128 * 65536 / bits(k)).rem_euclid(STEPS_PER_TURN as i128);
        Ok(Angle {
            steps: steps as i64,
        })
    }

    fn add(self, other: Angle) -> Angle {
        Angle::from_steps(self.steps + other.steps)
    }

    fn sub(self, other: Angle) -> Angle {
        Angle::from_steps(self.steps - other.steps)
    }

    /// The shortest turn from `self` to `other` in degrees, from −180 (exclusive) to 180 (inclusive).
    pub fn diff(self, other: Angle) -> Fixed {
        let mut d = (other.steps - self.steps).rem_euclid(STEPS_PER_TURN);
        if d > STEPS_PER_TURN / 2 {
            d -= STEPS_PER_TURN;
        }
        Fixed::from_bits(d * 360)
    }
}

/// The internal integer of the `fixed` nearest to `sin(2π·r / 65536)`, for `r` from 0 to 16384.
///
/// The error of `libm::sin` is far below half a step of `fixed`, and the tests check every input for a value near a
/// halfway point, so rounding the `f64` gives the `fixed` nearest to the exact value.
#[cfg(not(feature = "angle-table"))]
fn quarter_sin(r: i64) -> i64 {
    quarter_sin_libm(r)
}

/// The same values from a table made at build time from [`quarter_sin_libm`] (feature `angle-table`).
#[cfg(feature = "angle-table")]
fn quarter_sin(r: i64) -> i64 {
    i64::from(QUARTER_SIN[r as usize])
}

#[cfg(feature = "angle-table")]
static QUARTER_SIN: [u32; QUARTER as usize + 1] =
    include!(concat!(env!("OUT_DIR"), "/quarter_sin.rs"));

#[cfg_attr(feature = "angle-table", allow(dead_code))]
fn quarter_sin_libm(r: i64) -> i64 {
    match r {
        0 => 0,
        QUARTER => Fixed::ONE.to_bits(),
        _ => libm::rint(libm::sin(r as f64 * STEP_RAD) * 65536.0) as i64,
    }
}

fn fx(bits: i128) -> Result<Fixed, CommandError> {
    i64::try_from(bits)
        .map(Fixed::from_bits)
        .map_err(|_| CommandError::fixed_overflow())
}

fn bits(x: Fixed) -> i128 {
    x.to_bits() as i128
}

fn fv(x: Fixed, y: Fixed) -> FxVec2 {
    FxVec2 { x, y }
}

fn fx_from_f64(x: f64) -> Result<Fixed, CommandError> {
    Fixed::from_f64(x).ok_or_else(CommandError::fixed_overflow)
}

/// `(a·b + c·d) / 65536`, rounded toward zero.
fn mul_add_scaled(a: i128, b: i128, c: i128, d: i128) -> Result<Fixed, CommandError> {
    let sum = a
        .checked_mul(b)
        .zip(c.checked_mul(d))
        .and_then(|(p, q)| p.checked_add(q))
        .ok_or_else(CommandError::fixed_overflow)?;
    fx(sum / 65536)
}

/// `(a·b + c·d + e·65536) / 65536`, rounded toward zero: one row of an affine transform.
fn row(a: i128, b: i128, c: i128, d: i128, e: i128) -> Result<Fixed, CommandError> {
    let sum = a
        .checked_mul(b)
        .zip(c.checked_mul(d))
        .and_then(|(p, q)| p.checked_add(q))
        .and_then(|p| p.checked_add(e * 65536))
        .ok_or_else(CommandError::fixed_overflow)?;
    fx(sum / 65536)
}

impl FxAffine {
    /// The transform that changes nothing.
    pub const IDENTITY: FxAffine = FxAffine {
        a: Fixed::ONE,
        b: Fixed::ZERO,
        c: Fixed::ZERO,
        d: Fixed::ONE,
        tx: Fixed::ZERO,
        ty: Fixed::ZERO,
    };

    /// `self * m`: `m` first, then `self`. Each component is rounded once, toward zero.
    pub fn checked_then_after(self, m: FxAffine) -> Result<FxAffine, CommandError> {
        let s = self;
        Ok(FxAffine {
            a: row(bits(s.a), bits(m.a), bits(s.c), bits(m.b), 0)?,
            b: row(bits(s.b), bits(m.a), bits(s.d), bits(m.b), 0)?,
            c: row(bits(s.a), bits(m.c), bits(s.c), bits(m.d), 0)?,
            d: row(bits(s.b), bits(m.c), bits(s.d), bits(m.d), 0)?,
            tx: row(bits(s.a), bits(m.tx), bits(s.c), bits(m.ty), bits(s.tx))?,
            ty: row(bits(s.b), bits(m.tx), bits(s.d), bits(m.ty), bits(s.ty))?,
        })
    }

    /// The image of the point `p` (with the translation).
    pub fn checked_apply(self, p: FxVec2) -> Result<FxVec2, CommandError> {
        self.point(bits(p.x), bits(p.y))
    }

    fn point(self, x: i128, y: i128) -> Result<FxVec2, CommandError> {
        Ok(fv(
            row(bits(self.a), x, bits(self.c), y, bits(self.tx))?,
            row(bits(self.b), x, bits(self.d), y, bits(self.ty))?,
        ))
    }

    /// The inverse, or `None` if the determinant is exactly 0. Each component is `(cofactor) / determinant` computed
    /// from the exact determinant and rounded once, toward zero.
    pub fn checked_invert(self) -> Result<Option<FxAffine>, CommandError> {
        let (a, b, c, d, tx, ty) = (
            bits(self.a),
            bits(self.b),
            bits(self.c),
            bits(self.d),
            bits(self.tx),
            bits(self.ty),
        );
        // The determinant in units of 2^-32, exactly. A product is from -2^126 + 2^63 to 2^126, so no difference of two is
        // out of the range
        let det = a * d - b * c;
        if det == 0 {
            return Ok(None);
        }
        // x (units of 2^-16) / det (units of 2^-32), as units of 2^-16
        let coef = |x: i128| shl_div(x, 32, det);
        // p - q (units of 2^-32) / det, as units of 2^-16
        let shift = |p: i128, q: i128| shl_div(p - q, 16, det);
        Ok(Some(FxAffine {
            a: coef(d)?,
            b: coef(-b)?,
            c: coef(-c)?,
            d: coef(a)?,
            tx: shift(c * ty, d * tx)?,
            ty: shift(b * tx, a * ty)?,
        }))
    }
}

/// The length of `(dx, dy)` (each an internal integer, or a difference of two), rounded down.
fn exact_len(dx: i128, dy: i128) -> i128 {
    let (ux, uy) = (dx.unsigned_abs(), dy.unsigned_abs());
    let sq = |x: u128| x.checked_mul(x);
    if let Some(sum) = sq(ux).zip(sq(uy)).and_then(|(p, q)| p.checked_add(q)) {
        return sum.isqrt() as i128;
    }
    // The sum of two squares below 2^128 can be out of the range: looks for the last `l` with `l² - long² <= short²`
    let (long, short) = (ux.max(uy), ux.min(uy));
    let fits = |l: u128| {
        let gap = (l - long).checked_mul(l + long);
        gap.is_some_and(|gap| sq(short).is_none_or(|s| gap <= s))
    };
    let (mut lo, mut hi) = (long, long + short);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo as i128
}

/// `x·2^k / d`, rounded toward zero.
fn shl_div(x: i128, k: u32, d: i128) -> Result<Fixed, CommandError> {
    let (ux, ud) = (x.unsigned_abs(), d.unsigned_abs());
    let (mut q, mut r) = (ux / ud, ux % ud);
    for _ in 0..k {
        q = q.checked_mul(2).ok_or_else(CommandError::fixed_overflow)?;
        // `d` is at most 2^127, so twice a remainder fits
        r *= 2;
        if r >= ud {
            (q, r) = (q + 1, r - ud);
        }
    }
    let q = i128::try_from(q).map_err(|_| CommandError::fixed_overflow())?;
    fx(if (x < 0) == (d < 0) { q } else { -q })
}

fn negative_size(cmd: &'static str, r: FxRect) -> Result<FxRect, CommandError> {
    if r.w < Fixed::ZERO || r.h < Fixed::ZERO {
        return Err(CommandError::with_code(
            "geom.negative_size",
            [
                ("command", cmd.into()),
                ("w", Value::Fixed(r.w).to_text().into()),
                ("h", Value::Fixed(r.h).to_text().into()),
            ],
        ));
    }
    Ok(r)
}

/// The right and bottom edges, which may be out of the range of `fixed`.
fn far(r: FxRect) -> (i128, i128) {
    (bits(r.x) + bits(r.w), bits(r.y) + bits(r.h))
}

fn intersects(a: FxRect, b: FxRect) -> bool {
    let ((ar, ab), (br, bb)) = (far(a), far(b));
    a.w > Fixed::ZERO
        && a.h > Fixed::ZERO
        && b.w > Fixed::ZERO
        && b.h > Fixed::ZERO
        && bits(a.x) < br
        && bits(b.x) < ar
        && bits(a.y) < bb
        && bits(b.y) < ab
}

impl FxVec2 {
    /// The vector `(x, y)`.
    pub const fn new(x: Fixed, y: Fixed) -> Self {
        FxVec2 { x, y }
    }

    /// The direction of the vector, rounded to the nearest step (halves to even); 0 for the zero vector. It goes
    /// through `libm::atan2`.
    pub fn angle(self) -> Angle {
        if self.x == Fixed::ZERO && self.y == Fixed::ZERO {
            return Angle::default();
        }
        let rad = libm::atan2(self.y.to_bits() as f64, self.x.to_bits() as f64);
        Angle::from_steps(libm::rint(rad / STEP_RAD) as i64)
    }
}

/// The operators of `FxVec2` (componentwise) and `Angle` (wrapping).
pub(super) fn register_operators(reg: &mut PackageReg<'_, Geom>) {
    reg.binary_op(BinaryOp::Add, |_: &Ctx<Geom>, a: FxVec2, b: FxVec2| {
        Ok::<_, CommandError>(fv(fx(bits(a.x) + bits(b.x))?, fx(bits(a.y) + bits(b.y))?))
    });
    reg.binary_op(BinaryOp::Sub, |_: &Ctx<Geom>, a: FxVec2, b: FxVec2| {
        Ok::<_, CommandError>(fv(fx(bits(a.x) - bits(b.x))?, fx(bits(a.y) - bits(b.y))?))
    });
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, a: FxVec2, k: Fixed| {
        scale(a, k)
    });
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, k: Fixed, a: FxVec2| {
        scale(a, k)
    });
    reg.binary_op(BinaryOp::Div, |_: &Ctx<Geom>, a: FxVec2, k: Fixed| {
        if k == Fixed::ZERO {
            return Err(CommandError::division_by_zero());
        }
        let div = |c: Fixed| c.checked_div(k).ok_or_else(CommandError::fixed_overflow);
        Ok(fv(div(a.x)?, div(a.y)?))
    });
    reg.unary_op(UnaryOp::Neg, |_: &Ctx<Geom>, a: FxVec2| {
        Ok::<_, CommandError>(fv(fx(-bits(a.x))?, fx(-bits(a.y))?))
    });
    reg.binary_op(BinaryOp::Add, |_: &Ctx<Geom>, a: Angle, b: Angle| a.add(b));
    reg.binary_op(BinaryOp::Sub, |_: &Ctx<Geom>, a: Angle, b: Angle| a.sub(b));
    reg.unary_op(UnaryOp::Neg, |_: &Ctx<Geom>, a: Angle| {
        Angle::from_steps(-a.steps)
    });
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, a: Angle, k: i64| a.times(k));
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, k: i64, a: Angle| a.times(k));
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, a: Angle, k: Fixed| {
        a.times_fixed(k)
    });
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, k: Fixed, a: Angle| {
        a.times_fixed(k)
    });
    reg.binary_op(BinaryOp::Div, |_: &Ctx<Geom>, a: Angle, k: i64| {
        a.divided(k)
    });
    reg.binary_op(BinaryOp::Div, |_: &Ctx<Geom>, a: Angle, k: Fixed| {
        a.divided_fixed(k)
    });
    reg.binary_op(
        BinaryOp::Mul,
        |_: &Ctx<Geom>, m1: FxAffine, m2: FxAffine| m1.checked_then_after(m2),
    );
}

fn scale(a: FxVec2, k: Fixed) -> Result<FxVec2, CommandError> {
    let mul = |c: Fixed| c.checked_mul(k).ok_or_else(CommandError::fixed_overflow);
    Ok(fv(mul(a.x)?, mul(a.y)?))
}

/// The commands behind the methods of `geom.yomi` (only the package source calls them).
pub(super) fn register_queries(reg: &mut PackageReg<'_, Geom>) {
    reg.query("geom::fx_dot", |_: &Ctx<Geom>, a: FxVec2, b: FxVec2| {
        mul_add_scaled(bits(a.x), bits(b.x), bits(a.y), bits(b.y))
    })
    .internal();
    reg.query("geom::fx_cross", |_: &Ctx<Geom>, a: FxVec2, b: FxVec2| {
        mul_add_scaled(bits(a.x), bits(b.y), -bits(a.y), bits(b.x))
    })
    .internal();
    reg.query("geom::fx_len", |_: &Ctx<Geom>, a: FxVec2| {
        fx(exact_len(bits(a.x), bits(a.y)))
    })
    .internal();
    reg.query("geom::fx_dist", |_: &Ctx<Geom>, a: FxVec2, b: FxVec2| {
        fx(exact_len(bits(b.x) - bits(a.x), bits(b.y) - bits(a.y)))
    })
    .internal();
    reg.query("geom::fx_dist_sq", |_: &Ctx<Geom>, a: FxVec2, b: FxVec2| {
        let (dx, dy) = (bits(b.x) - bits(a.x), bits(b.y) - bits(a.y));
        mul_add_scaled(dx, dx, dy, dy)
    })
    .internal();
    reg.query("geom::fx_normalize", |_: &Ctx<Geom>, a: FxVec2| {
        let l = exact_len(bits(a.x), bits(a.y));
        if l == 0 {
            return Ok::<_, CommandError>(FxVec2::default());
        }
        Ok(fv(fx(bits(a.x) * 65536 / l)?, fx(bits(a.y) * 65536 / l)?))
    })
    .internal();
    reg.query(
        "geom::fx_rotate",
        |_: &Ctx<Geom>, a: FxVec2, angle: Angle| {
            let (s, c) = (bits(angle.sin()), bits(angle.cos()));
            Ok::<_, CommandError>(fv(
                mul_add_scaled(bits(a.x), c, -bits(a.y), s)?,
                mul_add_scaled(bits(a.x), s, bits(a.y), c)?,
            ))
        },
    )
    .internal();
    reg.query("geom::fx_angle", |_: &Ctx<Geom>, a: FxVec2| a.angle())
        .internal();
    reg.query(
        "geom::fx_move_towards",
        |_: &Ctx<Geom>, a: FxVec2, target: FxVec2, max_dist: Fixed| {
            let (dx, dy) = (bits(target.x) - bits(a.x), bits(target.y) - bits(a.y));
            let d = exact_len(dx, dy);
            let m = bits(max_dist);
            if m <= 0 {
                return Ok::<_, CommandError>(a);
            }
            if d <= m {
                return Ok(target);
            }
            Ok(fv(fx(bits(a.x) + dx * m / d)?, fx(bits(a.y) + dy * m / d)?))
        },
    )
    .internal();
    reg.query("geom::fx_to_float", |_: &Ctx<Geom>, a: FxVec2| Vec2 {
        x: a.x.to_f64(),
        y: a.y.to_f64(),
    })
    .internal();
    reg.query("geom::fx_from_float", |_: &Ctx<Geom>, a: Vec2| {
        Ok::<_, CommandError>(fv(fx_from_f64(a.x)?, fx_from_f64(a.y)?))
    })
    .internal();
    register_rect_queries(reg);
    register_angle_queries(reg);
    register_affine_queries(reg);
}

fn register_affine_queries(reg: &mut PackageReg<'_, Geom>) {
    reg.query("geom::fx_translation", |_: &Ctx<Geom>, p: FxVec2| {
        FxAffine {
            tx: p.x,
            ty: p.y,
            ..FxAffine::IDENTITY
        }
    })
    .internal();
    reg.query("geom::fx_rotation", |_: &Ctx<Geom>, angle: Angle| {
        let (s, c) = (angle.sin(), angle.cos());
        FxAffine {
            a: c,
            b: s,
            c: Fixed::from_bits(-s.to_bits()),
            d: c,
            ..FxAffine::IDENTITY
        }
    })
    .internal();
    reg.query("geom::fx_scaling", |_: &Ctx<Geom>, s: FxVec2| FxAffine {
        a: s.x,
        d: s.y,
        ..FxAffine::IDENTITY
    })
    .internal();
    reg.query(
        "geom::fx_around",
        |_: &Ctx<Geom>, m: FxAffine, pivot: FxVec2| {
            let to = FxAffine {
                tx: pivot.x,
                ty: pivot.y,
                ..FxAffine::IDENTITY
            };
            let back = FxAffine {
                tx: fx(-bits(pivot.x))?,
                ty: fx(-bits(pivot.y))?,
                ..FxAffine::IDENTITY
            };
            to.checked_then_after(m.checked_then_after(back)?)
        },
    )
    .internal();
    reg.query("geom::fx_apply", |_: &Ctx<Geom>, m: FxAffine, p: FxVec2| {
        m.checked_apply(p)
    })
    .internal();
    reg.query(
        "geom::fx_apply_vector",
        |_: &Ctx<Geom>, m: FxAffine, p: FxVec2| {
            Ok::<_, CommandError>(fv(
                row(bits(m.a), bits(p.x), bits(m.c), bits(p.y), 0)?,
                row(bits(m.b), bits(p.x), bits(m.d), bits(p.y), 0)?,
            ))
        },
    )
    .internal();
    reg.query(
        "geom::fx_apply_rect",
        |_: &Ctx<Geom>, m: FxAffine, r: FxRect| {
            let r = negative_size("geom::FxAffine::apply_rect", r)?;
            let (right, bottom) = far(r);
            let mut xs = [0i128; 4];
            let mut ys = [0i128; 4];
            for (i, (x, y)) in [
                (bits(r.x), bits(r.y)),
                (right, bits(r.y)),
                (bits(r.x), bottom),
                (right, bottom),
            ]
            .into_iter()
            .enumerate()
            {
                let p = m.point(x, y)?;
                (xs[i], ys[i]) = (bits(p.x), bits(p.y));
            }
            let (x0, x1) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
            let (y0, y1) = (*ys.iter().min().unwrap(), *ys.iter().max().unwrap());
            Ok::<_, CommandError>(FxRect {
                x: fx(x0)?,
                y: fx(y0)?,
                w: fx(x1 - x0)?,
                h: fx(y1 - y0)?,
            })
        },
    )
    .internal();
    reg.query("geom::fx_determinant", |_: &Ctx<Geom>, m: FxAffine| {
        mul_add_scaled(bits(m.a), bits(m.d), -bits(m.b), bits(m.c))
    })
    .internal();
    reg.query("geom::fx_invert", |_: &Ctx<Geom>, m: FxAffine| {
        m.checked_invert()
    })
    .internal();
    reg.query("geom::fx_affine_to_float", |_: &Ctx<Geom>, m: FxAffine| {
        Affine {
            a: m.a.to_f64(),
            b: m.b.to_f64(),
            c: m.c.to_f64(),
            d: m.d.to_f64(),
            tx: m.tx.to_f64(),
            ty: m.ty.to_f64(),
        }
    })
    .internal();
    reg.query("geom::fx_affine_from_float", |_: &Ctx<Geom>, m: Affine| {
        Ok::<_, CommandError>(FxAffine {
            a: fx_from_f64(m.a)?,
            b: fx_from_f64(m.b)?,
            c: fx_from_f64(m.c)?,
            d: fx_from_f64(m.d)?,
            tx: fx_from_f64(m.tx)?,
            ty: fx_from_f64(m.ty)?,
        })
    })
    .internal();
}

fn register_rect_queries(reg: &mut PackageReg<'_, Geom>) {
    reg.query(
        "geom::fx_contains",
        |_: &Ctx<Geom>, r: FxRect, p: FxVec2| {
            let r = negative_size("geom::FxRect::contains", r)?;
            let (right, bottom) = far(r);
            Ok::<_, CommandError>(
                r.x <= p.x && bits(p.x) < right && r.y <= p.y && bits(p.y) < bottom,
            )
        },
    )
    .internal();
    reg.query(
        "geom::fx_intersects",
        |_: &Ctx<Geom>, a: FxRect, b: FxRect| {
            let cmd = "geom::FxRect::intersects";
            Ok::<_, CommandError>(intersects(negative_size(cmd, a)?, negative_size(cmd, b)?))
        },
    )
    .internal();
    reg.query(
        "geom::fx_intersection",
        |_: &Ctx<Geom>, a: FxRect, b: FxRect| {
            let cmd = "geom::FxRect::intersection";
            let (a, b) = (negative_size(cmd, a)?, negative_size(cmd, b)?);
            if !intersects(a, b) {
                return Ok::<_, CommandError>(None);
            }
            let ((ar, ab), (br, bb)) = (far(a), far(b));
            let (x, y) = (a.x.max(b.x), a.y.max(b.y));
            Ok(Some(FxRect {
                x,
                y,
                w: fx(ar.min(br) - bits(x))?,
                h: fx(ab.min(bb) - bits(y))?,
            }))
        },
    )
    .internal();
    reg.query("geom::fx_union", |_: &Ctx<Geom>, a: FxRect, b: FxRect| {
        let cmd = "geom::FxRect::union";
        let (a, b) = (negative_size(cmd, a)?, negative_size(cmd, b)?);
        let ((ar, ab), (br, bb)) = (far(a), far(b));
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Ok::<_, CommandError>(FxRect {
            x,
            y,
            w: fx(ar.max(br) - bits(x))?,
            h: fx(ab.max(bb) - bits(y))?,
        })
    })
    .internal();
    reg.query("geom::fx_center", |_: &Ctx<Geom>, r: FxRect| {
        let r = negative_size("geom::FxRect::center", r)?;
        Ok::<_, CommandError>(fv(
            fx(bits(r.x) + bits(r.w) / 2)?,
            fx(bits(r.y) + bits(r.h) / 2)?,
        ))
    })
    .internal();
    reg.query("geom::fx_rect_to_float", |_: &Ctx<Geom>, r: FxRect| Rect {
        x: r.x.to_f64(),
        y: r.y.to_f64(),
        w: r.w.to_f64(),
        h: r.h.to_f64(),
    })
    .internal();
    reg.query("geom::fx_rect_from_float", |_: &Ctx<Geom>, r: Rect| {
        let r = FxRect {
            x: fx_from_f64(r.x)?,
            y: fx_from_f64(r.y)?,
            w: fx_from_f64(r.w)?,
            h: fx_from_f64(r.h)?,
        };
        negative_size("geom::FxRect::from_float", r)
    })
    .internal();
}

fn register_angle_queries(reg: &mut PackageReg<'_, Geom>) {
    reg.query("geom::angle_from_steps", |_: &Ctx<Geom>, n: i64| {
        Angle::from_steps(n)
    })
    .internal();
    reg.query("geom::angle_from_deg", |_: &Ctx<Geom>, d: Fixed| {
        Angle::from_deg(d)
    })
    .internal();
    reg.query("geom::angle_from_rad", |_: &Ctx<Geom>, r: Fixed| {
        Angle::from_rad(r)
    })
    .internal();
    reg.query("geom::angle_to_rad", |_: &Ctx<Geom>, a: Angle| a.to_rad())
        .internal();
    reg.query("geom::angle_sin", |_: &Ctx<Geom>, a: Angle| a.sin())
        .internal();
    reg.query("geom::angle_cos", |_: &Ctx<Geom>, a: Angle| a.cos())
        .internal();
    // One draw: the top 16 bits are the steps
    reg.query_random(
        "geom::angle_random",
        |_: &Ctx<Geom>, rngs: &mut Rngs, stream: String| {
            let steps = rngs.main_or_stream(&stream)?.next_u64() >> 48;
            Ok::<_, CommandError>(Angle::from_steps(steps as i64))
        },
    )
    .internal();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(x: f64) -> Fixed {
        Fixed::from_f64(x).unwrap()
    }

    #[test]
    fn sin_and_cos_are_the_nearest_fixed_for_every_step() {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for k in 0..STEPS_PER_TURN {
            let a = Angle::from_steps(k);
            let (s, c) = (a.sin().to_bits(), a.cos().to_bits());
            if k <= QUARTER {
                // the f64 value decides the nearest fixed: it is not near a halfway point
                let scaled = libm::sin(k as f64 * STEP_RAD) * 65536.0;
                let frac = scaled - libm::floor(scaled);
                assert!(
                    (frac - 0.5).abs() > 1e-6,
                    "step {k} is too near a halfway point"
                );
            }
            assert_eq!(s, -Angle::from_steps(k + 32768).sin().to_bits());
            assert_eq!(c, Angle::from_steps(k + 16384).sin().to_bits());
            assert_eq!(s, Angle::from_steps(32768 - k).sin().to_bits());
            for b in [s, c] {
                hash = (hash ^ (b as u64)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        // a change of the computation must not change any value
        assert_eq!(hash, 16_324_396_971_966_993_677);
    }

    #[cfg(feature = "angle-table")]
    // @spec: pkg-geom.fixed.angle-table
    #[test]
    fn the_table_matches_libm() {
        for r in 0..=QUARTER {
            assert_eq!(quarter_sin(r), quarter_sin_libm(r), "step {r}");
        }
    }

    // @spec: pkg-geom.fixed.from-deg
    #[test]
    fn degrees_are_exact() {
        assert_eq!(Angle::from_deg(f(90.0)).steps(), 16384);
        assert_eq!(Angle::from_deg(f(-90.0)).steps(), 49152);
        assert_eq!(Angle::from_deg(f(450.0)).steps(), 16384);
        assert_eq!(Angle::from_steps(1).to_deg(), Fixed::from_bits(360));
        assert_eq!(Angle::from_steps(-1).steps(), 65535);
        assert_eq!(
            Angle::from_deg(f(30.0)).diff(Angle::from_deg(f(300.0))),
            f(-90.0)
        );
        assert_eq!(
            Angle::from_deg(f(0.0)).diff(Angle::from_deg(f(180.0))),
            f(180.0)
        );
        assert_eq!(Angle::from_deg(f(90.0)).sin(), Fixed::ONE);
        assert_eq!(Angle::from_deg(f(180.0)).cos(), f(-1.0));
        assert_eq!(fv(f(0.0), f(2.0)).angle().steps(), 16384);
        assert_eq!(fv(f(-1.0), f(0.0)).angle().steps(), 32768);
    }

    #[test]
    fn lengths_and_quotients_are_exact_up_to_the_largest_operands() {
        const MAX: i128 = u64::MAX as i128;
        // The length of (n, n) is the root of 2n²: 1.4142…·n
        assert_eq!(exact_len(3, -4), 5);
        assert_eq!(exact_len(MAX, 0), MAX);
        assert_eq!(exact_len(0, -MAX), MAX);
        assert_eq!(exact_len(MAX, MAX), 26_087_635_650_665_564_423);
        // 3-4-5 scaled up, and one less on a side, where the sum of the squares is out of the range of `u128`
        let k = MAX / 4;
        assert_eq!(exact_len(3 * k, 4 * k), 5 * k);
        assert_eq!(exact_len(3 * k, 4 * k - 1), 5 * k - 1);
        let q = |x, k, d| shl_div(x, k, d).ok().map(Fixed::to_bits);
        assert_eq!(q(7, 1, 4), Some(3));
        assert_eq!(q(-7, 1, 4), Some(-3));
        assert_eq!(q(7, 1, -4), Some(-3));
        assert_eq!(q(i128::MAX, 16, i128::MAX), Some(1 << 16));
        assert_eq!(q(i128::MAX - 1, 16, i128::MAX), Some((1 << 16) - 1));
        assert_eq!(q(i128::MAX, 16, 3), None);
        assert_eq!(q(1, 64, -1), None);
    }

    #[test]
    fn angle_division_rounds_toward_zero_and_wraps() {
        let a = Angle::from_steps(49152); // 270 degrees
        assert_eq!(a.divided(2).unwrap().steps, 24576);
        assert_eq!(a.divided(-2).unwrap().steps, 65536 - 24576);
        assert_eq!(Angle::from_steps(7).divided(2).unwrap().steps, 3);
        assert_eq!(
            a.divided_fixed(Fixed::from_bits(2 << 16)).unwrap().steps,
            24576
        );
        assert_eq!(
            a.divided_fixed(Fixed::from_bits(1 << 15)).unwrap().steps,
            (49152 * 2) % 65536
        );
        assert!(a.divided(0).is_err());
        assert!(a.divided_fixed(Fixed::ZERO).is_err());
    }
}
