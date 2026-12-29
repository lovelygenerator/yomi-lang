//! Tests of `fn` and execution limits: syntax and type checking, forbidden statements, execution (recursion, compound
//! values, value semantics), limits (depth, instruction count, total memory), save, load and rollback.

use crate::util::{self, *};
use yomi_core::Program;
use yomi_core::Sugar;
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice], |r| {
        r.stop::<(), ()>("ui::pause").unwrap();
    })
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn compile_codes(src: &str) -> Vec<&'static str> {
    util::error_codes(src, &registry())
}

fn warning_codes(src: &str) -> Vec<&'static str> {
    util::diag_codes(src, &registry())
}

fn run_all(vm: &mut Vm<'_>) -> Vec<String> {
    util::run_all(vm, 5000)
}

fn texts_with(src: &str, cfg: VmConfig) -> Vec<String> {
    util::texts_with(src, &registry(), cfg, 5000)
}

fn texts(src: &str) -> Vec<String> {
    texts_with(src, VmConfig::default())
}

/// The output of a script with one body line (excluding `<end>`). `fns` are declarations such as `fn` placed before the
/// label.
fn one(fns: &str, body: &str) -> String {
    let src = format!("{fns}\nlabel start {{\n{body}\n}}\n");
    let t = texts(&src);
    assert_eq!(t.last().map(String::as_str), Some("<end>"), "{t:?}");
    t[..t.len() - 1].join("|")
}

mod asserts;

mod cross_module;

mod execution;

mod label_values;

mod lambda;

mod last_use;

mod limits;

mod mut_heads;

mod replay;

mod save_load;

mod syntax_types;

#[test]
fn an_expanded_call_counts_toward_the_call_depth() {
    let src = "fn bump(n: int) -> int {\n  return n + 1\n}\nfn outer(n: int) -> int {\n  return bump(n)\n}\nlabel start {\n  ${outer(1)}\n}\n";
    let cfg = |d| VmConfig::default().max_call_depth(d);
    assert_eq!(texts_with(src, cfg(1)), ["<call_depth_exceeded>"]);
    assert_eq!(texts_with(src, cfg(2)), ["2", "<end>"]);
}

