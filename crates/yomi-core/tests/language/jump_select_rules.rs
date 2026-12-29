//! Where `jump` and `select` can be written and what they do on the way (`spec/dsl/script/`, `spec/language/11-stops-fibers/`).

use crate::util::run_all;
use yomi_core::{
    CompileOptions, Diagnostic, Registry, Severity, Source, Sugar, Vm, VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(f64,), ()>("ui::wait").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

const CHAPTER2: &str = "label opening {\n  第二章\n}\n";
const CHAPTER3: &str = "label quiet {\n  end\n}\n\npub label loud {\n  end\n}\n";

fn compile(main: &str) -> Result<yomi_core::Program, Vec<Diagnostic>> {
    let sources = [
        Source::script("main", main),
        Source::script("chapter2", CHAPTER2),
        Source::core("chapter3", CHAPTER3),
    ];
    yomi_core::compile(&sources, &registry(), &CompileOptions::default()).map(|(p, _)| p)
}

fn errors(main: &str) -> Vec<Diagnostic> {
    match compile(main) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect(),
    }
}

fn codes(main: &str) -> Vec<&'static str> {
    errors(main).iter().map(|d| d.code.as_str()).collect()
}

fn texts(main: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile(main).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    run_all(&mut vm, 20)
}

// @spec: jump.where-not jump.other-module
#[test]
fn jump_is_written_in_labels_and_leaves_the_locals_behind() {
    assert_eq!(
        codes("fn f() {\n  jump start\n}\n\nlabel start {\n  end\n}\n"),
        ["not_allowed_in_fn"]
    );
    assert_eq!(
        codes(
            "label box() yields {\n  yield\n}\n\nlabel start {\n  call box() {\n    jump start\n  }\n}\n"
        ),
        ["not_allowed_in_label_block"]
    );
    assert_eq!(
        codes("label start {\n  defer {\n    jump start\n  }\n  end\n}\n"),
        ["not_allowed_in_defer"]
    );
    // A label of a script DSL file is public without `pub`; one of a core file is not
    assert_eq!(
        codes("use chapter2\n\nlabel start {\n  jump chapter2::opening\n}\n"),
        [] as [&str; 0]
    );
    assert_eq!(
        codes("use chapter3\n\nlabel start {\n  jump chapter3::loud\n}\n"),
        [] as [&str; 0]
    );
    assert_eq!(
        codes("use chapter3\n\nlabel start {\n  jump chapter3::quiet\n}\n"),
        ["private_item"]
    );
    assert_eq!(
        codes("label start {\n  jump chapter2::opening\n}\n"),
        ["module_not_imported"]
    );
    let got = errors(
        "label start {\n  let local = 1\n  jump farewell\n}\n\nlabel farewell {\n  ${local}\n}\n",
    );
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].code.as_str(), "unknown_name");
}

// @spec: jump.diverging-arm jump.in-loop jump.runs-defers yield.end
#[test]
fn jump_leaves_loops_and_value_branches_and_runs_the_defers() {
    let main = "save var log: str = \"\"\n\nlabel start {\n  let v: int = if log == \"\" { 5 } else { jump farewell }\n  let w = match Some(v) {\n    Some(n) if n > 9 => n,\n    _ => jump middle,\n  }\n  ここには来ない ${w}\n}\n\nlabel middle {\n  loop {\n    defer {\n      log += \"片付け\"\n    }\n    log += \"ループ・\"\n    jump farewell\n  }\n}\n\nlabel farewell {\n  ${log}\n  return\n}\n";
    assert_eq!(texts(main), ["ループ・片付け", "<end>"]);
}

// @spec: select.not-in-value-block select.prefix-form select.body select.pattern
#[test]
fn select_takes_the_first_wait_that_is_ready_and_binds_its_result() {
    assert_eq!(
        codes(
            "label start {\n  let x = {\n    select {\n      let _ = @ui::wait(1.0) => {}\n    }\n    1\n  }\n  ${x}\n}\n"
        ),
        ["not_allowed_in_value_block"]
    );
    let main = "label worker() -> int {\n  return 7\n}\n\nlabel start {\n  let h = spawn worker()\n  select {\n    let r = join h => 結果は ${r.is_ok()},\n    let () = @ui::wait(2.0) => {\n      時間切れ\n    }\n  }\n}\n";
    assert_eq!(texts(main), ["結果は true", "<end>"]);
}

// @spec: yield.end
#[test]
fn a_return_with_no_caller_ends_the_run() {
    let reg = registry();
    let prog = compile("label start {\n  return\n}\n").unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
}

// @spec: jump.no-old-locals
#[test]
fn a_variable_of_the_label_that_jumped_is_unknown_and_the_diagnostic_names_that_label() {
    let d = errors(
        "label start {\n  let gold = 3\n  jump shop\n}\n\nlabel shop {\n  let a = gold\n  let b = silver\n}\n",
    );
    let found: Vec<_> = d
        .iter()
        .map(|d| (d.code.as_str(), d.arg_str("name"), d.arg_str("jumped_from")))
        .collect();
    assert_eq!(
        found,
        [
            ("unknown_name", Some("gold"), Some("start")),
            ("unknown_name", Some("silver"), None)
        ]
    );
}
