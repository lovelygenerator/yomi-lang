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

// @spec: pkg-rand.stream
#[test]
fn main_stream_matches_random() {
    let with_rand = "use std::rand\nlabel start {\n  @ui::show(\"${rand::between(1, 6)} ${rand::between(1, 6)}\")\n}\n";
    let with_random = "label start {\n  @ui::show(\"${random(1, 6)} ${random(1, 6)}\")\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(with_rand, seed), run_all(with_random, seed));
    }
}

// @spec: pkg-rand.stream pkg-rand.stream-name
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
        fn draws() -> str {\n  let w = rand::weighted([0, 5, 0], stream: \"w\")\n  let s = rand::sample(5, 5, stream: \"s\").sorted()\n  let u = rand::unit()\n  let f: fixed = rand::unit()\n  return \"${w} ${s} ${u >= 0.0 && u < 1.0} ${f >= 0.0 && f < 1.0} ${rand::ratio(0, 3)} ${rand::ratio(3, 3)} ${rand::sample(4, 0)}\"\n}\n\
        label start {\n  @ui::show(draws())\n}\n";
    for seed in 0..5 {
        assert_eq!(
            run_all(src, seed),
            ["1 [0, 1, 2, 3, 4] true true false true []"]
        );
    }
}

#[test]
fn float_weights_skip_zero_weights() {
    let src = "use std::rand\nlabel start {\n  let mut seen = [0, 0, 0]\n  for i in range(0, 200) {\n    let k = rand::weighted([0.25, 0.0, 0.75])\n    seen[k] += 1\n  }\n  @ui::show(\"${seen[1]} ${seen[0] > 0} ${seen[2] > seen[0]}\")\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(src, seed), ["0 true true"]);
    }
}

// @spec: pkg-rand.sample-permutation
#[test]
fn sample_gives_distinct_values() {
    let src = "use std::rand\nlabel start {\n  let xs = rand::sample(100, 30)\n  let mut ok = true\n  for i, x in xs {\n    if x < 0 || x >= 100 || xs.filter(|y| y == x).len() != 1 {\n      ok = false\n    }\n  }\n  @ui::show(\"${xs.len()} ${ok}\")\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(src, seed), ["30 true"]);
    }
}

// @spec: ctx.rng-saved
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

// @spec: pkg-rand.stream-name pkg-rand.sample-limit ctx.rng-stream.name ctx.rng-stream.error
#[test]
fn bad_arguments_and_stream_names_are_runtime_errors() {
    let call =
        |expr: &str| format!("use std::rand\nlabel start {{\n  @ui::show(\"${{{expr}}}\")\n}}\n");
    let failed = |expr: &str| match run_error(&call(expr)) {
        VmErrorKind::CommandFailed { code, .. } => code,
        other => panic!("{other:?}"),
    };
    assert_eq!(failed("rand::between(2, 1)"), "rand.bounds_reversed");
    assert_eq!(
        failed("rand::between(fixed::from_bits(1), fixed::from_bits(0))"),
        "rand.bounds_reversed"
    );
    assert_eq!(failed("rand::chance(1.5)"), "rand.invalid_probability");
    assert_eq!(failed("rand::chance(-0.25)"), "rand.invalid_probability");
    assert_eq!(failed("rand::ratio(4, 3)"), "rand.invalid_ratio");
    assert_eq!(failed("rand::ratio(1, 0)"), "rand.invalid_ratio");
    // `rand::weighted([])` cannot infer the element type
    assert_eq!(
        failed("rand::weighted(rand::sample(0, 0))"),
        "rand.no_weight"
    );
    assert_eq!(failed("rand::between(2.5, 1.5)"), "rand.bounds_reversed");
    assert_eq!(
        failed("rand::weighted([fixed::from_bits(1), fixed::from_bits(-1)])"),
        "rand.negative_weight"
    );
    assert_eq!(failed("rand::normal(sd: -1.0fx)"), "rand.negative_sd");
    assert_eq!(failed("rand::weighted([1, -1])"), "rand.negative_weight");
    assert_eq!(
        failed("rand::weighted([1.5, -0.5])"),
        "rand.negative_weight"
    );
    assert_eq!(failed("rand::weighted([0.0, 0.0])"), "rand.no_weight");
    assert_eq!(
        failed("rand::weighted([9223372036854775807, 1])"),
        "rand.weights_too_large"
    );
    assert_eq!(failed("rand::sample(3, 4)"), "rand.invalid_sample");
    assert_eq!(
        failed("rand::sample(1048577, 1048577)"),
        "rand.invalid_sample"
    );
    assert_eq!(
        failed("rand::sample(9223372036854775807, 9223372036854775807)"),
        "rand.invalid_sample"
    );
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

// @spec: pkg-rand.generic
#[test]
fn between_takes_int_or_fixed_and_chance_takes_a_fixed_probability() {
    // `fixed` draws one value over the internal integers, from the same stream as `int`
    let src = "use std::rand\n\
        fn draws() -> str {\n  let lo: fixed = -1.5\n  let x: fixed = rand::between(lo, 1.5, stream: \"f\")\n  let same: fixed = rand::between(0.25, 0.25)\n  let n = rand::between(3, 3)\n  return \"${x >= -1.5 && x <= 1.5} ${same} ${n} ${rand::chance(0.0)} ${rand::chance(1.0)}\"\n}\n\
        label start {\n  @ui::show(draws())\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(src, seed), ["true 0.25 3 false true"]);
    }
    // `between` over the internal integers: the same draw as `int` with those integers
    let fx = "use std::rand\nlabel start {\n  let x: fixed = rand::between(fixed::from_bits(-5), fixed::from_bits(70000))\n  @ui::show(\"${x.to_bits()}\")\n}\n";
    let int = "use std::rand\nlabel start {\n  @ui::show(\"${rand::between(-5, 70000)}\")\n}\n";
    // `chance(p)` is true when the top 16 bits of one draw are below the internal integer of `p`
    let chance = "use std::rand\nlabel start {\n  @ui::show(\"${rand::chance(0.5)} ${rand::chance(0.5)}\")\n}\n";
    let unit = "use std::rand\nlabel start {\n  @ui::show(\"${rand::unit() < 0.5fx} ${rand::unit() < 0.5fx}\")\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(fx, seed), run_all(int, seed));
        assert_eq!(run_all(chance, seed), run_all(unit, seed));
    }
}

