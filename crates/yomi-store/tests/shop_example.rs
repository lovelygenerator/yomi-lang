//! Runs the shop (`examples/shop.script.yomi`) through the host example (`examples/shop.rs`).
#![cfg(feature = "sqlite")]

#[expect(dead_code)]
#[path = "../examples/shop.rs"]
mod shop;

#[test]
fn shop_buys_together_or_not_at_all() {
    let shown = shop::run(include_str!("../examples/shop.script.yomi")).unwrap();
    assert_eq!(
        shown,
        [
            "薬草を買った（残り 70）。",
            "鉄の剣を買うお金がない（所持金 70）。",
            "薬草を持っている。",
        ]
    );
}
