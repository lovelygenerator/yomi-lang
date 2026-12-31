//! The `color` package: RGBA colors, 4×5 color matrices, palettes and gradients (query commands only;
//! `spec/packages/color.md`).
//!
//! Colors are sRGB with straight (not premultiplied) alpha, each component `0.0..=1.0`. Powers and cube roots use `libm`,
//! like `math`, so results are the same on every platform. The types are plain Rust values that hosts can use without a
//! VM and save with `serde`.

use crate::prelude::*;

use alloc::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use yomi_core::{
    BinaryOp, CommandError, Ctx, DiagArg, IntoValue, Package, PackageReg, Value, YomiType,
};

/// The most colors `color::ramp`, `color::tints` and `color::shades` make.
const MAX_COLORS: i64 = 1 << 20;

/// The size of a color in a script (`Value::approx_bytes`).
const COLOR_BYTES: usize = 56;

/// `n` colors, or just enough of them for the VM to refuse the result for its size.
fn needed(ctx: &Ctx<ColorPkg>, n: i64) -> usize {
    (n as usize).min(ctx.max_value_bytes() / COLOR_BYTES + 1)
}

/// A color (`color::Color`): sRGB components and opacity, each `0.0..=1.0` when made by the commands.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "color")]
pub struct Color {
    /// Red.
    pub r: f64,
    /// Green.
    pub g: f64,
    /// Blue.
    pub b: f64,
    /// Opacity (1.0 is opaque; not premultiplied).
    pub a: f64,
}

/// One row of a [`Matrix`] (`color::Row`): the output component is `r·R + g·G + b·B + a·A + k`.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "color")]
pub struct Row {
    /// The weight of red.
    pub r: f64,
    /// The weight of green.
    pub g: f64,
    /// The weight of blue.
    pub b: f64,
    /// The weight of opacity.
    pub a: f64,
    /// The offset.
    pub k: f64,
}

/// A 4×5 color matrix (`color::Matrix`): one [`Row`] per output component. `m1 * m2` applies `m2` first.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "color")]
pub struct Matrix {
    /// The row for red.
    pub r: Row,
    /// The row for green.
    pub g: Row,
    /// The row for blue.
    pub b: Row,
    /// The row for opacity.
    pub a: Row,
}

/// The space in which colors are interpolated (`color::Space`). Opacity is always interpolated linearly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "color")]
#[non_exhaustive]
pub enum Space {
    /// The stored sRGB components.
    #[default]
    Srgb,
    /// Linear-light sRGB (the transfer function removed).
    LinearSrgb,
    /// OKLab (Björn Ottosson), where equal distances look about equally different.
    Oklab,
}

/// Named colors in order (`color::Palette`). The names are unique ([`Palette::new`] checks it).
#[derive(Debug, Clone, PartialEq, Default, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "color")]
#[serde(try_from = "Vec<(String, Color)>", into = "Vec<(String, Color)>")]
#[non_exhaustive]
pub struct Palette {
    #[yomi(private)]
    entries: Vec<(String, Color)>,
}

/// Colors at positions (`color::Gradient`). There is at least one stop and the positions are in ascending order
/// ([`Gradient::new`] checks it).
#[derive(Debug, Clone, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "color")]
#[serde(try_from = "GradientParts", into = "GradientParts")]
#[non_exhaustive]
pub struct Gradient {
    #[yomi(private)]
    stops: Vec<(f64, Color)>,
    #[yomi(private)]
    space: Space,
}

#[derive(Serialize, Deserialize)]
struct GradientParts {
    stops: Vec<(f64, Color)>,
    space: Space,
}

/// Why a [`Palette`] or [`Gradient`] could not be made. The error code of the command is [`SetError::code`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum SetError {
    /// Two colors of a palette have the same name.
    DuplicateName(String),
    /// A gradient has no stops.
    EmptyGradient,
    /// The stop at this index is before the one in front of it.
    UnorderedStops(usize),
}

impl SetError {
    /// The error code (`color.duplicate_name` and so on).
    pub fn code(&self) -> &'static str {
        match self {
            SetError::DuplicateName(_) => "color.duplicate_name",
            SetError::EmptyGradient => "color.empty_gradient",
            SetError::UnorderedStops(_) => "color.unordered_stops",
        }
    }
}

