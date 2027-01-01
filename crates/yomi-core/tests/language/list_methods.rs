//! The `list` and `map` methods: those that make new values, those that change a list in place, and receiving the value of
//! `pop` and `remove`.

use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, Input, Program, Registry, Severity, Source, Value, Vm,
    VmConfig, VmErrorKind, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    )
}

/// Runs to the end, answering every stop, and returns what was said (or the runtime error).
fn run(src: &str) -> Result<Vec<String>, VmErrorKind> {
    let reg = registry();
    let (p, _) = compile(src, &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().map_err(|e| e.kind)? {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => return Ok(out),
        }
    }
}

fn said(body: &str) -> Vec<String> {
    run(&in_start(body)).unwrap()
}

fn errors(src: &str) -> Vec<DiagCode> {
    match compile(src, &registry()) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect(),
    }
}

fn warnings(src: &str) -> Vec<DiagCode> {
    match compile(src, &registry()) {
        Ok((_, d)) | Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .map(|d| d.code)
            .collect(),
    }
}

fn in_start(body: &str) -> String {
    format!("label start {{\n{body}\n    end\n}}\n")
}

// @spec: list.len-empty-contains list.methods
#[test]
fn access_and_pairs() {
    let out = said(
        r#"    let xs = [3, 1, 4]
    @ui::say("${xs.first()} ${xs.last()} ${xs.get(1)} ${xs.get(-1)} ${xs.get(3)}")
    @ui::say("${xs.enumerate()} ${xs.zip(["a", "b"])} ${[(1, "a"), (2, "b")].unzip()}")
    let e: list<int> = []
    @ui::say("${e.first()} ${e.min()} ${e.product()} ${map { "k": 1 }.entries()}")"#,
    );
    assert_eq!(
        out,
        [
            "Some(3) Some(4) Some(1) None None",
            "[(0, 3), (1, 1), (2, 4)] [(3, a), (1, b)] ([1, 2], [a, b])",
            "None None 1 [(k, 1)]",
        ]
    );
}

#[test]
fn cutting_and_reshaping() {
    let out = said(
        r#"    let xs = [3, 1, 4, 1, 5]
    @ui::say("${xs.take(2)} ${xs.skip(3)} ${xs.take(9)} ${xs.skip(9)}")
    @ui::say("${xs.chunks(2)} ${xs.windows(4)} ${xs.windows(9)}")
    @ui::say("${[[1], [], [2, 3]].flatten()} ${[Some(1), None].flatten()}")
    let mut d = [1, 1, 2, 1]
    d.dedup()
    @ui::say("${xs.unique()} ${d} ${xs.min()} ${xs.max()} ${[2.0, 1.5].product()}")"#,
    );
    assert_eq!(
        out,
        [
            "[3, 1] [1, 5] [3, 1, 4, 1, 5] []",
            "[[3, 1], [4, 1], [5]] [[3, 1, 4, 1], [1, 4, 1, 5]] []",
            "[1, 2, 3] [1]",
            "[3, 1, 4, 5] [1, 2, 1] Some(1) Some(5) 3.0",
        ]
    );
}

// @spec: list.methods
#[test]
fn methods_with_functions() {
    let out = said(
        r#"    let xs = [3, 1, 4, 1, 5]
    @ui::say("${xs.position(|x| x == 4)} ${xs.position(|x| x > 9)}")
    @ui::say("${xs.take_while(|x| x > 2)} ${xs.skip_while(|x| x > 2)}")
    @ui::say("${xs.partition(|x| x > 2)} ${xs.group_by(|x| x % 2 == 0)}")
    @ui::say("${xs.flat_map(|x| [x, 0])} ${xs.filter_map(|x| if x > 3 { Some(x) } else { None })}")"#,
    );
    assert_eq!(
        out,
        [
            "Some(2) None",
            "[3] [1, 4, 1, 5]",
            "([3, 4, 5], [1, 1]) map { false: [3, 1, 1, 5], true: [4] }",
            "[3, 0, 1, 0, 4, 0, 1, 0, 5, 0] [4, 5]",
        ]
    );
}

// @spec: list.chain-order
#[test]
fn function_values_and_chains_give_the_same_results() {
    let src = "fn big(x: int) -> bool {\n    return x > 2\n}\n\nlabel start {\n    let xs = [3, 1, 4]\n    let f = big\n    @ui::say(\"${xs.position(f)} ${xs.partition(f)} ${xs.take_while(f)}\")\n    @ui::say(\"${xs.map(|x| x + 1).partition(|x| x > 2)} ${xs.map(|x| x * 2).group_by(|x| x > 4)}\")\n    end\n}\n";
    assert_eq!(
        run(src).unwrap(),
        [
            "Some(0) ([3, 4], [1]) [3]",
            "([4, 5], [2]) map { true: [6, 8], false: [2] }",
        ]
    );
}

