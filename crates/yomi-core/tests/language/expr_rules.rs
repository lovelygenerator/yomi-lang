//! Operators, `Result`, calls written as methods, what a `const fn` may not use and unused variables
//! (`spec/language/06-expressions/`, `12-builtins/`, `03-items/`, `13-diagnostics/15-other.md`).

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

fn diagnostics(src: &str) -> Vec<Diagnostic> {
    match yomi_core::compile(
        &[Source::script("main", src)],
        &registry(),
        &CompileOptions::default(),
    ) {
        Ok((_, w)) => w,
        Err(d) => d,
    }
}

fn codes_of(src: &str, severity: Severity) -> Vec<&'static str> {
    diagnostics(src)
        .iter()
        .filter(|d| d.severity == severity)
        .map(|d| d.code.as_str())
        .collect()
}

fn errors(head: &str, body: &str) -> Vec<&'static str> {
    codes_of(
        &format!("{head}label start {{\n{body}\n}}\n"),
        Severity::Error,
    )
}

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

// @spec: op.arithmetic-types op.int-div-rem op.str-concat op.assign-is-statement op.lambda-body-extent
#[test]
fn operators_take_two_values_of_one_number_type() {
    let out = shown(
        "",
        "  ${-7 / 2} ${-7 % 3} ${7.5 % 2.0} ${-7.5 % 2.0}\n  ${\"宿\" + \"屋\"} ${1.5 + 2.5} ${7 % 2}\n  let over = |x: int| x + 1 > 2\n  ${over(2)} ${over(1)}",
    );
    assert_eq!(out, ["-3 -1 1.5 -1.5", "宿屋 4.0 1", "true false"]);
    assert_eq!(errors("", "  let a = true + 1"), ["invalid_operation"]);
    assert_eq!(errors("", "  let a = \"a\" - \"b\""), ["invalid_operation"]);
    assert_eq!(errors("", "  let a = \"a\" + 1"), ["type_mismatch"]);
    assert_eq!(errors("", "  let mut a = 1\n  let b = (a = 2)").len(), 1);
}

// @spec: result.methods result.fn-args result.and-then-error-type result.to-string-and-compare
#[test]
fn a_result_has_its_methods() {
    let out = shown(
        "fn half(n: int) -> Result<int, str> {\n  if n % 2 == 0 {\n    return Ok(n / 2)\n  }\n  return Err(\"odd\")\n}\n",
        "  let a = half(4)\n  let b = half(3)\n  ${a} ${b} ${a == Ok(2)} ${b != a}\n  ${a.is_ok()} ${b.is_err()} ${b.unwrap_or(9)} ${a.map(|v| v + 1)} ${b.map_err(|e| e.len())}\n  ${a.and_then(|v| Ok(v + 1))} ${a.and_then(half)} ${a.ok()} ${b.err()} ${b.ok()}\n  ${b.unwrap_or_else(|e| e.len())} ${b.unwrap_or_default()} ${a.is_ok_and(|v| v > 1)} ${b.is_ok_and(|v| v > 1)}",
    );
    assert_eq!(
        out,
        [
            "Ok(2) Err(odd) true true",
            "true true 9 Ok(3) Err(3)",
            "Ok(3) Ok(1) Some(2) Some(odd) None",
            "3 0 true false"
        ]
    );
    let head = "fn r() -> Result<int, str> {\n  return Ok(1)\n}\n";
    assert_eq!(errors(head, "  let a = r().map(|v| v + \"a\")").len(), 1);
    assert_eq!(errors(head, "  let a = r().flatten()"), ["unknown_method"]);
}

// @spec: method-call.args method-call.mut-receiver method-call.ambiguous
#[test]
fn a_fn_is_called_as_a_method_of_its_first_argument() {
    let head = "struct Hero {\n  hp: int,\n}\nfn damage(h: &mut Hero, n: int = 1) {\n  h.hp -= n\n}\nfn left(h: Hero, of: int = 10) -> int {\n  return of - h.hp\n}\n";
    let out = shown(
        head,
        "  let mut hero = Hero { hp: 9 }\n  @hero.damage(3)\n  @hero.damage()\n  ${hero.hp} ${hero.left()} ${hero.left(of: 20)}",
    );
    assert_eq!(out, ["5 5 15"]);
    assert_eq!(
        errors(head, "  @Hero { hp: 1 }.damage(1)").len(),
        1,
        "a receiver that is written to is a place"
    );
}

// @spec: const-fn.no.builtins const-fn.no.commands const-fn.no.fn-values
#[test]
fn a_const_fn_cannot_use_what_changes_between_runs() {
    let body = |line: &str| {
        let src =
            format!("use kit\nconst fn f(n: int) -> int {{\n{line}\n}}\nlabel start {{\n}}\n");
        diagnostics(&src)
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| (d.code.as_str(), d.arg_str("what").map(str::to_string)))
            .collect::<Vec<_>>()
    };
    let not_const = |what: &str| vec![("const_fn_violation", Some(what.to_string()))];
    assert_eq!(body("  return random(1, n)"), not_const("builtin"));
    assert_eq!(body("  return kit::two() + n"), not_const("command"));
    assert_eq!(
        body("  let g = |x: int| x + n\n  return n")[0],
        not_const("fn_value")[0]
    );
    assert_eq!(body("  return n.abs().max(2)"), []);
}