// @spec: assert.todo
#[test]
fn todo_stops_with_its_message() {
    let reg = registry();
    let prog = compile_ok(
        "fn name(n: int) -> str {\n  if n > 0 {\n    return \"多い\"\n  }\n  todo(\"負の数\")\n}\n\nlabel start {\n  let s = name(-1)\n}\n",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(
        e.kind,
        VmErrorKind::NotImplemented {
            message: Some("負の数".to_string())
        }
    );
}

#[test]
fn todo_takes_the_type_of_its_position() {
    let reg = registry();
    let prog = compile_ok(
        "fn pick(b: bool) -> int {\n  let n: int = if b { 1 } else { todo() }\n  let xs: list<str> = match n {\n    1 => [\"a\"],\n    _ => todo(),\n  }\n  return xs.len()\n}\n\nfn later() -> int {\n  todo()\n}\n\nlabel start {\n  let n = pick(true)\n  ${n}\n  ${later()}\n}\n",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(vm.run().is_ok());
    resume(&mut vm);
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind, VmErrorKind::NotImplemented { message: None });
}

// @spec: assert.arg-types
#[test]
fn todo_takes_at_most_one_str() {
    assert_eq!(
        compile_codes("fn f() {\n  todo(1)\n  todo(\"a\", \"b\")\n}\n\nlabel start {\n  end\n}\n"),
        vec!["arg_type_mismatch", "arg_count"]
    );
}

// @spec: fn.never.call-type fn.never.statement-call
#[test]
fn never_returning_calls_leave_like_return() {
    let reg = registry();
    let prog = compile_ok(
        "fn fail(msg: str) -> ! {\n  todo(msg)\n}\n\nfn first(xs: list<int>) -> int {\n  let Some(x) = xs.first() else {\n    fail(\"空\")\n  }\n  let Some(y) = xs.last() else {\n    todo()\n  }\n  if x > 100 {\n    fail(\"大\")\n  }\n  let n: int = if y > 0 { y } else { fail(\"負\") }\n  x + n\n}\n\nlabel start {\n  ${first([1, 2])}\n  ${first([])}\n}\n",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(vm.run().is_ok());
    resume(&mut vm);
    let e = vm.run().unwrap_err();
    assert_eq!(
        e.kind,
        VmErrorKind::NotImplemented {
            message: Some("空".to_string())
        }
    );
}

#[test]
fn never_returning_label_ends_the_caller_path() {
    let src = "label start {\n  a\n  let n = call more()\n  ${n}\n}\n\nlabel over() -> ! {\n  b\n  end\n}\n\nlabel more() -> int {\n  call over()\n}\n";
    assert_eq!(texts(src), ["a", "b", "<end>"]);
}

// @spec: fn.never.where fn.never.no-return
#[test]
fn never_type_must_not_return_and_is_only_a_return_type() {
    assert_eq!(
        compile_codes(
            "fn a() -> ! {\n  let x = 1\n}\n\nfn b(c: bool) -> ! {\n  if c {\n    return\n  }\n  todo()\n}\n\nfn c(x: !) {\n}\n\nlabel start {\n  let y: list<!> = []\n  end\n}\n"
        ),
        [
            "never_returns",
            "never_returns",
            "misplaced_never_type",
            "misplaced_never_type",
            "cannot_infer_type",
        ]
    );
    assert_eq!(
        compile_codes(
            "trait Stop {\n  fn stop(self) -> !\n}\n\nstruct P {\n  x: int\n}\n\nimpl P {\n  fn halt(self) -> ! {\n    todo()\n  }\n}\n\nlabel start {\n  end\n}\n"
        ),
        ["misplaced_never_type"]
    );
}

#[test]
fn a_declared_todo_does_not_leave() {
    assert_eq!(
        compile_codes(
            "fn todo() {\n}\n\nfn f(a: Option<int>) -> int {\n  let Some(x) = a else {\n    todo()\n  }\n  x\n}\n\nlabel start {\n  ${f(None)}\n}\n"
        ),
        ["shadowed_builtin", "let_else_not_diverging"]
    );
}

#[test]
fn variant_name_gives_the_declared_name_of_any_variant() {
    let src = "enum Mood {\n  Calm,\n  Gold(int),\n  At { x: int, y: int },\n}\n\nimpl Display for Mood {\n  fn fmt(self) -> str {\n    return \"気分\"\n  }\n}\n\nfn names(ms: list<Mood>) -> str {\n  return ms.map(|m| variant_name(m)).join(\",\")\n}\n\nlabel start {\n  ${names([Mood::Calm, Mood::Gold(3), Mood::At { x: 1, y: 2 }])}\n  ${variant_name(Ordering::Less)}\n}\n";
    assert_eq!(texts(src), ["Calm,Gold,At", "Less", "<end>"]);
}

#[test]
fn variant_name_takes_one_enum() {
    assert_eq!(
        compile_codes(
            "fn f() -> str {\n  return variant_name(1)\n}\n\nfn g() -> str {\n  return variant_name()\n}\n\nlabel start {\n  let variant_name = 1\n}\n"
        ),
        vec!["arg_type_mismatch", "arg_count", "shadowed_builtin"]
    );
}

// @spec: fn.tail.expr-lines
#[test]
fn an_expression_line_that_is_not_the_last_is_reported() {
    let reg = registry();
    let src = "fn calc() -> int {\n    let a = 1\n    a + 1\n    a\n}\nlabel start {\n    let n = calc()\n}\n";
    let d = compile(&[Source::core("main", src)], &reg, &Default::default()).unwrap_err();
    let found: Vec<(u32, &str)> = d.iter().map(|d| (d.line, d.code.as_str())).collect();
    assert_eq!(found, [(3, "unused_block_value")]);
}

// @spec: fn.never.fn-value
#[test]
fn a_fn_that_never_returns_is_a_function_value_that_returns_unit() {
    let reg = registry();
    let src = "fn boom() -> ! { todo() }\nlabel start {\n    let f: fn() -> () = boom\n    let g = boom\n    let h: fn() -> () = g\n}\n";
    let diags = match compile(&[Source::core("main", src)], &reg, &Default::default()) {
        Ok((_, w)) => w,
        Err(d) => d,
    };
    assert!(
        diags
            .iter()
            .all(|d| d.severity != yomi_core::Severity::Error),
        "{diags:?}"
    );
}

// @spec: fn.args.where-usable label.one-line-body
#[test]
fn named_arguments_reach_fns_labels_and_commands_but_not_methods() {
    let reg = ui_registry(&[], |r| {
        r.stop::<(String,), ()>("game::show").unwrap();
        r.param_names("game::show", &["text"]).unwrap();
    });
    let decls = "fn give(item: str, count: int = 1) -> str { \"${item}x${count}\" }\nlabel hand(item: str, count: int = 1) { @ui::say(\"${item}:${count}\"); return }\n";
    let src = format!(
        "{decls}label start {{\n    @ui::say(give(\"薬草\", count: 3))\n    call hand(\"鍵\", count: 2)\n    @game::show(text: \"おわり\")\n}}\n"
    );
    let (prog, _) = compile(&[Source::core("main", &src)], &reg, &Default::default())
        .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(
        util::run_all(&mut vm, 10),
        ["薬草x3", "鍵:2", "おわり", "<end>"]
    );

    for call in ["\"ab\".repeat(n: 2)", "assert(cond: true)"] {
        let src = format!("label start {{\n    let c = {call}\n}}\n");
        let d = compile(&[Source::core("main", &src)], &reg, &Default::default()).unwrap_err();
        assert!(
            d.iter().any(|d| d.code.as_str() == "unknown_argument"),
            "{call}: {d:?}"
        );
    }
}

// @spec: label.private-default
#[test]
fn a_label_of_another_module_is_called_only_when_it_is_pub() {
    let reg = registry();
    let main = "use story\nlabel start {\n    call story::open()\n    call story::hidden()\n}\n";
    let story = "pub label open { return }\nlabel hidden { return }\n";
    let d = compile(
        &[Source::core("main", main), Source::core("story", story)],
        &reg,
        &Default::default(),
    )
    .unwrap_err();
    let found: Vec<(u32, &str)> = d.iter().map(|d| (d.line, d.code.as_str())).collect();
    assert_eq!(found, [(4, "private_item")]);
}
