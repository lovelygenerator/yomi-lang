//! The cost of a run (`spec/host/01-execution/`, 1.9): 1 per instruction, plus amounts that grow with the size of the
//! values an operation goes through, and what commands add.

use yomi_core::{
    CommandError, Ctx, Package, PackageReg, Registry, Sugar, Vm, VmConfig, VmErrorKind, Yield,
    YomiMap, YomiType,
};

struct Work;

/// Strings and elements in every kind of value that holds others.
type Nested = (
    Vec<Option<String>>,
    YomiMap<String, Vec<i64>>,
    Result<Load, String>,
);

#[derive(Clone, YomiType)]
#[yomi(name = "work::Load")]
enum Load {
    Empty,
    Text(String),
}

impl Package for Work {
    const NAME: &'static str = "work";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Load>();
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
        reg.query("work::nested", |_: &Ctx<Work>, v: Option<Nested>| v)
            .charge_by_size();
        reg.query("work::boxed", |_: &Ctx<Work>, s: String| (s, 0i64))
            .charge_by_size();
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
        "label start {{\n    let mut xs: list<int> = []\n    let mut i = 0\n    while i < {n} {{\n        xs.push(i)\n        i += 1\n    }}\n{body}\n    できた\n}}\n"
    )
}

fn extra(body: &str, n: usize) -> u64 {
    cost(&with_list(n, body)) - cost(&with_list(n, ""))
}

// @spec: limit.cost.per-run limit.cost.sum
#[test]
fn instructions_cost_one_each() {
    let a = cost("label start {\n    let x = 1\n    できた\n}\n");
    let b = cost("label start {\n    let x = 1\n    let y = 2\n    let z = 3\n    できた\n}\n");
    assert!(b > a);
    assert!(b - a <= 4, "{a} {b}");
}

// @spec: limit.cost.when-added limit.cost.rounding limit.cost.size
#[test]
fn list_operations_add_elements_over_16() {
    let contains = "    let b = xs.contains(-1)";
    let small = extra(contains, 15);
    let big = extra(contains, 1600);
    assert_eq!(big - small, 100);
    let sort = "    let ys = xs.sorted()";
    // 1024 × 10 ÷ 16
    assert_eq!(extra(sort, 1024) - extra(sort, 1), 640);
    let eq = "    let ys = xs\n    let b = xs == ys";
    assert_eq!(extra(eq, 1600) - extra(eq, 15), 100);
}

#[test]
fn copy_on_write_adds_the_copied_elements() {
    let copy = "    let mut ys = xs\n    ys.push(1)";
    let alone = "    let mut ys: list<int> = []\n    ys.push(1)";
    let n = 3200;
    let shared = cost(&with_list(n, copy));
    let fresh = cost(&with_list(n, alone));
    // The two bodies differ by an instruction or two besides the copy
    let copied = shared as i64 - fresh as i64 - (n / 16) as i64;
    assert!(copied.abs() <= 2, "{shared} {fresh}");
}

// @spec: limit.cost.rounding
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

// @spec: limit.cost.std-commands command-reg.ctx-charge limit.cost.command-time
#[test]
fn commands_add_what_they_charge() {
    let src = |n: i64| {
        format!("use work\nlabel start {{\n    let r = work::heavy({n})\n    できた\n}}\n")
    };
    assert_eq!(cost(&src(1000)) - cost(&src(0)), 1000);
    // A charge over the limit stops the run in the command
    assert!(!fits(&src(1_000_000), 1000));
}

// @spec: command-reg.charge-by-size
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
    // Without the mark, the size of the string (24 + 1600) ÷ 128 each time
    assert_eq!(cost(&src("plain", 1600)) - cost(&src("plain", 0)), 24);
    // Strings inside a tuple count too
    assert_eq!(cost(&src("boxed", 1600)) - cost(&src("boxed", 0)), 200);
}

