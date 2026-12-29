//! Edits that change nothing in what a script does (lines added before the code, another variable and label, the standard
//! format): a stopped VM reloaded with the edited script goes on the same way

use super::fibers::{all_resolved, lockstep, shrink};
use super::*;

/// Script generators, by name.
type Scripts = [(&'static str, fn(u64) -> String); 8];

const SCRIPTS: Scripts = [
    ("valid", |s| gen_script(&mut Rng::new(s))),
    ("composite", |s| {
        composite::gen_composite_script(&mut Rng::new(s))
    }),
    ("fn", |s| functions::gen_fn_script(&mut Rng::new(s))),
    ("exits", |s| exits::gen_pair(s).0[0].clone()),
    ("mut heads", |s| mut_heads::gen_pair(&mut Rng::new(s)).0),
    ("map", |s| gen_map_script(&mut Rng::new(s)).0),
    ("label values", |s| {
        label_values::gen_pair(&mut Rng::new(s)).0
    }),
    ("flows", fibers::gen_script),
];

/// The script after other declarations, with an empty line and a comment at the start of every label and `fn`.
fn shifted(src: &str) -> String {
    let mut out =
        String::from("// 足した行\nsave var added: int = 7\nlabel first_added {\n足した行\n}\n\n");
    for line in src.lines() {
        out.push_str(line);
        out.push('\n');
        let head = line.trim_start().trim_start_matches("pub ");
        if (head.starts_with("label ") || head.starts_with("fn ")) && line.ends_with('{') {
            out.push_str("\n// 足した行\n");
        }
    }
    out
}

#[cfg(feature = "fmt")]
fn formatted(src: &str) -> String {
    let sources = [yomi_core::Source::script("main", src)];
    yomi_core::tools::format::format_source(&sources, "main").unwrap()
}

/// The variables without the numbers of labels, which the added label changes.
fn plain(vars: &[yomi_core::Variable]) -> String {
    let text = format!("{vars:?}");
    let mut parts = text.split("Label(");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |out, p| {
        out + "Label(" + p.trim_start_matches(|c: char| c.is_ascii_digit())
    })
}

fn check(edit: fn(&str) -> String, seed: u64, src: &str, prog: &Program) {
    let reg = registry();
    let new = compile_ok(&edit(src), &reg);
    let mut is_new = false;
    let swap = |_: &mut Rng, b| {
        is_new = !is_new;
        let (vm, report) = Vm::reload(&b, if is_new { &new } else { prog }).unwrap();
        all_resolved(&report);
        vm
    };
    let _ = lockstep(prog, &reg, seed, swap, |x, a, y, b| {
        assert_eq!(x, y);
        assert_eq!(a.waiting(), b.waiting());
        assert_eq!(a.fibers(), b.fibers());
        let mut vars = b.variables();
        vars.retain(|v| v.name != "added");
        assert_eq!(plain(&a.variables()), plain(&vars));
    });
}

fn each_script(edit: fn(&str) -> String) {
    let check: &dyn Fn(u64, &str, &Program) = &|seed, src, prog| check(edit, seed, src, prog);
    for (name, script) in SCRIPTS {
        for case in 0..case_count().div_ceil(4) {
            let seed = base_seed() + 0xE000 + case as u64;
            let src = script(seed);
            let prog = compile_ok(&src, &registry());
            if let Err(p) = catch_unwind(AssertUnwindSafe(|| check(seed, &src, &prog))) {
                let small = shrink(check, seed, &src);
                eprintln!("--- 失敗した台本（{name} seed={seed}、縮めたもの）\n{small}");
                std::panic::resume_unwind(p);
            }
        }
    }
}

#[test]
fn lines_and_declarations_added_before_the_code_keep_every_position() {
    each_script(shifted);
}

#[cfg(feature = "fmt")]
#[test]
fn formatting_keeps_every_position() {
    each_script(formatted);
}

/// The conditions a label can be given: always true, with and without `old(…)` values kept in the frame.
const CONDITIONS: [&str; 5] = [
    "|r| r == r && old(n) == n",
    "|r| old(log.len()) <= log.len() + r * 0",
    "|r| (r > 0 || r <= 0) && old(total) == old(total)",
    "|r| r != r + 1",
    "|r| old(n + total) * 0 == r * 0 && old([n, 1]).len() == 2",
];

/// Other `#[ensures]` on the labels: some of those there are gone, the others are in another order, and some are added.
fn contracted(src: &str) -> String {
    let (mut out, mut before) = (String::new(), Vec::new());
    let mut rng = Rng::new(src.len() as u64);
    for line in src.lines() {
        if line.starts_with("#[ensures") {
            before.push(line.to_string());
            continue;
        }
        if line.starts_with("label w") {
            before.retain(|_| rng.chance(2, 3));
            before.reverse();
            for _ in 0..rng.below(3) {
                let new = format!("#[ensures({})]", rng.pick(&CONDITIONS));
                before.insert(rng.below(before.len() + 1), new);
            }
            before.drain(..).for_each(|l| out = format!("{out}{l}\n"));
        }
        out = format!("{out}{line}\n");
    }
    out
}

#[test]
fn contracts_added_to_and_taken_from_labels_keep_every_position() {
    let check: &dyn Fn(u64, &str, &Program) = &|seed, src, prog| check(contracted, seed, src, prog);
    for case in 0..case_count() {
        let seed = base_seed() + 0xE000 + case as u64;
        let src = contracted(&fibers::gen_script(seed));
        let prog = compile_ok(&src, &registry());
        if let Err(p) = catch_unwind(AssertUnwindSafe(|| check(seed, &src, &prog))) {
            let small = shrink(check, seed, &src);
            eprintln!("--- 失敗した台本（seed={seed}、縮めたもの）\n{small}");
            std::panic::resume_unwind(p);
        }
    }
}
