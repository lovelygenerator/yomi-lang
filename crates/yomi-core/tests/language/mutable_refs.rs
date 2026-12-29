//! Parameters that rewrite the caller's place (`&mut`): `fn`s, trait methods, built-in methods and host commands.

use yomi_core::{
    CommandError, CompileOptions, Ctx, DiagCode, Diagnostic, Input, Mut, Package, PackageReg,
    Program, Registry, Severity, Source, Value, Vm, VmConfig, VmErrorKind, Yield,
};

struct Counter;
impl Package for Counter {
    const NAME: &'static str = "counter";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("counter::bump", |_: &Ctx<Counter>, n: Mut<i64>, by: i64| {
            *n.borrow_mut() += by;
        });
        reg.query("counter::take", |_: &Ctx<Counter>, xs: Mut<Vec<i64>>| {
            xs.borrow_mut().pop().unwrap_or(-1)
        });
        reg.query("counter::fail", |_: &Ctx<Counter>, n: Mut<i64>| {
            *n.borrow_mut() = 99;
            Err::<(), _>(CommandError::with_code("counter.fail", []))
        });
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.package::<Counter>().unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    )
}

fn run(src: &str) -> Result<Vec<String>, VmErrorKind> {
    let reg = registry();
    let (p, _) = compile(src, &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().map_err(|e| e.kind)? {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => return Ok(out),
        }
    }
}

fn errors(src: &str) -> Vec<DiagCode> {
    match compile(src, &registry()) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect(),
    }
}

const PRELUDE: &str = "use counter\nstruct Hero {\n    hp: int,\n    bag: list<int>,\n}\nfn hit(h: &mut Hero, n: int) {\n    h.hp -= n\n}\nfn add(xs: &mut list<int>, x: int) -> int {\n    xs.push(x)\n    return xs.len()\n}\n";

fn said(body: &str) -> Vec<String> {
    run(&format!("{PRELUDE}label start {{\n{body}\n    end\n}}\n")).unwrap()
}

// @spec: mut-ref.meaning mut-ref.places
#[test]
fn a_fn_rewrites_the_callers_variable_field_and_element() {
    assert_eq!(
        said(
            "    let mut h = Hero { hp: 10, bag: [] }\n    @hit(&mut h, 3)\n    @h.hit(2)\n    let n = add(&mut h.bag, 7)\n    let mut hs = [h, h]\n    @hit(&mut hs[1], 4)\n    @ui::say(\"${h.hp} ${h.bag} ${n} ${hs[0].hp} ${hs[1].hp}\")"
        ),
        ["5 [7] 1 5 1"]
    );
}

#[test]
fn reads_in_other_arguments_happen_before_the_call() {
    assert_eq!(
        said(
            "    let mut xs = [1]\n    let n = add(&mut xs, xs.len())\n    @ui::say(\"${xs} ${n}\")"
        ),
        ["[1, 1] 2"]
    );
}

#[test]
fn writes_are_visible_in_the_callers_place_at_once_and_kept_after_an_error() {
    let src = format!(
        "{PRELUDE}save var g: Hero = Hero {{ hp: 1, bag: [] }}\nfn peek(h: &mut Hero) -> int {{\n    h.hp = 50\n    return g.hp\n}}\nfn boom(h: &mut Hero) {{\n    h.hp = 7\n    let x = h.bag[3]\n}}\nlabel start {{\n    let seen = peek(&mut g)\n    @ui::say(\"${{seen}}\")\n    @boom(&mut g)\n    end\n}}\n"
    );
    assert!(matches!(
        run(&src),
        Err(VmErrorKind::IndexOutOfRange { .. })
    ));
    let reg = registry();
    let (p, _) = compile(&src, &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run(), Ok(Yield::Stop { .. })));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert!(vm.run().is_err());
    let g = vm.variables().into_iter().find(|v| v.name == "g").unwrap();
    assert_eq!(g.value.to_text(), "Hero { hp: 7, bag: [] }");
}

#[test]
fn a_place_out_of_range_is_an_error_at_the_call() {
    assert!(matches!(
        run(&format!(
            "{PRELUDE}label start {{\n    let mut hs: list<Hero> = []\n    @hit(&mut hs[0], 1)\n    end\n}}\n"
        )),
        Err(VmErrorKind::IndexOutOfRange { index: 0, len: 0 })
    ));
}

// @spec: mut-ref.commands command-reg.mut-params
#[test]
fn host_commands_rewrite_places_given_with_mut() {
    assert_eq!(
        said(
            "    let mut n = 1\n    @counter::bump(&mut n, 4)\n    @n.bump(10)\n    let mut xs = [1, 2]\n    let last = counter::take(&mut xs)\n    @ui::say(\"${n} ${xs} ${last}\")"
        ),
        ["15 [1] 2"]
    );
    assert!(matches!(
        run(&format!(
            "{PRELUDE}label start {{\n    let mut n = 1\n    @counter::fail(&mut n)\n    end\n}}\n"
        )),
        Err(VmErrorKind::CommandFailed { .. })
    ));
}

