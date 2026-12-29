//! The language of the messages and the texts of a package's command errors (`spec/host/08-messages.md`).
#![cfg(feature = "messages")]

use yomi_core::messages::{Lang, Messages, PackageTexts};
use yomi_core::{DiagArg, VmErrorKind};

// @spec: messages.lang.default messages.lang.from-tag messages.lang.tag messages.send-sync
#[test]
fn the_language_is_chosen_by_the_main_part_of_a_tag() {
    assert_eq!(Lang::default(), Lang::En);
    for tag in ["ja", "ja-JP", "JA", "Ja-Hira-JP"] {
        assert_eq!(Lang::from_tag(tag), Lang::Ja, "{tag}");
    }
    for tag in ["en-US", "fr", "", "jav", "x-ja"] {
        assert_eq!(Lang::from_tag(tag), Lang::En, "{tag}");
    }
    assert_eq!((Lang::En.tag(), Lang::Ja.tag()), ("en", "ja"));
    fn shared<T: Clone + Send + Sync>() {}
    shared::<Messages>();
}

const TEXTS: PackageTexts = PackageTexts::new(
    "std-error-shop-too_poor = { $gold } gold is not enough for { $item }\n",
    "std-error-shop-too_poor = { $item } には { $gold } ゴールドでは足りない\n",
);

fn too_poor() -> VmErrorKind {
    VmErrorKind::CommandFailed {
        code: "shop.too_poor".to_string(),
        args: vec![
            ("gold", DiagArg::Int(3)),
            ("item", DiagArg::Str("薬草".into())),
        ],
    }
}

/// The text without the marks Fluent puts around the arguments.
fn plain(text: String) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

// @spec: messages.package-texts.ftl messages.command-errors
#[test]
fn a_command_error_takes_the_text_added_for_its_code() {
    let mut en = Messages::new(Lang::En);
    let raw = en.vm_error_kind(&too_poor());
    assert!(raw.contains("shop.too_poor (gold=3, item=薬草)"), "{raw}");
    en.add_package_texts(TEXTS);
    let text = plain(en.vm_error_kind(&too_poor()));
    assert!(text.contains("3 gold is not enough for 薬草"), "{text}");
    let mut ja = Messages::new(Lang::Ja);
    ja.add_package_texts(TEXTS);
    let text = plain(ja.vm_error_kind(&too_poor()));
    assert!(text.contains("薬草 には 3 ゴールドでは足りない"), "{text}");
}

// @spec: messages.package-texts.bad-ftl
#[test]
#[should_panic]
fn a_broken_text_source_panics_when_it_is_added() {
    let mut m = Messages::new(Lang::En);
    m.add_package_texts(PackageTexts::new(
        "std-error-shop-x = {",
        "std-error-shop-x = {",
    ));
}