// @spec: pkg-rand.between-float-literals
#[test]
fn between_takes_float_and_fixed_weights_and_normals_follow_their_float_versions() {
    let src = "use std::rand\n\
        fn draws() -> str {\n  let x = rand::between(-1.5, 1.5)\n  let same = rand::between(0.25, 0.25)\n  return \"${x >= -1.5 && x <= 1.5} ${same}\"\n}\n\
        label start {\n  @ui::show(draws())\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(src, seed), ["true 0.25"]);
    }
    // a `float` draw is `min + (max - min) * unit()`: one draw
    let fl = "use std::rand\nlabel start {\n  @ui::show(\"${rand::between(2.0, 6.0)}\")\n}\n";
    let unit = "use std::rand\nlabel start {\n  @ui::show(\"${2.0 + 4.0 * rand::unit()}\")\n}\n";
    // `fixed` weights are their internal integers as `int` weights
    let wf = "use std::rand\nlabel start {\n  let ws: list<fixed> = [0.5, 0.0, 1.25]\n  @ui::show(\"${rand::weighted(ws)} ${rand::weighted(ws)}\")\n}\n";
    let wi = "use std::rand\nlabel start {\n  @ui::show(\"${rand::weighted([32768, 0, 81920])} ${rand::weighted([32768, 0, 81920])}\")\n}\n";
    // `normal` of `fixed` is `normal` of `float` rounded to the nearest `fixed`
    let nf = "use std::rand\nlabel start {\n  @ui::show(\"${rand::normal(1.5fx, 2.0fx)}\")\n}\n";
    let nfl =
        "use std::rand\nlabel start {\n  @ui::show(\"${to_fixed(rand::normal(1.5, 2.0))}\")\n}\n";
    for seed in 0..5 {
        assert_eq!(run_all(fl, seed), run_all(unit, seed));
        assert_eq!(run_all(wf, seed), run_all(wi, seed));
        assert_eq!(run_all(nf, seed), run_all(nfl, seed));
    }
}

#[test]
fn an_error_through_a_type_parameter_is_reported_at_the_written_call() {
    // `between` reaches the host through the hidden function of `T::…`, made at the first call (line 4)
    let src = "use std::rand\nlabel start {\n    let big = 1.0e308\n    let a = rand::between(1, 3)\n    let b = rand::between(0.0 - big, big)\n    @ui::show(\"${a} ${b}\")\n}\n";
    let reg = registry();
    let prog = compile(src, &reg);
    let mut vm = Vm::new(&prog, &reg, config(1)).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(
        (e.label.as_deref(), e.line),
        (Some("start"), Some(5)),
        "{e:?}"
    );
}

