//! What the packages keep and what their commands cost: the packages that have no state slice and no persistent slice,
//! the versions of their rules, and the commands whose cost grows with the size of their arguments and results.

use yomi_core::{Package, Registry, Source, Vm, VmConfig, VmErrorKind, Yield};
use yomi_std::{
    geom::Geom, grid::GridPkg, heap::Heap, math::Math, metrics::Metrics, noise::Noise, rand::Rand,
    regex::RegexPkg, spatial::Spatial, time::TimePkg,
};

fn rules_of_a_package_that_keeps_nothing<P: Package<State = (), Persistent = ()>>() -> u32 {
    P::RULES_VERSION
}

// @spec: pkg-geom.stateless pkg-grid.stateless pkg-heap.stateless pkg-noise.stateless pkg-rand.stateless pkg-regex.stateless pkg-spatial.stateless pkg-time.stateless
#[test]
fn computing_packages_keep_nothing_and_their_rules_are_version_1() {
    assert_eq!(rules_of_a_package_that_keeps_nothing::<Geom>(), 1);
    assert_eq!(rules_of_a_package_that_keeps_nothing::<GridPkg>(), 1);
    assert_eq!(rules_of_a_package_that_keeps_nothing::<Heap>(), 1);
    assert_eq!(rules_of_a_package_that_keeps_nothing::<Noise>(), 1);
    assert_eq!(rules_of_a_package_that_keeps_nothing::<Rand>(), 1);
    assert_eq!(rules_of_a_package_that_keeps_nothing::<RegexPkg>(), 1);
    assert_eq!(rules_of_a_package_that_keeps_nothing::<Spatial>(), 1);
    assert_eq!(rules_of_a_package_that_keeps_nothing::<TimePkg>(), 1);
}

// @spec: pkg-math.stateless pkg-math.rules-version pkg-metrics.cues.stateless
#[test]
fn math_and_metrics_keep_nothing_and_the_rules_of_math_are_version_4() {
    assert_eq!(rules_of_a_package_that_keeps_nothing::<Math>(), 4);
    rules_of_a_package_that_keeps_nothing::<Metrics>();
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r
}

/// Whether the script reaches its stop within `limit`.
fn fits(src: &str, limit: u64) -> bool {
    let reg = registry();
    let program = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let cfg = VmConfig::default().max_cost_per_run(Some(limit));
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    match vm.run() {
        Ok(Yield::Stop { .. }) => true,
        Err(e) if e.kind == VmErrorKind::CostLimitExceeded => false,
        other => panic!("{other:?}"),
    }
}

/// The smallest limit with which the script reaches its stop (the cost of that run).
fn cost(src: &str) -> u64 {
    let (mut lo, mut hi) = (0u64, 1u64 << 32);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if fits(src, mid) { hi = mid } else { lo = mid }
    }
    hi
}

/// How much more `call` costs with the large values than with the small ones. Both scripts build the same values: a
/// string `big` of 16,000 bytes and lists `bigs` and `zeros` of 1,600 integers, and `small` and `smalls` of one.
fn extra_for_size(uses: &str, call: &str) -> u64 {
    let script = |big: &str, bigs: &str, zeros: &str| {
        let call = call
            .replace("BIGS", bigs)
            .replace("ZEROS", zeros)
            .replace("BIG", big);
        format!(
            "{uses}\nlabel start {{\n    let big = \"0123456789abcdef\".repeat(1000)\n    let small = \"0\"\n    let mut bigs: list<int> = []\n    let mut zeros: list<int> = []\n    let mut i = 0\n    while i < 1600 {{\n        bigs.push(i)\n        zeros.push(0)\n        i += 1\n    }}\n    let smalls = [1]\n    let _r = {call}\n    @ui::show(\"${{big.len() + small.len() + bigs.len() + zeros.len() + smalls.len()}}\")\n}}\n"
        )
    };
    cost(&script("big", "bigs", "zeros")) - cost(&script("small", "smalls", "smalls"))
}

