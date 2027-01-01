//! Forms written inside other forms: a value block that starts with `self` or `Self`, a condition that holds `{ }` of its
//! own, and an updating method whose value is used further, in every place that takes a value.

use yomi_core::{Vm, VmConfig};

use crate::util::{compile_modules, run_all, ui_registry};

/// Runs a core module whose `f()` gives a value, and returns that value as text.
fn value_of(src: &str) -> String {
    let src = format!("{src}\nlabel start {{\n    @ui::say(\"${{f()}}\")\n    end\n}}\n");
    let reg = ui_registry(&[], |_| {});
    let p =
        compile_modules(&[("main", &src)], &reg).unwrap_or_else(|d| panic!("{d:?}\nfor\n{src}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    run_all(&mut vm, 10)
        .concat()
        .trim_end_matches("<end>")
        .to_string()
}

/// The places of a value `#` in the body of a method that returns `int`.
const PLACES: [&str; 9] = [
    "#",
    "let v = #\n        v",
    "return #",
    "id(#)",
    "[#][0]",
    "let mut v = 0\n        v = #\n        v",
    "let g = |q: int| { let r = #; r + q }\n        g(0)",
    "let g = |q: int| {\n            #\n        }\n        g(0)",
    "let v = {\n            #\n        }\n        v",
];

// @spec: value-block.form value-block.one-line block-expr.body fn-block.one-line
#[test]
fn a_value_block_on_one_line_can_start_with_self() {
    let values = [
        ("if b { self.x } else { 0 }", 3),
        ("if !b { 0 } else { self.x }", 3),
        ("if !b { 0 } else if b { self.get() } else { self.x }", 3),
        ("match b { true => { self.x }, false => { 0 } }", 3),
        ("if b { Self::N } else { 0 }", 7),
        ("if b { let a = self.x; self.x + a } else { 0 }", 6),
        ("[1].map { q => self.x + q }[0]", 4),
        ("[1].map { _q => Self::N }[0]", 7),
        ("[1].map(|q| { self.x + q })[0]", 4),
    ];
    for (value, want) in values {
        for place in PLACES {
            let body = place.replace('#', value);
            let src = format!(
                "struct P {{ x: int }}\n\nfn id(n: int) -> int {{ n }}\n\nimpl P {{\n    const N: int = 7\n\n    fn get(&self) -> int {{ self.x }}\n\n    fn pick(&self, b: bool) -> int {{\n        {body}\n    }}\n}}\n\nfn f() -> int {{ P {{ x: 3 }}.pick(true) }}"
            );
            assert_eq!(value_of(&src), want.to_string(), "{body}");
        }
    }
}

// @spec: if-expr.else-required value-block.multi-line block-arg.head let.else
#[test]
fn the_head_of_an_if_or_a_match_can_hold_braces() {
    let conds = [
        "(if a == 1 { 2 } else { 1 }) == 2",
        "[if a == 1 { 2 } else { 1 }][0] == 2",
        // `yomi fmt` leaves the `( )` out
        "if a == 1 { 2 } else { 1 } == 2",
        "match a { 1 => 2, _ => 3 } == 2",
        "(match a { 1 => 2, _ => 3 }) == 2",
        "[1].any(|q| { q == a })",
        "[1].any(|q| match q { 1 => true, _ => false })",
        "[1].any() { q => q == a }",
        "(P { x: 1 }).x == a",
        "let P { x: 1 } = p",
        "a == 1 && let P { x: 1 } = p && [a].any(|q| { q == 1 })",
        "let Some(1) = [1].find(|q| { q == a })",
    ];
    // One line, and a `{` at the end of a line for each branch
    let shapes = [
        "let r = if # { 1 } else { 2 }\n    r",
        "let r = if a == 2 { 3 } else if # { 1 } else { 2 }\n    r",
        "let r = if # {\n        1\n    } else {\n        2\n    }\n    r",
        "let r = if a == 2 {\n        3\n    } else if # {\n        1\n    } else {\n        2\n    }\n    r",
        "let r = if # {\n        1\n    } else { 2 }\n    r",
        "let r = match a { 1 if # => { 1 }, _ => { 2 } }\n    r",
        "if # { 1 } else { 2 }",
        "if # {\n        1\n    } else {\n        2\n    }",
        "return if # { 1 } else { 2 }",
    ];
    for cond in conds {
        for shape in shapes {
            // The guard of an arm has no `let`
            if shape.contains("match") && cond.contains("let ") {
                continue;
            }
            let body = shape.replace('#', cond);
            let src = format!(
                "struct P {{ x: int }}\n\nfn f() -> int {{\n    let a = 1\n    let p = P {{ x: 1 }}\n    {body}\n}}"
            );
            assert_eq!(value_of(&src), "1", "{body}");
        }
    }
    let subject = "let r = match [1].any() { q => q == 1 } {\n        true => 1\n        false => 2\n    }\n    r";
    assert_eq!(
        value_of(&format!("fn f() -> int {{\n    {subject}\n}}")),
        "1"
    );
    // `let … else` is still told from them
    for init in [
        "[1].find(|q| { q == 2 })",
        "[1].find() { q => q == 2 }",
        "(if [1].any(|q| { q == 1 }) { [1] } else { [2] }).find(|q| { q == 2 })",
        "[1, 2].filter(|q| match q { 3 => true, _ => false }).first()",
    ] {
        for exit in ["else { return 9 }", "else {\n        return 9\n    }"] {
            let src = format!("fn f() -> int {{\n    let Some(q) = {init} {exit}\n    q\n}}");
            assert_eq!(value_of(&src), "9", "{init} {exit}");
        }
    }
}

// @spec: fn.tail.value assign.value-returning-methods value-block.multi-line block-arg.bracket
#[test]
fn a_line_can_go_on_after_an_updating_method() {
    // The expression, its value and what is left of the list
    let lines = [
        ("%.pop().unwrap_or(0)", "2 [5]"),
        ("%.pop()\n        .unwrap_or(0)", "2 [5]"),
        ("%.pop().unwrap_or(0) + 1", "3 [5]"),
        ("%.remove(0) + %.len()", "6 [2]"),
        ("%.pop().map(|q| q + 1).unwrap_or(0)", "3 [5]"),
    ];
    let places = ["xs", "h.xs", "l[0]"];
    for (line, want) in lines {
        for place in places {
            let line = line.replace('%', place);
            let shapes = [
                line.clone(),
                format!("if true {{\n        {line}\n    }} else {{\n        0\n    }}"),
                format!(
                    "match 1 {{\n        1 => {{\n            {line}\n        }}\n        _ => 0\n    }}"
                ),
                format!("return {line}"),
            ];
            for shape in shapes {
                let src = format!(
                    "struct H {{ xs: list<int> }}\n\nfn take(xs: &mut list<int>, h: &mut H, l: &mut list<list<int>>) -> int {{\n    {shape}\n}}\n\nfn f() -> str {{\n    let mut xs = [5, 2]\n    let mut h = H {{ xs: [5, 2] }}\n    let mut l = [[5, 2]]\n    let v = take(&mut xs, &mut h, &mut l)\n    \"${{v}} ${{{place}}}\"\n}}"
                );
                assert_eq!(value_of(&src), want, "{shape}");
            }
        }
    }
    // A line that is not the last throws the value away, also in a label
    let thrown =
        "fn f() -> int {\n    let mut c = [5, 2]\n    c.pop().unwrap_or(0)\n    c.len()\n}";
    assert_eq!(value_of(thrown), "1");
    let label = "save var c: list<int> = [5, 2]\n\nlabel start {\n    c.pop().unwrap_or(0)\n    @ui::say(\"${c}\")\n    end\n}\n";
    let reg = ui_registry(&[], |_| {});
    let p = compile_modules(&[("main", label)], &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert_eq!(run_all(&mut vm, 10), ["[5]", "<end>"]);
    // The value of a block written over lines, where the method may also be the last call
    let blocks = [
        (
            "let v = if true {\n        c.pop()\n    } else {\n        None\n    }\n    v.unwrap_or(0)",
            "2",
        ),
        (
            "let v = match 1 {\n        1 => {\n            c.pop()\n        }\n        _ => { None }\n    }\n    v.unwrap_or(0)",
            "2",
        ),
        ("let v = {\n        c.pop().unwrap_or(0)\n    }\n    v", "2"),
        (
            "let g = |x: int| {\n        let mut d = [x]\n        d.pop().unwrap_or(0)\n    }\n    g(4)",
            "4",
        ),
        (
            "let v: list<int> = both {\n        c.pop().unwrap_or(0)\n        7\n    }\n    v[0] * 10 + v[1]",
            "27",
        ),
    ];
    for (body, want) in blocks {
        let src = format!(
            "fn both(xs: list<int>) -> list<int> {{ xs }}\n\nfn f() -> int {{\n    let mut c = [5, 2]\n    {body}\n}}"
        );
        assert_eq!(value_of(&src), want, "{body}");
    }
}
