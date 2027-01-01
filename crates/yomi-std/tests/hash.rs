//! Tests of the `hash` package through scripts.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, Yield};

fn shown(decls: &str, expr: &str) -> String {
    let src =
        format!("use std::hash\n{decls}\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n");
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => s.to_string(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-hash.stable
#[test]
fn hashes_are_pinned_to_the_byte_encoding() {
    assert_eq!(shown("", "hash::of(1)"), "-1306494776482804796");
    assert_eq!(
        shown(
            "struct P { name: str, hp: int }",
            "hash::of(P { name: \"a\", hp: 3 })"
        ),
        "8251432510299074842"
    );
    assert_eq!(
        shown("", "hash::of(map { \"y\": 2, \"x\": 1 })"),
        "-2629325056341651508"
    );
    // The bytes 0x10 and the code point in 4 bytes
    assert_eq!(shown("", "hash::of('a')"), "986386831926069582");
    assert_eq!(shown("", "hash::of('😀')"), "2948686231637039536");
}

// @spec: pkg-hash.equal-values
#[test]
fn equal_values_hash_the_same_and_different_ones_do_not() {
    let decls = "enum E { A(int), B(int) }";
    assert_eq!(
        shown(
            decls,
            "hash::of(map { 1: \"a\", 2: \"b\" }) == hash::of(map { 2: \"b\", 1: \"a\" })"
        ),
        "true"
    );
    assert_eq!(
        shown(decls, "hash::of(E::A(1)) == hash::of(E::B(1))"),
        "false"
    );
    assert_eq!(
        shown(decls, "hash::of(Some(1)) == hash::of(Some(2))"),
        "false"
    );
    assert_eq!(shown(decls, "hash::of(1.5) == hash::of(1.5fx)"), "false");
    for (a, b, same) in [
        ("'a'", "'a'", "true"),
        ("'a'", "'b'", "false"),
        ("'a'", "\"a\"", "false"),
        ("[Some('a')]", "[Some('b')]", "false"),
    ] {
        let expr = format!("hash::of({a}) == hash::of({b})");
        assert_eq!(shown(decls, &expr), same, "{expr}");
    }
    assert_eq!(
        shown(decls, "hash::of([1, 2]) == hash::of((1, 2))"),
        "false"
    );
}

#[test]
fn values_that_are_not_serializable_are_rejected() {
    let src = "use std::hash\nlabel start {\n    let f = |x: int| x\n    let h = hash::of(f)\n}\n";
    let mut reg = Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    let err =
        yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default()).unwrap_err();
    assert!(format!("{err:?}").contains("ConstraintNotMet"), "{err:?}");
}

// @spec: pkg-hash.type-names pkg-hash.saved-type-name
#[test]
fn the_names_of_types_and_fields_are_part_of_the_hash() {
    let decls = "use std::geom\nstruct P { name: str, hp: int }\nstruct Q { name: str, hp: int }\nstruct R { name: str, mp: int }\nstruct FxVec2 { x: fixed, y: fixed }";
    assert_eq!(
        shown(
            decls,
            "hash::of(P { name: \"a\", hp: 1 }) == hash::of(Q { name: \"a\", hp: 1 })"
        ),
        "false"
    );
    assert_eq!(
        shown(
            decls,
            "hash::of(P { name: \"a\", hp: 1 }) == hash::of(R { name: \"a\", mp: 1 })"
        ),
        "false"
    );
    // the name written to saves has the modules: `geom::FxVec2` is not the `FxVec2` of this script
    assert_eq!(
        shown(
            decls,
            "hash::of(geom::FxVec2 { x: 1.0, y: 2.0 }) == hash::of(FxVec2 { x: 1.0, y: 2.0 })"
        ),
        "false"
    );
}
