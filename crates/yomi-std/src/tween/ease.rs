//! Easing functions and their names.

use crate::prelude::*;

use core::f64::consts::PI;
use core::fmt;
use core::str::FromStr;

use serde::{Deserialize, Serialize};
use yomi_core::YomiType;

macro_rules! eases {
    ($($family:ident: $in_:ident, $out:ident, $in_out:ident;)*) => {
        /// An easing function (`tween::Ease`). The formulas are those of the same names on easings.net, `CubicBezier` is
        /// CSS's `cubic-bezier()` and `Steps` is CSS's `steps(n, jump-end)`.
        #[derive(Debug, Clone, Copy, PartialEq, YomiType, Serialize, Deserialize)]
        #[yomi(namespace = "tween")]
        #[serde(into = "String", try_from = "String")]
        #[non_exhaustive]
pub enum Ease {
            /// No easing.
            Linear,
            $(
                #[doc = concat!("`", stringify!($family), "`, accelerating.")]
                $in_,
                #[doc = concat!("`", stringify!($family), "`, decelerating.")]
                $out,
                #[doc = concat!("`", stringify!($family), "`, accelerating then decelerating.")]
                $in_out,
            )*
            /// CSS's `cubic-bezier(x1, y1, x2, y2)`; `x1` and `x2` are 0 to 1.
            CubicBezier(f64, f64, f64, f64),
            /// CSS's `steps(n, jump-end)`; `n` is 1 or more.
            Steps(i64),
        }

        /// The names of the variants without data, in declaration order.
        const NAMED: &[(&str, Ease)] = &[
            ("linear", Ease::Linear),
            $(
                (concat!("in_", snake!($family)), Ease::$in_),
                (concat!("out_", snake!($family)), Ease::$out),
                (concat!("in_out_", snake!($family)), Ease::$in_out),
            )*
        ];
    };
}

macro_rules! snake {
    (Quad) => {
        "quad"
    };
    (Cubic) => {
        "cubic"
    };
    (Quart) => {
        "quart"
    };
    (Quint) => {
        "quint"
    };
    (Sine) => {
        "sine"
    };
    (Expo) => {
        "expo"
    };
    (Circ) => {
        "circ"
    };
    (Back) => {
        "back"
    };
    (Elastic) => {
        "elastic"
    };
    (Bounce) => {
        "bounce"
    };
}

eases! {
    Quad: InQuad, OutQuad, InOutQuad;
    Cubic: InCubic, OutCubic, InOutCubic;
    Quart: InQuart, OutQuart, InOutQuart;
    Quint: InQuint, OutQuint, InOutQuint;
    Sine: InSine, OutSine, InOutSine;
    Expo: InExpo, OutExpo, InOutExpo;
    Circ: InCirc, OutCirc, InOutCirc;
    Back: InBack, OutBack, InOutBack;
    Elastic: InElastic, OutElastic, InOutElastic;
    Bounce: InBounce, OutBounce, InOutBounce;
}

/// Why an [`Ease`] cannot be used: `x1` or `x2` of `CubicBezier` outside 0 to 1, or `Steps` below 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BadEase(pub Ease);

impl fmt::Display for BadEase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid easing `{}`", self.0)
    }
}

impl core::error::Error for BadEase {}

fn out_bounce(x: f64) -> f64 {
    const N1: f64 = 7.5625;
    const D1: f64 = 2.75;
    if x < 1.0 / D1 {
        N1 * x * x
    } else if x < 2.0 / D1 {
        let x = x - 1.5 / D1;
        N1 * x * x + 0.75
    } else if x < 2.5 / D1 {
        let x = x - 2.25 / D1;
        N1 * x * x + 0.9375
    } else {
        let x = x - 2.625 / D1;
        N1 * x * x + 0.984375
    }
}

fn pow(x: f64, n: f64) -> f64 {
    libm::pow(x, n)
}

/// `in_out` from the `in` curve `f`: `f(2x)/2` for the first half, mirrored for the second.
fn in_out(x: f64, f: fn(f64) -> f64) -> f64 {
    if x < 0.5 {
        f(2.0 * x) / 2.0
    } else {
        1.0 - f(2.0 - 2.0 * x) / 2.0
    }
}

