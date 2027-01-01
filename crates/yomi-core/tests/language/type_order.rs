//! The order in which the parts of a value are written does not decide whether its type is known: the ones whose type only
//! the others tell (`None`, `[]`, `Tree::Leaf`, `id(None)`, `|x| x`) can come first.

use yomi_core::{Registry, Vm, VmConfig};

use crate::util::{compile_modules, run_all, ui_registry};

const DECLS: &str = "\
enum Tree<T> {
    Leaf,
    Node(T),
    Named { v: T, rest: list<T> },
}
struct Slot<T> {
    v: Option<T>,
}
struct Two<T> {
    a: T,
    b: T,
}
enum Both<T> {
    Of(T, T),
    With { a: T, b: T },
}
fn id<T>(x: T) -> T {
    x
}
fn two<T>(a: T, b: T) -> list<T> {
    [a, b]
}
";

/// Values whose type another decides, and one that decides it.
const PAIRS: [(&str, &str); 17] = [
    ("None", "Some(\"a\")"),
    ("None", "Some(1)"),
    ("[]", "[1]"),
    ("[]", "[[2.5]]"),
    ("[None]", "[Some(1)]"),
    ("[[], []]", "[[1], []]"),
    ("map {}", "map { 1: \"a\" }"),
    ("map { 1: None }", "map { 2: Some(1) }"),
    ("Some(None)", "Some(Some(1))"),
    ("(None, 1)", "(Some(2), 3)"),
    ("id(None)", "Some(1)"),
    ("id([])", "id([1])"),
    ("Tree::Leaf", "Tree::Node(\"a\")"),
    ("Tree::Node(None)", "Tree::Node(Some(1))"),
    (
        "Tree::Named { v: None, rest: [] }",
        "Tree::Named { v: Some(1), rest: [None] }",
    ),
    ("Slot { v: None }", "Slot { v: Some(1) }"),
    ("Slot { v: id(None) }", "Slot { v: Some([1]) }"),
];

/// Where the two values meet, `$x` and `$y`, as statements that set `r`.
const PLACES: [&str; 16] = [
    "let r = [$x, $y]",
    "let r = [$x, $x, $y]",
    "let r = map { 1: $x, 2: $y }",
    "let r = if on { $x } else { $y }",
    "let r = if on { $x } else if !on { $x } else { $y }",
    "let r = match n { 1 => $x, 2 => $x, _ => $y }",
    "let r = match n { 1 => match n { 1 => $x, _ => $x }, _ => $y }",
    "let r = two($x, $y)",
    "let r = Two { a: $x, b: $y }",
    "let r = Both::Of($x, $y)",
    "let r = Both::With { a: $x, b: $y }",
    "let r = $x == $y",
    "let r = [($x, 1), ($y, 2)]",
    "let r = [[$x], [$y]]",
    "let r = two(a: $x, b: $y)",
    "let r = [Some($x), Some($y)]",
];

fn texts(src: &str, reg: &Registry) -> Vec<String> {
    let prog = compile_modules(&[("main", src)], reg).unwrap_or_else(|e| {
        let line = src.lines().nth(e[0].line as usize - 1).unwrap_or_default();
        panic!("{:?}\n{line}", e[0])
    });
    let mut vm = Vm::new(&prog, reg, VmConfig::default()).unwrap();
    let mut out = run_all(&mut vm, 5000);
    out.pop();
    out
}

/// The text that each list of statements leaves in `r`.
fn values(bodies: &[String], reg: &Registry) -> Vec<String> {
    let mut out = Vec::new();
    for part in bodies.chunks(100) {
        let mut src = DECLS.to_string();
        let mut lines = String::new();
        for (i, body) in part.iter().enumerate() {
            src += &format!("fn f{i}(on: bool, n: int) -> str {{\n{body}\n\"${{r}}\"\n}}\n");
            lines += &format!("@ui::say(f{i}(true, 1))\n");
        }
        src += &format!("label start {{\n{lines}end\n}}\n");
        out.extend(texts(&src, reg));
    }
    out
}

