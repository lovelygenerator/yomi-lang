//! Paths, number constants, `@` lines, lines that go on, block arguments and type arguments
//! (`spec/language/02-lines.md`, `04-types/`, `06-expressions/`, `08-block-args.md`, `09-modules/`).

use crate::util::run_all;
use yomi_core::{
    CompileOptions, Ctx, Diagnostic, Package, PackageReg, Registry, Severity, Source, Sugar, Vm,
    VmConfig,
};

struct Kit;
impl Package for Kit {
    const NAME: &'static str = "kit";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("kit::two", |_: &Ctx<Kit>| -> i64 { 2 });
        reg.effect("kit::ring", |_: &mut Ctx<Kit>| {});
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.package::<Kit>().unwrap();
    r
}

fn errors(src: &str) -> Vec<Diagnostic> {
    match yomi_core::compile(
        &[Source::script("main", src)],
        &registry(),
        &CompileOptions::default(),
    ) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect(),
    }
}

fn codes(src: &str) -> Vec<&'static str> {
    errors(src).iter().map(|d| d.code.as_str()).collect()
}

/// The texts shown by the lines `body` of the label `start` (after `head`).
fn shown(head: &str, body: &str) -> Vec<String> {
    let src = format!("{head}label start {{\n{body}\n}}\n");
    let reg = registry();
    let (program, _) = yomi_core::compile(
        &[Source::script("main", &src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{src}\n{d:?}"));
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let mut out = run_all(&mut vm, 20);
    assert_eq!(out.pop().as_deref(), Some("<end>"), "{src}");
    out
}

fn in_start(head: &str, body: &str) -> Vec<&'static str> {
    codes(&format!("{head}label start {{\n{body}\n}}\n"))
}

// @spec: path.legacy-dot command-line.method-form path.display
#[test]
fn a_path_written_with_a_dot_is_an_error_and_a_method_is_not() {
    let d = errors("use kit\nlabel start {\n  let a = kit.two()\n}\n");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].code.as_str(), "legacy_path_dot");
    assert_eq!(d[0].arg_str("written"), Some("kit.two"));
    assert_eq!(d[0].arg_str("suggestion"), Some("kit::two"));
    assert_eq!(in_start("use kit\n", "  @kit.ring()"), ["legacy_path_dot"]);

    let out = shown("", "  let mut xs = [1]\n  @xs.push(2)\n  ${xs.len()}");
    assert_eq!(out, ["2"]);
}

// @spec: num.type-constants num.f64-consts num.fallback-to-fn
#[test]
fn the_number_types_have_their_constants() {
    let out = shown(
        "use std::f64::consts\nfn double(x: int) -> int {\n  return x * 2\n}\n",
        "  ${i64::MAX} ${int::MIN}\n  ${float::PI == std::f64::consts::PI} ${consts::TAU == f64::PI * 2.0}\n  ${fixed::EPSILON > fixed::MIN} ${f64::EPSILON > 0.0}\n  ${3.double()}",
    );
    assert_eq!(
        out,
        [
            "9223372036854775807 -9223372036854775808",
            "true true",
            "true true",
            "6"
        ]
    );
    assert_eq!(in_start("", "  let a = 3.nothing()"), ["unknown_method"]);
}

// @spec: continuation.dot.after-blocks continuation.dot.heads continuation.dot.inside-brackets continuation.dot.skips-blank
#[test]
fn a_line_that_starts_with_a_dot_goes_on_in_a_core_file() {
    let src = "label start {
  let xs = [3, 1, 2]
  let a = xs.map { x => x * 2 } // doubled

    // sorted
    .sorted()
  let n = (xs.sorted()
    .len())
  if xs
    .is_empty() {
    return
  }
  @ui::say(\"${a[0]} ${n}\")
}
";
    let reg = registry();
    let (program, _) = yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    assert_eq!(run_all(&mut vm, 5), ["2 3", "<end>"]);
}

// @spec: continuation.interpolation block-arg.empty-parens block-arg.head
#[test]
fn an_open_interpolation_goes_on_and_a_block_argument_fits_in_a_head() {
    let out = shown(
        "",
        "  let xs = [3, 1, 2]\n  let b = xs.map() { x => x + 1 }\n  let s = \"合計 ${xs[0] +\n    b[0]} 個\"\n  if xs.any() { x => x > 2 } {\n    ${s} ${b.len()}\n  }",
    );
    assert_eq!(out, ["合計 7 個 3"]);
}

// @spec: command-line.after-at command-line.kinds command-line.package-name command-reg.stable-id-only-on-stops path.package-fn
#[test]
fn an_at_line_calls_an_effect_or_a_stop_by_its_package_name() {
    let kit = |body: &str| in_start("use kit\n", body);
    for line in ["  @", "  @1", "  @ring", "  @x = 1"] {
        assert_eq!(kit(line), ["expected_call_after_at"], "{line}");
    }
    assert_eq!(kit("  @ui::say(\"a\" \"b\")"), ["expected_arg_separator"]);
    assert_eq!(kit("  @kit::two()"), ["invalid_command_use"]);
    assert_eq!(kit("  @kit::ring() #a"), ["stable_id_not_allowed"]);
    assert_eq!(kit("  @kit::ring()\n  @ui::say(\"a\") #a"), [""; 0]);
    // A stop registered without a package needs no `use`
    assert_eq!(in_start("", "  @ui::say(\"a\")"), [""; 0]);
    assert_eq!(in_start("", "  @kit::ring()"), ["module_not_imported"]);
}

// @spec: generic.no-fn-value generic.list-literal-elements generic.default-example
#[test]
fn type_arguments_are_decided_by_the_arguments() {
    let fns = "fn same<T>(x: T) -> T {\n  return x\n}\nfn or_else<T>(x: Option<T>, d: T) -> T {\n  return x.unwrap_or(d)\n}\nfn both<X>(a: X, b: X) -> X {\n  return a\n}\n";
    assert_eq!(in_start(fns, "  let g = same"), ["generic_fn_value"]);
    assert_eq!(in_start(fns, "  let g = same::<_>"), ["unexpected_token"]);
    assert_eq!(in_start(fns, "  let a = both(1, \"a\")"), ["type_mismatch"]);
    let out = shown(
        fns,
        "  let g = same::<int>\n  let xs = [None, Some(1)]\n  ${g(4)} ${or_else(None, 10)} ${xs.len()}",
    );
    assert_eq!(out, ["4 10 2"]);
}

// @spec: embed.where script-embed.bodies
#[test]
fn an_embedding_inside_a_body_is_one_error_whatever_its_content() {
    for content in [
        "        こんにちは\n",
        "        label inner {\n            こんにちは\n        }\n",
    ] {
        let src = format!(
            "label start {{\n    let a = 1\n    script {{\n{content}    }}\n    let b = a\n}}\n"
        );
        let d = match yomi_core::compile(
            &[yomi_core::Source::core("main", &src)],
            &yomi_core::Registry::new(),
            &yomi_core::CompileOptions::default(),
        ) {
            Ok(_) => Vec::new(),
            Err(d) => d,
        };
        let errors: Vec<_> = d
            .iter()
            .filter(|d| d.severity == yomi_core::Severity::Error)
            .map(|d| (d.code.as_str(), d.line, d.arg_str("what")))
            .collect();
        assert_eq!(
            errors,
            [("declaration_not_allowed", 3, Some("script"))],
            "{content}"
        );
    }
}
