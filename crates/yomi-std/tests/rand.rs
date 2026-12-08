//! Tests of `rand` and the named random streams: the same values as `random`, independence of streams, saves, rollback
//! and errors.

use yomi_core::{Input, Program, Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Program {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0
}

fn config(seed: u64) -> VmConfig {
    let mut cfg = VmConfig::default();
    cfg.seed = seed;
    cfg
}

fn shown(y: Yield) -> String {
    match y {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => s.to_string(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn next(vm: &mut Vm<'_>) -> Yield {
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap()
}

/// Every value the script shows, until it ends.
fn run_all(src: &str, seed: u64) -> Vec<String> {
    let reg = registry();
    let prog = compile(src, &reg);
    let mut vm = Vm::new(&prog, &reg, config(seed)).unwrap();
    let mut out = Vec::new();
    let mut y = vm.run().unwrap();
    while let Yield::Stop { .. } = y {
        out.push(shown(y));
        y = next(&mut vm);
    }
    out
}

fn run_error(src: &str) -> VmErrorKind {
    let reg = registry();
    let prog = compile(src, &reg);
    let mut vm = Vm::new(&prog, &reg, config(1)).unwrap();
    vm.run().unwrap_err().kind
}

#[test]
fn main_stream_matches_random() {
    let with_rand = "use std::rand\nlabel start {\n  @ui::show(\"${rand::between(1, 6)} ${rand::between(1, 6)}\")\n}\n";
    let with_random = "label start {\n  @ui::show(\"${random(1, 6)} ${random(1, 6)}\")\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(with_rand, seed), run_all(with_random, seed));
    }
}

#[test]
fn named_stream_does_not_move_when_other_streams_draw() {
    let quiet = "use std::rand\nlabel start {\n  @ui::show(\"${rand::between(1, 1000, stream: \"drop\")}\")\n}\n";
    let busy = "use std::rand\nlabel start {\n  let a = random(1, 9) + rand::between(1, 9, stream: \"other\")\n  @ui::show(\"${rand::between(1, 1000, stream: \"drop\")}\")\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(quiet, seed), run_all(busy, seed));
    }
    let main = "use std::rand\nlabel start {\n  @ui::show(\"${rand::between(1, 1000)}\")\n}\n";
    assert_ne!(
        (0..5).map(|s| run_all(quiet, s)).collect::<Vec<_>>(),
        (0..5).map(|s| run_all(main, s)).collect::<Vec<_>>()
    );
}

#[test]
fn functions_work_in_fn_and_follow_their_rules() {
    let src = "use std::rand\n\
        fn draws() -> str {\n  let w = rand::weighted([0, 5, 0], stream: \"w\")\n  let s = rand::sample(5, 5, stream: \"s\").sort()\n  let u = rand::unit()\n  let f = rand::unit_fx()\n  return \"${w} ${s} ${u >= 0.0 && u < 1.0} ${f >= 0.0 && f < 1.0} ${rand::ratio(0, 3)} ${rand::ratio(3, 3)} ${rand::sample(4, 0)}\"\n}\n\
        label start {\n  @ui::show(draws())\n}\n";
    for seed in 0..5 {
        assert_eq!(
            run_all(src, seed),
            ["1 [0, 1, 2, 3, 4] true true false true []"]
        );
    }
}

#[test]
fn sample_gives_distinct_values() {
    let src = "use std::rand\nlabel start {\n  let xs = rand::sample(100, 30)\n  let ok = true\n  for i, x in xs {\n    if x < 0 || x >= 100 || xs.filter(|y| y == x).len() != 1 {\n      ok = false\n    }\n  }\n  @ui::show(\"${xs.len()} ${ok}\")\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(src, seed), ["30 true"]);
    }
}

#[test]
fn saves_and_rollback_keep_named_streams() {
    let src = "use std::rand\nlabel start {\n  @ui::show(\"${rand::between(1, 1000000, stream: \"a\")}\")\n  @ui::show(\"${rand::between(1, 1000000, stream: \"a\")} ${rand::between(1, 1000000, stream: \"b\")}\")\n}\n";
    let straight = run_all(src, 7);
    let reg = registry();
    let prog = compile(src, &reg);
    let mut vm = Vm::new(&prog, &reg, config(7)).unwrap();
    assert_eq!(shown(vm.run().unwrap()), straight[0]);
    let bytes = vm.save().unwrap();
    let snap = vm.snapshot().unwrap();
    assert_eq!(shown(next(&mut vm)), straight[1]);
    vm.restore(&snap).unwrap();
    assert_eq!(shown(next(&mut vm)), straight[1]);
    // A VM with another seed loads the save: the streams, and the seed that new streams are made from, come from it
    let (mut loaded, _) = Vm::load(&prog, &reg, config(99), &bytes).unwrap();
    assert_eq!(shown(next(&mut loaded)), straight[1]);
}

#[test]
fn bad_arguments_and_stream_names_are_runtime_errors() {
    let call =
        |expr: &str| format!("use std::rand\nlabel start {{\n  @ui::show(\"${{{expr}}}\")\n}}\n");
    let failed = |expr: &str| match run_error(&call(expr)) {
        VmErrorKind::CommandFailed { code, .. } => code,
        other => panic!("{other:?}"),
    };
    assert_eq!(failed("rand::between(2, 1)"), "rand.bounds_reversed");
    assert_eq!(failed("rand::ratio(4, 3)"), "rand.invalid_ratio");
    assert_eq!(failed("rand::ratio(1, 0)"), "rand.invalid_ratio");
    assert_eq!(failed("rand::weighted([])"), "rand.no_weight");
    assert_eq!(failed("rand::weighted([1, -1])"), "rand.negative_weight");
    assert_eq!(
        failed("rand::weighted([9223372036854775807, 1])"),
        "rand.weights_too_large"
    );
    assert_eq!(failed("rand::sample(3, 4)"), "rand.invalid_sample");
    let long = "x".repeat(65);
    assert_eq!(
        run_error(&call(&format!("rand::unit(stream: \"{long}\")"))),
        VmErrorKind::InvalidRandomStream { name: long }
    );
    let many = "use std::rand\nlabel start {\n  for i in range(0, 65) {\n    let x = rand::unit(stream: \"s${i}\")\n  }\n}\n";
    assert_eq!(
        run_error(many),
        VmErrorKind::TooManyRandomStreams { limit: 64 }
    );
}
