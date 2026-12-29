//! Lexical rules and the kinds of lines: names, numbers after a dot, `{name}` without `$`, `char` literals, calls
//! written without `@` and where a label ends (`spec/language/01-lexical.md`, `02-lines.md`, `10-labels.md`).

use crate::util::{compile_modules, run_all, ui_registry};
use yomi_core::{Diagnostic, Registry, Severity, Vm, VmConfig};

fn registry() -> Registry {
    ui_registry(&[], |r| {
        r.stop::<(f64,), ()>("wait").unwrap();
    })
}

fn diagnostics(src: &str) -> Vec<Diagnostic> {
    match yomi_core::compile(
        &[yomi_core::Source::core("main", src)],
        &registry(),
        &Default::default(),
    ) {
        Ok((_, w)) => w,
        Err(d) => d,
    }
}

fn codes(src: &str) -> Vec<(u32, &'static str)> {
    diagnostics(src)
        .iter()
        .map(|d| (d.line, d.code.as_str()))
        .collect()
}

fn texts(src: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_modules(&[("main", src)], &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    run_all(&mut vm, 20)
}

// @spec: ident.no-nfkc number.tuple-index char.literal space.chars
#[test]
fn full_width_names_are_other_names_and_a_digit_after_a_dot_is_an_element() {
    let out = texts(
        "fn ａ() -> int { 2 }\nfn a() -> int { 1 }\nlabel start {\n\tlet p = ((1, 2), 3)\n    let q = '\\''\n    let e = '\\u{1F600}'\n    let nl = '\\n'\n    @ui::say(\"${a()} ${ａ()} ${p.0.1} ${'あ'} ${q} ${e} ${nl == '\\n'}\")\n}\n",
    );
    assert_eq!(out[0], "1 2 2 あ ' 😀 true");
    assert_eq!(codes("label start {\n    let c = 'ab'\n}\n")[0].0, 2);
}

// @spec: string.missing-dollar
#[test]
fn a_brace_with_the_name_of_a_variable_in_a_string_is_reported_as_a_missing_dollar() {
    let d = diagnostics(
        "label start {\n    let name = \"x\"\n    @ui::say(\"{name} {other} {name.len} {{name}} \\${name}\")\n    @ui::say(r\"{name}\")\n    @ui::say(\"${name}\")\n}\n",
    );
    let found: Vec<(&str, Severity, Option<&str>)> = d
        .iter()
        .map(|d| (d.code.as_str(), d.severity, d.arg_str("name")))
        .collect();
    assert_eq!(
        found,
        [
            ("possible_missing_dollar", Severity::Warning, Some("name")),
            (
                "possible_missing_dollar",
                Severity::Warning,
                Some("name.len")
            ),
        ]
    );
}

// @spec: bare-call.stop-needs-at bare-call.malformed command-line.fn-name-clash
#[test]
fn a_stop_command_called_without_the_mark_is_a_warning() {
    let d = diagnostics(
        "fn add(a: int, b: int) -> int { a + b }\nlabel start {\n    wait(0.5)\n    @wait(0.5)\n    add(1, 2)\n}\n",
    );
    let found: Vec<(u32, &str, Option<&str>)> = d
        .iter()
        .map(|d| (d.line, d.code.as_str(), d.arg_str("name")))
        .collect();
    assert_eq!(found, [(3, "stop_call_without_at", Some("wait"))]);
    // The call still stops
    assert_eq!(texts("label start {\n    wait(0.5)\n}\n").len(), 2);

    assert_eq!(
        codes("fn add(a: int, b: int) -> int { a + b }\nlabel start {\n    add(1 2)\n}\n"),
        [(3, "expected_arg_separator")]
    );
    let clash = codes("fn wait(n: float) {\n}\nlabel start {\n}\n");
    assert_eq!(clash.len(), 1, "{clash:?}");
    assert_eq!(clash[0].0, 1);
}

// @spec: label-end.never label-return.where label-value.call.type
#[test]
fn a_label_that_never_returns_cannot_return_and_a_call_needs_a_label_value() {
    assert_eq!(
        codes("label over() -> ! {\n    return\n}\nlabel start {\n}\n"),
        [(2, "never_returns")]
    );
    assert!(
        codes("label over() -> ! {\n    end\n}\nlabel start {\n    call over()\n}\n").is_empty()
    );
    assert_eq!(
        codes("label start {\n    let n = 1\n    call n()\n}\n"),
        [(3, "type_mismatch")]
    );
    let out = texts(
        "fn pick(n: int) -> int {\n    if n > 0 {\n        return 1\n    }\n    return 2\n}\nlabel start {\n    @ui::say(\"${pick(3)} ${pick(0)}\")\n    return\n}\n",
    );
    assert_eq!(out[0], "1 2");
}

// @spec: fall-through.no-return-type fall-through.not-test entry.start-name
#[test]
fn a_label_that_reaches_its_end_is_reported_once_by_what_it_is() {
    let found = |src: &str| -> Vec<(&'static str, Option<String>)> {
        diagnostics(src)
            .iter()
            .map(|d| (d.code.as_str(), d.arg_str("reason").map(str::to_string)))
            .collect()
    };
    assert_eq!(
        found("label count() -> int {\n    @ui::say(\"一\")\n}\nlabel start {\n}\n"),
        [("missing_return", None)]
    );
    assert_eq!(
        found("#[test]\nlabel checks {\n    @assert(1 == 1)\n}\nlabel start {\n}\n"),
        []
    );
    assert_eq!(
        found("label start(n: int) {\n    @ui::say(\"${n}\")\n}\n"),
        [("start_label_not_startable", Some("arguments".to_string()))]
    );
    assert_eq!(
        found("label start() yields {\n    yield\n}\n"),
        [("start_label_not_startable", Some("yields".to_string()))]
    );
    assert_eq!(
        found("label start(n: int = 1) {\n    @ui::say(\"${n}\")\n}\n"),
        []
    );
}

// @spec: entry.host-start
#[test]
fn the_host_names_the_label_to_start_with_its_module() {
    let reg = registry();
    let main = "label start {\n    @ui::say(\"main\")\n}\n";
    let side = "pub label begin {\n    @ui::say(\"side\")\n}\n";
    let prog = compile_modules(&[("main", main), ("side", side)], &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("side::begin")).unwrap();
    assert_eq!(run_all(&mut vm, 5)[0], "side");
    assert!(Vm::new(&prog, &reg, VmConfig::default().start("begin")).is_err());
    let one = compile_modules(&[("side", side)], &reg).unwrap();
    let mut vm = Vm::new(&one, &reg, VmConfig::default().start("begin")).unwrap();
    assert_eq!(run_all(&mut vm, 5)[0], "side");
}

// @spec: stop-position.block-label-call yields.depth call.stop-capable
#[test]
fn a_call_with_a_block_is_a_statement_and_its_block_is_one_level_deeper() {
    let decl = "label twice() yields {\n    yield\n    yield\n}\nlabel give() -> Option<int> {\n    return None\n}\nlabel pass_on() -> Option<int> {\n    let n = call give()?\n    @ui::say(\"来ない\")\n    return Some(n)\n}\n";
    let bad = format!(
        "{decl}label start {{\n    if true && call twice() {{ @ui::say(\"x\") }} {{\n    }}\n}}\n"
    );
    assert!(
        diagnostics(&bad)
            .iter()
            .any(|d| d.severity == Severity::Error),
        "a call with a block in a condition"
    );
    let out = texts(&format!(
        "{decl}label start {{\n    call twice() {{\n        @ui::say(\"中\")\n    }}\n    let n = call pass_on()\n    @ui::say(\"${{n.is_none()}}\")\n}}\n"
    ));
    assert_eq!(out, ["中", "中", "true", "<end>"]);

    // start (1) + twice (2) + the block (3)
    let reg = registry();
    let src = format!(
        "{decl}label start {{\n    call twice() {{\n        @ui::say(\"中\")\n    }}\n}}\n"
    );
    let prog = compile_modules(&[("main", &src)], &reg).unwrap();
    let mut shallow = Vm::new(&prog, &reg, VmConfig::default().max_call_depth(2)).unwrap();
    let e = shallow.run().unwrap_err();
    assert_eq!(e.kind, yomi_core::VmErrorKind::CallDepthExceeded);
    let mut deep = Vm::new(&prog, &reg, VmConfig::default().max_call_depth(3)).unwrap();
    assert_eq!(run_all(&mut deep, 5).len(), 3);
}

// @spec: const.top-level
#[test]
fn a_const_in_a_label_or_a_fn_is_refused_and_const_stays_a_name_elsewhere() {
    let src = "fn f() -> int {\n    const A: int = 1\n    1\n}\nlabel start {\n    const B = 2\n    if true {\n        const fn g() -> int { 1 }\n    }\n    end\n}\n";
    let found: Vec<(u32, &str)> = codes(src)
        .into_iter()
        .filter(|(_, c)| *c == "declaration_not_allowed")
        .collect();
    assert_eq!(
        found,
        [
            (2, "declaration_not_allowed"),
            (6, "declaration_not_allowed"),
            (8, "declaration_not_allowed")
        ]
    );
    let what = diagnostics(src)[0].arg_str("what").map(str::to_string);
    assert_eq!(what.as_deref(), Some("const"));

    assert_eq!(
        codes("label start {\n    let const = 1\n    assert(const == 1)\n    end\n}\n"),
        []
    );
}
