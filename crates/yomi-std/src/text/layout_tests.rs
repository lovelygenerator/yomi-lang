//! Unit tests of the display width of text and of wrapping lines, for Latin and Japanese text.

use super::layout::*;
use super::*;

fn msg(r: Result<impl core::fmt::Debug, CommandError>) -> String {
    format!("{:?}", r.unwrap_err())
}

fn w(s: &str, width: i64) -> Vec<String> {
    wrap(s, width).unwrap()
}

#[test]
fn width_counts_wide_as_two_and_marks_as_zero() {
    assert_eq!(display_width("abc"), 3);
    assert_eq!(display_width("あいう"), 6);
    assert_eq!(display_width("ＡＢ"), 4);
    assert_eq!(display_width("ｱｲ"), 2);
    assert_eq!(display_width("e\u{0301}"), 1);
    assert_eq!(display_width("…○"), 2);
    assert_eq!(display_width("a\nb\t"), 2);
    assert_eq!(display_width("\u{1F468}\u{200D}\u{1F469}"), 2);
    assert_eq!(display_width(""), 0);
}

// @spec: pkg-text.width.cluster
#[test]
fn width_counts_flags_and_emoji_presentation_as_two() {
    assert_eq!(display_width("\u{1F1EF}\u{1F1F5}"), 2);
    assert_eq!(display_width("\u{1F1EF}\u{1F1F5}\u{1F1FA}"), 3);
    assert_eq!(display_width("\u{1F1FA}"), 1);
    assert_eq!(display_width("\u{2764}\u{FE0F}"), 2);
    assert_eq!(display_width("\u{2764}"), 1);
    assert_eq!(display_width("1\u{FE0F}\u{20E3}"), 2);
    assert_eq!(display_width("\u{FE0F}"), 0);
}

// @spec: pkg-text.wrap.break-points pkg-text.wrap.fill
#[test]
fn wrap_folds_latin_at_spaces_and_drops_trailing_spaces() {
    assert_eq!(w("the quick brown fox", 10), ["the quick", "brown fox"]);
    assert_eq!(w("a  b", 1), ["a", "b"]);
    assert_eq!(w("  indented text", 10), ["  indented", "text"]);
    assert_eq!(w("abcdefgh", 3), ["abc", "def", "gh"]);
}

#[test]
fn wrap_folds_japanese_between_any_wide_characters() {
    assert_eq!(w("あいうえおかき", 6), ["あいう", "えおか", "き"]);
    assert_eq!(w("剣を3本", 4), ["剣を", "3本"]);
}

// @spec: pkg-text.wrap.kinsoku
#[test]
fn wrap_keeps_line_start_and_end_rules() {
    // 。 cannot start a line, so う goes down with it
    assert_eq!(w("あいう。えお", 6), ["あい", "う。え", "お"]);
    // 「 cannot end a line
    assert_eq!(w("あい「うえ」", 6), ["あい", "「う", "え」"]);
    assert_eq!(w("ちょっとまって", 6), ["ちょっ", "とまっ", "て"]);
}

// @spec: pkg-text.wrap.paragraphs
#[test]
fn wrap_splits_paragraphs_like_lines() {
    assert_eq!(w("", 5), Vec::<String>::new());
    assert_eq!(w("a\n\nb\n", 5), ["a", "", "b"]);
    assert_eq!(w("a\r\nb", 5), ["a", "b"]);
}

// @spec: pkg-text.wrap.too-long
#[test]
fn wrap_puts_a_too_wide_cluster_on_its_own_line() {
    assert_eq!(w("あい", 1), ["あ", "い"]);
    assert_eq!(w("aあb", 1), ["a", "あ", "b"]);
}

#[test]
fn wrap_rejects_width_below_one() {
    assert!(msg(wrap("a", 0)).contains("text.out_of_range"));
}

