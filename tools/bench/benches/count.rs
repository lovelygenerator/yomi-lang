//! Instruction counts (Callgrind, through gungraun). The counts do not depend on the load of the machine, so they can be
//! compared between commits and kept in `baseline.txt`. Run with `tools/bench/count.sh` (needs Valgrind and
//! `gungraun-runner` of the same version as the library).

#![expect(
    missing_docs,
    reason = "gungraun のマクロが、説明のない公開の項目を作る"
)]

use std::hint::black_box;

use gungraun::{
    Callgrind, LibraryBenchmarkConfig, library_benchmark, library_benchmark_group, main,
};
use yomi_bench::*;
use yomi_core::{Program, Registry, SourceKind};

fn source(name: &str) -> (String, SourceKind, Registry) {
    let (text, kind) = script(name);
    (text, kind, registry())
}

#[library_benchmark]
#[bench::collide_index(setup = source, args = ("collide_index"))]
#[bench::collide_int(setup = source, args = ("collide_int"))]
#[bench::collide_spatial(setup = source, args = ("collide_spatial"))]
#[bench::collide_struct(setup = source, args = ("collide_struct"))]
#[bench::enum_events(setup = source, args = ("enum_events"))]
#[bench::fn_value(setup = source, args = ("fn_value"))]
#[bench::game_loop(setup = source, args = ("game_loop"))]
#[bench::label_call(setup = source, args = ("label_call"))]
#[bench::list_chain(setup = source, args = ("list_chain"))]
#[bench::list_chain_more(setup = source, args = ("list_chain_more"))]
#[bench::list_hof(setup = source, args = ("list_hof"))]
#[bench::list_hof_loop(setup = source, args = ("list_hof_loop"))]
#[bench::list_scale(setup = source, args = ("list_scale"))]
#[bench::list_update(setup = source, args = ("list_update"))]
#[bench::loop_fn(setup = source, args = ("loop_fn"))]
#[bench::loop_int(setup = source, args = ("loop_int"))]
#[bench::map_scale(setup = source, args = ("map_scale"))]
#[bench::map_update(setup = source, args = ("map_update"))]
#[bench::move_last_use(setup = source, args = ("move_last_use"))]
#[bench::recursion(setup = source, args = ("recursion"))]
#[bench::sort_cmp_option(setup = source, args = ("sort_cmp_option"))]
#[bench::sort_cmp_struct(setup = source, args = ("sort_cmp_struct"))]
#[bench::sort_ord_impl(setup = source, args = ("sort_ord_impl"))]
#[bench::stops(setup = source, args = ("stops"))]
#[bench::stops_labels(setup = source, args = ("stops_labels"))]
#[bench::str_copy(setup = source, args = ("str_copy"))]
#[bench::struct_copy(setup = source, args = ("struct_copy"))]
#[bench::struct_field(setup = source, args = ("struct_field"))]
#[bench::struct_make(setup = source, args = ("struct_make"))]
#[bench::struct_mixed(setup = source, args = ("struct_mixed"))]
#[bench::struct_mut(setup = source, args = ("struct_mut"))]
#[bench::text_join_split(setup = source, args = ("text_join_split"))]
fn compile((text, kind, registry): (String, SourceKind, Registry)) -> Program {
    black_box(compile_one(black_box(&text), kind, &registry))
}

