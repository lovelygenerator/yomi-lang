//! Recursive types from the host and the limit on the nesting depth of values (`spec/host/01-execution/` 1.9).

use yomi_core::{
    Ctx, Input, IntoValue, MAX_VALUE_DEPTH, Package, PackageReg, Registry, Vm, VmConfig,
    VmErrorKind, Yield, YomiType,
};

#[derive(YomiType, Clone)]
#[yomi(namespace = "links")]
struct Chain {
    pub next: Option<Box<Chain>>,
}

/// A chain with `links` structs (each one is a `struct` and an `Option`, so it is `2 * links` deep).
fn chain(links: usize) -> Chain {
    let mut c = Chain { next: None };
    for _ in 1..links {
        c = Chain {
            next: Some(Box::new(c)),
        };
    }
    c
}

struct Links;
impl Package for Links {
    const NAME: &'static str = "links";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Chain>();
        reg.query("links::make", |_: &Ctx<Links>, n: i64| chain(n as usize));
        reg.stop::<(), Chain>("links::wait");
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Links>().unwrap();
    r
}

fn run(src: &str) -> Result<Yield, VmErrorKind> {
    let r = registry();
    let prog = compile_script(src, "main", &r).unwrap();
    let mut vm = Vm::new(&prog, &r, VmConfig::default()).unwrap();
    vm.run().map_err(|e| e.kind)
}

// @spec: limit.value-depth
#[test]
fn values_from_commands_are_checked_for_depth() {
    let src =
        |n: u32| format!("use links\n\nlabel start {{\n  let _c = links::make({n})\n  end\n}}\n");
    assert_eq!(run(&src(MAX_VALUE_DEPTH / 2)), Ok(Yield::End));
    assert_eq!(
        run(&src(MAX_VALUE_DEPTH / 2 + 1)),
        Err(VmErrorKind::ValueTooDeep {
            limit: MAX_VALUE_DEPTH
        })
    );
    // Checking a much deeper value does not exhaust the stack
    assert_eq!(
        run(&src(1_000)),
        Err(VmErrorKind::ValueTooDeep {
            limit: MAX_VALUE_DEPTH
        })
    );
}

// @spec: limit.value-depth
#[test]
fn resume_values_are_checked_for_depth_and_leave_the_stop_as_it_was() {
    let r = registry();
    let src = "use links\n\nlabel start {\n  let _c = @links::wait()\n  end\n}\n";
    let prog = compile_script(src, "main", &r).unwrap();
    let mut vm = Vm::new(&prog, &r, VmConfig::default()).unwrap();
    assert!(matches!(vm.run(), Ok(Yield::Stop { .. })));
    let deep = chain(MAX_VALUE_DEPTH as usize).into_value();
    let e = vm.resume(Input::Return(deep)).unwrap_err();
    assert_eq!(
        e.kind,
        VmErrorKind::ValueTooDeep {
            limit: MAX_VALUE_DEPTH
        }
    );
    vm.resume(Input::Return(chain(3).into_value())).unwrap();
    assert_eq!(vm.run().unwrap(), Yield::End);
}

