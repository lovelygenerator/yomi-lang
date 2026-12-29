//! The `text` package: basic string functions (query commands only; `spec/packages/text.md`).
//!
//! # How "characters" are counted, and the limits
//!
//! `text::len` returns the number of grapheme clusters (characters as they appear). To avoid adding external dependencies,
//! this crate has its own **approximation** of the Unicode grapheme cluster rules (UAX #29). The following count as one
//! character.
//!
//! - `CR LF`
//! - A base character and the combining characters that follow it (the U+0300 block, U+1AB0 block, U+1DC0 block, U+20D0
//!   block, U+FE20 block, and the combining kana voiced and semi-voiced sound marks U+3099 and U+309A), variation
//!   selectors (U+FE00 to FE0F, U+E0100 to E01EF), skin tone modifiers (U+1F3FB to 1F3FF), tag characters (U+E0020 to
//!   E007F) and ZWNJ (U+200C)
//! - Sequences of emoji joined with ZWJ (U+200D) (when the character after the ZWJ is in the range used for emoji)
//! - Flags (two regional indicator symbols; from the third on, again two at a time)
//!
//! Since it is an approximation, the following are not counted correctly (it often counts more than the real rules).
//!
//! - Combining marks of Indic scripts, Thai, Arabic, Hebrew and others (those not in the ranges above)
//! - Sequences of initial, medial and final jamo (the Hangul U+1100 block) (precomposed modern syllables are one
//!   character)
//! - Emoji are detected by ranges. Symbols outside the ranges are not treated as joined even if connected by ZWJ
//!
//! The version of the counting is expressed by [`GRAPHEME_RULES_VERSION`]. Increase this value when the rules are fixed.
//! It is managed separately from [`Package::VERSION`] (the version of the state slice), which relates to the save format
//! (`text` has no state).
//!
//! So that the host (Rust) can use the same counting, [`grapheme_count`], [`grapheme_offsets`] and [`graphemes`] are
//! public. They give the same boundaries as the positions of `text::len`, `text::slice` and `text::find` in scripts. The host
//! can check the version of the counting with [`GRAPHEME_RULES_VERSION`].
//!
//! `contains` and `starts_with` compare as sequences of code points (no normalization, no check of cluster boundaries).
//! `trim` removes Unicode `White_Space` (including the full-width space U+3000) from both ends.
//!
//! # String operations
//!
//! `ends_with`, `replace`, `split`, `join`, `slice`, `find`, `repeat`, `pad_left`, `pad_right`, `upper`, `lower`,
//! `format_int`, `format_float`, `format_fixed`.
//! Positions and widths are in grapheme clusters. `upper` and `lower` change only ASCII letters.
//! Negative arguments, empty separators, out-of-range positions and results exceeding the limit (16 MiB) are
//! `CommandError`s (runtime errors). Functions whose results can be large (`replace`, `join`, `repeat`, `pad_*`) estimate
//! the size before building and refuse.
//! [`GRAPHEME_RULES_VERSION`] is increased only when the counting is fixed (not when functions are added).
//!
//! `text`'s `Package::RULES_VERSION` (the version of the rules for the results of the whole package, recorded in saves) is
//! kept separately from the counting. Increase it when a fix changes the result for the same arguments, such as the
//! counting, the whitespace of `trim`, what `upper` and `lower` affect, or how `find` decides positions. When the counting
//! is fixed, increase both.

use crate::prelude::*;

use yomi_core::{CommandError, Ctx, Fixed, Package, PackageReg, Value, YomiMap};

/// The `text` package. It has no state.
pub struct Text;

mod format;
mod grapheme;
mod layout;
mod ops;
mod parse;

pub use grapheme::*;
pub use layout::{cluster_width, display_width, fold_lines};
use ops::*;
pub(crate) use parse::*;

#[cfg(test)]
mod grapheme_tests;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod ops_tests;
#[cfg(test)]
mod parse_tests;

