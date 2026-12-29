//! Fibers: loads with a changed script (flows that start again, are cancelled or go on).

use super::*;

/// Runs to the end, saving and loading at every stop point; the bodies shown after each load.
fn trace_loading_each(src: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    while let Yield::Stop { .. } = vm.run().unwrap() {
        let bytes = vm.save().unwrap();
        vm = Vm::load(&prog, &reg, VmConfig::default(), &bytes)
            .unwrap()
            .0;
        let Some(Yield::Stop { args, .. }) = vm.current() else {
            panic!("止まっている");
        };
        out.push(args[0].to_text());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    out
}

// @spec: load.args-rebuilt.side-effects
#[test]
fn a_value_changed_inside_the_arguments_only_is_computed_again() {
    let src = "label start {\n  let a = 1\n  @ui::say(if a > 0 {\n    let mut q = [1, 2]\n    q.push(a)\n    \"${q}\"\n  } else {\n    \"x\"\n  })\n}\n";
    let prog = compile_ok(src);
    let start = prog.labels.iter().find(|l| l.name == "start").unwrap();
    assert!(start.stops.iter().all(|s| !s.fn_args));
    assert_eq!(trace_loading_each(src), bodies(src));
}
