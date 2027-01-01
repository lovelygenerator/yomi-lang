//! `#[deprecated]` and `#[non_exhaustive]` on items of a script and of a package's source.

use yomi_core::{DiagCode, Diagnostic, Package, PackageReg, Program, Registry, Source};

struct Kit;
impl Package for Kit {
    const NAME: &'static str = "kit";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source(concat!(
            "#[deprecated(since = \"0.2.0\", note = \"use power\")]\n",
            "pub fn old_power(x: int) -> int {\n    x * 2\n}\n\n",
            "pub fn power(x: int) -> int {\n    old_power(x)\n}\n\n",
            "#[non_exhaustive]\npub enum Element {\n    Fire,\n    Water,\n}\n\n",
            "#[non_exhaustive]\npub struct Stats {\n    pub hp: int,\n}\n\n",
            "pub fn stats() -> Stats {\n    Stats { hp: 1 }\n}\n\n",
            "pub fn name(e: Element) -> str {\n    match e {\n        Element::Fire => \"火\",\n        Element::Water => \"水\",\n    }\n}\n",
        ));
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Kit>().unwrap();
    r
}

fn compile(src: &str) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        &registry(),
        &Default::default(),
    )
}

fn codes(ds: &[Diagnostic]) -> Vec<(DiagCode, u32)> {
    ds.iter().map(|d| (d.code, d.line)).collect()
}

