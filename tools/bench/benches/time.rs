//! Wall time (criterion). The times depend on the machine and its load: compare runs on the same machine
//! (`cargo bench --bench time -- --save-baseline before`, then `-- --baseline before`). The reports are in
//! `target/criterion`.

use std::hint::black_box;
use std::time::Duration;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use yomi_bench::*;

fn scripts(c: &mut Criterion) {
    let names = script_names();
    let mut g = c.benchmark_group("compile");
    for name in &names {
        let (text, kind) = script(name);
        let registry = registry();
        g.bench_function(name, |b| {
            b.iter(|| compile_one(black_box(&text), kind, &registry))
        });
    }
    g.finish();
    let mut g = c.benchmark_group("run");
    g.sample_size(10).measurement_time(Duration::from_secs(10));
    for name in &names {
        let compiled = Compiled::script(name);
        g.bench_function(name, |b| {
            b.iter(|| run_to_end(&compiled.program, &compiled.registry))
        });
    }
    g.finish();
}

fn saves(c: &mut Criterion) {
    let s = Saved::new();
    let m = Migration::new();
    let mut g = c.benchmark_group("save");
    g.bench_function("save", |b| {
        b.iter_batched(
            || s.vm(),
            |vm| vm.save().expect("saves"),
            BatchSize::LargeInput,
        )
    });
    g.bench_function("save_persistent", |b| {
        b.iter_batched(
            || s.vm(),
            |vm| vm.save_persistent().expect("saves"),
            BatchSize::LargeInput,
        )
    });
    g.bench_function("load", |b| b.iter(|| s.load()));
    g.bench_function("load_persistent", |b| b.iter(|| s.load_persistent()));
    g.bench_function("program_to_bytes", |b| {
        b.iter(|| {
            s.compiled
                .program
                .to_bytes(&s.compiled.registry)
                .expect("fits")
        })
    });
    g.bench_function("program_from_bytes", |b| b.iter(|| s.load_program()));
    g.bench_function("migrate_convert_2000", |b| {
        b.iter(|| m.load().variables().len())
    });
    g.finish();
}

fn tools(c: &mut Criterion) {
    let d = DialectInput::new(300);
    let contract = ContractInput::new();
    let mut g = c.benchmark_group("tools");
    g.bench_function("dialect_lower_300", |b| b.iter(|| d.lower()));
    g.bench_function("dialect_compile_300", |b| b.iter(|| d.compile()));
    g.bench_function("verify_approval", |b| b.iter(|| contract.verify().states));
    g.finish();
}

criterion_group!(benches, scripts, saves, tools);
criterion_main!(benches);