impl core::fmt::Display for SetError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SetError::DuplicateName(n) => write!(f, "duplicate color name `{n}`"),
            SetError::EmptyGradient => f.write_str("a gradient needs at least one stop"),
            SetError::UnorderedStops(i) => write!(f, "gradient stop {i} is out of order"),
        }
    }
}

impl core::error::Error for SetError {}

impl Color {
    /// Opaque white.
    pub const WHITE: Color = Color::rgb(1.0, 1.0, 1.0);
    /// Opaque black.
    pub const BLACK: Color = Color::rgb(0.0, 0.0, 0.0);
    /// Transparent black.
    pub const TRANSPARENT: Color = Color {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    /// An opaque color.
    pub const fn rgb(r: f64, g: f64, b: f64) -> Color {
        Color { r, g, b, a: 1.0 }
    }

    /// Interpolates to `other` in `space` (`x` = 0 is `self`, 1 is `other`; other values extrapolate). The result is
    /// clamped to `0.0..=1.0`.
    pub fn mix(self, other: Color, x: f64, space: Space) -> Color {
        let lerp = |a: f64, b: f64| a + (b - a) * x;
        let [p, q] = [self, other].map(|c| to_space([c.r, c.g, c.b], space));
        let m = from_space(
            [lerp(p[0], q[0]), lerp(p[1], q[1]), lerp(p[2], q[2])],
            space,
        );
        Color {
            r: m[0],
            g: m[1],
            b: m[2],
            a: lerp(self.a, other.a),
        }
        .clamped()
    }

    /// The relative luminance (`0.2126·R + 0.7152·G + 0.0722·B` of linear-light sRGB).
    pub fn luminance(self) -> f64 {
        0.2126 * to_linear(self.r) + 0.7152 * to_linear(self.g) + 0.0722 * to_linear(self.b)
    }

    /// Hue (radians, `0 ≤ h < 2π`; 0 for grays), saturation and value.
    pub fn to_hsv(self) -> (f64, f64, f64) {
        let max = self.r.max(self.g).max(self.b);
        let min = self.r.min(self.g).min(self.b);
        let d = max - min;
        let s = if max > 0.0 { d / max } else { 0.0 };
        if d == 0.0 {
            return (0.0, s, max);
        }
        let sector = if max == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if max == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        let h = sector * core::f64::consts::FRAC_PI_3;
        (if h >= TAU { 0.0 } else { h }, s, max)
    }

    /// The components as integers `0..=255` (red, green, blue, opacity): each is clamped, multiplied by 255 and rounded half
    /// away from zero.
    pub fn to_rgba255(self) -> [i64; 4] {
        [self.r, self.g, self.b, self.a].map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as i64)
    }