#[test]
fn a_value_at_the_limit_survives_save_and_load() {
    let r = registry();
    let src = "use links\n\nenum L { Nil, Cons(int, L) }\n\nsave var l: L = L::Nil\n\nlabel start {\n  let mut i = 0\n  while i < 63 {\n    l = L::Cons(i, l)\n    i += 1\n  }\n  let _c = @links::wait()\n  end\n}\n";
    let prog = compile_script(src, "main", &r).unwrap();
    let mut vm = Vm::new(&prog, &r, VmConfig::default()).unwrap();
    assert!(matches!(vm.run(), Ok(Yield::Stop { .. })));
    let bytes = vm.save().unwrap();
    let (loaded, _) = Vm::load(&prog, &r, VmConfig::default(), &bytes).unwrap();
    assert_eq!(loaded.save().unwrap(), bytes);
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

// @spec: host-value.value-conversion
#[test]
fn value_converts_as_it_is_inside_other_types() {
    use yomi_core::{FromValue, IntoValue, Value};
    let state = Value::List(vec![Value::Int(1)].into());
    let v = (state.clone(), vec![2_i64, 3]).into_value();
    assert_eq!(
        <(Value, Vec<i64>)>::from_value(&v),
        Some((state, vec![2, 3]))
    );
    assert_eq!(<(Value, Vec<String>)>::from_value(&v), None);
}

// @spec: host-value.display
#[test]
fn display_of_a_value_is_the_notation_of_interpolation() {
    use yomi_core::Value;
    let v = Value::tuple(vec![Value::some(Value::Float(3.0)), Value::Str("a".into())]);
    assert_eq!(v.to_string(), "(Some(3.0), a)");
    assert_eq!(v.to_repl_text(), "(Some(3.0), \"a\")");
}

/// Runs the body of `start`.
fn run_body(items: &str, body: &str, config: VmConfig) -> Result<Yield, VmErrorKind> {
    let r = registry();
    let src = format!("{items}\nlabel start {{\n{body}\n  end\n}}\n");
    let prog = compile_script(&src, "main", &r).unwrap();
    let mut vm = Vm::new(&prog, &r, config).unwrap();
    vm.run().map_err(|e| e.kind)
}

// @spec: limit.iter-depth
#[test]
fn the_steps_of_an_iterator_are_limited_in_depth() {
    let body = |n: u32, step: &str| {
        format!(
            "  let mut it = (0..3).iter()\n  for _ in 0..{n} {{\n    it = it.{step}\n  }}\n  let _n = it.count()"
        )
    };
    let too_deep = VmErrorKind::ValueTooDeep {
        limit: MAX_VALUE_DEPTH,
    };
    for step in ["map(|x| x + 1)", "take(3)", "chain((0..1).iter())"] {
        // The range itself is one level
        let run = |n: u32| run_body("", &body(n, step), VmConfig::default());
        assert_eq!(run(MAX_VALUE_DEPTH - 1), Ok(Yield::End), "{step}");
        assert_eq!(run(MAX_VALUE_DEPTH), Err(too_deep.clone()), "{step}");
        assert_eq!(run(100_000), Err(too_deep.clone()), "{step}");
    }
}

// @spec: limit.size.iter
#[test]
fn an_iterator_that_holds_itself_twice_reaches_the_size_limit() {
    for step in [
        "it.chain(it)",
        "it.zip(it).map(|p| p.0)",
        "[it, it].iter().flat_map(|x| x)",
    ] {
        let body = format!(
            "  let mut it = (0..2).iter()\n  for _ in 0..60 {{\n    it = {step}\n  }}\n  let _n = it.count()"
        );
        let kind = run_body("", &body, VmConfig::default()).unwrap_err();
        assert!(
            matches!(
                kind,
                VmErrorKind::ValueTooLarge | VmErrorKind::ValueTooDeep { .. }
            ),
            "{step}: {kind:?}"
        );
    }
}

// @spec: limit.host-stack
#[test]
fn work_on_the_stack_of_the_host_is_limited_whatever_the_call_depth() {
    let lazy = "fn f(n: int) -> Iter<int> {\n  if n == 0 {\n    return (0..1).iter()\n  }\n  (0..1).iter().flat_map(|x| f(n - 1))\n}\n";
    let nested = "fn g(n: int) -> int {\n  if n == 0 {\n    return 0\n  }\n  (0..1).iter().map(|x| g(n - 1)).fold(0, |a, b| a + b)\n}\n";
    let next = "struct U {\n  n: int,\n}\nimpl Iterator for U {\n  type Item = int\n  fn next(&mut self) -> Option<int> {\n    let u = U { n: self.n - 1 }\n    Some(u.count())\n  }\n}\n";
    // Builds without optimization use several times more stack
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            for depth in [256, 1_000_000] {
                let config = || VmConfig::default().max_call_depth(depth);
                for (items, call) in [
                    (lazy, "f(100000).count()"),
                    (nested, "g(100000)"),
                    (next, "U { n: 100000 }.take(1).count()"),
                ] {
                    assert_eq!(
                        run_body(items, &format!("  let _n = {call}"), config()),
                        Err(VmErrorKind::CallDepthExceeded),
                        "{call} {depth}"
                    );
                }
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn an_error_in_the_next_of_a_script_is_an_error_of_the_run() {
    let items = "struct U {\n  n: int,\n}\nimpl Iterator for U {\n  type Item = int\n  fn next(&mut self) -> Option<int> {\n    Some(1 / self.n)\n  }\n}\n";
    // Many variables in the caller, more than `next` has
    let vars: String = (0..40).map(|i| format!("  let v{i} = {i}\n")).collect();
    let used: Vec<String> = (0..40).map(|i| format!("v{i}")).collect();
    let body = format!(
        "{vars}  let _n = U {{ n: 0 }}.take(1).count()\n  let _all = [{}]",
        used.join(", ")
    );
    let kind = run_body(items, &body, VmConfig::default()).unwrap_err();
    assert_eq!(kind, VmErrorKind::DivisionByZero);
}