// @spec: list.non-fn-methods
#[test]
fn methods_that_change_a_list() {
    let out = said(
        r#"    let mut xs = [3, 1, 4]
    xs.extend([1, 5])
    xs.retain(|x| x != 1)
    xs.swap(0, 2)
    xs.truncate(2)
    xs.pop()
    let mut grid = [[1, 2], [3, 4]]
    let i = 1
    grid[i].retain(|v| v > 3)
    @ui::say("${xs} ${grid}")"#,
    );
    assert_eq!(out, ["[5] [[1, 2], [4]]"]);
}

#[test]
fn pop_and_remove_give_their_values_where_received() {
    let out = said(
        r#"    let mut xs = [3, 1, 4]
    let last = xs.pop()
    let mut first = xs.remove(0)
    let mut m = map { "a": 1 }
    let had = m.remove("a")
    let missing = m.remove("a")
    let mut rest = [7]
    let Some(only) = rest.pop() else {
        end
    }
    let gone = rest.pop()
    first = xs.remove(0)
    @ui::say("${last} ${first} ${had} ${missing} ${only} ${gone} ${xs} ${m}")"#,
    );
    assert_eq!(out, ["Some(4) 1 Some(1) None 7 None [] map {}"]);
}

#[test]
fn pop_works_in_fns() {
    let src = "fn drop_last(mut xs: list<int>) -> Option<int> {\n    let v = xs.pop()\n    return v\n}\n\nlabel start {\n    @ui::say(\"${drop_last([1, 2])}\")\n    end\n}\n";
    assert_eq!(run(src).unwrap(), ["Some(2)"]);
}

// @spec: list.negative-count
#[test]
fn counts_out_of_range_are_runtime_errors() {
    for (body, method, value) in [
        ("let t = [1].take(-1)", "take", -1),
        ("let t = [1].skip(-2)", "skip", -2),
        ("let t = [1].chunks(0)", "chunks", 0),
        ("let t = [1].windows(-1)", "windows", -1),
        ("let mut t = [1]\n    t.truncate(-3)", "truncate", -3),
    ] {
        assert_eq!(
            run(&in_start(&format!("    {body}"))),
            Err(VmErrorKind::InvalidCount { method, value }),
            "{body}"
        );
    }
    assert!(matches!(
        run(&in_start("    let mut t = [1]\n    t.swap(0, 1)")),
        Err(VmErrorKind::IndexOutOfRange { index: 1, len: 1 })
    ));
}

// @spec: list.element-type-mismatch
#[test]
fn misuse_is_reported() {
    assert!(errors(&in_start("    let mut xs = [1]\n    let b = [xs.pop()]")).is_empty());
    assert!(
        errors(&in_start(
            "    let mut xs = [1]\n    let n = xs.len() + xs.remove(0)"
        ))
        .is_empty()
    );
    assert_eq!(
        warnings(&in_start(
            "    let mut xs = [1]\n    let b = xs.push(2)\n    @ui::say(\"${b}\")"
        )),
        [DiagCode::CallWithoutValue]
    );
    for body in [
        "let u = [1.5].unique()",
        "let u = [1].unzip()",
        "let u = [1].flatten()",
        "let u = [\"a\"].product()",
        "let u = [[1]].min()",
    ] {
        assert_eq!(
            errors(&in_start(&format!("    {body}"))),
            [DiagCode::UnsupportedElementType],
            "{body}"
        );
    }
    assert_eq!(
        errors(&in_start("    let g = [1.5].group_by(|x| x)")),
        [DiagCode::InvalidMapKey]
    );
}

// @spec: list.chain-order
#[test]
fn fused_chains_give_the_results_of_one_method_at_a_time() {
    // Lambdas written in a chain are fused into one loop; the same steps through function values are run one by one
    let src = r#"fn third(y: int) -> Option<int> {
    return if y % 3 == 0 { Some(y / 3) } else { None }
}
fn twice(x: int) -> list<int> {
    return [x, x + 1]
}
fn small(x: int) -> bool {
    return x < 7
}
fn odd(x: int) -> bool {
    return x % 2 == 1
}