// @spec: pkg-text.truncate
#[test]
fn truncate_cuts_to_width_with_ellipsis() {
    assert_eq!(truncate("勇者の剣", 8, "…").unwrap(), "勇者の剣");
    assert_eq!(truncate("勇者の剣", 7, "…").unwrap(), "勇者の…");
    assert_eq!(truncate("勇者の剣", 6, "…").unwrap(), "勇者…");
    assert_eq!(truncate("abcdef", 4, "...").unwrap(), "a...");
    assert_eq!(truncate("abcdef", 3, "").unwrap(), "abc");
    assert!(msg(truncate("abc", -1, "…")).contains("text.negative"));
    assert!(msg(truncate("abcdef", 2, "...")).contains("text.out_of_range"));
    assert_eq!(truncate("ab", 2, "...").unwrap(), "ab");
}

// @spec: pkg-text.convert.katakana
#[test]
fn kana_conversion_maps_both_ways() {
    assert_eq!(to_katakana("ゆうしゃゝ"), "ユウシャヽ");
    assert_eq!(to_hiragana("ユウシャヽヷー"), "ゆうしゃゝヷー");
    assert_eq!(to_katakana("ｱ漢a"), "ｱ漢a");
}

// @spec: pkg-text.convert.halfwidth
#[test]
fn full_and_half_width_conversion_maps_ascii() {
    assert_eq!(to_halfwidth("ＨＰ：１０　ｏｋ！"), "HP:10 ok!");
    assert_eq!(to_fullwidth("HP:10 ok!").unwrap(), "ＨＰ：１０　ｏｋ！");
    assert_eq!(to_fullwidth("かな").unwrap(), "かな");
}

fn vals(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

// @spec: pkg-text.template.placeholder pkg-text.template.braces
#[test]
fn fill_replaces_names_and_escaped_braces() {
    let v = vals(&[("name", "勇者"), ("n", "3"), (" x ", "s")]);
    assert_eq!(
        fill("{name}は薬草を{n}個持っている", &v).unwrap(),
        "勇者は薬草を3個持っている"
    );
    assert_eq!(fill("{{n}} = {n}", &v).unwrap(), "{n} = 3");
    assert_eq!(fill("{ x }", &v).unwrap(), "s");
    assert_eq!(
        fill("{v}", &vals(&[("v", "{n}")])).unwrap(),
        "{n}",
        "values are not read again"
    );
}

// @spec: pkg-text.template.unknown
#[test]
fn fill_reports_bad_templates_at_grapheme_positions() {
    let v = vals(&[("n", "3")]);
    assert!(msg(fill("{m}", &v)).contains("text.unknown_placeholder"));
    let e = msg(fill("あい{}", &v));
    assert!(
        e.contains("text.bad_template") && e.contains("Int(2)"),
        "{e}"
    );
    assert!(msg(fill("{n", &v)).contains("text.bad_template"));
    let e = msg(fill("a}b", &v));
    assert!(
        e.contains("text.bad_template") && e.contains("Int(1)"),
        "{e}"
    );
}

#[test]
fn fold_lines_takes_any_width() {
    let cs: Vec<(&str, f64)> = ["ab", " ", "cd", "。", "ef"]
        .iter()
        .map(|g| (*g, if *g == " " { 0.25 } else { 1.5 }))
        .collect();
    // A break after the space and none before 。.
    assert_eq!(fold_lines(&cs, 3.0), vec![0..1, 2..4, 4..5]);
    assert_eq!(fold_lines(&cs, 10.0), vec![0..5]);
    assert_eq!(fold_lines::<f64>(&[], 1.0), vec![0..0]);
    // The same lines as `wrap` with display widths.
    let s = "設定を保存しました。次へ";
    let cs: Vec<(&str, usize)> = graphemes(s).map(|g| (g, cluster_width(g))).collect();
    let lines: Vec<String> = fold_lines(&cs, 8)
        .into_iter()
        .map(|r| cs[r].iter().map(|c| c.0).collect())
        .collect();
    assert_eq!(lines, wrap(s, 8).unwrap());
}
