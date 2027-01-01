//! REPL tests (checks of `apply` that cannot be triggered by normal use).

use crate::prelude::*;

use super::*;
use crate::compile::compile_script;
use crate::host::registry::Registry;
use crate::vm::{Input, Vm, VmConfig, Yield};

const SRC: &str = "save var favor: int = 3\nsave var items: list<int> = [1]\n\
label start {\n  let n = 5\n  \\あ${favor / n}\n}\n";

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(crate::Sugar::Plain, "ui::say").unwrap();
    r
}

fn global_index(vm: &Vm<'_>, name: &str) -> usize {
    vm.program_ref()
        .globals
        .iter()
        .position(|g| g.name == name)
        .unwrap()
}

/// Calls `apply` with a copy where `favor` is rewritten to `value`.
fn apply_with(config: VmConfig, value: Value) -> (Result<Applied, ApplyError>, Vec<u8>, Vec<u8>) {
    let reg = registry();
    let prog = compile_script(SRC, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, config).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let mut repl = Repl::attach(&vm).unwrap();
    let i = global_index(&repl.core.vm, "favor");
    repl.core.vm.set_global(i, value);
    let before = vm.save().unwrap();
    let r = repl.apply(&mut vm);
    (r, before, vm.save().unwrap())
}

#[test]
fn apply_rejects_mismatched_types_and_keeps_script() {
    let (r, before, after) = apply_with(VmConfig::default(), Value::Str("x".into()));
    match r {
        Err(ApplyError::Invalid { name, reason }) => {
            assert_eq!(name.name, "favor");
            assert_eq!(reason, ApplyInvalid::Type);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(before, after);
}

#[test]
fn apply_rejects_too_large_values_and_keeps_script() {
    let big = Value::List((0..1000).map(Value::Int).collect::<Vec<_>>().into());
    let reg = registry();
    let prog = compile_script(SRC, "main", &reg).unwrap();
    let cfg = VmConfig::default().max_value_bytes(64);
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    vm.run().unwrap();
    let mut repl = Repl::attach(&vm).unwrap();
    let i = global_index(&repl.core.vm, "items");
    repl.core.vm.set_global(i, big);
    let before = vm.save().unwrap();
    match repl.apply(&mut vm) {
        Err(ApplyError::Invalid { name, reason }) => {
            assert_eq!(name.name, "items");
            assert_eq!(reason, ApplyInvalid::ValueTooLarge);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(vm.save().unwrap(), before);
}

#[test]
fn apply_rejects_total_over_limit_as_memory_limit() {
    let big = Value::List((0..200).map(Value::Int).collect::<Vec<_>>().into());
    let reg = registry();
    let prog = compile_script(SRC, "main", &reg).unwrap();
    let cfg = VmConfig::default().max_total_bytes(Some(400));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    vm.run().unwrap();
    let mut repl = Repl::attach(&vm).unwrap();
    let i = global_index(&repl.core.vm, "items");
    repl.core.vm.set_global(i, big);
    let before = vm.save().unwrap();
    match repl.apply(&mut vm) {
        Err(ApplyError::Invalid { reason, .. }) => assert_eq!(reason, ApplyInvalid::MemoryLimit),
        other => panic!("{other:?}"),
    }
    assert_eq!(vm.save().unwrap(), before);
}

#[test]
fn apply_rejects_too_deep_values_as_not_savable() {
    let mut v = Value::Int(1);
    for _ in 0..200 {
        v = Value::List(vec![v].into());
    }
    let reg = registry();
    let prog = compile_script(
        "save var deep: list<int> = [1]\nlabel start {\n  \\あ\n}\n",
        "main",
        &reg,
    )
    .unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let mut repl = Repl::attach(&vm).unwrap();
    let i = global_index(&repl.core.vm, "deep");
    repl.core.vm.set_global(i, v);
    let before = vm.save().unwrap();
    match repl.apply(&mut vm) {
        // Type checking may fail first (either way, the script is unchanged)
        Err(ApplyError::Invalid { reason, .. }) => {
            assert!(matches!(
                reason,
                ApplyInvalid::Type | ApplyInvalid::NotSavable
            ));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(vm.save().unwrap(), before);
}

#[test]
fn script_continues_normally_after_successful_apply() {
    let (r, _, _) = apply_with(VmConfig::default(), Value::Int(6));
    let applied = r.unwrap();
    assert_eq!(applied.variables.len(), 1);
    let reg = registry();
    let prog = compile_script(SRC, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
}

const INC_SRC: &str = "struct Pt { x: int, y: int }\nenum Mood { Calm, Angry }\nsave var gold: int = 10\n\
fn double(n: int) -> int {\n  return n * 2\n}\n\
fn helper(n: int) -> int {\n  let xs = [1, 2, 3].map(|a| a + n)\n  return xs.len()\n}\n\
label start {\n  let p = Pt { x: 1, y: 2 }\n  let m = Mood::Calm\n  \\あ${double(gold)}\n  \\い${helper(2)}\n}\n";

/// Compiles `expr` on top of `INC_SRC` with and without the base program's code, runs both, and checks that the values and
/// types are the same and that the base program's code is kept as it was.
fn incremental_matches_full(expr: &str) {
    let reg = registry();
    let prog = compile_script(INC_SRC, "main", &reg).unwrap();
    let asts = parse_program(&prog);
    let ast = InputAst::Expr(parse_expr_line(expr, REPL_MODULE, 1).unwrap());
    let vars = vec![ReplVar {
        name: "k".to_string(),
        ty: Ty::Int,
        kind: VarKind::StopLocal,
    }];
    let rc = |incremental| ReplCompile {
        cur_module: Some("main"),
        decls: &[],
        vars: &vars,
        input: &ast,
        quiet: true,
        incremental,
        kind: crate::SourceKind::Script,
    };
    let full = rc(None);
    let inc = rc(Some(Incremental {
        base: &prog,
        asts: &asts,
        declined: core::cell::Cell::new(false),
    }));
    let (p_full, o_full, _) = compile_repl(&prog, &reg, &full).unwrap();
    let (p_inc, o_inc, _) = compile_repl(&prog, &reg, &inc).unwrap();
    assert!(
        !inc.incremental.as_ref().unwrap().declined.get(),
        "{expr}: the incremental compile_script was declined"
    );
    assert_eq!(o_inc.input_ty, o_full.input_ty, "{expr}");
    assert_eq!(p_inc.labels[..prog.labels.len()], prog.labels[..], "{expr}");
    assert_eq!(p_inc.globals, p_full.globals, "{expr}");
    assert_eq!(p_inc.types, p_full.types, "{expr}");
    let vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let run = |p: Program, label: usize| {
        let mut run = vm.fork();
        run.set_program(ProgRef::shared(Arc::new(p)), Some((1, 0)))
            .unwrap();
        run.set_global(prog.globals.len(), Value::Int(4));
        run.begin_input(label);
        run.run().unwrap();
        run.stack_top()
    };
    let v_full = run(p_full, o_full.input_label);
    let v_inc = run(p_inc, o_inc.input_label);
    assert!(v_full.is_some(), "{expr}");
    assert_eq!(v_inc, v_full, "{expr}");
}

#[test]
fn incremental_compile_agrees_with_full_compile() {
    for expr in [
        "k + 1",
        "gold * 2",
        "double(k)",
        "helper(k)",
        "[1, 2, 3].map(|a| a + k).len()",
        "[1, 2, 3].filter(|a| a > k).len()",
        "[4, 5].map(|a| a * 2).len() + helper(1)",
        "Pt { x: k, y: 1 }.x",
        "Mood::Angry == Mood::Calm",
        "k + 2 * 3",
        "k > 3",
    ] {
        incremental_matches_full(expr);
    }
}

#[test]
fn incremental_compile_is_declined_for_a_position_literal() {
    let reg = registry();
    let prog = compile_script(INC_SRC, "main", &reg).unwrap();
    let asts = parse_program(&prog);
    let ast = InputAst::Expr(parse_expr_line("visited(\"main::start\")", REPL_MODULE, 1).unwrap());
    let inc = Incremental {
        base: &prog,
        asts: &asts,
        declined: core::cell::Cell::new(false),
    };
    let rc = ReplCompile {
        cur_module: Some("main"),
        decls: &[],
        vars: &[],
        input: &ast,
        quiet: true,
        incremental: Some(inc),
        kind: crate::SourceKind::Script,
    };
    // It falls back to the full compile_script and still gives a program
    let (program, outcome, _) = compile_repl(&prog, &reg, &rc).unwrap();
    assert!(rc.incremental.as_ref().unwrap().declined.get());
    assert_eq!(outcome.input_ty, Some(Ty::Bool));
    assert_eq!(program.labels.len(), prog.labels.len() + 1);
}