    /// `#rrggbbaa` (lowercase), rounded like [`Color::to_rgba255`].
    pub fn to_hex(self) -> String {
        let [r, g, b, a] = self.to_rgba255();
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA` (hexadecimal, either case).
    pub fn from_hex(code: &str) -> Option<Color> {
        let digits = code.strip_prefix('#')?;
        if !(digits.len() == 6 || digits.len() == 8)
            || !digits.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return None;
        }
        let part = |i: usize| {
            f64::from(u8::from_str_radix(&digits[i..i + 2], 16).expect("hex digits")) / 255.0
        };
        Some(Color {
            r: part(0),
            g: part(2),
            b: part(4),
            a: if digits.len() == 8 { part(6) } else { 1.0 },
        })
    }

    /// An opaque color from hue (radians, taken modulo 2π), saturation and value (`0.0..=1.0`).
    pub fn from_hsv(h: f64, s: f64, v: f64) -> Color {
        let h = h.rem_euclid(TAU) / core::f64::consts::FRAC_PI_3;
        let sector = h.floor();
        let f = h - sector;
        let p = v * (1.0 - s);
        let q = v * (1.0 - s * f);
        let t = v * (1.0 - s * (1.0 - f));
        let (r, g, b) = match sector as i64 {
            0 => (v, t, p),
            1 => (q, v, p),
            2 => (p, v, t),
            3 => (p, q, v),
            4 => (t, p, v),
            _ => (v, p, q),
        };
        Color::rgb(r, g, b)
    }

    /// The color with its HSV hue turned by `angle` radians (saturation, value and opacity kept).
    pub fn rotate_hue(self, angle: f64) -> Color {
        let (h, s, v) = self.to_hsv();
        Color {
            a: self.a,
            ..Color::from_hsv(h + angle, s, v)
        }
    }

    /// The color and the colors with its hue turned by each of `angles` (a color scheme).
    pub fn scheme(self, angles: &[f64]) -> Vec<Color> {
        core::iter::once(self)
            .chain(angles.iter().map(|&a| self.rotate_hue(a)))
            .collect()
    }

    /// `n` colors from `self` toward `to`, mixed in OKLab (`self` first, `to` not included).
    pub fn steps_toward(self, to: Color, n: usize) -> Vec<Color> {
        (0..n)
            .map(|i| self.mix(to, i as f64 / n as f64, Space::Oklab))
            .collect()
    }

    fn clamped(self) -> Color {
        Color {
            r: self.r.clamp(0.0, 1.0),
            g: self.g.clamp(0.0, 1.0),
            b: self.b.clamp(0.0, 1.0),
            a: self.a.clamp(0.0, 1.0),
        }
    }
}

const TAU: f64 = core::f64::consts::TAU;

fn to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        libm::pow((c + 0.055) / 1.055, 2.4)
    }
}

fn from_linear(l: f64) -> f64 {
    if l <= 0.003_130_8 {
        12.92 * l
    } else {
        1.055 * libm::pow(l, 1.0 / 2.4) - 0.055
    }
}

fn to_space(c: [f64; 3], space: Space) -> [f64; 3] {
    match space {
        Space::Srgb => c,
        Space::LinearSrgb => c.map(to_linear),
        Space::Oklab => oklab(c.map(to_linear)),
    }
}

fn from_space(c: [f64; 3], space: Space) -> [f64; 3] {
    match space {
        Space::Srgb => c,
        Space::LinearSrgb => c.map(from_linear),
        Space::Oklab => linear_from_oklab(c).map(from_linear),
    }
}

fn oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = libm::cbrt(0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b);
    let m = libm::cbrt(0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b);
    let s = libm::cbrt(0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b);
    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn linear_from_oklab([l, a, b]: [f64; 3]) -> [f64; 3] {
    let cube = |x: f64| x * x * x;
    let l_ = cube(l + 0.396_337_777_4 * a + 0.215_803_757_3 * b);
    let m_ = cube(l - 0.105_561_345_8 * a - 0.063_854_172_8 * b);
    let s_ = cube(l - 0.089_484_177_5 * a - 1.291_485_548_0 * b);
    [
        4.076_741_662_1 * l_ - 3.307_711_591_3 * m_ + 0.230_969_929_2 * s_,
        -1.268_438_004_6 * l_ + 2.609_757_401_1 * m_ - 0.341_319_396_5 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_614_7 * m_ + 1.707_614_701_0 * s_,
    ]
}

impl Row {
    const fn new(r: f64, g: f64, b: f64, a: f64, k: f64) -> Row {
        Row { r, g, b, a, k }
    }

    fn dot(self, c: Color) -> f64 {
        self.r * c.r + self.g * c.g + self.b * c.b + self.a * c.a + self.k
    }

    fn to_array(self) -> [f64; 5] {
        [self.r, self.g, self.b, self.a, self.k]
    }

    fn from_array([r, g, b, a, k]: [f64; 5]) -> Row {
        Row { r, g, b, a, k }
    }
}

impl Matrix {
    /// The matrix that changes nothing.
    pub const IDENTITY: Matrix = Matrix {
        r: Row::new(1.0, 0.0, 0.0, 0.0, 0.0),
        g: Row::new(0.0, 1.0, 0.0, 0.0, 0.0),
        b: Row::new(0.0, 0.0, 1.0, 0.0, 0.0),
        a: Row::new(0.0, 0.0, 0.0, 1.0, 0.0),
    };

    /// Applies the matrix to a color (the result is clamped to `0.0..=1.0`).
    pub fn apply(&self, c: Color) -> Color {
        Color {
            r: self.r.dot(c),
            g: self.g.dot(c),
            b: self.b.dot(c),
            a: self.a.dot(c),
        }
        .clamped()
    }

    /// The matrix that applies `inner` first and then `self` (`self * inner`).
    pub fn then_after(&self, inner: &Matrix) -> Matrix {
        let rows = |m: &Matrix| [m.r, m.g, m.b, m.a].map(Row::to_array);
        let (p, q) = (rows(self), rows(inner));
        let out = p.map(|row| {
            let mut o = [0.0; 5];
            for (j, slot) in o.iter_mut().enumerate() {
                *slot = (0..4).map(|k| row[k] * q[k][j]).sum::<f64>();
            }
            o[4] += row[4];
            Row::from_array(o)
        });
        Matrix {
            r: out[0],
            g: out[1],
            b: out[2],
            a: out[3],
        }
    }

    /// Interpolates each of the 20 values (not clamped).
    pub fn lerp(&self, other: &Matrix, x: f64) -> Matrix {
        let row = |p: Row, q: Row| {
            let (p, q) = (p.to_array(), q.to_array());
            Row::from_array(core::array::from_fn(|i| p[i] + (q[i] - p[i]) * x))
        };
        Matrix {
            r: row(self.r, other.r),
            g: row(self.g, other.g),
            b: row(self.b, other.b),
            a: row(self.a, other.a),
        }
    }

    fn rgb(m: [[f64; 3]; 3]) -> Matrix {
        let row = |[r, g, b]: [f64; 3]| Row::new(r, g, b, 0.0, 0.0);
        Matrix {
            r: row(m[0]),
            g: row(m[1]),
            b: row(m[2]),
            a: Matrix::IDENTITY.a,
        }
    }

    fn per_channel(slope: f64, offset: f64) -> Matrix {
        Matrix {
            r: Row::new(slope, 0.0, 0.0, 0.0, offset),
            g: Row::new(0.0, slope, 0.0, 0.0, offset),
            b: Row::new(0.0, 0.0, slope, 0.0, offset),
            a: Matrix::IDENTITY.a,
        }
    }

    /// Grayscale by luminance (`amount` 0 changes nothing, 1 is fully gray), as the `grayscale()` filter.
    pub fn grayscale(amount: f64) -> Matrix {
        let s = 1.0 - amount;
        Matrix::rgb([
            [
                0.2126 + 0.7874 * s,
                0.7152 - 0.7152 * s,
                0.0722 - 0.0722 * s,
            ],
            [
                0.2126 - 0.2126 * s,
                0.7152 + 0.2848 * s,
                0.0722 - 0.0722 * s,
            ],
            [
                0.2126 - 0.2126 * s,
                0.7152 - 0.7152 * s,
                0.0722 + 0.9278 * s,
            ],
        ])
    }

    /// Sepia, as the `sepia()` filter.
    pub fn sepia(amount: f64) -> Matrix {
        let s = 1.0 - amount;
        Matrix::rgb([
            [0.393 + 0.607 * s, 0.769 - 0.769 * s, 0.189 - 0.189 * s],
            [0.349 - 0.349 * s, 0.686 + 0.314 * s, 0.168 - 0.168 * s],
            [0.272 - 0.272 * s, 0.534 - 0.534 * s, 0.131 + 0.869 * s],
        ])
    }

    /// Saturation times `k`, as the `saturate()` filter.
    pub fn saturate(k: f64) -> Matrix {
        Matrix::rgb([
            [0.213 + 0.787 * k, 0.715 - 0.715 * k, 0.072 - 0.072 * k],
            [0.213 - 0.213 * k, 0.715 + 0.285 * k, 0.072 - 0.072 * k],
            [0.213 - 0.213 * k, 0.715 - 0.715 * k, 0.072 + 0.928 * k],
        ])
    }

    /// Rotates hue by `angle` radians, as the `hue-rotate()` filter.
    pub fn hue_rotate(angle: f64) -> Matrix {
        let (s, c) = (libm::sin(angle), libm::cos(angle));
        Matrix::rgb([
            [
                0.213 + c * 0.787 - s * 0.213,
                0.715 - c * 0.715 - s * 0.715,
                0.072 - c * 0.072 + s * 0.928,
            ],
            [
                0.213 - c * 0.213 + s * 0.143,
                0.715 + c * 0.285 + s * 0.140,
                0.072 - c * 0.072 - s * 0.283,
            ],
            [
                0.213 - c * 0.213 - s * 0.787,
                0.715 - c * 0.715 + s * 0.715,
                0.072 + c * 0.928 + s * 0.072,
            ],
        ])
    }

    /// Inverts (`amount` 0 changes nothing, 1 fully inverts), as the `invert()` filter.
    pub fn invert(amount: f64) -> Matrix {
        Matrix::per_channel(1.0 - 2.0 * amount, amount)
    }

    /// Brightness times `k`, as the `brightness()` filter.
    pub fn brightness(k: f64) -> Matrix {
        Matrix::per_channel(k, 0.0)
    }

    /// Contrast times `k` around 0.5, as the `contrast()` filter.
    pub fn contrast(k: f64) -> Matrix {
        Matrix::per_channel(k, 0.5 - 0.5 * k)
    }

    /// Opacity times `k`, as the `opacity()` filter.
    pub fn opacity(k: f64) -> Matrix {
        Matrix {
            a: Row::new(0.0, 0.0, 0.0, k, 0.0),
            ..Matrix::IDENTITY
        }
    }
}

impl core::ops::Mul for Matrix {
    type Output = Matrix;

    fn mul(self, inner: Matrix) -> Matrix {
        self.then_after(&inner)
    }
}

impl Palette {
    /// A palette of named colors in order. Two colors with the same name are [`SetError::DuplicateName`].
    pub fn new(entries: Vec<(String, Color)>) -> Result<Palette, SetError> {
        let mut seen = BTreeSet::new();
        if let Some((name, _)) = entries.iter().find(|(name, _)| !seen.insert(name)) {
            return Err(SetError::DuplicateName(name.clone()));
        }
        Ok(Palette { entries })
    }

    /// The number of colors.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no colors.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The `i`-th color (from 0).
    pub fn at(&self, i: usize) -> Option<Color> {
        self.entries.get(i).map(|e| e.1)
    }

    /// The names and colors in order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, Color)> + '_ {
        self.entries.iter().map(|(n, c)| (n.as_str(), *c))
    }

    /// The color named `name`.
    pub fn get(&self, name: &str) -> Option<Color> {
        self.entries
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| *c)
    }

    /// The index of the color nearest to `c` (distance in OKLab, opacity ignored; the smaller index on ties).
    pub fn nearest(&self, c: Color) -> Option<usize> {
        let lab = |c: Color| to_space([c.r, c.g, c.b], Space::Oklab);
        let target = lab(c);
        let dist = |e: &(String, Color)| {
            let p = lab(e.1);
            (0..3)
                .map(|i| (p[i] - target[i]) * (p[i] - target[i]))
                .sum::<f64>()
        };
        let mut best: Option<(usize, f64)> = None;
        for (i, e) in self.entries.iter().enumerate() {
            let d = dist(e);
            if best.is_none_or(|(_, b)| d < b) {
                best = Some((i, d));
            }
        }
        best.map(|(i, _)| i)
    }
}

impl Gradient {
    /// A gradient. No stops is [`SetError::EmptyGradient`] and positions out of ascending order are
    /// [`SetError::UnorderedStops`] (equal positions switch colors there).
    pub fn new(stops: Vec<(f64, Color)>, space: Space) -> Result<Gradient, SetError> {
        if stops.is_empty() {
            return Err(SetError::EmptyGradient);
        }
        if let Some(i) = (1..stops.len()).find(|&i| stops[i].0 < stops[i - 1].0) {
            return Err(SetError::UnorderedStops(i));
        }
        Ok(Gradient { stops, space })
    }

    /// The positions and colors in order.
    pub fn stops(&self) -> &[(f64, Color)] {
        &self.stops
    }

    /// The space colors between stops are interpolated in.
    pub fn space(&self) -> Space {
        self.space
    }

    /// The color at position `x`: the first color before the first stop, the last after the last, otherwise interpolated
    /// in the gradient's space between the two stops around `x` (the later of equal positions).
    pub fn sample(&self, x: f64) -> Color {
        let Some(&(first_at, first)) = self.stops.first() else {
            return Color::TRANSPARENT;
        };
        if x < first_at {
            return first;
        }
        let next = self.stops.partition_point(|(at, _)| *at <= x);
        if next == self.stops.len() {
            return self.stops[next - 1].1;
        }
        let (a_at, a) = self.stops[next - 1];
        let (b_at, b) = self.stops[next];
        a.mix(b, (x - a_at) / (b_at - a_at), self.space)
    }

    /// `n` colors at equal steps from the first stop to the last (both included; `n` ≥ 2).
    pub fn ramp(&self, n: usize) -> Vec<Color> {
        let (lo, hi) = match (self.stops.first(), self.stops.last()) {
            (Some(a), Some(b)) => (a.0, b.0),
            _ => return Vec::new(),
        };
        (0..n)
            .map(|i| {
                let x = if i + 1 == n {
                    hi
                } else {
                    lo + (hi - lo) * i as f64 / (n - 1) as f64
                };
                self.sample(x)
            })
            .collect()
    }
}

impl TryFrom<Vec<(String, Color)>> for Palette {
    type Error = SetError;

    fn try_from(entries: Vec<(String, Color)>) -> Result<Palette, SetError> {
        Palette::new(entries)
    }
}

impl From<Palette> for Vec<(String, Color)> {
    fn from(p: Palette) -> Self {
        p.entries
    }
}

impl IntoIterator for Palette {
    type Item = (String, Color);
    type IntoIter = alloc::vec::IntoIter<(String, Color)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}

impl core::ops::Index<usize> for Palette {
    type Output = Color;

    fn index(&self, i: usize) -> &Color {
        &self.entries[i].1
    }
}

impl core::ops::Index<&str> for Palette {
    type Output = Color;

    /// Panics when no color has the name (use [`Palette::get`] otherwise).
    fn index(&self, name: &str) -> &Color {
        let e = self.entries.iter().find(|(n, _)| n == name);
        &e.unwrap_or_else(|| panic!("no color named `{name}`")).1
    }
}

impl TryFrom<GradientParts> for Gradient {
    type Error = SetError;

    fn try_from(p: GradientParts) -> Result<Gradient, SetError> {
        Gradient::new(p.stops, p.space)
    }
}

impl From<Gradient> for GradientParts {
    fn from(g: Gradient) -> Self {
        GradientParts {
            stops: g.stops,
            space: g.space,
        }
    }
}

fn set_error(command: &str, e: SetError) -> CommandError {
    let code = e.code();
    match e {
        SetError::DuplicateName(name) => {
            CommandError::with_code(code, [("name", name.as_str().into())])
        }
        SetError::EmptyGradient => CommandError::with_code(code, [("command", command.into())]),
        SetError::UnorderedStops(i) => CommandError::with_code(
            code,
            [("command", command.into()), ("index", (i as i64).into())],
        ),
    }
}

/// The `color` package (`use std::color`).
pub struct ColorPkg;

fn float_text(v: f64) -> DiagArg {
    Value::Float(v).to_text().into()
}

fn out_of_range(command: &str, arg: &str, value: f64) -> CommandError {
    CommandError::with_code(
        "color.out_of_range",
        [
            ("command", command.into()),
            ("arg", arg.into()),
            ("value", float_text(value)),
        ],
    )
}

fn unit(command: &str, arg: &str, value: f64) -> Result<f64, CommandError> {
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(out_of_range(command, arg, value))
    }
}

fn non_negative(command: &str, arg: &str, value: f64) -> Result<f64, CommandError> {
    if value >= 0.0 {
        Ok(value)
    } else {
        Err(out_of_range(command, arg, value))
    }
}

fn byte(command: &str, arg: &str, value: i64) -> Result<f64, CommandError> {
    if (0..=255).contains(&value) {
        Ok(value as f64 / 255.0)
    } else {
        Err(out_of_range(command, arg, value as f64))
    }
}

fn rgba(command: &str, r: f64, g: f64, b: f64, a: f64) -> Result<Color, CommandError> {
    Ok(Color {
        r: unit(command, "r", r)?,
        g: unit(command, "g", g)?,
        b: unit(command, "b", b)?,
        a: unit(command, "a", a)?,
    })
}

/// Parses `#RRGGBB` or `#RRGGBBAA`; a malformed code is the error `color.invalid_hex`.
pub fn parse_hex(code: &str) -> Result<Color, CommandError> {
    Color::from_hex(code)
        .ok_or_else(|| CommandError::with_code("color.invalid_hex", [("code", code.into())]))
}

/// `color::hsv`: `s` and `v` outside `0.0..=1.0` are the error `color.out_of_range`.
pub fn hsv(h: f64, s: f64, v: f64) -> Result<Color, CommandError> {
    let s = unit("color::hsv", "s", s)?;
    let v = unit("color::hsv", "v", v)?;
    Ok(Color::from_hsv(h, s, v))
}

fn register_colors(reg: &mut PackageReg<'_, ColorPkg>) {
    reg.query_const("color::rgb", |r: f64, g: f64, b: f64| {
        rgba("color::rgb", r, g, b, 1.0)
    })
    .param_names(&["r", "g", "b"]);
    reg.query_const("color::rgba", |r: f64, g: f64, b: f64, a: f64| {
        rgba("color::rgba", r, g, b, a)
    })
    .param_names(&["r", "g", "b", "a"]);
    reg.query_const("color::rgb255", |r: i64, g: i64, b: i64| {
        Ok::<_, CommandError>(Color::rgb(
            byte("color::rgb255", "r", r)?,
            byte("color::rgb255", "g", g)?,
            byte("color::rgb255", "b", b)?,
        ))
    })
    .param_names(&["r", "g", "b"]);
    reg.query_const("color::rgba255", |r: i64, g: i64, b: i64, a: i64| {
        Ok::<_, CommandError>(Color {
            r: byte("color::rgba255", "r", r)?,
            g: byte("color::rgba255", "g", g)?,
            b: byte("color::rgba255", "b", b)?,
            a: byte("color::rgba255", "a", a)?,
        })
    })
    .param_names(&["r", "g", "b", "a"]);
    reg.query_const("color::gray", |v: f64| rgba("color::gray", v, v, v, 1.0))
        .param_names(&["v"]);
    reg.query_const("color::hex", |code: String| parse_hex(&code))
        .param_names(&["code"]);
    reg.query_const("color::hsv", |h: f64, s: f64, v: f64| hsv(h, s, v))
        .param_names(&["h", "s", "v"]);
    reg.query_const("color::with_alpha", |c: Color, a: f64| {
        Ok::<_, CommandError>(Color {
            a: unit("color::with_alpha", "a", a)?,
            ..c
        })
    })
    .param_names(&["c", "a"]);
    reg.query_const("color::mix", |a: Color, b: Color, x: f64, space: Space| {
        a.mix(b, x, space)
    })
    .param_names(&["a", "b", "x", "space"])
    .defaults(&[("space", Space::Srgb.into_value())]);
    reg.query_const("color::luminance", |c: Color| c.luminance())
        .param_names(&["c"]);
    reg.query_const("color::to_rgba255", |c: Color| c.to_rgba255().to_vec())
        .param_names(&["c"]);
    reg.query_const("color::to_hex", |c: Color| c.to_hex())
        .param_names(&["c"]);
    reg.query_const("color::to_hsv", |c: Color| c.to_hsv())
        .param_names(&["c"]);
}

fn register_matrices(reg: &mut PackageReg<'_, ColorPkg>) {
    reg.binary_op(
        BinaryOp::Mul,
        |_: &Ctx<ColorPkg>, m1: Matrix, m2: Matrix| m1 * m2,
    );
    reg.query_const("color::identity", || Matrix::IDENTITY);
    reg.query(
        "color::lerp_matrix",
        |_: &Ctx<ColorPkg>, a: Matrix, b: Matrix, x: f64| a.lerp(&b, x),
    )
    .internal();
    reg.query_const("color::apply", |m: Matrix, c: Color| m.apply(c))
        .param_names(&["m", "c"]);
    reg.query_const("color::grayscale", |amount: f64| {
        Ok::<_, CommandError>(Matrix::grayscale(unit(
            "color::grayscale",
            "amount",
            amount,
        )?))
    })
    .param_names(&["amount"])
    .defaults(&[("amount", 1.0f64.into_value())]);
    reg.query_const("color::sepia", |amount: f64| {
        Ok::<_, CommandError>(Matrix::sepia(unit("color::sepia", "amount", amount)?))
    })
    .param_names(&["amount"])
    .defaults(&[("amount", 1.0f64.into_value())]);
    reg.query_const("color::saturate", |k: f64| {
        Ok::<_, CommandError>(Matrix::saturate(non_negative("color::saturate", "k", k)?))
    })
    .param_names(&["k"]);
    reg.query_const("color::hue_rotate", |angle: f64| Matrix::hue_rotate(angle))
        .param_names(&["angle"]);
    reg.query_const("color::invert", |amount: f64| {
        Ok::<_, CommandError>(Matrix::invert(unit("color::invert", "amount", amount)?))
    })
    .param_names(&["amount"])
    .defaults(&[("amount", 1.0f64.into_value())]);
    reg.query_const("color::brightness", |k: f64| {
        Ok::<_, CommandError>(Matrix::brightness(non_negative(
            "color::brightness",
            "k",
            k,
        )?))
    })
    .param_names(&["k"]);
    reg.query_const("color::contrast", |k: f64| {
        Ok::<_, CommandError>(Matrix::contrast(non_negative("color::contrast", "k", k)?))
    })
    .param_names(&["k"]);
    reg.query_const("color::opacity", |k: f64| {
        Ok::<_, CommandError>(Matrix::opacity(unit("color::opacity", "k", k)?))
    })
    .param_names(&["k"]);
}

fn register_schemes(reg: &mut PackageReg<'_, ColorPkg>) {
    use core::f64::consts::{FRAC_PI_2, FRAC_PI_6, PI};
    reg.query_const("color::rotate_hue", |c: Color, angle: f64| {
        c.rotate_hue(angle)
    })
    .param_names(&["c", "angle"]);
    reg.query_const("color::complementary", |c: Color| c.scheme(&[PI]))
        .param_names(&["c"]);
    reg.query_const("color::analogous", |c: Color, angle: f64| {
        let mut xs = c.scheme(&[-angle, angle]);
        xs.swap(0, 1);
        xs
    })
    .param_names(&["c", "angle"])
    .defaults(&[("angle", FRAC_PI_6.into_value())]);
    reg.query_const("color::triadic", |c: Color| {
        c.scheme(&[2.0 * PI / 3.0, 4.0 * PI / 3.0])
    })
    .param_names(&["c"]);
    reg.query_const("color::split_complementary", |c: Color, angle: f64| {
        c.scheme(&[PI - angle, PI + angle])
    })
    .param_names(&["c", "angle"])
    .defaults(&[("angle", FRAC_PI_6.into_value())]);
    reg.query_const("color::tetradic", |c: Color| {
        c.scheme(&[FRAC_PI_2, PI, 3.0 * FRAC_PI_2])
    })
    .param_names(&["c"]);
    for (name, to) in [
        ("color::tints", Color::WHITE),
        ("color::shades", Color::BLACK),
    ] {
        reg.query(name, move |ctx: &Ctx<ColorPkg>, c: Color, n: i64| {
            if !(1..=MAX_COLORS).contains(&n) {
                return Err(CommandError::with_code(
                    "color.bad_count",
                    [("command", name.into()), ("n", n.into())],
                ));
            }
            Ok(c.steps_toward(Color { a: c.a, ..to }, needed(ctx, n)))
        })
        .param_names(&["c", "n"]);
    }
}

fn register_sets(reg: &mut PackageReg<'_, ColorPkg>) {
    reg.query_const("color::palette", |entries: Vec<(String, Color)>| {
        Palette::new(entries).map_err(|e| set_error("color::palette", e))
    })
    .param_names(&["entries"])
    .defaults(&[("entries", Vec::<(String, Color)>::new().into_value())]);
    reg.query_const("color::get", |p: Palette, name: String| p.get(&name))
        .param_names(&["p", "name"]);
    reg.query_const("color::at", |p: Palette, i: i64| {
        usize::try_from(i).ok().and_then(|i| p.at(i))
    })
    .param_names(&["p", "i"]);
    reg.query_const("color::len", |p: Palette| p.len() as i64)
        .param_names(&["p"]);
    reg.query_const("color::nearest", |p: Palette, c: Color| {
        p.nearest(c).map(|i| i as i64)
    })
    .param_names(&["p", "c"]);
    reg.query_const(
        "color::gradient",
        |stops: Vec<(f64, Color)>, space: Space| {
            Gradient::new(stops, space).map_err(|e| set_error("color::gradient", e))
        },
    )
    .param_names(&["stops", "space"])
    .defaults(&[("space", Space::Srgb.into_value())]);
    reg.query_const("color::sample", |g: Gradient, x: f64| g.sample(x))
        .param_names(&["g", "x"]);
    reg.query("color::ramp", |ctx: &Ctx<ColorPkg>, g: Gradient, n: i64| {
        if !(2..=MAX_COLORS).contains(&n) {
            return Err(CommandError::with_code(
                "color.bad_count",
                [("command", "color::ramp".into()), ("n", n.into())],
            ));
        }
        Ok(g.ramp(needed(ctx, n)))
    })
    .param_names(&["g", "n"]);
}

impl Package for ColorPkg {
    const NAME: &'static str = "color";
    const STD: bool = true;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Color>();
        reg.ty::<Row>();
        reg.ty::<Matrix>();
        reg.ty::<Space>();
        reg.ty::<Palette>();
        reg.ty::<Gradient>();
        register_colors(reg);
        register_matrices(reg);
        register_schemes(reg);
        register_sets(reg);
        reg.source(include_str!("color.yomi"));
    }
}