label start {
    let xs = [9, 3, 8, 1, 6, 12, 5, 15, 2]
    let a = xs.map(|x| x + 1).filter_map(|y| if y % 3 == 0 { Some(y / 3) } else { None }).sum()
    let b = xs.map(|x| x + 1).filter_map(third).sum()
    @ui::say("${a} ${b}")
    let c = xs.filter(|x| x > 2).flat_map(|x| [x, x + 1]).take(5)
    let d = xs.filter(|x| x > 2).flat_map(twice).take(5)
    @ui::say("${c} ${d}")
    let e = xs.skip_while(|x| x > 2).take_while(|x| x < 7).map(|x| x * 10)
    let f = xs.skip_while(|x| x > 2).take_while(small).map(|x| x * 10)
    @ui::say("${e} ${f}")
    let g = xs.map(|x| x * 2).position(|y| y == 12)
    let h = xs.map(|x| x * 2).position(|y| y > 100)
    @ui::say("${g} ${h} ${xs.filter(|x| x > 4).position(|x| x == 6)}")
    let i = xs.flat_map(|x| [x, 0]).filter_map(|y| if y > 8 { Some(y) } else { None }).count(|y| y > 9)
    @ui::say("${i} ${xs.flat_map(|x| [x]).take_while(|x| x > 2)} ${xs.flat_map(twice).take_while(small)}")
    @ui::say("${xs.filter(odd).skip_while(|x| x > 2).filter_map(|x| if x > 4 { Some(x) } else { None })}")
    end
}
"#;
    assert_eq!(
        run(src).unwrap(),
        [
            "6 6",
            "[9, 10, 3, 4, 8] [9, 10, 3, 4, 8]",
            "[10, 60] [10, 60]",
            "Some(4) None Some(2)",
            "2 [9, 3, 8] []",
            "[5, 15]",
        ]
    );
}

// @spec: str.push-str
#[test]
fn push_str_appends_to_the_place_and_leaves_copies_alone() {
    let out = said(
        r#"    let mut s = "a"
    let t = s
    s.push_str("b")
    @s.push_str("c")
    let mut parts = ["x"]
    parts[0].push_str("y")
    let n = 3
    let mut log = ""
    for i in 0..n {
        log.push_str("${i},")
    }
    @ui::say("${s} ${t} ${parts} ${log}")"#,
    );
    assert_eq!(out, ["abc a [xy] 0,1,2,"]);
}

// @spec: str.push-str
#[test]
fn push_str_misuse_is_reported() {
    assert!(
        errors(&in_start("    let mut s = \"a\"\n    s.push_str(1)"))
            .contains(&DiagCode::TypeMismatch)
    );
    assert!(
        warnings(&in_start(
            "    let mut s = \"a\"\n    let v = s.push_str(\"b\")"
        ))
        .contains(&DiagCode::CallWithoutValue)
    );
    assert!(
        errors(&in_start("    let n = 1\n    n.push_str(\"b\")"))
            .contains(&DiagCode::UnknownMethod)
    );
}

// @spec: str.size-limit
#[test]
fn push_str_beyond_the_value_size_limit_fails() {
    let reg = registry();
    let src = in_start(
        "    let mut s = \"aaaa\"\n    s.push_str(\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\")",
    );
    let (p, _) = compile(&src, &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default().max_value_bytes(64)).unwrap();
    assert_eq!(
        vm.run().map_err(|e| e.kind).err(),
        Some(VmErrorKind::ValueTooLarge)
    );
}

// @spec: list.sort.compare-fn
#[test]
fn comparing_and_key_forms_follow_rust() {
    let out = said(
        r#"    let xs = [(1, "a"), (3, "b"), (2, "c"), (3, "d"), (1, "e")]
    let by_key = xs.sorted_by_key(|p| p.0)
    let desc = xs.sorted_by(|a, b| b.0.cmp(a.0))
    let two = xs.sorted_by(|a, b| a.0.cmp(b.0).then(b.1.cmp(a.1)))
    @ui::say("${by_key} ${desc} ${two}")
    @ui::say("${xs.min_by_key(|p| p.0)} ${xs.max_by_key(|p| p.0)} ${xs.min_by(|a, b| a.0.cmp(b.0))} ${xs.max_by(|a, b| a.0.cmp(b.0))}")
    let ns = [3, 1, 3]
    @ui::say("${ns.max()} ${[(1, 0), (1, 1)].max()} ${ns.iter().max_by_key(|n| n)} ${ns.iter().min_by(|a, b| a.cmp(b))}")"#,
    );
    assert_eq!(
        out,
        [
            "[(1, a), (1, e), (2, c), (3, b), (3, d)] [(3, b), (3, d), (2, c), (1, a), (1, e)] [(1, e), (1, a), (2, c), (3, d), (3, b)]",
            "Some((1, a)) Some((3, d)) Some((1, a)) Some((3, d))",
            "Some(3) Some((1, 1)) Some(3) Some(1)",
        ]
    );
}

