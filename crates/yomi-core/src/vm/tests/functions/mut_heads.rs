//! `&mut place` at the head of `for`, `if let`, `while let` and `match`: the names are the parts of the place.

use super::*;

#[test]
fn sizes_of_variables_follow_the_changes_inside_contents() {
    // Growing a string inside an `enum` in a `list` is counted in the limits
    let src = "enum S { T(str) }\nsave var xs: list<S> = [S::T(\"\")]\nlabel start {\n  for s in &mut xs {\n    if let S::T(t) = &mut s {\n      for _ in 0..200 { t.push_str(\"0123456789\") }\n    }\n  }\n  a\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let cfg = VmConfig {
        max_value_bytes: 1000,
        ..VmConfig::default()
    };
    let e = Vm::new(&prog, &reg, cfg).unwrap().run().unwrap_err();
    assert_eq!(e.kind, VmErrorKind::ValueTooLarge);
    // The sizes held by the values stay right: saving and loading agree with them
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(vm.globals[0].approx_bytes(), vm2.globals[0].approx_bytes());
    assert_eq!(vm.total, vm2.recount_total());
}