fn bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let curve = |p1: f64, p2: f64, s: f64| {
        let u = 1.0 - s;
        3.0 * u * u * s * p1 + 3.0 * u * s * s * p2 + s * s * s
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..64 {
        let mid = (lo + hi) / 2.0;
        if curve(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve(y1, y2, (lo + hi) / 2.0)
}

impl Ease {
    /// Checks the data of `CubicBezier` and `Steps`.
    pub fn validate(self) -> Result<Ease, BadEase> {
        match self {
            Ease::CubicBezier(x1, _, x2, _)
                if !(0.0..=1.0).contains(&x1) || !(0.0..=1.0).contains(&x2) =>
            {
                Err(BadEase(self))
            }
            Ease::Steps(n) if n < 1 => Err(BadEase(self)),
            _ => Ok(self),
        }
    }

    /// The value of the easing function at `x` (clamped to 0 to 1). Invalid data (see [`Ease::validate`]) is clamped
    /// into range.
    pub fn apply(self, x: f64) -> f64 {
        const C1: f64 = 1.70158;
        const C2: f64 = C1 * 1.525;
        const C3: f64 = C1 + 1.0;
        const C4: f64 = 2.0 * PI / 3.0;
        const C5: f64 = 2.0 * PI / 4.5;
        let x = x.clamp(0.0, 1.0);
        match self {
            Ease::Linear => x,
            Ease::InQuad => x * x,
            Ease::OutQuad => 1.0 - (1.0 - x) * (1.0 - x),
            Ease::InOutQuad => in_out(x, |x| x * x),
            Ease::InCubic => x * x * x,
            Ease::OutCubic => 1.0 - pow(1.0 - x, 3.0),
            Ease::InOutCubic => in_out(x, |x| x * x * x),
            Ease::InQuart => pow(x, 4.0),
            Ease::OutQuart => 1.0 - pow(1.0 - x, 4.0),
            Ease::InOutQuart => in_out(x, |x| pow(x, 4.0)),
            Ease::InQuint => pow(x, 5.0),
            Ease::OutQuint => 1.0 - pow(1.0 - x, 5.0),
            Ease::InOutQuint => in_out(x, |x| pow(x, 5.0)),
            Ease::InSine => 1.0 - libm::cos(x * PI / 2.0),
            Ease::OutSine => libm::sin(x * PI / 2.0),
            Ease::InOutSine => -(libm::cos(PI * x) - 1.0) / 2.0,
            Ease::InExpo => {
                if x == 0.0 {
                    0.0
                } else {
                    pow(2.0, 10.0 * x - 10.0)
                }
            }
            Ease::OutExpo => {
                if x == 1.0 {
                    1.0
                } else {
                    1.0 - pow(2.0, -10.0 * x)
                }
            }
            Ease::InOutExpo => {
                if x == 0.0 || x == 1.0 {
                    x
                } else if x < 0.5 {
                    pow(2.0, 20.0 * x - 10.0) / 2.0
                } else {
                    (2.0 - pow(2.0, -20.0 * x + 10.0)) / 2.0
                }
            }
            Ease::InCirc => 1.0 - libm::sqrt(1.0 - x * x),
            Ease::OutCirc => libm::sqrt(1.0 - (x - 1.0) * (x - 1.0)),
            Ease::InOutCirc => in_out(x, |x| 1.0 - libm::sqrt(1.0 - x * x)),
            Ease::InBack => C3 * x * x * x - C1 * x * x,
            Ease::OutBack => 1.0 + C3 * pow(x - 1.0, 3.0) + C1 * pow(x - 1.0, 2.0),
            Ease::InOutBack => {
                if x < 0.5 {
                    pow(2.0 * x, 2.0) * ((C2 + 1.0) * 2.0 * x - C2) / 2.0
                } else {
                    (pow(2.0 * x - 2.0, 2.0) * ((C2 + 1.0) * (x * 2.0 - 2.0) + C2) + 2.0) / 2.0
                }
            }
            Ease::InElastic => {
                if x == 0.0 || x == 1.0 {
                    x
                } else {
                    -pow(2.0, 10.0 * x - 10.0) * libm::sin((x * 10.0 - 10.75) * C4)
                }
            }
            Ease::OutElastic => {
                if x == 0.0 || x == 1.0 {
                    x
                } else {
                    pow(2.0, -10.0 * x) * libm::sin((x * 10.0 - 0.75) * C4) + 1.0
                }
            }
            Ease::InOutElastic => {
                if x == 0.0 || x == 1.0 {
                    x
                } else if x < 0.5 {
                    -(pow(2.0, 20.0 * x - 10.0) * libm::sin((20.0 * x - 11.125) * C5)) / 2.0
                } else {
                    pow(2.0, -20.0 * x + 10.0) * libm::sin((20.0 * x - 11.125) * C5) / 2.0 + 1.0
                }
            }
            Ease::InBounce => 1.0 - out_bounce(1.0 - x),
            Ease::OutBounce => out_bounce(x),
            Ease::InOutBounce => {
                if x < 0.5 {
                    (1.0 - out_bounce(1.0 - 2.0 * x)) / 2.0
                } else {
                    (1.0 + out_bounce(2.0 * x - 1.0)) / 2.0
                }
            }
            Ease::CubicBezier(x1, y1, x2, y2) => {
                if x == 0.0 || x == 1.0 {
                    x
                } else {
                    bezier(x1.clamp(0.0, 1.0), y1, x2.clamp(0.0, 1.0), y2, x)
                }
            }
            Ease::Steps(n) => {
                if x >= 1.0 {
                    1.0
                } else {
                    let n = n.max(1) as f64;
                    (x * n).floor() / n
                }
            }
        }
    }

    /// The easing named `name` (`out_back`, `steps(4)`, `cubic_bezier(0.25, 0.1, 0.25, 1)`); `None` for other names and
    /// for data that [`Ease::validate`] rejects.
    pub fn from_name(name: &str) -> Option<Ease> {
        if let Some((_, e)) = NAMED.iter().find(|(n, _)| *n == name) {
            return Some(*e);
        }
        let args = |prefix: &str| -> Option<Vec<&str>> {
            let inner = name
                .strip_prefix(prefix)?
                .strip_prefix('(')?
                .strip_suffix(')')?;
            let mut parts = inner.split(',');
            let first = parts.next()?;
            Some(
                core::iter::once(first)
                    .chain(parts.map(|a| a.strip_prefix(' ').unwrap_or(a)))
                    .collect(),
            )
        };
        let number = |s: &str| -> Option<f64> {
            let digits = s.strip_prefix('-').unwrap_or(s);
            let ok = !digits.is_empty()
                && digits.bytes().all(|c| c.is_ascii_digit() || c == b'.')
                && digits.bytes().filter(|&c| c == b'.').count() <= 1
                && !digits.starts_with('.')
                && !digits.ends_with('.');
            if ok { s.parse().ok() } else { None }
        };
        let e = if let Some(a) = args("steps") {
            match a[..] {
                [n] if !n.contains('.') => Ease::Steps(n.parse().ok()?),
                _ => return None,
            }
        } else {
            match args("cubic_bezier")?[..] {
                [x1, y1, x2, y2] => {
                    Ease::CubicBezier(number(x1)?, number(y1)?, number(x2)?, number(y2)?)
                }
                _ => return None,
            }
        };
        e.validate().ok()
    }
}

impl fmt::Display for Ease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ease::CubicBezier(x1, y1, x2, y2) => {
                write!(f, "cubic_bezier({x1:?}, {y1:?}, {x2:?}, {y2:?})")
            }
            Ease::Steps(n) => write!(f, "steps({n})"),
            e => f.write_str(
                NAMED
                    .iter()
                    .find(|(_, v)| v == e)
                    .map_or("linear", |(n, _)| n),
            ),
        }
    }
}

