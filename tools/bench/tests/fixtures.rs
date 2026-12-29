//! The fixtures of the benchmarks work (so that a change of the language does not break the benchmarks silently).

use yomi_bench::*;

#[test]
fn every_load_script_runs_to_the_end() {
    for name in script_names() {
        let c = Compiled::script(&name);
        let t = std::time::Instant::now();
        let stops = run_to_end(&c.program, &c.registry);
        eprintln!("{name}\t{stops} stops\t{:?}", t.elapsed());
    }
}

#[test]
fn saves_load_back() {
    let s = Saved::new();
    assert!(
        s.save.len() > 10_000 && s.persistent.len() > 1_000,
        "{} {}",
        s.save.len(),
        s.persistent.len()
    );
    assert_eq!(s.load(), 1);
    s.load_persistent();
    let _ = s.load_program();
    let _ = s.vm().save().unwrap();
}

#[test]
fn the_old_save_is_converted() {
    let m = Migration::new();
    let vm = m.load();
    let bag = vm
        .variables()
        .into_iter()
        .find(|v| v.name == "bag")
        .unwrap();
    let text = format!("{:?}", bag.value);
    assert!(
        text.contains("amount") && text.contains("19990"),
        "{}",
        &text[..200.min(text.len())]
    );
}

#[test]
fn the_dialect_is_lowered_and_compiled() {
    let d = DialectInput::new(300);
    assert!(d.lower() > 300 * 20);
    let _ = d.compile();
}

#[test]
fn the_contract_is_verified() {
    let c = ContractInput::new();
    let report = c.verify();
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    eprintln!("states: {}", report.states);
}

#[test]
fn the_count_benchmarks_list_every_load_script() {
    let text = include_str!("../benches/count.rs");
    for name in script_names() {
        for setup in ["source", "Compiled::script"] {
            let line = format!("#[bench::{name}(setup = {setup}, args = (\"{name}\"))]");
            assert!(text.contains(&line), "benches/count.rs lacks {line}");
        }
    }
}
