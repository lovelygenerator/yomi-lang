//! Expressions are evaluated from left to right, also when an operand writes a variable that an operand before it reads, and
//! the indices of a place that a statement updates are evaluated once, before the value.

use yomi_core::{Registry, Vm, VmConfig};

use crate::util::{compile_modules, run_all, ui_registry};

/// A type, the value of the variable before the operand that writes it, the one it writes, the one that operand gives, and
/// the expressions, with `#0`, `#1`… for their operands.
struct Case {
    ty: &'static str,
    before: &'static str,
    written: &'static str,
    given: &'static str,
    exprs: &'static [&'static str],
}

const CASES: [Case; 9] = [
    Case {
        ty: "int",
        before: "1",
        written: "3",
        given: "2",
        exprs: &[
            "#0 + #1",
            "#0 - #1",
            "#0 * #1",
            "#0 / #1",
            "#0 % #1",
            "#0 & #1",
            "#0 | #1",
            "#0 ^ #1",
            "#0 << #1",
            "#0 >> #1",
            "#0 < #1",
            "#0 <= #1",
            "#0 > #1",
            "#0 >= #1",
            "#0 == #1",
            "#0 != #1",
            "#0 + #1 + #2",
            "#0 - (#1 - #2)",
            "-#0 * #1",
            "(#0 + 1) * #1",
            "#0.max(#1)",
            "#0.min(#1)",
            "#0.clamp(#1, 9)",
            "(#0..#1).len()",
            "[#0, #1, #2]",
            "(#0, #1)",
            "[7, 8, 9, 10][#0] + #1",
            "two(#0, #1)",
            "#0.two(#1)",
            "(|a: int, b: int| two(a, b))(#0, #1)",
            "if #0 < #1 { 1 } else { 2 }",
            "if #0 == 1 && #1 == 2 { 7 } else { 9 }",
            "Some(#0) == Some(#1)",
            "match #0 { n if n + #1 == 3 => n, 1 => 11, 3 => 33, _ => 99 }",
            "Pair { a: #0, b: #1 }",
            "Pair { a: #0, ..Pair { a: 0, b: #1 } }",
            "map { #0: #1, 5: #2 }",
            "\"${#0} ${#1} ${#2}\"",
            "to_float(#0) + to_float(#1)",
        ],
    },
    Case {
        ty: "float",
        before: "1.5",
        written: "3.5",
        given: "2.5",
        exprs: &[
            "#0 + #1",
            "#0 - #1",
            "#0 * #1",
            "#0 / #1",
            "#0 < #1",
            "#0 >= #1",
            "#0 == #1",
            "#0.max(#1)",
            "#0.lerp(#1, 0.5)",
        ],
    },
    Case {
        ty: "fixed",
        before: "1.5fx",
        written: "3.5fx",
        given: "2.5fx",
        exprs: &[
            "#0 + #1",
            "#0 - #1",
            "#0 * #1",
            "#0 / #1",
            "#0 < #1",
            "#0 >= #1",
            "#0 == #1",
            "#0.max(#1)",
            "#0.lerp(#1, 0.5)",
        ],
    },
    Case {
        ty: "bool",
        before: "true",
        written: "false",
        given: "true",
        exprs: &[
            "#0 == #1",
            "#0 != #1",
            "#0 & #1",
            "#0 | #1",
            "#0 ^ #1",
            "#0 && #1",
            "!#0 || #1",
            "#0 < #1",
        ],
    },
    Case {
        ty: "str",
        before: "\"ab\"",
        written: "\"abc\"",
        given: "\"b\"",
        exprs: &[
            "#0 + #1",
            "#0 == #1",
            "#0 < #1",
            "#0.contains(#1)",
            "#0.replace(#1, #2)",
            "#0.split(#1)",
            "#0.len() + #1.len()",
        ],
    },
    Case {
        ty: "list<int>",
        before: "[1, 2]",
        written: "[3, 4, 5]",
        given: "[1, 3]",
        exprs: &[
            "#0 == #1",
            "#0.len() - #1.len()",
            "#0[#1[0] % 2]",
            "#0.contains(#1[1])",
            "#0.get(#1.len())",
            "#0[0] + #1[0]",
            "#0.take(#1[1])",
            "#0.fold(#1[1], |a, b| a * 10 + b)",
            "match #0 { [a, b] if #1[0] == 1 => a + b, [a, b] => a * b, _ => 99 }",
        ],
    },
    Case {
        ty: "map<str, int>",
        before: "map { \"a\": 1 }",
        written: "map { \"a\": 2, \"b\": 3 }",
        given: "map { \"b\": 4 }",
        exprs: &[
            "#0 == #1",
            "#0.len() * 10 + #1.len()",
            "#0.get(#1.keys()[0])",
            "#0.contains_key(#1.keys()[0])",
            "#0.get(\"a\").unwrap_or(0) + #1.len()",
        ],
    },
    Case {
        ty: "Pair",
        before: "Pair { a: 1, b: 2 }",
        written: "Pair { a: 3, b: 4 }",
        given: "Pair { a: 1, b: 5 }",
        exprs: &[
            "#0 == #1",
            "#0.a + #1.b",
            "#0.a * #0.b + #1.a",
            "#0.add_both(#1)",
            "Pair { a: #0.a, ..#1 }",
            "#0 + #1",
        ],
    },
    Case {
        ty: "Option<int>",
        before: "Some(1)",
        written: "None",
        given: "Some(2)",
        exprs: &[
            "#0 == #1",
            "#0.unwrap_or(#1.unwrap_or(5))",
            "#0.is_some() && #1.is_some()",
            "#0.or(#1)",
        ],
    },
];

