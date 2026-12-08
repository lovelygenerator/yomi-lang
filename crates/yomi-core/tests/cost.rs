//! The cost of a run (`spec/host/01-execution.md`, 1.9): 1 per instruction, plus amounts that grow with the size of the
//! values an operation goes through, and what commands add.

use yomi_core::{
    CommandError, Ctx, Package, PackageReg, Registry, Sugar, Vm, VmConfig, VmErrorKind, Yield,
};

struct Work;

impl Package for Work {
    const NAME: &'static str = "work";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query(
            "work::heavy",
            |ctx: &Ctx<Work>, n: i64| -> Result<i64, CommandError> {
                ctx.charge(n as u64)?;
                Ok(n)
            },
        );
        reg.query("work::echo", |_: &Ctx<Work>, s: String| s)
            .charge_by_size();
        reg.query("work::plain", |_: &Ctx<Work>, s: String| s);
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.package::<Work>().unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

/// Whether the script reaches its first stop within `limit`.
fn fits(src: &str, limit: u64) -> bool {
    let reg = registry();
    let program = compile_script(src, "main", &reg).unwrap();
    let cfg = VmConfig::default().max_cost_per_run(Some(limit));
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    match vm.run() {
        Ok(Yield::Stop { .. }) => true,
        Err(e) if e.kind == VmErrorKind::CostLimitExceeded => false,
        other => panic!("{other:?}"),
    }
}

/// The smallest limit with which the script reaches its first stop (the cost of that run).
fn cost(src: &str) -> u64 {
    let (mut lo, mut hi) = (0u64, 1u64 << 32);
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if fits(src, mid) { hi = mid } else { lo = mid }
    }
    hi
}

/// A script that builds a list of `n` integers, then runs `body`, then stops.
fn with_list(n: usize, body: &str) -> String {
    format!(
        "label start {{\n    let xs: list<int> = []\n    let i = 0\n    while i < {n} {{\n        xs.push(i)\n        i += 1\n    }}\n{body}\n    できた\n}}\n"
    )
}

fn extra(body: &str, n: usize) -> u64 {
    cost(&with_list(n, body)) - cost(&with_list(n, ""))
}

#[test]
fn instructions_cost_one_each() {
    let a = cost("label start {\n    let x = 1\n    できた\n}\n");
    let b = cost("label start {\n    let x = 1\n    let y = 2\n    let z = 3\n    できた\n}\n");
    assert!(b > a);
    assert!(b - a <= 4, "{a} {b}");
}

#[test]
fn list_operations_add_elements_over_16() {
    let contains = "    let b = xs.contains(-1)";
    let small = extra(contains, 15);
    let big = extra(contains, 1600);
    assert_eq!(big - small, 100);
    let sort = "    let ys = xs.sort()";
    // 1024 × 10 ÷ 16
    assert_eq!(extra(sort, 1024) - extra(sort, 1), 640);
    let eq = "    let ys = xs\n    let b = xs == ys";
    assert_eq!(extra(eq, 1600) - extra(eq, 15), 100);
}

#[test]
fn copy_on_write_adds_the_copied_elements() {
    let copy = "    let ys = xs\n    ys.push(1)";
    let alone = "    let ys: list<int> = []\n    ys.push(1)";
    let n = 3200;
    let shared = cost(&with_list(n, copy));
    let fresh = cost(&with_list(n, alone));
    // The two bodies differ by an instruction or two besides the copy
    let copied = shared as i64 - fresh as i64 - (n / 16) as i64;
    assert!(copied.abs() <= 2, "{shared} {fresh}");
}

#[test]
fn strings_add_bytes_over_64() {
    let make = |n: usize| {
        format!(
            "label start {{\n    let s = \"{}\"\n    let t = \"${{s}}!\"\n    できた\n}}\n",
            "a".repeat(n)
        )
    };
    // 6399 + 1 bytes ÷ 64 = 100; 63 + 1 ÷ 64 = 1
    assert_eq!(cost(&make(6399)) - cost(&make(63)), 99);
}

#[test]
fn commands_add_what_they_charge() {
    let src = |n: i64| {
        format!("use work\nlabel start {{\n    let r = work::heavy({n})\n    できた\n}}\n")
    };
    assert_eq!(cost(&src(1000)) - cost(&src(0)), 1000);
    // A charge over the limit stops the run in the command
    assert!(!fits(&src(1_000_000), 1000));
}

#[test]
fn sized_commands_add_their_input_and_output() {
    let src = |f: &str, n: usize| {
        format!(
            "use work\nlabel start {{\n    let r = work::{f}(\"{}\")\n    できた\n}}\n",
            "a".repeat(n)
        )
    };
    // 1600 bytes in, 1600 bytes out: 100 + 100
    assert_eq!(cost(&src("echo", 1600)) - cost(&src("echo", 0)), 200);
    assert_eq!(cost(&src("plain", 1600)), cost(&src("plain", 0)));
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