// @spec: pkg-rand.pick-by-key
#[test]
fn shuffle_and_pick_by_key_are_deterministic_and_handle_empty_lists() {
    let src = concat!(
        "use std::rand\n",
        "label start {\n",
        "    let mut xs = [1, 2, 3, 4, 5, 6]\n",
        "    @rand::shuffle(&mut xs, stream: \"deck\")\n",
        "    let mut empty: list<int> = []\n",
        "    @rand::shuffle(&mut empty)\n",
        "    let p1 = rand::pick_by_key([\"a\", \"b\", \"c\", \"d\"], \"chest_1\")\n",
        "    let p2 = rand::pick_by_key([\"a\", \"b\", \"c\", \"d\"], \"chest_1\")\n",
        "    let p0 = rand::pick_by_key(empty, \"chest_1\")\n",
        "    @ui::show(\"${xs.sorted()} ${empty.len()} ${p1 == p2} ${p1.is_some()} ${p0}\")\n",
        "}\n",
    );
    assert_eq!(run_all(src, 1), ["[1, 2, 3, 4, 5, 6] 0 true true None"]);
    assert_eq!(run_all(src, 42), run_all(src, 42));
}

/// Draws of every kind, from `$` (`rand::` for the main stream, or a method call on a generator).
const DRAWS: &str = "${$between(1, 1000)} ${$between(-1.5, 1.5)} ${$between(-1.5fx, 1.5fx)} ${$unit()} ${$unit::<fixed>()} ${$normal()} ${$normal(1fx, 2fx)} ${$chance(0.5)} ${$ratio(1, 3)} ${$weighted([1, 2, 3])} ${$weighted([0.5, 1.5])} ${$weighted([1fx, 2fx])} ${$sample(20, 5)} ${$choose([1, 2, 3, 4])} ${xs}";

// @spec: pkg-rand.rng.value
#[test]
fn rng_value_draws_the_same_as_the_main_stream_of_its_seed() {
    let script = |make: &str, shuffle: &str, prefix: &str| {
        format!(
            "use std::rand\nlabel start {{\n  {make}\n  let mut xs = [1, 2, 3, 4, 5, 6]\n  {shuffle}(&mut xs)\n  @ui::show(\"{}\")\n}}\n",
            DRAWS.replace("{$", &format!("{{{prefix}"))
        )
    };
    for seed in 0..20 {
        let main = script("", "@rand::shuffle", "rand::");
        let value = script(
            &format!("let mut r = rand::Rng::new({seed})"),
            "r.shuffle",
            "r.",
        );
        assert_eq!(run_all(&main, seed), run_all(&value, 999), "seed {seed}");
    }
}

#[test]
fn rng_value_moves_only_itself() {
    let src = "use std::rand\n\
        struct Dice { rng: rand::Rng, total: int, deck: list<int> }\n\
        fn roll(mut s: Dice) -> Dice {\n  s.total += s.rng.between(1, 6)\n  s.rng.shuffle(&mut s.deck)\n  return s\n}\n\
        label start {\n  let s = Dice { rng: rand::Rng::new(3), total: 0, deck: [1, 2, 3, 4] }\n  let a = roll(s)\n  let b = roll(s)\n  let c = roll(a)\n  @ui::show(\"${a == b} ${a == c} ${s.total} ${s.deck}\")\n  @ui::show(\"${random(1, 1000)}\")\n}\n";
    let plain = "label start {\n  @ui::show(\"${random(1, 1000)}\")\n}\n";
    let out = run_all(src, 5);
    assert_eq!(out[0], "true false 0 [1, 2, 3, 4]");
    assert_eq!(out[1], run_all(plain, 5)[0]);
}

#[test]
fn split_generators_differ_from_the_original_also_when_nested() {
    let src = "use std::rand\nlabel start {\n  let mut a = rand::Rng::new(1)\n  let mut b = a.split()\n  let mut c = b.split()\n  let mut d = a.split()\n  let all = [a, b, c, d]\n  let mut same = 0\n  for i, x in all {\n    for j, y in all {\n      if i < j && x == y {\n        same += 1\n      }\n    }\n  }\n  @ui::show(\"${same}\")\n}\n";
    assert_eq!(run_all(src, 0), ["0"]);
}