// @spec: value-block.same-type generic.list-literal-elements
#[test]
fn a_value_takes_its_type_from_the_others_wherever_it_is_written() {
    let reg = ui_registry(&[], |_| {});
    let mut bodies = Vec::new();
    for (open, whole) in PAIRS {
        for place in PLACES {
            if open.contains("Tree") && place.contains("==") && whole.contains("rest") {
                continue;
            }
            // In a variable, a value has the type of its own
            let fill = |x: &str, y: &str| place.replace("$x", x).replace("$y", y);
            bodies.push(fill(open, whole));
            let ty = typed(whole);
            bodies.push(format!(
                "let x: {ty} = {open}\nlet y: {ty} = {whole}\n{}",
                fill("x", "y")
            ));
            bodies.push(fill(whole, open));
            bodies.push(format!(
                "let x: {ty} = {open}\nlet y: {ty} = {whole}\n{}",
                fill("y", "x")
            ));
        }
    }
    let got = values(&bodies, &reg);
    assert_eq!(got.len(), bodies.len());
    let wrong: Vec<String> = got
        .chunks(2)
        .zip(bodies.chunks(2))
        .filter(|(g, _)| g[0] != g[1])
        .map(|(g, b)| format!("{}: {}, not {}", b[0], g[0], g[1]))
        .collect();
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

/// The type of one of [`PAIRS`].
fn typed(whole: &str) -> &'static str {
    match whole {
        "Some(\"a\")" => "Option<str>",
        "Some(1)" => "Option<int>",
        "[1]" | "id([1])" => "list<int>",
        "[[2.5]]" => "list<list<float>>",
        "[Some(1)]" => "list<Option<int>>",
        "[[1], []]" => "list<list<int>>",
        "map { 1: \"a\" }" => "map<int, str>",
        "map { 2: Some(1) }" => "map<int, Option<int>>",
        "Some(Some(1))" => "Option<Option<int>>",
        "(Some(2), 3)" => "(Option<int>, int)",
        "Tree::Node(\"a\")" => "Tree<str>",
        "Tree::Node(Some(1))" | "Tree::Named { v: Some(1), rest: [None] }" => "Tree<Option<int>>",
        "Slot { v: Some(1) }" => "Slot<int>",
        "Slot { v: Some([1]) }" => "Slot<list<int>>",
        other => panic!("no type for {other}"),
    }
}

// @spec: loop-expr.value labeled-block.no-stop
#[test]
fn the_values_of_break_have_one_type_in_any_order() {
    let reg = ui_registry(&[], |_| {});
    let pairs = [
        ("None", "Some(\"a\")", "None", "Some(a)"),
        ("None", "Some(1)", "None", "Some(1)"),
        ("[]", "[1]", "[]", "[1]"),
        ("map {}", "map { 1: 2 }", "map {}", "map { 1: 2 }"),
        ("Tree::Leaf", "Tree::Node(n)", "Tree::Leaf", "Tree::Node(1)"),
        ("1", "2.5", "1.0", "2.5"),
        ("-1", "0.5fx", "-1.0", "0.5"),
        ("Some(1)", "Some(2.5)", "Some(1.0)", "Some(2.5)"),
        ("[1, 2]", "[to_float(n)]", "[1.0, 2.0]", "[1.0]"),
        (
            "(1, None)",
            "(0.5, Some(n))",
            "(1.0, None)",
            "(0.5, Some(1))",
        ),
        ("1", "n", "1", "1"),
    ];
    let forms = [
        "let r = loop {\nif $on {\nbreak $x\n}\nbreak $y\n}",
        "let r = 'a: loop {\nfor i in 0..2 {\nif $on {\nbreak 'a $x\n}\n}\nbreak $y\n}",
        "let r = 'a: {\nif $on {\nbreak 'a $x\n}\n$y\n}",
        "let r = loop {\nif $on {\nbreak $x\n} else if n == 7 {\nbreak $x\n}\nbreak $y\n}",
    ];
    let mut bodies = Vec::new();
    let mut want = Vec::new();
    for (x, y, xt, yt) in pairs {
        for form in forms {
            for (a, b, at, bt) in [(x, y, xt, yt), (y, x, yt, xt)] {
                for (on, w) in [("on", at), ("!on", bt)] {
                    let body = form.replace("$on", on);
                    bodies.push(body.replace("$x", a).replace("$y", b));
                    want.push(w);
                }
            }
        }
    }
    let got = values(&bodies, &reg);
    for ((g, w), b) in got.iter().zip(want).zip(&bodies) {
        assert_eq!(g, w, "{b}");
    }
    // Three values: the last one decides the type of both
    let three = "let r = loop {\nif n == 0 {\nbreak None\n}\nif n == 1 {\nbreak Some(1)\n}\nbreak Some(2.5)\n}";
    assert_eq!(values(&[three.to_string()], &reg), ["Some(1.0)"]);

    for (src, codes) in [
        (
            "loop {\nif on {\nbreak 1\n}\nbreak \"a\"\n}",
            vec![("type_mismatch", 6)],
        ),
        (
            "loop {\nif on {\nbreak None\n}\nbreak 1\n}",
            vec![("type_mismatch", 4)],
        ),
        (
            "loop {\nif on {\nbreak None\n}\nbreak None\n}",
            vec![("cannot_infer_type", 4)],
        ),
        (
            "loop {\nif on {\nbreak 1\n}\nif on {\nbreak n\n}\nbreak 2.5\n}",
            vec![("type_mismatch", 9)],
        ),
    ] {
        let src = format!("fn f(on: bool, n: int) {{\nlet _r = {src}\n}}\n");
        let found = compile_modules(&[("main", &src)], &reg)
            .err()
            .unwrap_or_default();
        let found: Vec<(&str, u32)> = found.iter().map(|d| (d.code.as_str(), d.line)).collect();
        assert_eq!(found, codes, "{src}");
    }
}

