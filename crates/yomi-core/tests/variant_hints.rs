//! The places where a bare name can be an `enum` variant, as `infer` reports them for editors.

use yomi_core::{Registry, Source, VariantHint, infer};

fn hints(src: &str) -> Vec<(u32, u32, String)> {
    infer(&[Source::core("main", src)], &Registry::new())
        .variant_hints
        .into_iter()
        .map(|VariantHint { line, col, ty, .. }| (line, col, ty))
        .collect()
}

#[test]
fn bare_names_where_the_type_is_an_enum_are_reported() {
    let src = "enum Button { Left, Right }\nfn press(b: Button) -> bool {\n    return b == Le\n}\nfn pick() -> Button {\n    return Right\n}\n";
    let h = hints(src);
    assert!(h.contains(&(3, 17, "main::Button".into())), "{h:?}");
    assert!(h.contains(&(6, 12, "main::Button".into())), "{h:?}");
}

#[test]
fn match_patterns_and_constants_are_reported() {
    let src = "enum Mood { Happy, Sad }\nconst M: Mood = Ha\nfn f(m: Mood) -> int {\n    return match m {\n        Sa => 1,\n        _ => 0,\n    }\n}\n";
    let h = hints(src);
    assert!(h.contains(&(2, 17, "main::Mood".into())), "{h:?}");
    assert!(h.contains(&(5, 9, "main::Mood".into())), "{h:?}");
}

#[test]
fn names_that_mean_something_else_are_not_reported() {
    let src = "enum Button { Left, Right }\nfn press(b: Button, Left: Button) -> bool {\n    return b == Left\n}\nfn other(n: int) -> int {\n    return n\n}\n";
    assert!(hints(src).is_empty());
}