// @spec: command-reg.charge-by-size
#[test]
fn sized_commands_count_the_strings_and_elements_inside_every_kind_of_value() {
    let text = |n: usize| format!("\"{}\"", "a".repeat(n));
    let ints = |n: usize| format!("[{}]", vec!["1"; n].join(", "));
    // What the call adds to the cost of making the value
    let call = |xs: String, m: String, r: String| {
        let of = |call: &str| {
            cost(&format!(
                "use work\nlabel start {{\n    let a: list<Option<str>> = {xs}\n    let b: map<str, list<int>> = {m}\n    let c: Result<work::Load, str> = {r}\n    let r = {call}(Some((a, b, c)))\n    できた\n}}\n"
            ))
        };
        of("work::nested") - of("Some")
    };
    let some = |n: usize| format!("[Some({})]", text(n));
    let map = |k: usize, n: usize| format!("map {{ {}: {} }}", text(k), ints(n));
    let ok = |n: usize| format!("Ok(work::Load::Text({}))", text(n));
    // An empty one costs its size ÷ 128, which is 1 in and 1 out
    let empty = call(some(0), map(0, 0), ok(0)) - 2;
    let added = |xs, m, r| call(xs, m, r) - empty;
    // Two elements (one of the list, one of the map) are under 16
    assert_eq!(added(some(0), map(0, 0), ok(0)), 2);
    // In and out: 2 × (bytes ÷ 16)
    assert_eq!(added(some(1600), map(0, 0), ok(0)), 200);
    assert_eq!(added(some(0), map(1600, 0), ok(0)), 200);
    assert_eq!(added(some(0), map(0, 0), ok(1600)), 200);
    assert_eq!(
        added(some(0), map(0, 0), format!("Err({})", text(1600))),
        200
    );
    // All the strings are added before the division: 8 + 8 = 16
    assert_eq!(added(some(8), map(8, 0), ok(0)), 2);
    // The size ÷ 128 is more than the elements ÷ 16 (15 and 160 of them) when the values around them count
    assert_eq!(added(some(0), map(0, 13), ok(0)), 2 * 2);
    assert_eq!(added(some(0), map(0, 158), ok(0)), 2 * 11);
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

#[test]
fn push_str_adds_the_appended_bytes_over_64() {
    let make = |n: usize| {
        format!(
            "label start {{\n    let mut s = \"\"\n    s.push_str(\"{}\")\n    できた\n}}\n",
            "a".repeat(n)
        )
    };
    assert_eq!(cost(&make(6400)) - cost(&make(0)), 100);
}

/// The cost that grows with a list: of 1600 elements, less that of 320.
fn growth(expr: &str) -> u64 {
    let body = format!("    let ys = {expr}");
    extra(&body, 1600) - extra(&body, 320)
}

// @spec: limit.cost.constant-time
#[test]
fn reading_one_element_or_the_length_adds_nothing() {
    for expr in [
        "xs.len()",
        "xs.is_empty()",
        "xs[1]",
        "xs.get(1)",
        "xs.first()",
        "xs.last()",
    ] {
        assert_eq!(growth(expr), 0, "{expr}");
    }
    let of = |n: usize, expr: &str| {
        cost(&format!(
            "label start {{\n    let s = \"{}\"\n    let t = {expr}\n    できた\n}}\n",
            "a".repeat(n)
        ))
    };
    for expr in ["s.len()", "s.is_empty()", "s.is_char_boundary(1)"] {
        assert_eq!(of(6400, expr), of(0, expr), "{expr}");
    }
    // Methods that read or make a string: bytes ÷ 64
    for expr in ["s.contains(\"b\")", "s[1..]", "s.to_uppercase()"] {
        assert_eq!(of(6401, expr) - of(1, expr), 100, "{expr}");
    }
    assert_eq!(of(6400, "s[64..128]"), of(128, "s[64..128]"));
}

// @spec: limit.cost.rounding
#[test]
fn methods_that_make_lists_add_what_they_go_through() {
    for expr in ["xs.take(3)", "xs.unique()", "xs.split_at(3)", "xs[0..]"] {
        assert_eq!(growth(expr), 80, "{expr}");
    }
    // Pairs made: ÷ 4
    assert_eq!(growth("xs.zip(xs)"), 320);
    assert_eq!(growth("xs.enumerate()"), 320);
    // The lists made count too: 80 for each of the two, and the 640 lists ÷ 4
    assert_eq!(growth("xs.chunks(2)"), 320);
    assert_eq!(growth("[xs].flatten()"), 80);
    // A part costs its own length, not that of the whole list
    assert_eq!(growth("xs[0..160]"), 0);
    assert_eq!(growth("xs[xs.len() - 160..]"), 0);
    let part = |n: usize| extra(&format!("    let ys = xs[0..{n}]"), 1600);
    assert_eq!(part(1600) - part(0), 100);
}

// @spec: limit.cost.sum
#[test]
fn a_map_lookup_adds_the_bytes_of_its_key_over_64() {
    for read in ["m.get(k)", "m.contains_key(k)"] {
        let of = |n: usize| {
            let key = "a".repeat(n);
            cost(&format!(
                "label start {{\n    let k = \"{key}\"\n    let m = map {{ \"b\": 1 }}\n    let x = {read}\n    できた\n}}\n"
            ))
        };
        assert_eq!(of(640) - of(63), 10, "{read}");
    }
}
