//! Unit test of reading the first word of every `use` path (what decides which dependencies a script needs).

use super::use_heads;

#[test]
fn use_heads_finds_the_first_word_of_every_path() {
    let source =
        "use a::b\nuse {c::d, e::{f, g}} // x\n  use h\nuser i\nuse j as k\nlabel use {\n}\n";
    assert_eq!(
        use_heads(source),
        [
            (1, 5, "a".to_string()),
            (2, 6, "c".to_string()),
            (2, 12, "e".to_string()),
            (5, 5, "j".to_string()),
        ]
    );
}
