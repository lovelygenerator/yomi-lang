//! A lambda gives the same result whether the types of its parameters are written or not: `list` methods write the body of
//! an untyped one in their loop, and a chain of them in one loop.

use yomi_core::{Registry, Vm, VmConfig};

use crate::util::{compile_modules, run_all, ui_registry};

const DECLS: &str = "\
struct P {
    n: int,
    w: list<int>,
}
fn opt(n: int) -> Option<int> {
    if n % 2 == 1 {
        Some(n)
    } else {
        None
    }
}
fn add(k: &mut int) -> int {
    k += 5
    0
}
";

fn texts(src: &str, reg: &Registry) -> Vec<String> {
    let prog = compile_modules(&[("main", src)], reg).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut vm = Vm::new(&prog, reg, VmConfig::default()).unwrap();
    let mut out = run_all(&mut vm, 1000);
    out.pop();
    out
}

fn error_codes(src: &str, reg: &Registry) -> Vec<&'static str> {
    match compile_modules(&[("main", src)], reg) {
        Ok(_) => Vec::new(),
        Err(d) => d.iter().map(|d| d.code.as_str()).collect(),
    }
}

/// The methods, with `$b` for the body of a lambda on `int` that gives an `int`.
const INTS: [&str; 6] = [
    "map(|$p| $b)",
    "sorted_by_key(|$p| $b)",
    "min_by_key(|$p| $b)",
    "max_by_key(|$p| $b)",
    "group_by(|$p| $b)",
    "fold(0, |a: int, $p| $b)",
];

/// The methods that take a lambda that gives a `bool`.
const BOOLS: [&str; 9] = [
    "filter(|$p| $b)",
    "any(|$p| $b)",
    "all(|$p| $b)",
    "find(|$p| $b)",
    "count(|$p| $b)",
    "position(|$p| $b)",
    "partition(|$p| $b)",
    "take_while(|$p| $b)",
    "skip_while(|$p| $b)",
];

/// What comes before the method: alone, after a stage, and after a stage that reads the element again.
const BEFORE: [&str; 4] = [
    "",
    ".map(|m| m)",
    ".filter(|m| true)",
    ".filter(|mut m| {\nm += 100\nm > 0\n})",
];

/// A receiver, the type of its elements, a body that changes the parameter and gives an `int`, and one that gives a `bool`.
const ELEMENTS: [(&str, &str, &str, &str); 4] = [
    (
        "[3, 1, 2]",
        "int",
        "{\nn = 7 - n\nn\n}",
        "{\nn = 7 - n\nn < 6\n}",
    ),
    (
        "[[3], [1, 1], []]",
        "list<int>",
        "{\nn.push(9)\nn.len() * n[0]\n}",
        "{\nn.push(9)\nn[0] < 9\n}",
    ),
    (
        "[P { n: 1, w: [5] }, P { n: 4, w: [] }]",
        "P",
        "{\nn.n += 1\nn.w.push(n.n)\nn.w[0]\n}",
        "{\nn.n += 1\nn.w.push(n.n)\nn.w[0] == 5\n}",
    ),
    (
        "[\"b\", \"a\"]",
        "str",
        "{\nn += \"z\"\nn.len()\n}",
        "{\nn += \"z\"\nn == \"bz\"\n}",
    ),
];

fn fill(method: &str, param: &str, body: &str) -> String {
    method.replace("$p", param).replace("$b", body)
}

/// Runs each expression in a label and in a `fn`; both must give the same text.
fn values(exprs: &[(String, String)], reg: &Registry) -> Vec<String> {
    let mut out = Vec::new();
    for part in exprs.chunks(60) {
        let mut fns = String::new();
        let mut lines = String::new();
        for (i, (before, e)) in part.iter().enumerate() {
            fns += &format!("fn a{i}() -> str {{\n{before}let r = {e}\n\"${{r}}\"\n}}\n");
            lines +=
                &format!("if true {{\n{before}let r = {e}\n@ui::say(\"${{r}};${{a{i}()}}\")\n}}\n");
        }
        let src = format!("{DECLS}{fns}label start {{\n{lines}end\n}}\n");
        out.extend(texts(&src, reg));
    }
    assert_eq!(out.len(), exprs.len());
    out.into_iter()
        .zip(exprs)
        .map(|(text, (_, e))| {
            let (label, f) = text.split_once(';').unwrap();
            assert_eq!(label, f, "label and fn differ: {e}");
            label.to_string()
        })
        .collect()
}