#[library_benchmark]
#[bench::collide_index(setup = Compiled::script, args = ("collide_index"))]
#[bench::collide_int(setup = Compiled::script, args = ("collide_int"))]
#[bench::collide_spatial(setup = Compiled::script, args = ("collide_spatial"))]
#[bench::collide_struct(setup = Compiled::script, args = ("collide_struct"))]
#[bench::enum_events(setup = Compiled::script, args = ("enum_events"))]
#[bench::fn_value(setup = Compiled::script, args = ("fn_value"))]
#[bench::game_loop(setup = Compiled::script, args = ("game_loop"))]
#[bench::label_call(setup = Compiled::script, args = ("label_call"))]
#[bench::list_chain(setup = Compiled::script, args = ("list_chain"))]
#[bench::list_chain_more(setup = Compiled::script, args = ("list_chain_more"))]
#[bench::list_hof(setup = Compiled::script, args = ("list_hof"))]
#[bench::list_hof_loop(setup = Compiled::script, args = ("list_hof_loop"))]
#[bench::list_scale(setup = Compiled::script, args = ("list_scale"))]
#[bench::list_update(setup = Compiled::script, args = ("list_update"))]
#[bench::loop_fn(setup = Compiled::script, args = ("loop_fn"))]
#[bench::loop_int(setup = Compiled::script, args = ("loop_int"))]
#[bench::map_scale(setup = Compiled::script, args = ("map_scale"))]
#[bench::map_update(setup = Compiled::script, args = ("map_update"))]
#[bench::move_last_use(setup = Compiled::script, args = ("move_last_use"))]
#[bench::recursion(setup = Compiled::script, args = ("recursion"))]
#[bench::sort_cmp_option(setup = Compiled::script, args = ("sort_cmp_option"))]
#[bench::sort_cmp_struct(setup = Compiled::script, args = ("sort_cmp_struct"))]
#[bench::sort_ord_impl(setup = Compiled::script, args = ("sort_ord_impl"))]
#[bench::stops(setup = Compiled::script, args = ("stops"))]
#[bench::stops_labels(setup = Compiled::script, args = ("stops_labels"))]
#[bench::str_copy(setup = Compiled::script, args = ("str_copy"))]
#[bench::struct_copy(setup = Compiled::script, args = ("struct_copy"))]
#[bench::struct_field(setup = Compiled::script, args = ("struct_field"))]
#[bench::struct_make(setup = Compiled::script, args = ("struct_make"))]
#[bench::struct_mixed(setup = Compiled::script, args = ("struct_mixed"))]
#[bench::struct_mut(setup = Compiled::script, args = ("struct_mut"))]
#[bench::text_join_split(setup = Compiled::script, args = ("text_join_split"))]
fn run(c: Compiled) -> usize {
    black_box(run_to_end(&c.program, &c.registry))
}

library_benchmark_group!(name = scripts, benchmarks = [compile, run]);

#[library_benchmark]
#[bench::saved(setup = stopped_for_save)]
fn save(vm: yomi_core::Vm<'static>) -> usize {
    black_box(vm.save().expect("saves").len())
}

#[library_benchmark]
#[bench::saved(setup = stopped_for_save)]
fn save_persistent(vm: yomi_core::Vm<'static>) -> usize {
    black_box(vm.save_persistent().expect("saves").len())
}

#[library_benchmark]
#[bench::saved(setup = Saved::new)]
fn load(s: Saved) -> usize {
    black_box(s.load())
}

#[library_benchmark]
#[bench::saved(setup = Saved::new)]
fn load_persistent(s: Saved) {
    s.load_persistent();
}

#[library_benchmark]
#[bench::saved(setup = Saved::new)]
fn program_to_bytes(s: Saved) -> usize {
    black_box(
        s.compiled
            .program
            .to_bytes(&s.compiled.registry)
            .expect("fits")
            .len(),
    )
}

#[library_benchmark]
#[bench::saved(setup = Saved::new)]
fn program_from_bytes(s: Saved) -> Program {
    black_box(s.load_program())
}

#[library_benchmark]
#[bench::convert_2000(setup = Migration::new)]
fn migrate(m: Migration) -> usize {
    black_box(m.load().variables().len())
}

library_benchmark_group!(
    name = saves,
    benchmarks = [
        save,
        save_persistent,
        load,
        load_persistent,
        program_to_bytes,
        program_from_bytes,
        migrate
    ]
);

#[library_benchmark]
#[bench::lines_300(setup = DialectInput::new, args = (300))]
fn dialect_lower(d: DialectInput) -> usize {
    black_box(d.lower())
}

#[library_benchmark]
#[bench::lines_300(setup = DialectInput::new, args = (300))]
fn dialect_compile(d: DialectInput) -> Program {
    black_box(d.compile())
}

#[library_benchmark]
#[bench::approval(setup = ContractInput::new)]
fn verify(c: ContractInput) -> usize {
    black_box(c.verify().states)
}

#[library_benchmark]
#[bench::approval(setup = Startup::approval)]
#[bench::stops_labels(setup = Startup::script, args = ("stops_labels"))]
fn start(s: Startup) -> bool {
    let stopped = black_box(s.start());
    // Dropping the registry is not part of starting
    core::mem::forget(s);
    stopped
}

library_benchmark_group!(name = startup, benchmarks = [start]);

library_benchmark_group!(
    name = tools,
    benchmarks = [dialect_lower, dialect_compile, verify]
);

// Only the instruction counts are kept, so the cache simulation (slow) is off.
main!(
    config = LibraryBenchmarkConfig::default().tool(Callgrind::with_args(["--cache-sim=no"]));
    library_benchmark_groups = scripts, saves, startup, tools
);