// @spec: unused-variable.targets unused-variable.excluded unused-variable.reads unused-variable.not-with-errors
#[test]
fn a_local_that_is_never_read_is_warned_about() {
    let warned = |head: &str, body: &str| {
        let src = format!("{head}label start {{\n{body}\n}}\n");
        diagnostics(&src)
            .iter()
            .filter(|d| d.code.as_str() == "unused_variable")
            .map(|d| d.arg_str("name").unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        warned("", "  let a = 1\n  let mut b = 1\n  b = 2"),
        ["a", "b"]
    );
    // Not targets: `_` names, arguments, loop variables and module variables
    assert_eq!(
        warned(
            "save var kept: int = 0\nfn f(arg: int) {\n}\n",
            "  let _spare = 1\n  for i in 0..2 {\n  }"
        ),
        [""; 0]
    );
    // Reads: a compound assignment, an assignment to a part and a method statement
    assert_eq!(
        warned(
            "struct P {\n  x: int,\n}\n",
            "  let mut n = 1\n  n += 1\n  let mut p = P { x: 1 }\n  p.x = 2\n  let mut xs = [1]\n  @xs.push(2)\n  let g = |v| v + 1\n  ${g(1)}"
        ),
        [""; 0]
    );
    assert_eq!(warned("", "  let a = 1\n  let b = nothing"), [""; 0]);
}

// @spec: sugar.kinds sugar.per-kind sugar.stop-only sugar.bind-once sugar.arg-shape
#[test]
fn each_sugar_is_bound_once_to_a_stop_of_its_shape() {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Option<yomi_core::Identity>, String), ()>("ui::say_as")
        .unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.package::<Kit>().unwrap();
    assert!(r.bind(Sugar::Plain, "kit::ring").is_err());
    assert!(r.bind(Sugar::Plain, "kit::two").is_err());
    assert!(r.bind(Sugar::Plain, "ui::say_as").is_err());
    assert!(r.bind(Sugar::Quote, "ui::say").is_err());
    assert!(r.bind(Sugar::Choice, "ui::say").is_err());
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Quote, "ui::say_as").unwrap();
    r.bind(Sugar::Choice, "ui::choose").unwrap();
    assert!(r.bind(Sugar::Plain, "ui::say").is_err());
    assert!(r.ignore(Sugar::Quote).is_err());

    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.ignore(Sugar::Plain).unwrap();
    assert!(r.ignore(Sugar::Plain).is_err());
    assert!(r.bind(Sugar::Plain, "ui::say").is_err());
}

#[test]
fn a_const_compares_equal_numbers_like_a_run() {
    let ops = ["<", "<=", ">", ">=", "==", "!="];
    for (a, b) in [("2", "2"), ("2.5", "2.5"), ("2", "3"), ("3.5", "2.5")] {
        let consts: String = (ops.iter().enumerate())
            .map(|(i, op)| format!("const C{i}: bool = {a} {op} {b}\n"))
            .collect();
        let of_consts: Vec<String> = (0..ops.len()).map(|i| format!("${{C{i}}}")).collect();
        let of_run: Vec<String> = ops.iter().map(|op| format!("${{x {op} y}}")).collect();
        let out = shown(
            &consts,
            &format!(
                "    let x = {a}\n    let y = {b}\n    @ui::say(\"{}\")\n    @ui::say(\"{}\")",
                of_consts.join(" "),
                of_run.join(" ")
            ),
        );
        assert_eq!(out[0], out[1], "{a} {b}");
    }
}

#[test]
fn a_const_that_fails_names_the_error_once_with_its_arguments() {
    let d = diagnostics(
        "const fn at(i: int) -> int { [1, 2][i] }\nconst N: int = at(5)\nlabel start {\n}\n",
    );
    let args: Vec<(&str, String)> = (d[0].args.iter())
        .map(|(k, v)| (*k, format!("{v:?}")))
        .collect();
    assert_eq!(d[0].code.as_str(), "const_eval_failed");
    assert_eq!(
        args,
        [
            ("error", "Str(\"index_out_of_range\")".to_string()),
            ("index", "Int(5)".to_string()),
            ("len", "Int(2)".to_string()),
        ]
    );
}

#[test]
fn a_private_inherent_const_fn_is_called_in_a_const_of_its_module() {
    let out = shown(
        "struct Hp { n: int }\nimpl Hp {\n    const fn twice(n: int) -> int { Hp::plus(n, n) }\n    const fn plus(a: int, b: int) -> int { a + b }\n}\nconst N: int = Hp::twice(4)\n",
        "    @ui::say(\"${N}\")",
    );
    assert_eq!(out, ["8"]);
}

#[test]
fn an_unknown_field_of_a_const_suggests_a_near_name() {
    let d = diagnostics(
        "struct Hp { limit: int, name: str }\nconst H: Hp = Hp { limit: 3, name: \"a\" }\nconst N: int = H.limt\nconst M: int = H.zzzzzz\nlabel start {\n}\n",
    );
    let found: Vec<(u32, &str, Option<String>)> = (d.iter())
        .map(|d| {
            let near = d.args.iter().find(|(k, _)| *k == "suggestions");
            (d.line, d.code.as_str(), near.map(|(_, v)| format!("{v:?}")))
        })
        .collect();
    assert_eq!(
        found,
        [
            (3, "unknown_field", Some("List([\"limit\"])".to_string())),
            (4, "unknown_field", None),
        ]
    );
}
