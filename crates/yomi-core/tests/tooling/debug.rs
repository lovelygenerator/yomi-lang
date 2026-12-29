//! Debugging by source line (`spec/host/09-debug.md`).
#![cfg(feature = "dev")]

use std::sync::{Arc, Mutex};

#[cfg(feature = "dev")]
use yomi_core::tools::debug::DebugYield;
use yomi_core::tools::debug::Debugger;
use yomi_core::tools::debug::StepMode;
use yomi_core::{Input, Program, Registry, Sugar, UnitKind, Value, Vm, VmConfig, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

const SCRIPT: &str = "fn double(x: int) -> int {
    let y = x * 2
    return y
}
label start {
    let a = double(3)
    let b = a + 1
    一行目 #one
    二行目 #two
}
";

fn program(reg: &Registry) -> Program {
    compile_script(SCRIPT, "main", reg).unwrap()
}

fn say(vm: &mut Vm, dbg: &mut Debugger) -> DebugYield {
    vm.run_debug(dbg).unwrap()
}

fn resume(vm: &mut Vm) {
    vm.resume(Input::Return(Value::Unit)).unwrap();
}

// @spec: debug-line.event.changed debug-line.after-return step-mode.trace debug-line.event.first debug.line-unit run-debug.stops debug-line.no-event.resume-from-stop
#[test]
fn trace_reports_each_line_once_including_the_return_into_the_caller() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let mut dbg = Debugger::new();
    dbg.set_trace(Some(Box::new(move |e| {
        sink.lock()
            .unwrap()
            .push((e.unit.to_string(), e.line, e.depth));
    })));
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    resume(&mut vm);
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    resume(&mut vm);
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::End)
    ));
    let lines: Vec<(String, u32, usize)> = seen.lock().unwrap().clone();
    let expected = [
        ("start", 6, 0),
        ("double", 2, 1),
        ("double", 3, 1),
        ("start", 6, 0),
        ("start", 7, 0),
        ("start", 8, 0),
        ("start", 9, 0),
        // The implicit end of the label has the line of its header
        ("start", 5, 0),
    ];
    let expected: Vec<(String, u32, usize)> = expected
        .iter()
        .map(|(n, l, d)| (n.to_string(), *l, *d))
        .collect();
    assert_eq!(lines, expected);
}

// @spec: debug-line.pause-before debug-line.no-event.resume-from-pause step-mode.breakpoints debug.stops-at debug-inspect.frame-variables
#[test]
fn a_breakpoint_pauses_before_the_line_and_going_on_does_not_repeat_it() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[7]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert!(vm.is_paused());
    let stack = vm.call_stack().unwrap();
    assert_eq!(stack.len(), 1);
    assert_eq!((stack[0].name.as_str(), stack[0].line), ("start", 7));
    let vars = vm.frame_variables(0).unwrap();
    let a = vars.iter().find(|v| v.name == "a").unwrap();
    assert_eq!(a.value, Value::Int(6));
    // `save`, `snapshot` and `resume` are for stop points only
    assert!(vm.save().is_err());
    assert!(vm.snapshot().is_err());
    assert!(vm.resume(Input::Return(Value::Unit)).is_err());
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
}

// @spec: step-mode.in step-mode.out debug-depth.stepping
#[test]
fn step_in_enters_the_fn_and_step_out_returns_to_the_caller() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[6]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    dbg.set_mode(StepMode::In);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    let stack = vm.call_stack().unwrap();
    assert_eq!(stack.len(), 2);
    assert_eq!(
        (stack[0].name.as_str(), stack[0].kind, stack[0].line),
        ("double", UnitKind::Fn, 2)
    );
    // The outer frame shows the line of the call
    assert_eq!((stack[1].name.as_str(), stack[1].line), ("start", 6));
    let x = vm.frame_variables(0).unwrap();
    assert_eq!(x[0].name, "x");
    assert_eq!(x[0].value, Value::Int(3));
    assert!(vm.frame_variables(9).unwrap().is_empty());
    dbg.set_mode(StepMode::Out);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    let stack = vm.call_stack().unwrap();
    assert_eq!(stack.len(), 1);
    assert_eq!(stack[0].name, "start");
}

