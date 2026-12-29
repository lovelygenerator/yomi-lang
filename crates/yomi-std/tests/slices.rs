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