// @spec: ordering.methods
#[test]
fn reduce_scan_and_ordering_methods() {
    let out = said(
        r#"    let xs = [1, 2, 3]
    let e: list<int> = []
    @ui::say("${xs.reduce(|a, b| a + b)} ${e.reduce(|a, b| a + b)} ${xs.scan(0, |a, x| a + x)} ${xs.iter().scan(10, |a, x| a - x).collect()}")
    let o = 1.cmp(2)
    @ui::say("${o} ${o.reverse()} ${"b".cmp("a")} ${true.cmp(false)} ${(1, 2).cmp((1, 2))} ${o.is_lt()} ${o.is_ge()} ${Ordering::Equal.then(o)}")"#,
    );
    assert_eq!(
        out,
        [
            "Some(6) None [1, 3, 6] [9, 7, 4]",
            "Ordering::Less Ordering::Greater Ordering::Greater Ordering::Greater Ordering::Equal true false Ordering::Less",
        ]
    );
}

// @spec: list.sort.legacy-key-fn
#[test]
fn old_one_parameter_by_forms_warn_and_keep_working() {
    let src = in_start(
        r#"    let xs = [3, 1, 2]
    let a = xs.sorted_by(|x| x)
    let b = xs.map(|x| x * 2).min_by(|x| x)
    let k = |x: int| -x
    let c = xs.max_by(k)
    @ui::say("${a} ${b} ${c}")"#,
    );
    let (_, warnings) = compile(&src, &registry()).unwrap();
    let deprecated = warnings
        .iter()
        .filter(|d| d.code == DiagCode::DeprecatedBuiltin)
        .count();
    assert_eq!(deprecated, 3, "{warnings:?}");
    assert_eq!(run(&src).unwrap(), ["[1, 2, 3] Some(2) Some(1)"]);
}

// @spec: list.sort.legacy-key-fn
#[test]
fn old_one_parameter_by_forms_take_a_function_value() {
    let src = in_start(
        r#"    let key = |p: (int, str)| -p.0
    let xs = [(1, "a"), (3, "b"), (1, "c"), (2, "d")]
    let it = || -> Iter<(int, str)> { xs.iter().filter(|p| p.1 != "d") }
    @ui::say("${xs.sorted_by(key)} ${it().min_by(key)} ${it().max_by(key)}")"#,
    );
    let (_, warnings) = compile(&src, &registry()).unwrap();
    assert!(
        warnings
            .iter()
            .all(|d| d.code == DiagCode::DeprecatedBuiltin)
    );
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert_eq!(
        run(&src).unwrap(),
        ["[(3, b), (2, d), (1, a), (1, c)] Some((3, b)) Some((1, c))"]
    );
}

#[test]
fn map_insert_gives_the_old_value() {
    let out = said(
        r#"    let mut m = map { "a": 1, "b": 2 }
    let old = m.insert("a", 10)
    m.insert("c", 3)
    @ui::say("${old} ${m.insert("d", 4)} ${m}")
    let mut bag = map { "x": map { "k": 1 } }
    let key = "x"
    @ui::say("${bag[key].insert("k", 5)} ${bag[key].insert("j", 6)} ${bag}")
    @m.insert("e", 5)
    @ui::say("${m.len()}")"#,
    );
    assert_eq!(
        out,
        [
            "Some(1) None map { a: 10, b: 2, c: 3, d: 4 }",
            "Some(1) None map { x: map { k: 5, j: 6 } }",
            "5",
        ]
    );
}

#[test]
fn map_insert_checks_its_arguments() {
    let codes = errors(&in_start(
        "    let mut m = map { \"a\": 1 }\n    m.insert(\"b\")\n    let x = m.insert(1, 2)",
    ));
    assert_eq!(codes, [DiagCode::ArgCount, DiagCode::TypeMismatch]);
}

// @spec: iter.rev
#[test]
fn rev_on_any_iterator() {
    let out = said(
        r#"    let xs = [3, 1, 4]
    @ui::say("${xs.iter().rev().collect()} ${"abc".chars().rev().collect()}")
    @ui::say("${xs.iter().enumerate().rev().collect()} ${xs.iter().map(|x| x * 2).filter(|x| x > 2).rev().collect()}")
    @ui::say("${(0..4).iter().rev().collect()} ${(0..4).rev().collect()} ${xs.iter().rev().rev().collect()}")
    @ui::say("${xs.iter().skip(1).rev().first()} ${map { "a": 1, "b": 2 }.iter().rev().collect()}")"#,
    );
    assert_eq!(
        out,
        [
            "[4, 1, 3] [c, b, a]",
            "[(2, 4), (1, 1), (0, 3)] [8, 6]",
            "[3, 2, 1, 0] [3, 2, 1, 0] [3, 1, 4]",
            "Some(4) [(b, 2), (a, 1)]",
        ]
    );
}