// @spec: pkg-hash.cost pkg-regex.cost pkg-spatial.cost pkg-rand.cost
#[test]
fn sized_commands_cost_more_for_larger_arguments_and_results() {
    // 16,000 bytes of a string are 1,000 more, and 1,600 elements of a list are 100 more
    assert!(extra_for_size("use std::hash", "hash::of(BIG)") >= 1000);
    assert!(extra_for_size("use std::regex", "regex::is_match(BIG, \"^x\")") >= 1000);
    assert!(extra_for_size("use std::spatial", "spatial::within(BIGS, ZEROS, 0, 0, 1)") >= 200);
    assert!(extra_for_size("use std::rand", "rand::weighted(BIGS)") >= 100);
    // A quarter of the values drawn, and the size of the result
    let sample = |k| {
        let call = format!("r = rand::sample(10000, {k}).len()");
        added("use std::rand", "", &call)
    };
    assert_eq!(sample(1600) - sample(0), 400 + 100);
}

// @spec: pkg-noise.fbm.cost
#[test]
fn fbm_costs_one_more_for_each_octave() {
    let script = |octaves: u32| {
        format!(
            "use std::noise\nlabel start {{\n    let v = noise::fbm(0.3, octaves: {octaves})\n    @ui::show(\"${{v}}\")\n}}\n"
        )
    };
    assert_eq!(cost(&script(16)) - cost(&script(1)), 15);
}

// @spec: pkg-grid.cost
#[test]
fn grid_searches_cost_more_on_larger_boards() {
    let script = |side: u32| {
        format!(
            "use std::grid\nlabel start {{\n    let g = grid::new({side}, {side})\n    let d = grid::distances(g, [grid::Point {{ x: 0, y: 0 }}])\n    @ui::show(\"${{d.len()}}\")\n}}\n"
        )
    };
    // 1,024 cells: the board, the result and the cells taken out, each ÷ 16
    assert!(cost(&script(32)) - cost(&script(1)) >= 3 * 1024 / 16 - 3);
}

/// The cost of making `made` and then `call`, less that of making it only.
fn added(uses: &str, made: &str, call: &str) -> u64 {
    let script = |call: &str| {
        format!(
            "{uses}\nlabel start {{\n    {made}\n    let mut r = 0\n    {call}\n    @ui::show(\"${{r}}\")\n}}\n"
        )
    };
    cost(&script(call)) - cost(&script(""))
}

// @spec: pkg-regex.cost.pattern
#[test]
fn a_pattern_costs_the_states_it_is_compiled_into() {
    let of = |pattern: &str| {
        let call = format!("r = regex::find_all(\"a\", \"{pattern}\").len()");
        added("use std::regex", "", &call)
    };
    assert!(of("b") < 200);
    assert!(of("\\\\w") >= 400);
    assert!(of("\\\\w{10}") >= 4000);
    // The cost is not taken off when the pattern is in the cache
    let twice = "r = regex::find_all(\"a\", \"\\\\w\").len()\n    r = regex::find_all(\"a\", \"\\\\w\").len()";
    assert!(added("use std::regex", "", twice) >= 800);
}