// @spec: step-mode.over
#[test]
fn step_over_does_not_enter_the_fn() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[6]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    dbg.set_breakpoints("main", &[]);
    dbg.set_mode(StepMode::Over);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    let stack = vm.call_stack().unwrap();
    assert_eq!(stack.len(), 1);
    // Back in the caller, still on the line of the call (the assignment of the result)
    assert_eq!(stack[0].line, 6);
    dbg.set_mode(StepMode::Over);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert_eq!(vm.call_stack().unwrap()[0].line, 7);
}

// @spec: debug-inspect.call-stack debug-inspect.when step-mode.continue
#[test]
fn call_stack_works_at_a_stop_point_and_the_run_goes_on_afterwards() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    let stack = vm.call_stack().unwrap();
    assert_eq!((stack[0].name.as_str(), stack[0].line), ("start", 8));
    resume(&mut vm);
    // A plain `run` goes on too
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
}

// @spec: run-debug.plain-run
#[test]
fn pausing_in_the_middle_and_going_on_with_run_finishes_the_script() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[2]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    assert!(!vm.is_paused());
}

#[test]
fn a_pause_request_pauses_at_the_next_line() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.pause_handle().request();
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert_eq!(vm.call_stack().unwrap()[0].line, 6);
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
}

// @spec: debug-lines.executable
#[test]
fn breakable_lines_are_the_lines_with_instructions() {
    let reg = registry();
    let p = program(&reg);
    let lines = Debugger::breakable_lines(&p, "main");
    for l in [2, 6, 7, 8, 9] {
        assert!(lines.contains(&l), "{lines:?}");
    }
    assert!(!lines.contains(&4) && !lines.contains(&10), "{lines:?}");
    assert!(lines.windows(2).all(|w| w[0] < w[1]));
    assert!(Debugger::breakable_lines(&p, "nope").is_empty());
}

// @spec: run-debug.limits
#[test]
fn the_cost_limit_still_applies_in_a_debug_run() {
    let reg = registry();
    let p = compile_script(
        "label start {\n    while true {\n        let x = 1\n    }\n}\n",
        "main",
        &reg,
    )
    .unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default().max_cost_per_run(Some(1000))).unwrap();
    let mut dbg = Debugger::new();
    let err = vm.run_debug(&mut dbg).unwrap_err();
    assert_eq!(err.kind.code(), "cost_limit_exceeded");
}

#[test]
fn restore_forgets_the_last_line() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    let snap = vm.snapshot().unwrap();
    resume(&mut vm);
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    vm.restore(&snap).unwrap();
    // After the restore, the line of the stop point is reported again
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    dbg.set_trace(Some(Box::new(move |e| sink.lock().unwrap().push(e.line))));
    resume(&mut vm);
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    assert_eq!(seen.lock().unwrap().first(), Some(&9));
}

// @spec: debug-set.variables
#[test]
fn a_local_variable_can_be_written_while_paused_and_the_script_uses_it() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[2]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    vm.set_frame_variable(0, "x", Value::Int(10)).unwrap();
    assert_eq!(vm.frame_variables(0).unwrap()[0].value, Value::Int(10));
    // A write to a frame further out
    vm.set_frame_variable(1, "a", Value::Int(5)).unwrap();
    assert_eq!(
        vm.frame_variables(1)
            .unwrap()
            .iter()
            .find(|v| v.name == "a")
            .unwrap()
            .value,
        Value::Int(5)
    );
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    let vars = vm.frame_variables(0).unwrap();
    let get = |n: &str| vars.iter().find(|v| v.name == n).unwrap().value.clone();
    assert_eq!(get("a"), Value::Int(20));
    assert_eq!(get("b"), Value::Int(21));
}