impl FromStr for Ease {
    type Err = UnknownEase;

    fn from_str(s: &str) -> Result<Ease, UnknownEase> {
        Ease::from_name(s).ok_or_else(|| UnknownEase(s.to_string()))
    }
}

/// A name that is not an easing ([`Ease::from_name`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownEase(pub String);

impl fmt::Display for UnknownEase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown easing `{}`", self.0)
    }
}

impl core::error::Error for UnknownEase {}

impl From<Ease> for String {
    fn from(e: Ease) -> String {
        e.to_string()
    }
}

impl TryFrom<String> for Ease {
    type Error = UnknownEase;

    fn try_from(s: String) -> Result<Ease, UnknownEase> {
        s.parse()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ease_starts_at_0_and_ends_at_1_and_names_round_trip() {
        let mut all: Vec<Ease> = NAMED.iter().map(|(_, e)| *e).collect();
        all.extend([Ease::CubicBezier(0.25, 0.1, 0.25, 1.0), Ease::Steps(4)]);
        assert_eq!(NAMED.len(), 31);
        for e in all {
            assert!(e.apply(0.0).abs() < 1e-12, "{e}");
            assert!((e.apply(1.0) - 1.0).abs() < 1e-12, "{e}");
            assert_eq!(Ease::from_name(&e.to_string()), Some(e), "{e}");
        }
    }

    // @spec: pkg-tween.ease-name.numbers pkg-tween.ease-name.invalid
    #[test]
    fn names_accept_numbers_and_reject_bad_data() {
        assert_eq!(Ease::from_name("out_back"), Some(Ease::OutBack));
        assert_eq!(Ease::from_name("steps(4)"), Some(Ease::Steps(4)));
        assert_eq!(
            Ease::from_name("cubic_bezier(0.25,0.1, 0.25, 1)"),
            Some(Ease::CubicBezier(0.25, 0.1, 0.25, 1.0))
        );
        for bad in [
            "OutBack",
            " linear",
            "steps(0)",
            "steps(1.5)",
            "cubic_bezier(1.5, 0, 0, 1)",
            "cubic_bezier(0, 0, 1)",
            "steps( 4)",
            "steps(4",
        ] {
            assert_eq!(Ease::from_name(bad), None, "{bad}");
        }
        assert_eq!(
            Ease::CubicBezier(0.25, 0.1, 0.25, 1.0).to_string(),
            "cubic_bezier(0.25, 0.1, 0.25, 1.0)"
        );
    }

    // @spec: pkg-tween.ease.steps pkg-tween.ease.cubic-bezier
    #[test]
    fn steps_and_bezier_follow_css() {
        assert_eq!(Ease::Steps(4).apply(0.3), 0.25);
        assert_eq!(Ease::Steps(4).apply(0.999), 0.75);
        let linear = Ease::CubicBezier(0.0, 0.0, 1.0, 1.0).apply(0.3);
        assert!((linear - 0.3).abs() < 1e-9);
        assert!(Ease::CubicBezier(0.5, 0.0, 0.5, 2.0).apply(0.5) > 0.5);
    }
}
