//! Font-independent text measurement for Yomi diagrams.
//!
//! [`Metrics`] gives the width of a grapheme cluster in a [`Face`] and the kerning between two clusters, and names the
//! font that draws them. [`NotoSansJp`] measures with the advance widths and the pair kerning of Noto Sans JP (tables
//! built into the crate, so the result is the same on every machine and in WebAssembly); [`Estimate`] measures without
//! any font.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]
#![no_std]

mod noto_sans_jp;

use yomi_std::text::cluster_width;

/// The face a run of text is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    /// The regular face (also italic, drawn slanted at the same widths).
    Regular,
    /// The bold face.
    Bold,
    /// The monospace face (inline code).
    Mono,
}

/// The widths of letters, and the font that draws them.
pub trait Metrics {
    /// The width of one grapheme cluster in `face`, as a fraction of the font size (em).
    fn advance(&self, cluster: &str, face: Face) -> f64;

    /// How much the space between `left` and `right` (two grapheme clusters next to each other in `face`) changes, as a
    /// fraction of the font size: negative when the pair is drawn closer. Nothing by default.
    fn kern(&self, left: &str, right: &str, face: Face) -> f64 {
        let _ = (left, right, face);
        0.0
    }

    /// The `font-family` of the SVG.
    fn family(&self) -> &str;
}

/// The width of a run of grapheme clusters in one face (em): the advances and the kerning between them.
pub fn run_width(m: &dyn Metrics, clusters: &[&str], face: Face) -> f64 {
    let mut w = 0.0;
    for (i, c) in clusters.iter().enumerate() {
        w += m.advance(c, face);
        if i > 0 {
            w += m.kern(clusters[i - 1], c, face);
        }
    }
    w
}

/// The guess for a cluster with no width of its own: 1em for a full-width letter, 0.5em for others (0.6em in the
/// monospace face, the width of the common monospace fonts), nothing for a control or zero-width cluster.
fn guess(cluster: &str, face: Face) -> f64 {
    match cluster_width(cluster) {
        0 => 0.0,
        2 => 1.0,
        _ if face == Face::Mono => 0.6,
        _ => 0.5,
    }
}

/// Measures with the widths and pair kerning of Noto Sans JP (regular and bold) and draws with it: the default.
/// Kerning includes the ligatures the font draws by default (`fi`, `fl`, `ff`; `ffi` and `ffl` as two of them, a few
/// thousandths of an em off). Letters the font does not have are
/// guessed: 1em for full-width letters, 0.5em for others. Inline code is measured in a monospace face without kerning:
/// 0.6em, 1em for full-width letters.
#[derive(Debug, Clone, Copy, Default)]
pub struct NotoSansJp;

/// The index in the tables of the single letter `cluster` (a letter with combining marks counts as the letter).
fn listed(cluster: &str) -> Option<usize> {
    let mut chars = cluster.chars();
    let c = chars.next()?;
    if chars.next().is_some() && cluster_width(cluster) == 2 {
        return None;
    }
    noto_sans_jp::CODES.binary_search(&u32::from(c)).ok()
}

impl Metrics for NotoSansJp {
    fn advance(&self, cluster: &str, face: Face) -> f64 {
        let table = match face {
            Face::Mono => return guess(cluster, face),
            Face::Regular => &noto_sans_jp::REGULAR,
            Face::Bold => &noto_sans_jp::BOLD,
        };
        let mut chars = cluster.chars();
        let Some(c) = chars.next() else {
            return 0.0;
        };
        // A sequence drawn as one picture (an emoji with modifiers, a flag) is one full-width letter; a letter with
        // combining marks is as wide as the letter.
        if chars.next().is_some() && cluster_width(cluster) == 2 {
            return 1.0;
        }
        match noto_sans_jp::CODES.binary_search(&u32::from(c)) {
            Ok(i) => f64::from(table[i]) / 1000.0,
            Err(_) => guess(&cluster[..c.len_utf8()], face),
        }
    }