// @spec: mut-ref.builtin-methods
#[test]
fn built_in_methods_that_rewrite_their_receiver_can_be_used_in_expressions() {
    assert_eq!(
        said(
            "    let mut xs = [1, 2, 3]\n    let a = xs.pop()\n    let b = xs.len() + xs.remove(0)\n    @ui::say(\"${a} ${b} ${xs} ${[xs.pop(), xs.pop()]}\")"
        ),
        ["Some(3) 3 [2] [Some(2), None]"]
    );
}

// @spec: mut-ref.call
#[test]
fn misuse_is_reported() {
    let e = |body: &str| errors(&format!("{PRELUDE}label start {{\n{body}\n    end\n}}\n"));
    assert_eq!(
        e("    let h = Hero { hp: 1, bag: [] }\n    @hit(h, 1)"),
        [DiagCode::MutRefRequired]
    );
    assert_eq!(
        e("    let x = 1\n    let y = x.abs()\n    @counter::bump(&mut (x + 1), 1)"),
        [DiagCode::MutRefNotPlace]
    );
    assert_eq!(
        e("    let mut xs = [1]\n    @counter::bump(&mut xs[0], xs.pop()?)"),
        [DiagCode::MutRefConflict, DiagCode::QuestionOutsideFn]
    );
    assert!(e("    let f = hit\n    let g = add").is_empty());
    assert_eq!(
        e("    let mut xs = [1]\n    let n = add(&mut xs, add(&mut xs, 1))"),
        [DiagCode::MutRefConflict]
    );
    assert!(e("    let mut xs = [1, 2]\n    @counter::bump(&mut xs[0], 1)\n    @counter::bump(&mut xs[1], xs[0])").is_empty());
    assert_eq!(
        errors(&format!(
            "{PRELUDE}fn f(h: &mut Hero) {{\n}}\nlabel hurt(h: &mut Hero) {{\n    end\n}}\nlabel start {{\n    end\n}}\n"
        )),
        [DiagCode::InvalidMutRef]
    );
}

#[test]
fn a_fn_with_a_mut_parameter_cannot_be_called_by_the_host() {
    let src = format!("{PRELUDE}label start {{\n    end\n}}\n");
    let reg = registry();
    let (p, _) = compile(&src, &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let e = vm
        .call_fn("main::add", vec![Value::List(vec![].into()), Value::Int(1)])
        .unwrap_err();
    assert!(matches!(e.kind, VmErrorKind::EntryNotCallable { .. }));
}

// @spec: mut-ref.fn-value fn-mut.call
#[test]
fn function_values_with_mut_parameters_rewrite_the_callers_place() {
    assert_eq!(
        said(
            "    let mut h = Hero { hp: 10, bag: [] }\n    let f = hit\n    f(&mut h, 3)\n    let g = |x: &mut Hero, n: int| {\n        x.hp += n\n        x.bag.push(n)\n    }\n    g(&mut h, 5)\n    let k = add\n    let n = k(&mut h.bag, 9)\n    @ui::say(\"${h.hp} ${h.bag} ${n}\")"
        ),
        ["12 [5, 9] 2"]
    );
}

// @spec: fn-mut.values
#[test]
fn a_function_value_with_a_mut_parameter_is_kept_across_a_save() {
    let src = format!(
        "{PRELUDE}struct Tool {{\n    on: fn(&mut Hero, int),\n}}\nlabel start {{\n    let mut h = Hero {{ hp: 10, bag: [] }}\n    let t = Tool {{ on: hit }}\n    let f = hit\n    let g = |x: &mut Hero| {{\n        x.hp += 100\n    }}\n    @ui::say(\"before\")\n    f(&mut h, 3)\n    g(&mut h)\n    let on = t.on\n    on(&mut h, 1)\n    @ui::say(\"${{h.hp}}\")\n    end\n}}\n"
    );
    let reg = registry();
    let (p, diags) = compile(&src, &reg).unwrap();
    assert!(
        diags.iter().all(|d| d.severity != Severity::Error),
        "{diags:?}"
    );
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let bytes = vm.save().unwrap();
    drop(vm);
    let (mut vm, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => assert_eq!(args[0], Value::Str("106".into())),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_contents_of_a_result_are_rewritten_in_place() {
    let src = "\
fn up(n: &mut int) {
  n += 1
}
label start {
  let mut r: Result<int, str> = Ok(1)
  if let Ok(v) = &mut r {
    v += 1
    up(&mut v)
    assert_eq(v, 3)
  }
  let mut e: Result<int, list<int>> = Err([1])
  if let Err(xs) = &mut e {
    xs.push(2)
    for x in &mut xs {
      x += 1
    }
    assert_eq(xs.len() + xs[0], 4)
  }
  match &mut e {
    Err(ys) => ys.push(5),
    Ok(_) => todo(),
  }
  assert_eq(r, Ok(3))
  assert_eq(e, Err([2, 3, 5]))
}
";
    let reg = registry();
    let prog = compile(src, &reg).unwrap().0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
}