// @spec: debug-set.misuse
#[test]
fn writing_a_variable_checks_the_state_the_name_and_the_type() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    // Not paused yet
    assert!(vm.set_frame_variable(0, "x", Value::Int(1)).is_err());
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[2]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert!(vm.set_frame_variable(0, "nope", Value::Int(1)).is_err());
    assert!(vm.set_frame_variable(9, "x", Value::Int(1)).is_err());
    assert!(vm.set_frame_variable(0, "x", Value::Bool(true)).is_err());
    assert!(
        vm.set_frame_variable(0, "x", Value::Float(f64::NAN))
            .is_err()
    );
    // Nothing changed
    assert_eq!(vm.frame_variables(0).unwrap()[0].value, Value::Int(3));
}

// @spec: debug-eval.environment debug-eval.on-copy debug-eval.result
#[test]
fn an_expression_is_evaluated_in_the_environment_of_a_frame_without_changing_the_vm() {
    use yomi_core::tools::repl::EvalError;
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    // Not stopped yet
    assert!(matches!(vm.evaluate(0, "1"), Err(EvalError::Misuse(_))));
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[2]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    let x = vm.frame_variables(0).unwrap()[0].value.clone();
    let Value::Int(x) = x else { panic!("int") };
    assert_eq!(vm.evaluate(0, "x + 1").unwrap().value, Value::Int(x + 1));
    assert!(vm.evaluate(0, "[x, x + 1]").is_ok());
    // Another frame
    assert!(vm.evaluate(1, "a").is_ok());
    assert!(matches!(vm.evaluate(99, "1"), Err(EvalError::Misuse(_))));
    assert!(matches!(vm.evaluate(0, "nope"), Err(EvalError::Invalid(_))));
    assert!(matches!(
        vm.evaluate(0, "let q = 1"),
        Err(EvalError::NotExpression)
    ));
    // The VM is unchanged and goes on as before
    assert_eq!(vm.frame_variables(0).unwrap()[0].value, Value::Int(x));
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
}

// @spec: debug-eval.cached
#[test]
fn a_cached_expression_gives_the_same_value_and_follows_the_variables() {
    use yomi_core::tools::repl::EvalCache;
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[2]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    let mut cache = EvalCache::new();
    let first = vm.evaluate_cached(&mut cache, 0, "x * 10").unwrap();
    let again = vm.evaluate_cached(&mut cache, 0, "x * 10").unwrap();
    assert_eq!(first, again);
    // A changed variable gives a new value from the same compiled expression
    vm.set_frame_variable(0, "x", Value::Int(7)).unwrap();
    assert_eq!(
        vm.evaluate_cached(&mut cache, 0, "x * 10").unwrap().value,
        Value::Int(70)
    );
    // The same text in another frame is another expression
    assert!(vm.evaluate_cached(&mut cache, 1, "x * 10").is_err());
    assert!(vm.evaluate_cached(&mut cache, 1, "a * 10").is_ok());
    // The uncached evaluation agrees
    assert_eq!(vm.evaluate(0, "x * 10").unwrap().value, Value::Int(70));
}

const FAILING: &str = "fn share(total: int, people: int) -> int {
    let each = total / people
    return each
}
label start {
    let gold = 120
    最初の行 #first
    let n = share(gold, 0)
    届かない行
}
";

