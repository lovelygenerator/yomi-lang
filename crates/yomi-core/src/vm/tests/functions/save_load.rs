//! Save, load and rollback

use super::*;

#[test]
fn fn_locals_are_not_saved_and_fn_frames_are_empty_at_stop_points() {
    let src = "fn f(x: int) -> int {\n  let t = x * 2\n  return t\n}\nsave var v: int = 0\nlabel start {\n  v = f(4)\n  一 #a\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    // At a stop point there are no `fn` frames (the list of variables does not show `fn` local variables either)
    assert!(vm.fn_frames.is_empty() && vm.cur_fn.is_none());
    let names: Vec<_> = vm.variables().into_iter().map(|v| v.name).collect();
    assert_eq!(names, ["v"]);
    let bytes = vm.save().unwrap();
    let (vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(var(&vm2, "v"), Value::Int(8));
    // Adding `fn` does not change the save format version
    assert_eq!(&bytes[4..6], &crate::vm::save::FORMAT_VERSION.to_le_bytes());
}