// @spec: mut.positions value.semantics
#[test]
fn a_mut_parameter_is_a_copy_of_the_element() {
    let reg = ui_registry(&[], |_| {});
    let mut exprs = Vec::new();
    for (xs, ty, int, boolean) in ELEMENTS {
        for (method, body) in INTS
            .iter()
            .map(|m| (m, int))
            .chain(BOOLS.iter().map(|m| (m, boolean)))
        {
            for before in BEFORE {
                if before.contains("+= 100") && ty != "int" {
                    continue;
                }
                let of = |param: &str| {
                    let call = fill(method, param, body).replace("a: int", "a");
                    (String::new(), format!("{xs}{before}.{call}"))
                };
                exprs.push(of("mut n"));
                let typed = fill(method, &format!("mut n: {ty}"), body);
                exprs.push((String::new(), format!("{xs}{before}.{typed}")));
            }
        }
    }
    let got = values(&exprs, &reg);
    let wrong: Vec<String> = got
        .chunks(2)
        .zip(exprs.chunks(2))
        .filter(|(g, _)| g[0] != g[1])
        .map(|(g, e)| format!("{}: {} (typed: {})", e[0].1, g[0], g[1]))
        .collect();
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

// @spec: mut.positions value.semantics
#[test]
fn retain_with_a_mut_parameter_keeps_the_elements_as_they_are() {
    let src = "\
struct H {
    xs: list<int>
}
save var G: list<int> = [1, 2, 3]
fn keep(xs: &mut list<int>) {
    xs.retain(|mut n| {
        n += 10
        n > 11
    })
}
label start {
    let mut a = [1, 2, 3]
    keep(&mut a)
    let mut h = H { xs: [1, 2, 3] }
    h.xs.retain(|mut n| {
        n += 10
        n > 11
    })
    let mut l = [[0], [1, 2, 3]]
    l[1].retain(|mut n| {
        n += 10
        n > 11
    })
    G.retain(|mut n| {
        n += 10
        n > 11
    })
    let mut m = map { 1: [1], 2: [2] }
    m.retain(|k, mut v| {
        v.push(k)
        v[0] > 1
    })
    @ui::say(\"${a} ${h.xs} ${l} ${G} ${m}\")
    end
}
";
    let reg = ui_registry(&[], |_| {});
    assert_eq!(
        texts(src, &reg),
        ["[2, 3] [2, 3] [[0], [2, 3]] [2, 3] map { 2: [2] }"]
    );
}

// @spec: lambda.return-type
#[test]
fn a_written_return_type_decides_the_value_of_every_method() {
    let reg = ui_registry(&[], |_| {});
    // `$p` is the parameter with or without a type
    let cases = [
        ("[1, 2].map(|$p| -> float { 1 })[0] / 2", "0.5"),
        ("[1, 2].map(|m| m).map(|$p| -> float { 1 })[0] / 2", "0.5"),
        ("[1, 2].map(|$p| -> Option<int> { None })", "[None, None]"),
        ("[1, 2].flat_map(|$p| -> list<float> { [1] })[1] / 2", "0.5"),
        ("[1, 2].flat_map(|$p| -> list<int> { [] })", "[]"),
        (
            "[1, 2].filter_map(|$p| -> Option<float> { Some(1) })[0] / 2",
            "0.5",
        ),
        ("[1, 2].filter_map(|$p| -> Option<int> { None }).len()", "0"),
        ("[2, 1].sorted_by_key(|$p| -> float { 1 })", "[2, 1]"),
        ("[2, 1].min_by_key(|$p| -> float { 1 })", "Some(2)"),
        (
            "[2, 1].group_by(|$p| -> str { \"a\" })",
            "map { a: [2, 1] }",
        ),
        ("[2, 1].fold(0.5, |a, $p| -> float { 1 }) / 2", "0.5"),
        ("[2, 1].filter(|$p| -> bool { n > 1 })", "[2]"),
        ("[2, 1].map(|m| m).any(|$p| -> bool { n > 1 })", "true"),
    ];
    let exprs: Vec<(String, String)> = cases
        .iter()
        .flat_map(|(e, _)| {
            let typed = e.replace("$p", "n: int").replace("|a, ", "|a: float, ");
            [e.replace("$p", "n"), typed].map(|e| (String::new(), e))
        })
        .collect();
    let got = values(&exprs, &reg);
    for (i, (e, want)) in cases.iter().enumerate() {
        assert_eq!([&got[2 * i], &got[2 * i + 1]], [want, want], "{e}");
    }

    let wrong = [
        ("n", "-> str", "type_mismatch"),
        ("n", "-> Nope", "unknown_type"),
    ];
    for method in INTS
        .iter()
        .chain(&BOOLS)
        .chain(&["flat_map(|$p| $b)", "filter_map(|$p| $b)"])
    {
        for before in ["", ".map(|m| m)"] {
            for param in ["n", "n: int"] {
                for (body, ret, code) in wrong {
                    let call = method.replace("$p| $b", &format!("{param}| {ret} {{ {body} }}"));
                    let src = format!("fn f() {{\n    let _r = [1]{before}.{call}\n}}\n");
                    let codes = error_codes(&src, &reg);
                    assert!(codes.contains(&code), "{src}{codes:?}");
                }
            }
        }
    }
}

// @spec: lambda.capture
#[test]
fn the_lambdas_of_a_chain_capture_before_the_first_value_of_fold_is_evaluated() {
    let reg = ui_registry(&[], |_| {});
    // What changes `k` from 1 to 6 and gives 0
    let inits = [
        ("", "add(&mut k)"),
        ("", "0 + add(&mut k)"),
        ("", "[add(&mut k)][0]"),
        ("let mut p = P { n: 1, w: [7, 6] }\n", "p.w.remove(0) - 7"),
        ("let mut q = [0, 7, 8, 9, 10, 11]\n", "q.remove(0)"),
    ];
    let mut exprs = Vec::new();
    let mut want = Vec::new();
    for (i, (vars, init)) in inits.iter().enumerate() {
        let k = ["k", "k", "k", "p.w.len()", "q.len()"][i];
        let (before, after) = [(1, 6), (1, 6), (1, 6), (2, 1), (6, 5)][i];
        for (chain, map) in [
            (format!("[1, 2].map(|x| x + {k})"), before),
            (format!("[1, 2].filter(|x| x > 0).map(|x| x + {k})"), before),
            (format!("[1, 2].flat_map(|x| [x + {k}])"), before),
            (format!("[1, 2].filter_map(|x| Some(x + {k}))"), before),
            (format!("[1, 2].iter().map(|x| x + {k})"), before),
        ] {
            for (last, at_last) in [
                ("a * 100 + x".to_string(), 0),
                (format!("a * 100 + x + {k}"), after),
            ] {
                for param in ["|a, x|", "|a: int, x: int|"] {
                    exprs.push((
                        format!("let mut k = 1\n{vars}"),
                        format!("{chain}.fold({init}, {param} {last})"),
                    ));
                    want.push(((1 + map + at_last) * 100 + 2 + map + at_last).to_string());
                }
            }
        }
    }
    let got = values(&exprs, &reg);
    let wrong: Vec<String> = got
        .iter()
        .zip(&want)
        .zip(&exprs)
        .filter(|((g, w), _)| g != w)
        .map(|((g, w), e)| format!("{}: {g}, not {w}", e.1))
        .collect();
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

// @spec: lambda.form
#[test]
fn a_question_mark_leaves_the_lambda_and_not_the_loop() {
    let reg = ui_registry(&[], |_| {});
    let cases = [
        ("[1, 2, 3].filter_map(|$p| Some(opt(n)? * 2))", "[2, 6]"),
        (
            "[1, 2, 3].map(|m| m).filter_map(|$p| Some(opt(n)? * 2))",
            "[2, 6]",
        ),
        (
            "[1, 2, 3].filter_map(|$p| Some(opt(n)? * 2)).filter(|n| n > 2)",
            "[6]",
        ),
        ("[1, 2].map(|$p| Some(opt(n)?))", "[Some(1), None]"),
        (
            "[1, 2].map(|$p| -> Option<int> {\nlet v = opt(n)?\nSome(v * 2)\n})",
            "[Some(2), None]",
        ),
        (
            "[1, 2].map(|$p| {\nif n > 0 {\nlet v = [opt(n)?]\nreturn Some(v[0])\n}\nSome(9)\n})",
            "[Some(1), None]",
        ),
        (
            "[1, 2].map(|$p| {\nwhile opt(n)? > 5 {\n}\nSome(n)\n})",
            "[Some(1), None]",
        ),
        (
            "[1, 2].map(|$p| [n].map(|k| Some(opt(k)?)))",
            "[[Some(1)], [None]]",
        ),
    ];
    let exprs: Vec<(String, String)> = cases
        .iter()
        .flat_map(|(e, _)| [e.replace("$p", "n"), e.replace("$p", "n: int")])
        .map(|e| (String::new(), e))
        .collect();
    let got = values(&exprs, &reg);
    for (i, (e, want)) in cases.iter().enumerate() {
        assert_eq!([&got[2 * i], &got[2 * i + 1]], [want, want], "{e}");
    }
}

// @spec: for.mut
#[test]
fn places_named_in_the_lambdas_of_a_chain_are_written() {
    let reg = ui_registry(&[], |_| {});
    let sum = "{\nlet mut ys = [1, 2]\nfor y in &mut ys {\ny += n\n}\nys[0] + ys[1]\n}";
    let ends = ["filter(|m| m > 0)", "map(|m| m)", "sorted_by_key(|m| m)"];
    let mut cases: Vec<(String, &str)> = ends
        .iter()
        .map(|end| (format!("[1, 2].map(|n| {sum}).{end}"), "[5, 7]"))
        .collect();
    cases.push((format!("[1, 2].map(|n| {sum})"), "[5, 7]"));
    cases.push((format!("[1, 2].map(|n| n).fold(0, |a, n| {sum})"), "7"));
    cases.push((format!("[1, 2].min_by_key(|n| {sum})"), "Some(1)"));
    let exprs: Vec<(String, String)> = cases
        .iter()
        .map(|(e, _)| (String::new(), e.clone()))
        .collect();
    for (got, (e, want)) in values(&exprs, &reg).iter().zip(&cases) {
        assert_eq!(got, want, "{e}");
    }
}