const DECLS: &str = "\
struct Pair { a: int, b: int }
impl Pair {
    fn add_both(&self, o: Pair) -> int { self.a * 1000 + self.b * 100 + o.a * 10 + o.b }
}
impl Add for Pair {
    type Output = Pair
    fn add(self, o: Pair) -> Pair { Pair { a: self.a + o.a, b: self.b + o.b } }
}
struct Held<T> { x: T }
fn two(a: int, b: int) -> int { a * 100 + b }
fn put<T>(x: &mut T, written: T, given: T) -> T {
    x = written
    given
}
";

/// The number of operands of `expr`.
fn holes(expr: &str) -> usize {
    (0..3).filter(|i| expr.contains(&format!("#{i}"))).count()
}

fn fill(expr: &str, operands: &[String]) -> String {
    let mut out = expr.to_string();
    for (i, o) in operands.iter().enumerate() {
        out = out.replace(&format!("#{i}"), o);
    }
    out
}

fn texts(src: &str, reg: &Registry) -> Vec<String> {
    let program = compile_modules(&[("main", src)], reg).unwrap_or_else(|e| {
        let line = src.lines().nth(e[0].line as usize - 1).unwrap_or_default();
        panic!("{:?}\n{line}", e[0])
    });
    let mut vm = Vm::new(&program, reg, VmConfig::default()).expect("a VM");
    let mut out = run_all(&mut vm, 1000);
    assert_eq!(out.pop().as_deref(), Some("<end>"), "{out:?}");
    out
}