// @spec: pkg-regex.cost.text pkg-regex.cost.reads
#[test]
fn regex_searches_that_read_past_each_match_cost_what_they_read() {
    let hay = |unit: &str, n: usize| format!("let hay = \"{unit}\".repeat({n})");
    let of = |call: &str, hay: &str| added("use std::regex", hay, &format!("r = {call}.len()"));
    for (call, unit) in [
        ("regex::find_all(hay, \".*[^A-Z]|[A-Z]\")", "A"),
        ("regex::split(hay, \".*[^A-Z]|[A-Z]\")", "A"),
        ("regex::replace(hay, \".*[^A-Z]|[A-Z]\", \"\")", "A"),
        // Next to a word boundary
        ("regex::find_all(hay, \"A\\\\b.*Z|あ\")", "Aあ"),
    ] {
        let (small, big) = (of(call, &hay(unit, 200)), of(call, &hay(unit, 1200)));
        assert!(big > 12 * small, "{call}: {small} {big}");
    }
    // One match reads the text once: 48,000 bytes × (64 + 4 × 2 + 400) ÷ 4,096, and ÷ 16 for the size of the argument
    let of_text = |n| of("regex::find(hay, \"\\\\w\").unwrap_or(\"\")", &hay("あ", n));
    let added = of_text(16_000) - of_text(0);
    assert!(added.abs_diff(48_000 * 472 / 4096 + 3000) <= 2, "{added}");
    // Words are found in one pass
    for (call, unit) in [
        ("regex::find_all(hay, \"\\\\w+\")", "日本 word、"),
        ("regex::find_all(hay, \"\\\\b\\\\w+\\\\b\")", "日本 word、"),
        ("regex::split(hay, \"\\\\s*,\\\\s*\")", "ab , "),
    ] {
        let (small, big) = (of(call, &hay(unit, 200)), of(call, &hay(unit, 800)));
        assert!(big < 5 * small, "{call}: {small} {big}");
    }
}

// @spec: pkg-spatial.cost
#[test]
fn points_in_one_place_cost_the_pairs_compared_and_the_result_has_a_limit() {
    let uses = "use std::spatial";
    let points = |n: usize| {
        format!(
            "let xs: list<int> = (0..{n}).map(|i| 0).collect()\n    let ones: list<int> = (0..{n}).map(|i| 1).collect()"
        )
    };
    for call in [
        "r = spatial::pairs_within(xs, xs, 1).len()",
        "r = spatial::overlaps(xs, xs, ones).len()",
        "r = spatial::rect_overlaps(xs, xs, ones, ones).len()",
    ] {
        let (small, big) = (
            added(uses, &points(100), call),
            added(uses, &points(800), call),
        );
        assert!(big > 30 * small, "{call}: {small} {big}");
        // 50,000 points would make 1,250,000,000 pairs
        let src = format!(
            "{uses}\nlabel start {{\n    {}\n    let mut r = 0\n    {call}\n    end\n}}\n",
            points(50_000)
        );
        let reg = registry();
        let (program, _) =
            yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default()).unwrap();
        for limit in [None, Some(50_000_000)] {
            let cfg = VmConfig::default().max_cost_per_run(limit);
            let e = Vm::new(&program, &reg, cfg).unwrap().run().expect_err(call);
            assert_eq!(e.kind, VmErrorKind::ValueTooLarge, "{call}");
        }
    }
}

#[test]
fn names_are_checked_for_repeats_in_one_pass() {
    // Comparing each with all before it would take minutes
    let names = "(0..60000).map(|i| \"a long enough name ${i}\").collect()";
    let start = std::time::Instant::now();
    for (uses, made, code) in [
        (
            "use std::event",
            format!(
                "let mut xs: list<str> = {names}\n    xs.push(xs[7])\n    let r = @event::wait(xs)"
            ),
            "event.duplicate_name",
        ),
        (
            "use std::color",
            format!(
                "let xs: list<str> = {names}\n    let mut ys = xs.map(|x| (x, color::WHITE))\n    ys.push(ys[7])\n    let r = color::palette(ys)"
            ),
            "color.duplicate_name",
        ),
    ] {
        let src = format!("{uses}\nlabel start {{\n    {made}\n    end\n}}\n");
        let reg = registry();
        let (program, _) =
            yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default()).unwrap();
        let e = Vm::new(&program, &reg, VmConfig::default())
            .unwrap()
            .run()
            .unwrap_err();
        assert!(
            matches!(&e.kind, VmErrorKind::CommandFailed { code: c, .. } if c == code),
            "{e:?}"
        );
    }
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}