impl Package for Text {
    const NAME: &'static str = "text";
    const STD: bool = true;
    /// The version of the rules for the results of all of `text` (separate from the counting version
    /// [`GRAPHEME_RULES_VERSION`]). Recorded in saves; if it differs on load, it appears in `LoadReport::changed_rules`.
    /// Increase it also when the counting is fixed.
    const RULES_VERSION: u32 = 2;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query_const("text::to_int", |s: String| -> Option<i64> { parse_int(&s) })
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("text::to_float", |s: String| -> Option<f64> {
            parse_float(&s)
        })
        .charge_by_size()
        .param_names(&["s"]);
        reg.query_const("text::len", |s: String| grapheme_count(&s) as i64)
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("text::contains", |s: String, part: String| {
            s.contains(part.as_str())
        })
        .deprecated("s.contains(part)")
        .charge_by_size()
        .param_names(&["s", "part"]);
        reg.query_const("text::starts_with", |s: String, prefix: String| {
            s.starts_with(prefix.as_str())
        })
        .deprecated("s.starts_with(prefix)")
        .charge_by_size()
        .param_names(&["s", "prefix"]);
        reg.query_const("text::trim", |s: String| s.trim().to_string())
            .deprecated("s.trim()")
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("text::ends_with", |s: String, suffix: String| {
            ends_with(&s, &suffix)
        })
        .deprecated("s.ends_with(suffix)")
        .charge_by_size()
        .param_names(&["s", "suffix"]);
        reg.query_const("text::replace", |s: String, from: String, to: String| {
            replace(&s, &from, &to)
        })
        .deprecated("s.replace(from, to)")
        .charge_by_size()
        .param_names(&["s", "from", "to"]);
        reg.query_const("text::split", |s: String, sep: String| split(&s, &sep))
            .deprecated("s.split(sep)")
            .charge_by_size()
            .param_names(&["s", "sep"]);
        reg.query_const("text::join", |parts: Vec<String>, sep: String| {
            join(&parts, &sep)
        })
        .deprecated("parts.join(sep)")
        .charge_by_size()
        .param_names(&["parts", "sep"])
        .defaults(&[("sep", Value::Str("".into()))]);
        reg.query_const("text::slice", |s: String, start: i64, end: i64| {
            slice(&s, start, end)
        })
        .charge_by_size()
        .param_names(&["s", "start", "to"]);
        reg.query_const("text::find", |s: String, part: String| find(&s, &part))
            .charge_by_size()
            .param_names(&["s", "part"]);
        reg.query_const("text::rfind", |s: String, part: String| rfind(&s, &part))
            .charge_by_size()
            .param_names(&["s", "part"]);
        reg.query("text::repeat", |_: &Ctx<Text>, s: String, n: i64| {
            repeat(&s, n)
        })
        .deprecated("s.repeat(n)")
        .charge_by_size()
        .param_names(&["s", "n"]);
        reg.query_const("text::pad_left", |s: String, width: i64, fill: String| {
            pad("text::pad_left", &s, width, &fill, true)
        })
        .charge_by_size()
        .param_names(&["s", "width", "fill"])
        .defaults(&[("fill", Value::Str(" ".into()))]);
        reg.query_const("text::pad_right", |s: String, width: i64, fill: String| {
            pad("text::pad_right", &s, width, &fill, false)
        })
        .charge_by_size()
        .param_names(&["s", "width", "fill"])
        .defaults(&[("fill", Value::Str(" ".into()))]);
        reg.query_const("text::upper", |s: String| s.to_ascii_uppercase())
            .deprecated("s.to_ascii_uppercase()")
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("text::lower", |s: String| s.to_ascii_lowercase())
            .deprecated("s.to_ascii_lowercase()")
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("text::format_int", |n: i64, sep: String, group: i64| {
            format::format_int(n, &sep, group)
        })
        .charge_by_size()
        .param_names(&["n", "sep", "group"])
        .defaults(&[("sep", Value::Str(",".into())), ("group", Value::Int(3))]);
        reg.query_const("text::format_float", |x: f64, digits: i64, sep: String| {
            format::format_float(x, digits, &sep)
        })
        .charge_by_size()
        .param_names(&["x", "digits", "sep"])
        .defaults(&[("sep", Value::Str("".into()))]);
        reg.query_const(
            "text::format_fixed",
            |x: Fixed, digits: i64, sep: String| format::format_fixed(x, digits, &sep),
        )
        .charge_by_size()
        .param_names(&["x", "digits", "sep"])
        .defaults(&[("sep", Value::Str("".into()))]);
        reg.query_const("text::width", |s: String| {
            i64::try_from(layout::display_width(&s)).unwrap_or(i64::MAX)
        })
        .charge_by_size()
        .param_names(&["s"]);
        reg.query_const("text::wrap", |s: String, width: i64| {
            layout::wrap(&s, width)
        })
        .charge_by_size()
        .param_names(&["s", "width"]);
        reg.query_const(
            "text::truncate",
            |s: String, width: i64, ellipsis: String| layout::truncate(&s, width, &ellipsis),
        )
        .charge_by_size()
        .param_names(&["s", "width", "ellipsis"])
        .defaults(&[("ellipsis", Value::Str("…".into()))]);
        reg.query_const("text::to_katakana", |s: String| layout::to_katakana(&s))
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("text::to_hiragana", |s: String| layout::to_hiragana(&s))
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("text::to_halfwidth", |s: String| layout::to_halfwidth(&s))
            .charge_by_size()
            .param_names(&["s"]);
        reg.query_const("text::to_fullwidth", |s: String| layout::to_fullwidth(&s))
            .charge_by_size()
            .param_names(&["s"]);
        // `text::fill` is a generic `fn` of the source (`text.yomi`) that turns each value into its `${}` text and calls this
        reg.query_const(
            "text::fill_text",
            |template: String, values: YomiMap<String, String>| layout::fill(&template, &values.0),
        )
        .charge_by_size()
        .param_names(&["template", "values"])
        .internal();
        reg.source(include_str!("text.yomi"));
    }
}