// @spec: debug-after-error.inspect debug-after-error.set run-debug.runtime-error debug-after-error.evaluate debug-after-error.recover
#[test]
fn after_a_runtime_error_the_place_of_the_error_can_be_inspected_but_not_changed() {
    let reg = registry();
    let options = yomi_core::CompileOptions::default().keep_variables(true);
    let (p, _) = yomi_core::compile(
        &[yomi_core::Source::script("main", FAILING)],
        &reg,
        &options,
    )
    .unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let snap = vm.snapshot().unwrap();
    resume(&mut vm);
    let mut dbg = Debugger::new();
    let e = vm.run_debug(&mut dbg).unwrap_err();
    assert_eq!(e.kind.code(), "division_by_zero");

    let stack = vm.call_stack().unwrap();
    let places: Vec<(String, u32)> = stack.iter().map(|f| (f.name.clone(), f.line)).collect();
    assert_eq!(places, [("share".to_string(), 2), ("start".to_string(), 8)]);
    let names: Vec<String> = vm
        .frame_variables(0)
        .unwrap()
        .into_iter()
        .map(|v| format!("{}={}", v.name, v.value.to_repl_text()))
        .collect();
    assert!(names.contains(&"total=120".to_string()), "{names:?}");
    assert!(names.contains(&"people=0".to_string()), "{names:?}");
    assert_eq!(vm.evaluate(1, "gold + 1").unwrap().value, Value::Int(121));

    let poisoned = |e: yomi_core::VmError| e.kind.code() == "poisoned";
    assert!(poisoned(
        vm.set_frame_variable(0, "people", Value::Int(1))
            .unwrap_err()
    ));
    assert!(poisoned(vm.run().unwrap_err()));

    vm.restore(&snap).unwrap();
    assert!(vm.is_stopped());
}

const YIELDS: &str = "label around() yields {
    let k = 1
    yield
    let z = k
}
label start {
    let a = 1
    call around() {
        let b = a + 1
    }
    let c = 3
}
";