// @spec: pkg-rand.rng.jump pkg-rand.rng.jump-twice
#[test]
fn jumped_generators_give_the_sequences_of_the_standard_jump() {
    let src = "use std::rand\nlabel start {\n  let map = rand::Rng::new(7)\n  let mut loot = map\n  loot.jump()\n  let mut deck = loot\n  deck.jump()\n  let mut twice = map\n  twice.jump()\n  twice.jump()\n  @ui::show(\"${deck == twice} ${loot == map}\")\n  @ui::show(\"${loot.between(int::MIN, int::MAX)} ${deck.between(int::MIN, int::MAX)}\")\n}\n";
    // Computed from the published algorithm, apart from the crate used
    let first = [
        17_670_575_670_617_547_464_u64,
        10_818_930_515_478_721_286_u64,
    ];
    let shown = first.map(|n| n.cast_signed().to_string()).join(" ");
    assert_eq!(run_all(src, 0), ["true false".to_string(), shown]);
    let mut host = yomi_std::rand::Rng::new(7);
    host.jump();
    let mut core = yomi_core::Rng::try_from(host).unwrap();
    assert_eq!(core.next_u64(), first[0]);
}

// @spec: pkg-rand.rng.eq-and-save pkg-rand.no-draw-on-error
#[test]
fn rng_value_is_saved_and_reports_bad_arguments_without_moving() {
    let src = "use std::rand\nsave var rng: rand::Rng = rand::Rng::new(0)\nlabel start {\n  rng = rand::Rng::new(8)\n  @ui::show(\"${rng.between(1, 1000000)}\")\n  @ui::show(\"${rng.between(1, 1000000)}\")\n}\n";
    let straight = run_all(src, 0);
    let reg = registry();
    let prog = compile(src, &reg);
    let mut vm = Vm::new(&prog, &reg, config(0)).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut back, _) = Vm::load(&prog, &reg, config(1), &bytes).unwrap();
    assert_eq!(shown(next(&mut back)), straight[1]);
    for (call, code) in [
        ("between(2, 1)", "rand.bounds_reversed"),
        ("sample(3, 4)", "rand.invalid_sample"),
        (
            "sample(9000000000000, 9000000000000)",
            "rand.invalid_sample",
        ),
        ("chance(1.5)", "rand.invalid_probability"),
        ("ratio(2, 1)", "rand.invalid_ratio"),
    ] {
        let src = format!(
            "use std::rand\nlabel start {{\n  let mut r = rand::Rng::new(1)\n  @ui::show(\"${{r.{call}}}\")\n}}\n"
        );
        match run_error(&src) {
            VmErrorKind::CommandFailed { code: got, .. } => assert_eq!(got, code),
            other => panic!("{other:?}"),
        }
    }
}

// @spec: pkg-rand.rng.rust
#[test]
fn host_converts_rng_values_with_their_state() {
    use yomi_std::rand::{Rng, ZeroState};
    let state = [1, u64::MAX, 3, 1 << 63];
    let r = Rng::try_from(state).unwrap();
    assert_eq!(<[u64; 4]>::from(r), state);
    assert_eq!(Rng::try_from([0; 4]), Err(ZeroState));
    let core = yomi_core::Rng::from_seed(9);
    assert_eq!(Rng::from(&core), Rng::new(9));
    assert_eq!(yomi_core::Rng::try_from(Rng::new(9)), Ok(core));
}

fn compile_errors(src: &str) -> Vec<yomi_core::DiagCode> {
    let reg = registry();
    yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .expect_err(src)
        .iter()
        .map(|d| d.code)
        .collect()
}

// @spec: pkg-rand.int-range
#[test]
fn between_of_integers_draws_like_the_builtin_random() {
    let script = |call: &str| {
        format!(
            "use std::rand\nlabel start {{\n  let mut i = 0\n  while i < 20 {{\n    @ui::show(\"${{{call}}}\")\n    i += 1\n  }}\n}}\n"
        )
    };
    for (min, max) in [(1, 6), (-50, 49), (0, 9223372036854775807i64)] {
        assert_eq!(
            run_all(&script(&format!("rand::between({min}, {max})")), 7),
            run_all(&script(&format!("random({min}, {max})")), 7)
        );
    }
}

// @spec: pkg-rand.weighted-empty
#[test]
fn weighted_of_a_bare_empty_list_has_no_element_type() {
    let src = "use std::rand\nlabel start {\n  let i = rand::weighted([])\n}\n";
    assert!(compile_errors(src).contains(&yomi_core::DiagCode::CannotInferType));
}

// @spec: pkg-rand.ratio-edges
#[test]
fn ratio_of_none_and_of_all_is_fixed_and_draws_once() {
    let script = |first: &str| {
        format!(
            "use std::rand\nlabel start {{\n  let a = {first}\n  @ui::show(\"${{a}} ${{rand::between(1, 1000000)}}\")\n}}\n"
        )
    };
    for seed in 0..30 {
        let none = run_all(&script("rand::ratio(0, 5)"), seed);
        let all = run_all(&script("rand::ratio(5, 5)"), seed);
        let one_draw = run_all(&script("rand::between(0, 4) < 0"), seed);
        assert_eq!(none, one_draw);
        assert_eq!(all[0].replace("true", "false"), none[0]);
        assert!(all[0].starts_with("true "));
    }
}