// @spec: value-block.same-type generic-type.values collect-block.spread
#[test]
fn numbers_lambdas_and_spreads_take_the_type_of_their_place() {
    let reg = ui_registry(&[], |_| {});
    let cases = [
        ("let r = if on { 1 } else { 2.5 }", "1.0"),
        (
            "let r = if on { 1 } else if n == 2 { 2 } else { 2.5 }",
            "1.0",
        ),
        ("let r = match n { 1 => (1, 2), _ => (0.5, n) }", "(1.0, 2)"),
        ("let r = [|x| x, |x: str| x].map(|g| g(\"a\"))", "[a, a]"),
        (
            "let g = if on { |x| x + 1 } else { |x: int| x }\nlet r = g(1)",
            "2",
        ),
        (
            "let h = Hold { on: |x| Some(x), k: 1 }\nlet g = h.on\nlet r = g(3)",
            "Some(3)",
        ),
        (
            "let h = Hold { k: 1, on: |x| [x] }\nlet g = h.on\nlet r = g(3)",
            "[3]",
        ),
        ("let r = floats() {\n1\n..[2]\n..[]\n}", "[1.0, 2.0]"),
        (
            "let r = opts() {\n..[None, Some(1)]\n..[None]\n..[]\n}",
            "[None, Some(1), None]",
        ),
        ("let r = any() {\n0.5\n..[1, 2]\n}", "[0.5, 1.0, 2.0]"),
        ("let r = any() {\n..[0.5]\n1\n}", "[0.5, 1.0]"),
    ];
    let decls = "struct Hold<M> {\n    on: fn(int) -> M,\n    k: int,\n}\n\
                 fn floats(xs: list<float>) -> list<float> {\n    xs\n}\n\
                 fn opts(xs: list<Option<int>>) -> list<Option<int>> {\n    xs\n}\n\
                 fn any<T>(xs: list<T>) -> list<T> {\n    xs\n}\n";
    for (body, want) in cases {
        let src = format!(
            "{decls}fn f(on: bool, n: int) -> str {{\n{body}\n\"${{r}}\"\n}}\nlabel start {{\n@ui::say(f(true, 1))\nend\n}}\n"
        );
        assert_eq!(texts(&src, &reg), [want], "{body}");
    }
}

// @spec: const.type const.constant-expr
#[test]
fn the_type_of_a_constant_comes_from_the_last_of_many_branches() {
    let reg = ui_registry(&[], |_| {});
    // Each level looks for the type in the levels inside it: that must not double the work of each
    let ifs = |value: &str, last: &str| {
        let arms: String = (1..=20)
            .map(|i| format!("if A == {i} {{ {value} }} else "))
            .collect();
        format!("if A == 0 {{ {value} }} else {arms}{{ {last} }}")
    };
    let src = format!(
        "const A = 0\nconst E: list<int> = []\nconst X = {}\nconst Y = {}\nconst Z = {}\nlabel start {{\n@ui::say(\"${{X / 2}} ${{Y == None}} ${{Z}}\")\nend\n}}\n",
        ifs("1", "2.5"),
        ifs("None", "Some(1)"),
        ifs("E", "E"),
    );
    assert_eq!(texts(&src, &reg), ["0.5 true []"]);
}