#[test]
fn step_in_at_yield_enters_the_block_and_step_over_goes_past_it() {
    let reg = registry();
    let p = compile_script(YIELDS, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[3]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    dbg.set_breakpoints("main", &[]);
    dbg.set_mode(StepMode::In);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    let stack = vm.call_stack().unwrap();
    let names: Vec<(&str, u32)> = stack.iter().map(|f| (f.name.as_str(), f.line)).collect();
    assert_eq!(names, [("start", 9), ("around", 3), ("start", 8)]);
    assert!(vm.frame_variables(0).unwrap().iter().any(|v| v.name == "a"));
    // Over the end of the block: back in the label after `yield`
    dbg.set_mode(StepMode::Over);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert_eq!(vm.call_stack().unwrap()[0].line, 4);
    // Over the `yield` line from the start: the block runs without stopping
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    dbg.set_breakpoints("main", &[3]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    dbg.set_breakpoints("main", &[]);
    dbg.set_mode(StepMode::Over);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert_eq!(vm.call_stack().unwrap()[0].line, 4);
}

/// Everything the debugger shows of one run: each line event, and at each pause the call stack and the variables of every
/// frame.
fn debug_view(source: &str, breakpoints: &[u32], modes: &[StepMode]) -> Vec<String> {
    let reg = registry();
    let p = compile_script(source, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let mut dbg = Debugger::new();
    dbg.set_trace(Some(Box::new(move |e| {
        sink.lock()
            .unwrap()
            .push(format!("line {} {} {}", e.unit, e.line, e.depth));
    })));
    dbg.set_breakpoints("main", breakpoints);
    let mut modes = modes.iter();
    loop {
        match vm.run_debug(&mut dbg).unwrap() {
            DebugYield::Paused => {
                let mut out = seen.lock().unwrap();
                for (i, f) in vm.call_stack().unwrap().iter().enumerate() {
                    let vars: Vec<String> = vm
                        .frame_variables(i)
                        .unwrap()
                        .iter()
                        .map(|v| format!("{}={:?}", v.name, v.value))
                        .collect();
                    out.push(format!("frame {} {} {:?}", f.name, f.line, vars));
                }
                dbg.set_mode(modes.next().copied().unwrap_or(StepMode::Continue));
            }
            DebugYield::Stop(Yield::Stop { .. }) => resume(&mut vm),
            _ => break,
        }
    }
    seen.lock().unwrap().clone()
}

// @spec: debug-depth.inlined
#[test]
fn an_expanded_fn_looks_the_same_as_a_called_one_in_the_debugger() {
    // `==` of two variables may run `eq` of an `impl`, so the second `double` is called instead of expanded
    let expanded = SCRIPT.replace("let y = x * 2", "let y = if x < x { 0 } else { x * 2 }");
    let called = SCRIPT.replace("let y = x * 2", "let y = if x == x { x * 2 } else { 0 }");
    assert_ne!(expanded, SCRIPT);
    for (bps, modes) in [
        (&[2][..], &[StepMode::In, StepMode::In, StepMode::In][..]),
        (&[6], &[StepMode::In, StepMode::Over, StepMode::Over]),
        (&[3], &[StepMode::Out]),
        (&[6], &[StepMode::Over]),
    ] {
        assert_eq!(
            debug_view(&expanded, bps, modes),
            debug_view(&called, bps, modes)
        );
    }
}

/// Test helper: compiles one script module, with the warnings.
fn compile_script_with_warnings(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<(yomi_core::Program, Vec<yomi_core::Diagnostic>), Vec<yomi_core::Diagnostic>> {
    yomi_core::compile(
        &[yomi_core::Source::script(module, source)],
        registry,
        &yomi_core::CompileOptions::default(),
    )
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}

#[test]
fn a_mut_parameter_shows_the_value_of_the_place_it_refers_to() {
    let reg = registry();
    let src = "fn bump(n: &mut int) {\n    n += 1\n    n += 1\n}\nlabel start {\n    let mut a = 10\n    @bump(&mut a)\n    終わり\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[3]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    let n = vm.frame_variables(0).unwrap();
    assert_eq!((n[0].name.as_str(), &n[0].value), ("n", &Value::Int(11)));
    let a = vm.frame_variables(1).unwrap();
    assert_eq!((a[0].name.as_str(), &a[0].value), ("a", &Value::Int(11)));
    vm.set_frame_variable(0, "n", Value::Int(40)).unwrap();
    assert_eq!(vm.frame_variables(1).unwrap()[0].value, Value::Int(40));
    dbg.set_breakpoints("main", &[]);
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    assert_eq!(vm.frame_variables(0).unwrap()[0].value, Value::Int(41));
}

#[test]
fn a_mut_parameter_of_an_expanded_call_shows_and_writes_an_element() {
    let reg = registry();
    let src = "fn bump(n: &mut int) {\n    n += 1\n    n += 1\n}\nlabel start {\n    let mut xs = [10, 20]\n    @bump(&mut xs[1])\n    終わり\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[3]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    let n = vm.frame_variables(0).unwrap();
    assert_eq!((n[0].name.as_str(), &n[0].value), ("n", &Value::Int(21)));
    vm.set_frame_variable(0, "n", Value::Int(40)).unwrap();
    let xs = vm.frame_variables(1).unwrap();
    assert_eq!(
        xs[0].value,
        Value::List(vec![Value::Int(10), Value::Int(40)].into())
    );
    dbg.set_breakpoints("main", &[]);
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    assert_eq!(
        vm.frame_variables(0).unwrap()[0].value,
        Value::List(vec![Value::Int(10), Value::Int(41)].into())
    );
}

/// Records the labels entered and pauses at the ones in `pause`.
struct Enters {
    seen: Vec<(String, usize)>,
    pause: Vec<&'static str>,
}

impl yomi_core::tools::debug::DebugHook for Enters {
    fn on_line(
        &mut self,
        _: &yomi_core::tools::debug::LineEvent<'_>,
    ) -> yomi_core::tools::debug::HookAction {
        yomi_core::tools::debug::HookAction::Continue
    }

    fn on_enter(
        &mut self,
        e: &yomi_core::tools::debug::EnterEvent<'_>,
    ) -> yomi_core::tools::debug::HookAction {
        self.seen
            .push((format!("{}::{}", e.module, e.label), e.depth));
        if self.pause.contains(&e.label) {
            yomi_core::tools::debug::HookAction::Pause
        } else {
            yomi_core::tools::debug::HookAction::Continue
        }
    }
}

const ENTERS: &str = "label start {
    let mut n = 0
    while n < 2 {
        n += 1
    }
    call helper(n)
    let f = spawn worker()
    f.join()
    jump finish
}
label helper(k: int) {
    let x = k
}
label worker {
    let y = 1
}
label finish {
    終わり #end
}
";

// @spec: debug-entry.pause debug-depth.jump debug.hook-decides
#[test]
fn entering_a_label_is_told_once_per_entry_and_can_pause() {
    let reg = registry();
    let p = compile_script(ENTERS, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut hook = Enters {
        seen: Vec::new(),
        pause: vec!["helper"],
    };
    assert_eq!(vm.run_debug(&mut hook).unwrap(), DebugYield::Paused);
    // Paused before the first instruction of `helper`, with its parameter set
    assert_eq!(vm.call_stack().unwrap()[0].name, "helper");
    let k = vm.frame_variables(0).unwrap();
    assert_eq!(k[0].value, Value::Int(2));
    assert!(matches!(
        vm.run_debug(&mut hook).unwrap(),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    assert_eq!(vm.label_name(), "finish");
    let names: Vec<(&str, usize)> = hook.seen.iter().map(|(n, d)| (n.as_str(), *d)).collect();
    assert_eq!(
        names,
        [
            ("main::start", 0),
            ("main::helper", 1),
            ("main::worker", 0),
            ("main::finish", 0),
        ]
    );
}

// @spec: step-mode.resets step-mode.stop-line step-mode.base-depth run-debug.like-run debug-after-error.misuse
#[test]
fn a_step_is_one_pause_and_a_stop_point_on_the_line_comes_next() {
    let reg = registry();
    let p = program(&reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    // Before any pause, `In` pauses at the first line
    dbg.set_mode(StepMode::In);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert_eq!(vm.call_stack().unwrap()[0].line, 6);

    // The step is over: the next run goes to the breakpoint, not to the next line
    dbg.set_breakpoints("main", &[8]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert_eq!(vm.call_stack().unwrap()[0].line, 8);
    // Going on from the line of a stop point gives the stop point
    dbg.set_breakpoints("main", &[]);
    dbg.set_mode(StepMode::Over);
    let DebugYield::Stop(Yield::Stop { args, .. }) = say(&mut vm, &mut dbg) else {
        panic!("the stop point of line 8");
    };
    assert_eq!(args, [Value::Str("一行目".into())]);

    // Like `run`, it cannot be called while a stop point waits
    let before = vm.save().unwrap();
    let e = vm.run_debug(&mut dbg).unwrap_err();
    assert_eq!(e.kind.code(), "already_stopped");
    assert_eq!(vm.save().unwrap(), before);
    resume(&mut vm);
    // The step that met the stop point ends at the next line
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert_eq!(vm.call_stack().unwrap()[0].line, 9);
}

// @spec: debug-reload.when debug-reload.breakpoints debug-line.repeat-in-line
#[test]
fn reload_waits_for_a_stop_point_and_keeps_the_breakpoints() {
    let reg = registry();
    let src = "label start {\n    let mut n = 0\n    while n < 3 { n += 1 }\n    一 #one\n    let m = n\n    二 #two\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let mut dbg = Debugger::new();
    dbg.set_trace(Some(Box::new(move |e| sink.lock().unwrap().push(e.line))));
    dbg.set_breakpoints("main", &[3, 5]);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert!(vm.reload(&p).is_err());
    assert!(matches!(
        say(&mut vm, &mut dbg),
        DebugYield::Stop(Yield::Stop { .. })
    ));
    // The loop written on one line is one line event
    assert_eq!(*seen.lock().unwrap(), [2, 3, 4]);

    let (mut vm, _) = vm.reload(&p).unwrap();
    resume(&mut vm);
    assert_eq!(say(&mut vm, &mut dbg), DebugYield::Paused);
    assert_eq!(vm.call_stack().unwrap()[0].line, 5);
}

// @spec: debug-eval.module debug-eval.in-label
#[test]
fn an_expression_is_evaluated_in_a_module_or_with_the_parameters_of_a_label() {
    use yomi_core::tools::repl::{EvalCache, LabelScope};
    let reg = registry();
    let src = "save var gold: int = 5\nfn twice(n: int) -> int { n * 2 }\nlabel buy(price: int) {\n    let left = gold - price\n    @ui::say(\"${left}\")\n}\nlabel start {\n    call buy(2)\n}\n";
    let p = yomi_core::compile(
        &[yomi_core::Source::core("main", src)],
        &reg,
        &Default::default(),
    )
    .unwrap()
    .0;
    let vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut cache = EvalCache::new();
    let value = vm
        .evaluate_module(&mut cache, "main", "twice(gold) + 1")
        .unwrap()
        .value;
    assert_eq!(value, Value::Int(11));
    assert!(vm.evaluate_module(&mut cache, "main", "price").is_err());
    let typed = vm
        .evaluate_in_label(&mut cache, "main", "buy", LabelScope::Params, "price > 0")
        .unwrap();
    assert_eq!(typed.ty, yomi_core::Ty::Bool);
}

// @spec: debug-inspect.fibers
#[test]
fn a_breakpoint_pauses_in_any_flow_and_the_stack_of_another_flow_can_be_read() {
    let src = "label worker(n: int) {\n    let twice = n * 2\n    はたらく ${twice} #w\n}\nlabel start {\n    let h = spawn worker(2)\n    まつ #m\n    let _ = h.join()\n}\n";
    let reg = registry();
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut dbg = Debugger::new();
    dbg.set_breakpoints("main", &[3]);
    let mut paused = false;
    loop {
        match vm.run_debug(&mut dbg).unwrap() {
            DebugYield::Paused => {
                paused = true;
                // The stack and the variables are those of the flow that paused
                let stack = vm.call_stack().unwrap();
                assert_eq!((stack[0].name.as_str(), stack[0].line), ("worker", 3));
                let vars = vm.frame_variables(0).unwrap();
                assert_eq!(vars[0].value, Value::Int(2));
                let main = vm.call_stack_of(yomi_core::FiberId::MAIN).unwrap();
                assert_eq!(main[0].name, "start");
                assert!(vm.call_stack_of(yomi_core::FiberId::new(9)).is_err());
            }
            DebugYield::Stop(Yield::Stop { .. }) => resume(&mut vm),
            _ => break,
        }
    }
    assert!(paused);
}

/// Records the line of every line event.
struct Lines(Vec<u32>);

impl yomi_core::tools::debug::DebugHook for Lines {
    fn on_line(
        &mut self,
        e: &yomi_core::tools::debug::LineEvent<'_>,
    ) -> yomi_core::tools::debug::HookAction {
        self.0.push(e.line);
        yomi_core::tools::debug::HookAction::Continue
    }
}

// @spec: debug-line.no-line-instructions
#[test]
fn the_instructions_the_compiler_adds_give_no_line_event() {
    // A `for`, a `defer`, a contract and an interpolation all make instructions without a line
    let src = "#[ensures(|r| r >= 0)]
fn total(xs: list<int>) -> int {
    let mut sum = 0
    for x in xs {
        sum += x
    }
    return sum
}
label start {
    defer {
        let _done = 1
    }
    let t = total([1, 2, 3])
    合計は ${t} #sum
}
";
    let reg = registry();
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut hook = Lines(Vec::new());
    loop {
        match vm.run_debug(&mut hook).unwrap() {
            DebugYield::Stop(Yield::Stop { .. }) => resume(&mut vm),
            DebugYield::Stop(_) => break,
            other => panic!("the hook never pauses: {other:?}"),
        }
    }
    assert!(hook.0.len() > 10, "{:?}", hook.0);
    assert!(hook.0.iter().all(|l| (1..=15).contains(l)), "{:?}", hook.0);
}