    fn kern(&self, left: &str, right: &str, face: Face) -> f64 {
        let (lefts, rights, n, kern): (&[u8], &[u8], usize, &[i16]) = match face {
            Face::Mono => return 0.0,
            Face::Regular => (
                &noto_sans_jp::REGULAR_LEFT,
                &noto_sans_jp::REGULAR_RIGHT,
                noto_sans_jp::REGULAR_RIGHTS,
                &noto_sans_jp::REGULAR_KERN,
            ),
            Face::Bold => (
                &noto_sans_jp::BOLD_LEFT,
                &noto_sans_jp::BOLD_RIGHT,
                noto_sans_jp::BOLD_RIGHTS,
                &noto_sans_jp::BOLD_KERN,
            ),
        };
        let (Some(a), Some(b)) = (listed(left), listed(right)) else {
            return 0.0;
        };
        let (l, r) = (usize::from(lefts[a]), usize::from(rights[b]));
        if l == 0 || r == 0 {
            return 0.0;
        }
        f64::from(kern[l * n + r]) / 1000.0
    }

    fn family(&self) -> &str {
        "'Noto Sans JP', sans-serif"
    }
}

/// Measures without any font: 1em for full-width letters, 0.5em for others (0.6em in the monospace face), without
/// kerning, and draws with the viewer's sans-serif font.
#[derive(Debug, Clone, Copy, Default)]
pub struct Estimate;

impl Metrics for Estimate {
    fn advance(&self, cluster: &str, face: Face) -> f64 {
        match (cluster_width(cluster), face) {
            (2, _) => 1.0,
            (_, Face::Mono) => 0.6,
            _ => 0.5,
        }
    }

    fn family(&self) -> &str {
        "sans-serif"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noto_widths() {
        let m = NotoSansJp;
        let w = |s: &str| m.advance(s, Face::Regular);
        assert_eq!(w("A"), 0.608);
        assert_eq!(w("i"), 0.275);
        assert_eq!(w(" "), 0.224);
        assert_eq!(w("あ"), 1.0);
        assert_eq!(w("漢"), 1.0);
        assert_eq!(w("、"), 1.0);
        assert_eq!(m.advance("A", Face::Bold), 0.641);
        assert_eq!(m.advance("A", Face::Mono), 0.6);
        assert_eq!(m.advance("あ", Face::Mono), 1.0);
        // Not in the font: guessed.
        assert_eq!(w("한"), 1.0);
        assert_eq!(w("👍🏽"), 1.0);
        assert_eq!(w("e\u{301}"), w("e"));
    }

    #[test]
    fn noto_kerning() {
        let m = NotoSansJp;
        let k = |a: &str, b: &str| m.kern(a, b, Face::Regular);
        // Capitals that fit into each other are drawn closer.
        assert!(k("A", "V") < 0.0);
        assert!(k("T", "o") < 0.0);
        assert!(m.kern("A", "V", Face::Bold) < 0.0);
        // Letters without kerning, full-width letters, inline code.
        assert_eq!(k("o", "o"), 0.0);
        assert_eq!(k("あ", "い"), 0.0);
        assert_eq!(m.kern("A", "V", Face::Mono), 0.0);
        // The `ff` ligature is narrower than two `f`s.
        assert!(k("f", "f") < 0.0);
        // The widths HarfBuzz gives for the font (`AVATAR Toyota` is 7.129em without kerning). A ligature of three
        // letters (`ffi`, `ffl`) is the two ligatures of its pairs, a few thousandths off.
        let shaped = [
            ("AVATAR Toyota", Face::Regular, 6.868),
            ("Hello World", Face::Regular, 5.456),
            ("WAVE", Face::Regular, 2.635),
            ("Type", Face::Regular, 2.257),
            ("office", Face::Regular, 2.564),
            ("AVATAR Toyota", Face::Bold, 7.229),
            ("office", Face::Bold, 2.728),
        ];
        for (text, face, want) in shaped {
            let clusters: [&str; 16] = core::array::from_fn(|i| text.get(i..=i).unwrap_or(""));
            let w = run_width(&m, &clusters[..text.len()], face);
            assert!((w - want).abs() < 0.007, "{text}: {w} (HarfBuzz {want})");
        }
    }
}