// @spec: attr.deprecated.dependencies
#[test]
fn a_use_of_a_deprecated_fn_warns_but_not_inside_the_package() {
    let (_, warnings) = compile(
        "use kit\n\nlabel start {\n    let a = kit::old_power(1)\n    let _b = kit::power(a)\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(codes(&warnings), [(DiagCode::DeprecatedItem, 4)]);
}

// @spec: attr.non-exhaustive.enum
#[test]
fn a_match_on_a_foreign_non_exhaustive_enum_needs_a_wildcard_arm() {
    let errs = compile("use kit\n\nfn f(e: kit::Element) -> int {\n    match e {\n        kit::Element::Fire => 1,\n        kit::Element::Water => 2,\n    }\n}\n")
        .unwrap_err();
    assert_eq!(codes(&errs), [(DiagCode::NonExhaustiveMatch, 4)]);
    compile("use kit\n\nfn f(e: kit::Element) -> int {\n    match e {\n        kit::Element::Fire => 1,\n        _ => 2,\n    }\n}\n")
        .unwrap_or_else(|e| panic!("{e:?}"));
}

// @spec: attr.non-exhaustive.struct
#[test]
fn a_foreign_non_exhaustive_struct_has_no_literal_but_its_fields_are_read() {
    let errs =
        compile("use kit\n\nfn f() -> int {\n    let s = kit::Stats { hp: 2 }\n    s.hp\n}\n")
            .unwrap_err();
    assert_eq!(codes(&errs), [(DiagCode::NonExhaustiveStruct, 4)]);
    compile(
        "use kit\n\nfn f() -> int {\n    let { hp } = kit::stats()\n    kit::stats().hp + hp\n}\n",
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn non_exhaustive_has_no_effect_in_its_own_crate() {
    compile("#[non_exhaustive]\nenum Mode {\n    A,\n    B,\n}\n\n#[non_exhaustive]\nstruct P {\n    x: int,\n}\n\nfn f(m: Mode) -> int {\n    let p = P { x: 1 }\n    match m {\n        Mode::A => p.x,\n        Mode::B => 2,\n    }\n}\n")
        .unwrap_or_else(|e| panic!("{e:?}"));
}

// @spec: attr.where.deprecated attr.where.non-exhaustive
#[test]
fn wrong_attributes_are_reported() {
    let bad = |src: &str| codes(&compile(src).unwrap_err());
    assert_eq!(
        bad("#[deprecated(when = \"x\")]\nfn f() {}\n"),
        [(DiagCode::InvalidAttribute, 1)]
    );
    assert_eq!(
        bad("#[deprecated]\n#[deprecated]\nfn f() {}\n"),
        [(DiagCode::DuplicateAttribute, 2)]
    );
    assert_eq!(
        bad("#[non_exhaustive]\nfn f() {}\n"),
        [(DiagCode::MisplacedAttribute, 1)]
    );
    assert_eq!(
        bad("fn f() {\n    #[deprecated]\n    let _a = 1\n}\n"),
        [(DiagCode::MisplacedAttribute, 2)]
    );
    assert_eq!(
        bad("fn f() {}\n#[deprecated]\n"),
        [(DiagCode::MisplacedAttribute, 2)]
    );
}

// @spec: attr.deprecated.warning
#[test]
fn deprecated_items_of_the_same_script_warn_at_each_use() {
    let (_, w) = compile("#[deprecated = \"use B\"]\nstruct A {\n    x: int,\n}\n\n#[deprecated]\nconst N: int = 1\n\nfn f() -> int {\n    let a = A { x: N }\n    a.x\n}\n")
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        codes(&w),
        [
            (DiagCode::DeprecatedItem, 10),
            (DiagCode::DeprecatedItem, 10)
        ]
    );
    assert!(w[0].args.iter().any(|(k, _)| *k == "note"));
}

// @spec: attr.deprecated.every-module attr.deprecated.no-meaning attr.deprecated.trait-method
#[test]
fn deprecated_warns_where_the_name_is_used_and_changes_nothing_else() {
    let src = concat!(
        "use kit\n\n",
        "#[deprecated]\nfn old() -> int {\n    if false {\n        old()\n    } else {\n        1\n    }\n}\n\n",
        "#[deprecated]\nfn older() -> int {\n    old()\n}\n\n",
        "trait Area {\n    #[deprecated]\n    fn area(&self) -> int\n}\n\n",
        "struct Dot {}\n\nimpl Area for Dot {\n    fn area(&self) -> int {\n        3\n    }\n}\n\n",
        "fn total() -> int {\n    kit::old_power(1) + older() + Dot {}.area()\n}\n",
    );
    let (program, w) = compile(src).unwrap_or_else(|e| panic!("{e:?}"));
    // Not inside the item itself, and not inside another deprecated item
    assert_eq!(codes(&w), [(DiagCode::DeprecatedItem, 31); 3]);
    let reg = registry();
    let mut vm =
        yomi_core::Vm::new(&program, &reg, yomi_core::VmConfig::default().start("")).unwrap();
    let got = vm.call_fn("main::total", vec![]).unwrap();
    assert_eq!(format!("{got:?}"), "Int(6)");
}

// @spec: attr.one-per-line attr.where.test attr.where.label-attrs test-attr.where
#[test]
fn an_attribute_takes_a_line_of_its_own_before_a_declaration_that_takes_it() {
    let ok = "/// The old way.\n#[deprecated] // gone in the next version\n#[non_exhaustive]\n/// More.\npub struct A {\n    x: int,\n}\n\n#[test]\nfn t() {}\n\n#[history(local)]\n#[explore(skip)]\nlabel l {\n    end\n}\n";
    compile(ok).unwrap_or_else(|e| panic!("{e:?}"));
    let bad = |src: &str, code: DiagCode| {
        let e = compile(src).expect_err(src);
        assert!(e.iter().any(|d| d.code == code), "{e:?}\n{src}");
    };
    bad(
        "#[test] #[deprecated]\nfn t() {}\n",
        DiagCode::InvalidAttribute,
    );
    bad(
        "#[test]\nstruct S {\n    a: int,\n}\n",
        DiagCode::MisplacedAttribute,
    );
    bad(
        "#[history(local)]\nfn h() {}\n",
        DiagCode::MisplacedAttribute,
    );
    bad(
        "#[explore(skip)]\nconst N: int = 1\n",
        DiagCode::MisplacedAttribute,
    );
}

#[cfg(feature = "fmt")]
// @spec: attr.fmt
#[test]
fn attribute_lines_are_formatted_in_the_standard_form() {
    let src = "#[ deprecated( note=\"a\" ,since=\"1\" ) ]   // old\nfn f() {}\n\nstruct H {\n    hp: int,\n}\n\nimpl H {\n        #[deprecated]\n    fn g(&self) -> int {\n        1\n    }\n}\n";
    let out =
        yomi_core::tools::format::format_source(&[Source::core("main", src)], "main").unwrap();
    assert_eq!(
        out,
        "#[deprecated(since = \"1\", note = \"a\")]  // old\nfn f() {}\n\nstruct H {\n    hp: int,\n}\n\nimpl H {\n    #[deprecated]\n    fn g(&self) -> int {\n        1\n    }\n}\n"
    );
    let src = "#[ history( local ) ]\n #[explore (skip)] // both\nlabel start {\n}\n";
    let out =
        yomi_core::tools::format::format_source(&[Source::core("main", src)], "main").unwrap();
    assert!(
        out.starts_with("#[history(local)]\n#[explore(skip)]  // both\nlabel start"),
        "{out}"
    );
}

#[cfg(feature = "fmt")]
// @spec: contract.fmt
#[test]
fn contract_attributes_keep_their_conditions_when_formatted() {
    let src = "#![invariant(gold>=0)]\n\nsave var gold: int = 1\n\nstruct H {\n    hp: int,\n}\n\nimpl H {\n        #[requires( k > 0 )]\n    fn g(&self, k: int) -> int {\n        k\n    }\n}\n\n#[ensures(|r|   r == (gold >= 1))]\nfn f() -> bool {\n    true\n}\n\n#[ensures(|_| gold == old(gold) - 1)]\nlabel b {\n    gold -= 1\n}\n";
    let out =
        yomi_core::tools::format::format_source(&[Source::core("main", src)], "main").unwrap();
    assert_eq!(
        out,
        "#![invariant(gold>=0)]\n\nsave var gold: int = 1\n\nstruct H {\n    hp: int,\n}\n\nimpl H {\n    #[requires(k > 0)]\n    fn g(&self, k: int) -> int {\n        k\n    }\n}\n\n#[ensures(|r| r == (gold >= 1))]\nfn f() -> bool {\n    true\n}\n\n#[ensures(|_| gold == old(gold) - 1)]\nlabel b {\n    gold -= 1\n}\n"
    );
}

// @spec: attr.where.misplaced
#[test]
fn attributes_do_not_go_on_variants_and_fields() {
    for (item, line) in [
        ("enum E {\n    #[ATTR]\n    A,\n    B,\n}\n", 2),
        ("enum E {\n    A,\n    #[ATTR] B(int),\n}\n", 3),
        ("enum E {\n    A { #[ATTR] n: int },\n}\n", 2),
        ("struct S {\n    #[ATTR]\n    x: int,\n}\n", 2),
        (
            "struct S {\n    x: int,\n    #[ATTR]\n    pub y: int,\n}\n",
            3,
        ),
    ] {
        for attr in [
            "deprecated",
            "deprecated(\"a\")",
            "non_exhaustive",
            "test",
            "requires(true)",
            "history(local)",
        ] {
            let src = item.replace("ATTR", attr);
            let errs = compile(&src).unwrap_err();
            assert_eq!(
                codes(&errs),
                [(DiagCode::MisplacedAttribute, line)],
                "{src}"
            );
            let name = attr.split('(').next().unwrap();
            assert_eq!(errs[0].args, [("name", name.into())]);
        }
    }
}