// @spec: pkg-rand.rng.private-fields
#[test]
fn the_fields_of_a_generator_are_hidden() {
    let src =
        "use std::rand\nlabel start {\n  let r = rand::Rng::new(3)\n  @ui::show(\"${r}\")\n}\n";
    assert_eq!(run_all(src, 1), ["Rng { .. }"]);
    let src = "use std::rand\nlabel start {\n  let r = rand::Rng { state: 3 }\n}\n";
    assert!(!compile_errors(src).is_empty());
}

// @spec: pkg-rand.uniform-trait
#[test]
fn a_type_of_the_script_can_be_drawn_with_between() {
    let src = "use std::rand\nstruct Level { n: int }\nimpl rand::Uniform for Level {\n  fn uniform(min: Level, max: Level, stream: str) -> Level {\n    return Level { n: rand::between(min.n, max.n, stream: stream) }\n  }\n  fn uniform_from(rng: &mut rand::Rng, min: Level, max: Level) -> Level {\n    return Level { n: rng.between(min.n, max.n) }\n  }\n}\nlabel start {\n  let a = rand::between(Level { n: 3 }, Level { n: 9 })\n  let mut rng = rand::Rng::new(5)\n  let b = rng.between(Level { n: 20 }, Level { n: 20 })\n  @ui::show(\"${a.n >= 3 && a.n <= 9} ${b.n}\")\n}\n";
    assert_eq!(run_all(src, 1), ["true 20"]);
}

// @spec: command-kind.query-random command-name.use command-name.packageless-stop
#[test]
fn a_random_query_is_called_like_a_query_and_not_in_a_constant() {
    let reg = registry();
    let src = "use std::rand\nfn roll() -> int {\n    rand::between(1, 6)\n}\nlabel start {\n    let n = roll() + rand::between(1, 6)\n    @ui::show(\"${n >= 2 && n <= 12}\")\n}\n";
    let prog = compile(src, &reg);
    let mut vm = Vm::new(&prog, &reg, config(7)).unwrap();
    assert_eq!(shown(vm.run().unwrap()), "true");

    let found = yomi_core::compile(
        &[Source::core(
            "main",
            "use std::rand\nconst N: int = rand::between(1, 6)\n",
        )],
        &reg,
        &Default::default(),
    )
    .unwrap_err();
    assert_eq!(found[0].code.as_str(), "not_constant");
}

// @spec: pkg-rand.rng.next-bits
#[test]
fn next_bits_are_the_bits_of_the_host_generator() {
    let src = "use std::rand\nlabel start {\n  let mut rng = rand::Rng::new(7)\n  let a = rng.next_bits()\n  let b = rng.next_bits().unsigned_rem(6)\n  @ui::show(\"${a} ${b} ${rng.next_bits()}\")\n}\n";
    let mut core = yomi_core::Rng::from_seed(7);
    let a = core.next_u64().cast_signed();
    let b = core.next_u64() % 6;
    let c = core.next_u64().cast_signed();
    assert_eq!(run_all(src, 0), [format!("{a} {b} {c}")]);
}

// @spec: random-draws.what random-draws.package-line
#[test]
fn draws_from_the_generators_of_the_vm_are_told_from_those_of_a_value() {
    let src = r#"use std::rand

fn from_state(rng: rand::Rng) -> int {
    let mut rng = rng
    let mut xs = [1, 2, 3]
    rng.shuffle(&mut xs)
    let slot = rng.next_bits().unsigned_rem(6)
    return rng.between(1, 6) + slot + rng.sample(3, 1).len()
}

fn from_vm(xs: list<int>) -> int {
    let mut ys = xs
    rand::shuffle(&mut ys)
    if rand::chance(0.5) { return 0 }
    return rand::between(1, 6)
}
"#;
    let reg = registry();
    let p = compile(src, &reg);
    let draws = |name: &str| {
        let f = p.fn_entry(name).unwrap();
        (p.random_draws(&f, &reg).into_iter())
            .map(|d| format!("{} {}:{}", d.name, d.unit, d.line))
            .collect::<Vec<_>>()
    };
    assert_eq!(draws("from_state"), Vec::<String>::new());
    assert_eq!(
        draws("from_vm"),
        [
            "rand::between_int from_vm:13",
            "rand::chance from_vm:14",
            "rand::between_int from_vm:15"
        ]
    );
}