// @spec: mut-ref.in-expr mut-ref.meaning
#[test]
fn an_operand_keeps_its_value_when_a_later_one_writes_the_variable() {
    let reg = ui_registry(&[], |_| {});
    let mut wrong = Vec::new();
    for c in &CASES {
        // The body for each expression: written at once, and with one `let` for each operand
        let mut bodies = Vec::new();
        for expr in c.exprs {
            let n = holes(expr);
            for place in ["x", "h.x", "l[0]"] {
                let put = format!("put(&mut {place}, {}, {})", c.written, c.given);
                let writers = [
                    put.clone(),
                    format!("(if l.len() == 1 {{ {put} }} else {{ {} }})", c.before),
                    format!("(match l.len() {{ 1 => {put}, _ => {} }})", c.before),
                ];
                for (w, writes) in writers
                    .iter()
                    .flat_map(|w| (1..1u32 << n).map(move |b| (w, b)))
                {
                    // An operand written twice in the expression is evaluated twice, so it does not write
                    if (0..n)
                        .any(|i| writes >> i & 1 == 1 && expr.matches(&format!("#{i}")).count() > 1)
                    {
                        continue;
                    }
                    let ops: Vec<String> = (0..n)
                        .map(|i| if writes >> i & 1 == 1 { w } else { place }.to_string())
                        .collect();
                    let names: Vec<String> = (0..n).map(|i| format!("o{i}")).collect();
                    let steps: String = names
                        .iter()
                        .zip(&ops)
                        .map(|(n, o)| format!("let {n} = {o}\n"))
                        .collect();
                    let direct = fill(expr, &ops);
                    let vars = format!(
                        "let mut x: {0} = {1}\nlet mut h: Held<{0}> = Held {{ x: {1} }}\nlet mut l: list<{0}> = [{1}]\n",
                        c.ty, c.before
                    );
                    bodies.push((
                        direct.clone(),
                        format!("{vars}let r = ({direct})\n"),
                        format!("{vars}{steps}let r = ({})\n", fill(expr, &names)),
                    ));
                }
            }
        }
        // In a `fn` and in a label, whose variables are held in another way
        for (k, part) in bodies.chunks(100).enumerate() {
            let mut fns = String::new();
            let mut lines = String::new();
            for (i, (_, direct, steps)) in part.iter().enumerate() {
                fns += &format!(
                    "fn a{i}() -> str {{\n{direct}\"${{r}}\"\n}}\nfn b{i}() -> str {{\n{steps}\"${{r}}\"\n}}\n"
                );
                lines += &format!(
                    "if true {{\n{direct}@ui::say(\"${{a{i}()}};${{r}};${{b{i}()}}\")\n}}\n"
                );
            }
            let src = format!("{DECLS}{fns}label start {{\n{lines}end\n}}\n");
            let got = texts(&src, &reg);
            assert_eq!(got.len(), part.len(), "{} {k}", c.ty);
            for ((direct, ..), text) in part.iter().zip(got) {
                let all: Vec<&str> = text.split(';').collect();
                if all.len() != 3 || all[0] != all[2] || all[1] != all[2] {
                    wrong.push(format!("{}: {direct} (fn;label;in steps) {text}", c.ty));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

/// Statements that update a place (`$`, whose index notes `i`), with what they note: `i` for each index and `v` for each
/// value, in the order they are evaluated. `val` notes `v` and gives its value.
const UPDATES: [(&str, &str); 30] = [
    ("$.n = val(&mut t, 3)", "iv"),
    ("$.s += val(&mut t, \"z\")", "iv"),
    ("$.s.push_str(val(&mut t, \"z\"))", "iv"),
    ("$.v += val(&mut t, V { a: 5 })", "iv"),
    ("$.v -= val(&mut t, 5)", "iv"),
    ("$.v = $.v + V { a: 1 }", "ii"),
    ("$.l.push(val(&mut t, 9))", "iv"),
    ("$.l.insert(val(&mut t, 0), 9)", "iv"),
    ("$.l.sort()", "i"),
    ("$.l.sort_by(|x| 0 - x)", "i"),
    ("$.l.retain(|x| x > 1)", "i"),
    ("$.l.extend(val(&mut t, [7, 8]))", "iv"),
    ("$.l.swap(val(&mut t, 0), val(&mut t, 1))", "ivv"),
    ("let _q = $.l.pop()", "i"),
    ("let _q = 1 + $.l.remove(val(&mut t, 0))", "iv"),
    ("$.m.insert(val(&mut t, \"q\"), val(&mut t, 2))", "ivv"),
    ("$.m.remove(val(&mut t, \"k\"))", "iv"),
    ("$.up()", "i"),
    ("$.up_twice()", "i"),
    ("up_any(&mut $)", "i"),
    ("let _q = $.grow(val(&mut t, 4))", "iv"),
    ("let _q = $.grow(1) + $.grow(2)", "ii"),
    ("let _q = take(&mut $.n, val(&mut t, 4))", "iv"),
    ("if let Some(z) = &mut $.o {\nz += 1\n}", "i"),
    (
        "match &mut $.o {\nSome(z) => {\nz += 1\n}\nNone => {}\n}",
        "i",
    ),
    ("for z in &mut $.l {\nz += 1\n}", "i"),
    ("for z in $.l {\n$.n += z\n}", "iiii"),
    ("let _q = $.o.take()", "i"),
    ("$ = Cell { n: val(&mut t, 7), ..$ }", "ivi"),
    ("$.b = !$.b", "ii"),
];

/// The compound assignments, for each field that takes them, with a value.
const COMPOUND: [(&str, &str, &[&str]); 5] = [
    (
        "n",
        "3",
        &["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"],
    ),
    (
        "l[at(&mut t, 0)]",
        "3",
        &["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"],
    ),
    (
        "m[\"k\"]",
        "3",
        &["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"],
    ),
    ("x", "2fx", &["+", "-", "*", "/"]),
    ("b", "false", &["&", "|", "^"]),
];

const CELLS: &str = "\
struct V { a: int }
impl Add for V {
    type Output = V
    fn add(self, o: V) -> V { V { a: self.a + o.a } }
}
impl Sub<int> for V {
    type Output = V
    fn sub(self, o: int) -> V { V { a: self.a - o } }
}
struct Cell {
    n: int, l: list<int>, s: str, v: V, b: bool, o: Option<int>, m: map<str, int>, x: fixed
}
trait Up {
    fn up(&mut self)
    fn up_twice(&mut self) {
        self.up()
        self.up()
    }
}
impl Up for Cell {
    fn up(&mut self) { self.n += 100 }
}
impl Cell {
    fn new(n: int) -> Cell {
        Cell { n: n, l: [3, 1, 2], s: \"s\", v: V { a: n }, b: true, o: Some(n), m: map { \"k\": 1 }, x: 1fx }
    }
    fn grow(&mut self, k: int) -> int {
        self.n += k
        self.n
    }
}
fn up_any<T: Up>(x: &mut T) { x.up() }
fn at(t: &mut str, i: int) -> int {
    t += \"i\"
    i
}
fn val<T>(t: &mut str, x: T) -> T {
    t += \"v\"
    x
}
fn take(n: &mut int, k: int) -> int {
    n += k
    n
}
";

// @spec: assign.line assign.compound-once
#[test]
fn the_indices_of_an_updated_place_are_evaluated_once_before_the_value() {
    let reg = ui_registry(&[], |_| {});
    let mut updates: Vec<(String, String, String)> = UPDATES
        .iter()
        .map(|(s, notes)| (s.to_string(), notes.to_string(), s.to_string()))
        .collect();
    for (field, value, ops) in COMPOUND {
        for op in ops {
            // The same as with the place written twice, apart from what is noted
            updates.push((
                format!("$.{field} {op}= val(&mut t, {value})"),
                if field.contains("at(") { "iiv" } else { "iv" }.to_string(),
                format!("$.{field} = $.{field} {op} val(&mut t, {value})"),
            ));
        }
    }
    let mut src = CELLS.to_string();
    let mut lines = String::new();
    for (i, (update, _, long)) in updates.iter().enumerate() {
        for (f, s, index) in [("a", update, "at(&mut t, 1)"), ("b", long, "1")] {
            src += &format!(
                "fn {f}{i}() -> (str, bool, Cell) {{\nlet mut t = \"\"\nlet mut cs = [Cell::new(10), Cell::new(20)]\n{}\n(t, cs[0] == Cell::new(10), cs[1])\n}}\n",
                s.replace('$', &format!("cs[{index}]"))
            );
        }
        lines += &format!("@ui::say(\"${{a{i}().0}};${{a{i}().1}};${{a{i}().2 == b{i}().2}}\")\n");
    }
    let got = texts(&format!("{src}label start {{\n{lines}end\n}}\n"), &reg);
    let wrong: Vec<String> = updates
        .iter()
        .zip(&got)
        .filter(|((_, notes, _), text)| **text != format!("{notes};true;true"))
        .map(|((update, notes, _), text)| format!("{update}: {text} (expected {notes})"))
        .collect();
    assert_eq!(got.len(), updates.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// @spec: assign.compound-once
#[test]
fn a_compound_assignment_reads_the_place_after_the_value() {
    let reg = ui_registry(&[], |_| {});
    for (op, result) in [("+", 14), ("|", 15), ("^", 13), ("<<", 44)] {
        for place in ["x", "h.x", "l[0]"] {
            let src = format!(
                "{DECLS}fn grow(x: &mut int) -> int {{\nx += 10\n2\n}}\nfn f() -> int {{\nlet mut x = 1\nlet mut h = Held {{ x: 1 }}\nlet mut l = [1]\n{place} {op}= grow(&mut {place}) + if x + h.x + l[0] == 13 {{ {} }} else {{ 0 }}\n{place}\n}}\nlabel start {{\n@ui::say(\"${{f()}}\")\nend\n}}\n",
                match op {
                    "+" => 1,
                    "|" => 2,
                    "^" => 4,
                    _ => 0,
                },
            );
            assert_eq!(texts(&src, &reg), [result.to_string()], "{place} {op}=");
        }
    }
}

// @spec: assign.compound-once
#[test]
fn an_updating_method_evaluates_the_indices_of_its_place_before_its_arguments() {
    let reg = ui_registry(&[], |_| {});
    let decls = "struct Cell { o: Option<int>, l: list<int>, m: map<int, int>, s: str, i: Iter<int> }\n\nfn cell() -> Cell {\n    Cell { o: Some(1), l: [1, 2, 3], m: map { 1: 1 }, s: \"\", i: [1, 2, 3].iter() }\n}\n\nfn at(t: &mut str, s: str, n: int) -> int {\n    t.push_str(s)\n    n\n}\n";
    // `#` is the element, after its index `i`; the arguments are `a` and `b`
    for (call, notes) in [
        ("#.o.replace(at(&mut t, \"a\", 5))", "ia"),
        ("#.o.take()", "i"),
        ("#.i.nth(at(&mut t, \"a\", 1))", "ia"),
        ("#.l.push(at(&mut t, \"a\", 5))", "ia"),
        ("#.l.remove(at(&mut t, \"a\", 0))", "ia"),
        (
            "#.l.insert(at(&mut t, \"a\", 0), at(&mut t, \"b\", 5))",
            "iab",
        ),
        (
            "#.l.swap(at(&mut t, \"a\", 0), at(&mut t, \"b\", 1))",
            "iab",
        ),
        ("#.l.swap_remove(at(&mut t, \"a\", 0))", "ia"),
        ("#.l.truncate(at(&mut t, \"a\", 1))", "ia"),
        ("#.l.split_off(at(&mut t, \"a\", 1))", "ia"),
        ("#.l.extend([at(&mut t, \"a\", 1)])", "ia"),
        (
            "#.m.insert(at(&mut t, \"a\", 1), at(&mut t, \"b\", 1))",
            "iab",
        ),
        ("#.m.remove(at(&mut t, \"a\", 1))", "ia"),
        ("#.s.push_str(\"${at(&mut t, \"a\", 1)}\")", "ia"),
    ] {
        let call = call.replace('#', "cs[at(&mut t, \"i\", 1)]");
        let src = format!(
            "{decls}\nfn f() -> str {{\n    let mut t = \"\"\n    let mut cs = [cell(), cell()]\n    {call}\n    if cs[0].l.len() != 3 {{ return \"wrong element\" }}\n    t\n}}\n\nlabel start {{\n    @ui::say(f())\n    end\n}}\n"
        );
        assert_eq!(texts(&src, &reg), [notes], "{call}");
    }
}
