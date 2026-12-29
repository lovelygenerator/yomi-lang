//! Identifiers: NFC normalization, UAX #31, and position hashes that ignore how the source is spaced.

use crate::util::{self, *};
use yomi_core::DiagArg;
use yomi_core::Sugar;
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice, Sugar::Quote], |_| {})
}

fn compile_codes(src: &str) -> Vec<&'static str> {
    util::diag_codes(src, &registry())
}

fn texts_with(src: &str, cfg: VmConfig) -> Vec<String> {
    util::texts_with(src, &registry(), cfg, 5000)
}

fn texts(src: &str) -> Vec<String> {
    texts_with(src, VmConfig::default())
}

// ---------------------------------------------------------------------------
// Identifiers: UAX #31 and NFC
// ---------------------------------------------------------------------------

/// The decomposed form of "が" (か + dakuten).
const GA_D: &str = "\u{304B}\u{3099}";

/// The composed form of "が".
const GA_C: &str = "\u{304C}";

// @spec: ident.nfc-not-literals
#[test]
fn bodies_and_string_literals_are_not_normalized() {
    let src = "label start {\n  let s = \"{D}\"\n  本文{D}\n  ${s}\n}\n".replace("{D}", GA_D);
    let t = texts(&src);
    // Still decomposed (normalizing would change the bytes)
    assert_eq!(t[0].as_bytes(), format!("本文{GA_D}").as_bytes());
    assert_eq!(t[1].as_bytes(), GA_D.as_bytes());
    assert_ne!(t[1].as_bytes(), GA_C.as_bytes());
}

// @spec: ident.not-allowed
#[test]
fn characters_against_uax31_cannot_be_used_in_identifiers() {
    for bad in [
        "let 🐱 = 1",
        "let a🐱 = 1",
        "let a\u{3000}b = 1",
        "let a-b = 1",
        "let a+ = 1",
        "let 1a = 1",
        "let ¥ = 1",
        "let ① = 1",
        "let ‿a = 1",
    ] {
        let src = format!("label start {{\n  {bad}\n}}\n");
        let codes = compile_codes(&src);
        assert!(!codes.is_empty(), "通ってしまった: {bad}");
        assert!(
            codes.iter().all(|c| *c == "unexpected_token"
                || *c == "unexpected_eol"
                || *c == "unknown_name"
                || *c == "full_width_space"),
            "{bad}: {codes:?}"
        );
    }
}

// @spec: ident.xid
#[test]
fn characters_following_uax31_can_be_used_in_identifiers() {
    // Hiragana, katakana, kanji, the long vowel mark, iteration marks, accented Latin letters, Greek letters, `_`, digits
    // (second character onward)
    for ok in [
        "あ",
        "ア",
        "案内人",
        "ゆーざー",
        "人々",
        "café",
        "αβγ",
        "_x",
        "x_1",
        "ｘ１",
        "日本語2",
    ] {
        let src = format!("label start {{\n  let {ok} = 1\n  ${{{ok}}}\n}}\n");
        assert_eq!(texts(&src), ["1", "<end>"], "{ok}");
    }
}

// @spec: ident.nfc
#[test]
fn latin_precomposed_and_decomposed_accents_are_same_name() {
    let src = "label start {\n  let caf\u{e9} = 1\n  ${cafe\u{301}}\n}\n";
    assert_eq!(texts(src), ["1", "<end>"]);
    // No NFKC conversion (full-width and half-width are different names)
    let src = "label start {\n  let a = 1\n  ${ａ}\n}\n";
    assert_eq!(compile_codes(src), ["unknown_name"]);
}

#[test]
fn diagnostic_names_and_suggestions_for_decomposed_identifiers_are_nfc() {
    // Candidates with close spellings are compared in NFC and returned in NFC
    let src = format!("label start {{\n  let {GA_D}ame = 1\n  ${{{GA_D}amx}}\n}}\n");
    let reg = registry();
    let Err(d) = crate::util::script(&src, "main", &reg) else {
        panic!("エラーのはず")
    };
    assert_eq!(d[0].code.as_str(), "unknown_name");
    let name = d[0].args.iter().find(|(k, _)| *k == "name").unwrap();
    assert_eq!(
        format!("{:?}", name.1),
        format!("{:?}", DiagArg::Str(format!("{GA_C}amx")))
    );
    let sug = d[0].args.iter().find(|(k, _)| *k == "suggestions").unwrap();
    assert_eq!(
        format!("{:?}", sug.1),
        format!("{:?}", DiagArg::List(vec![format!("{GA_C}ame")]))
    );
}
