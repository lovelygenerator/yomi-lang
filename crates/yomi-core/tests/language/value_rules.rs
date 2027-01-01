//! Values and expressions of chapters 4 to 6: the Rust-style constructors, `fixed` as a key, trailing commas, `${}`
//! of `fixed` and `Display`, `clone`, `enum` values, updating methods, `for … in &mut`, function values with `&mut`,
//! value blocks, `loop` expressions and infix calls (`spec/language/04-types/`, `05-statements/`, `06-expressions/`).

use crate::util::{compile_modules, error_codes, run_all, ui_registry};
use yomi_core::{Registry, Vm, VmConfig};

fn registry() -> Registry {
    ui_registry(&[], |_| {})
}

fn passes(body: &str, decls: &str) {
    let src = format!("{decls}\nlabel start {{\n{body}\n    @ui::say(\"ok\")\n}}\n");
    let reg = registry();
    let prog = compile_modules(&[("main", &src)], &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(run_all(&mut vm, 20), ["ok", "<end>"], "{body}");
}

// The source is read as a script DSL, where a call statement takes `@`.
fn errors(src: &str) -> Vec<&'static str> {
    error_codes(&src.replace("    assert(", "    @assert("), &registry())
}

fn body_errors(body: &str, decls: &str) -> Vec<&'static str> {
    errors(&format!("{decls}\nlabel start {{\n{body}\n    end\n}}\n"))
}

// @spec: type.rust-constructors
#[test]
fn the_rust_constructors_make_empty_values_typed_by_their_position() {
    passes(
        r#"    let s = String::new()
    let t = String::from("ab")
    let v: list<int> = Vec::new()
    let m: map<str, int> = HashMap::new()
    assert(s == "" && t == "ab" && v.is_empty() && m.is_empty())"#,
        "",
    );
    assert_eq!(
        body_errors("    let s = String::from(1)\n    @ui::say(s)", ""),
        ["type_mismatch"]
    );
    assert_eq!(
        body_errors("    let v = Vec::new()\n    @ui::say(\"${v}\")", ""),
        ["cannot_infer_type"]
    );
}

// @spec: fixed.key-and-constraints
#[test]
fn fixed_is_a_key_satisfies_eq_and_ord_and_is_not_reserved() {
    passes(
        r#"    let fixed = 1
    let k: map<fixed, int> = map { 1.5fx: 1 }
    assert(k[1.5fx] == fixed)
    assert(larger(1.5fx, 2.5fx) == 2.5fx && same(1.5fx, 1.5fx))
    let mut fs = [2.5fx, 1.5fx]
    fs.sort()
    assert(fs == [1.5fx, 2.5fx])"#,
        r#"fn larger<T: Ord>(a: T, b: T) -> T { if a > b { a } else { b } }
fn same<T: Eq>(a: T, b: T) -> bool { a == b }"#,
    );
}

// @spec: literal.trailing-comma literal.field-read interpolation.fixed
#[test]
fn literals_take_a_trailing_comma_and_fixed_is_embedded_exactly() {
    passes(
        r#"    let xs = [1, 2,]
    let m = map { "a": 1, }
    let hp = Hp { n: 3, }
    assert(total(xs.len(), m.len(),) == 3 && hp.n == 3)
    assert("${1.5fx}" == "1.5" && "${3.0fx}" == "3.0" && "${-0.25fx}" == "-0.25")"#,
        r#"struct Hp { n: int }
fn total(a: int, b: int) -> int { a + b }"#,
    );
    assert_eq!(
        body_errors(
            "    let hp = Hp { n: 3 }\n    @ui::say(\"${hp.m}\")",
            "struct Hp { n: int }"
        ),
        ["unknown_field"]
    );
}

// @spec: interpolation.display literal.clone value.label-type
#[test]
fn display_types_are_embedded_by_fmt_and_every_value_has_to_string_and_clone() {
    passes(
        r#"    let hp = Hp { n: 3 }
    assert("${hp}" == "HP3" && "${[hp]}" == "[HP3]" && hp.to_string() == "HP3")
    assert(7.to_string() == "7" && [1, 2].to_string() == "[1, 2]")
    assert(hp.clone().n == 3 && [1, 2].clone() == [1, 2])
    assert(Own {}.clone() == 5)
    let l: label(int) = side
    let p: label() -> () = plain
    assert("${l}" == "<label>" && "${p}" == "<label>" && "${half}" == "<fn>")"#,
        r#"struct Hp { n: int }
impl Display for Hp { fn fmt(self) -> str { "HP${self.n}" } }
struct Own {}
impl Own { fn clone(self) -> int { 5 } }
fn half(n: int) -> int { n / 2 }
label side(n: int) { end }
label plain { end }"#,
    );
    let decls = "fn half(n: int) -> int { n / 2 }\nlabel side(n: int) { end }";
    for (body, code) in [
        (
            "    let f = half\n    @ui::say(f.to_string())",
            "unknown_method",
        ),
        (
            "    let l: label(int) = side\n    @ui::say(l.to_string())",
            "unknown_method",
        ),
        (
            "    let l: label(int) = side\n    let f: fn(int) -> int = l\n    @ui::say(\"${f}\")",
            "type_mismatch",
        ),
        (
            "    let l: label(int) = half\n    @ui::say(\"${l}\")",
            "type_mismatch",
        ),
        (
            "    let l: label(int) = side\n    let m: label(int) = side\n    assert(l == m)",
            "invalid_operation",
        ),
    ] {
        assert_eq!(body_errors(body, decls), [code], "{body}");
    }
    assert_eq!(
        errors(
            "struct Pen { x: int }\nlabel side(p: Pen) { end }\nlabel start {\n    let l: label(&mut Pen) = side\n    end\n}\n"
        ),
        ["unexpected_token"]
    );
}

// @spec: enum-value.form enum-value.take-out
#[test]
fn a_variant_without_arguments_takes_no_parentheses() {
    let decls = "enum Shape { Dot, Circle(float) }";
    passes(
        r#"    let d = Shape::Dot
    let c = Shape::Circle(2.0)
    let r = match c {
        Shape::Circle(x) => x,
        Shape::Dot => 0.0,
    }
    assert(r == 2.0 && d == Shape::Dot)"#,
        decls,
    );
    for (body, code) in [
        (
            "    let d = Shape::Dot()\n    assert(d == d)",
            "name_not_callable",
        ),
        (
            "    let d: Shape = Dot()\n    assert(d == d)",
            "name_not_callable",
        ),
        (
            "    let c = Shape::Circle()\n    assert(c == c)",
            "arg_count",
        ),
        (
            "    let c = Shape::Circle(\"a\")\n    assert(c == c)",
            "type_mismatch",
        ),
    ] {
        assert_eq!(body_errors(body, decls), [code], "{body}");
    }
    assert_eq!(
        errors(&format!(
            "{decls}\nconst D: Shape = Shape::Dot()\nlabel start {{\n    assert(D == D)\n    end\n}}\n"
        )),
        ["name_not_callable"]
    );
}

// @spec: assign.str-methods assign.value-returning-methods
#[test]
fn updating_methods_are_statements_and_some_give_a_value() {
    passes(
        r#"    let mut text = "a"
    text.push_str("b")
    @text.push_str("c")
    assert(text == "abc")
    let mut v = [1, 2, 3]
    let mut m: map<str, int> = map {}
    let last = v.pop()
    let old = m.insert("k", 1)
    let gone = m.remove("k")
    let first = v.remove(0)
    assert(last == Some(3) && old == None && gone == Some(1) && first == 1)
    let mut total = 0
    total += v.remove(0)
    v.push(9)
    v.pop()
    while let Some(n) = v.pop() {
        total += n
    }
    assert(total == 2)"#,
        "",
    );
}

// @spec: for.mut
#[test]
fn for_in_mut_writes_into_the_elements() {
    passes(
        r#"    let mut ys = [1, 2, 3]
    for y in &mut ys { y *= 2 }
    for i, y in &mut ys {
        y += i
    }
    assert(ys == [2, 5, 8])
    let mut mm = map { "a": 1 }
    for (_k, val) in &mut mm { val += 1 }
    for _k, val in &mut mm { val += 1 }
    assert(mm["a"] == 3)
    let mut ps = [(1, 2)]
    for (a, b) in &mut ps {
        a += 10
        b += 20
    }
    assert(ps == [(11, 22)])"#,
        "",
    );
}

// @spec: fn-mut.type fn-mut.body value-block.lambda
#[test]
fn a_lambda_writes_only_its_mut_arguments() {
    let decls = r#"struct Pen { x: int }
impl Pen { fn step(&mut self) { self.x += 1 } }
fn apply(p: &mut Pen, f: fn(&mut Pen)) { f(&mut p) }
fn twice(n: int, f: fn(int) -> int) -> int { f(f(n)) }"#;
    passes(
        r#"    let mut pen = Pen { x: 0 }
    apply(&mut pen, |p| p.step())
    apply(&mut pen, |p| {
        let mut d = 5
        d += 5
        p.x += d
    })
    assert(pen.x == 11)"#,
        decls,
    );
    for (body, code) in [
        (
            "    let mut n = 0\n    let r = twice(1, |x| {\n        n += 1\n        x\n    })\n    assert(r == n)",
            "assign_in_lambda",
        ),
        (
            "    let r = twice(1, |x| {\n        x += 1\n        x\n    })\n    assert(r == 3)",
            "assign_in_lambda",
        ),
    ] {
        assert_eq!(body_errors(body, decls), [code], "{body}");
    }
    for ty in ["fn(list<&mut Pen>)", "fn() -> &mut Pen"] {
        assert_eq!(
            errors(&format!(
                "struct Pen {{ x: int }}\nfn take(f: {ty}) {{}}\nlabel start {{\n    end\n}}\n"
            )),
            ["unexpected_token"],
            "{ty}"
        );
    }
}

// @spec: value-block.bracket loop-expr.body-lines loop-expr.no-stop labeled-block.line-head stmt.expr-statement
#[test]
fn value_blocks_and_loop_expressions_span_lines_and_hold_no_stops() {
    passes(
        r#"    let big = {
        let a = 1
        a + 1
    }
    let n = loop {
        if big > 1 {
            break big * 2
        }
    }
    let m = 'scan: loop {
        break 'scan 7
    }
    assert(big == 2 && n == 4 && m == 7 && tail() == 1)"#,
        r#"fn tail() -> int {
    'out: {
        if true { break 'out 1 }
        2
    }
}"#,
    );
    assert_eq!(
        body_errors("    let n = loop { break 1 }\n    assert(n == 1)", ""),
        ["unexpected_token"]
    );
    assert_eq!(
        body_errors(
            "    let n = loop {\n        @ui::say(\"a\")\n        break 1\n    }\n    assert(n == 1)",
            ""
        ),
        ["not_allowed_in_value_block"]
    );
    assert!(
        compile_modules(
            &[("main", "label start {\n    1 + 2\n    end\n}\n")],
            &registry()
        )
        .is_err()
    );
}

// @spec: infix-call.right infix-call.not-constant
#[test]
fn the_right_side_of_an_infix_call_is_typed_as_the_second_argument() {
    let decls = r#"struct Pt { x: int }
infix fn dist(a: Pt, b: Pt) -> int { a.x - b.x }
infix fn mul(a: float, b: float) -> float { a * b }"#;
    passes(
        r#"    let a = Pt { x: 5 }
    let b = Pt { x: 2 }
    assert(a dist b == 3)
    assert(2.0 mul 3 == 6.0)"#,
        decls,
    );
    assert_eq!(
        body_errors("    let a = Pt { x: 5 }\n    assert(a dist 3 == 0)", decls),
        ["arg_type_mismatch"]
    );
    assert_eq!(
        errors(&format!(
            "{decls}\nconst C: int = Pt {{ x: 1 }} dist Pt {{ x: 2 }}\nlabel start {{\n    assert(C == 0)\n    end\n}}\n"
        )),
        ["not_constant"]
    );
}

// @spec: expr-size.comma-items expr-size.chain
#[test]
fn the_size_of_an_expression_is_counted_for_each_listed_item_and_for_a_whole_chain() {
    let sum = |n: usize| vec!["1"; n].join(" + ");
    let check = |expr: &str| body_errors(&format!("    let x = {expr}\n    assert(x == x)"), "");
    let no_errors: [&str; 0] = [];
    assert_eq!(
        check(&format!("[{}]", vec!["1"; 500].join(", "))),
        no_errors
    );
    assert_eq!(check(&sum(150)), no_errors);
    assert_eq!(check(&sum(300)), ["expr_too_long"]);
    // Each item has its own count: three items of 150 terms are more than 200 terms together
    assert_eq!(check(&format!("[{0}, {0}, {0}]", sum(150))), no_errors);
    assert_eq!(
        check(&format!("total({0}, {0}, {0})", sum(150))),
        ["unknown_function"]
    );
    assert_eq!(check(&format!("[1, {}]", sum(300))), ["expr_too_long"]);
    assert_eq!(
        check(&format!("1{}", ".abs()".repeat(250))),
        ["expr_too_long"]
    );
}

const NODE: &str = r#"struct Node<M> { text: str, pad: int, on: Option<M> }
impl<M> Node<M> {
    fn padding(self, n: int) -> Node<M> { Node { text: self.text, pad: n, on: self.on } }
}
enum Msg { Tap }
fn text<M>(s: str) -> Node<M> { Node { text: s, pad: 0, on: None } }
fn view() -> Node<Msg> { return text("a").padding(2).padding(3) }"#;

// @spec: generic.receiver.position-typed generic.receiver.call generic.receiver.inherent-method
#[test]
fn the_receiver_of_an_inherent_method_takes_its_type_from_the_position_of_the_call() {
    passes(
        "    let v = view()\n    assert(v.pad == 3 && v.text == \"a\" && v.on == None)",
        NODE,
    );
    // Without a type at the position of the call, the type argument is not decided
    assert_eq!(
        body_errors(
            "    let v = text(\"a\").padding(2)\n    assert(v.pad == 2)",
            NODE
        ),
        ["cannot_infer_type"]
    );
}

// @spec: int-as-float.left-operand
#[test]
fn a_left_operand_typed_only_by_its_position_takes_the_type_of_the_right_one() {
    passes(
        r#"    let n: Option<int> = Some(1)
    assert(None != n)
    let xs = [1]
    assert([] != xs)
    let f = 2.5
    assert(pick() + f == 2.5 && pick() < f)
    let x = 1.5fx
    assert(pick() + x == 1.5fx)"#,
        "fn pick<T: Default>() -> T { T::default() }",
    );
}

// @spec: value.decl-top-level
#[test]
fn types_are_declared_at_the_top_level_and_share_no_name_with_a_label() {
    assert_eq!(
        errors("label start {\n    struct In { x: int }\n    end\n}\n"),
        ["declaration_not_allowed"]
    );
    assert_eq!(
        errors("label start {\n    enum In { A }\n    end\n}\n"),
        ["declaration_not_allowed"]
    );
    assert_eq!(
        errors("label Hero { end }\nstruct Hero { x: int }\nlabel start {\n    end\n}\n"),
        ["duplicate_name"]
    );
    let reg = registry();
    let prog = compile_modules(
        &[
            ("main", "use data\nlabel start {\n    let h = data::Hero { hp: 3 }\n    let own = Hero { name: \"a\" }\n    ui::say(\"${h.hp}${own.name}\")\n}\nstruct Hero { name: str }\n"),
            ("data", "pub struct Hero { pub hp: int }\n"),
        ],
        &reg,
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    assert_eq!(run_all(&mut vm, 20), ["3a", "<end>"]);
}

// @spec: block.head-line
#[test]
fn a_closed_brace_in_a_head_is_a_block_argument_only_before_another_brace() {
    passes(
        r#"    let xs = [1, 2]
    let mut k = 0
    if xs.any() { x => x > 1 } { k += 1 }
    if xs.is_empty() { k += 10 }
    assert(k == 1)"#,
        "",
    );
}

// @spec: expr-line.assignment-head expr-line.assignment-anywhere match-stmt.statement-or-expr
#[test]
fn an_assignment_is_a_statement_anywhere_and_match_is_a_statement_or_a_value() {
    passes(
        r#"    let mut favor = 1
    favor += 1
    favor   = favor * 2
    total = favor
    match favor {
        4 => {
            favor -= 1
        }
        _ => {}
    }
    let word = match favor {
        3 => "three",
        _ => "other",
    }
    assert(total == 4 && favor == 3 && word == "three")"#,
        "save var total: int = 0",
    );
}

// @spec: pattern.named-variant pattern.type path.variant
#[test]
fn patterns_name_the_fields_of_a_variant_and_the_type_of_a_dyn_value() {
    passes(
        r#"    let m = Msg::Move { x: 3, y: 0 }
    let a = match m {
        Msg::Move { x, y: 0 } => x,
        Msg::Move { x, .. } => -x,
        Msg::Stop => 0,
    }
    let mood: Mood = Gold(10)
    let b = match mood {
        Mood::Gold(n) => n,
        Mood::Happy => 0,
    }
    let shown: dyn Named = Item { name: "剣" }
    let c = match shown {
        _: Hero => "hero",
        i: Item => i.name,
        _ => "?",
    }
    assert(a == 3 && b == 10 && c == "剣" && Mood::Happy != mood)"#,
        r#"enum Msg { Move { x: int, y: int }, Stop }
enum Mood { Happy, Gold(int) }
trait Named {
    fn title(self) -> str
}
struct Item { name: str }
struct Hero { name: str }
impl Named for Item {
    fn title(self) -> str {
        return self.name
    }
}
impl Named for Hero {
    fn title(self) -> str {
        return self.name
    }
}"#,
    );
    assert_eq!(
        body_errors(
            "    let n = 1\n    let s = match n {\n        _: int => 1,\n    }\n    @ui::say(\"${s}\")",
            ""
        )
        .len(),
        1
    );
}

// @spec: visited.not-reserved diag.severity.error
#[test]
fn a_declaration_named_visited_hides_the_builtin_and_one_error_fails_the_compilation() {
    passes(
        "    assert(visited() == 7)",
        "fn visited() -> int {\n    return 7\n}",
    );
    let reg = registry();
    let warned = "label start {\n    let unused = 1\n    end\n}\n";
    assert!(compile_modules(&[("main", warned)], &reg).is_ok());
    let wrong = "label start {\n    let unused = 1\n    let x: int = \"a\"\n    end\n}\n";
    let errors = compile_modules(&[("main", wrong)], &reg).unwrap_err();
    let codes: Vec<&str> = errors.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["type_mismatch"]);
}

// @spec: private-field.default-value module.use-first choice.core-file
#[test]
fn a_private_field_gets_its_default_and_use_comes_first() {
    let reg = registry();
    let shop = "pub struct Bag {\n    pub n: int,\n    secret: int = 7,\n}\npub fn peek(b: Bag) -> int {\n    return b.secret\n}\npub fn empty() -> Bag {\n    return Bag { n: 1, .. }\n}\n";
    let main = "use shop\nlabel start {\n    let b = shop::empty()\n    assert(shop::peek(b) == 7)\n    @ui::say(\"ok\")\n}\n";
    let prog = compile_modules(&[("main", main), ("shop", shop)], &reg)
        .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    assert_eq!(run_all(&mut vm, 5), ["ok", "<end>"]);

    let codes = |modules: &[(&str, &str)]| -> Vec<&'static str> {
        match compile_modules(modules, &reg) {
            Ok(_) => Vec::new(),
            Err(d) => d.iter().map(|d| d.code.as_str()).collect(),
        }
    };
    let late = "label start {\n    end\n}\nuse shop\n";
    assert!(codes(&[("main", late), ("shop", shop)]).contains(&"import_not_first"));
    let quoted = "label start {\n    choice {\n        「進む」 => end\n    }\n}\n";
    let reg = ui_registry(&[yomi_core::Sugar::Choice], |_| {});
    let Err(found) = compile_modules(&[("main", quoted)], &reg) else {
        panic!("compiled");
    };
    assert_eq!(found[0].code.as_str(), "script_syntax_in_core");
}

// @spec: wait.contextual-words fiber.handles.where block-expr.position pattern.broken-arm
#[test]
fn join_and_recv_are_names_too_and_a_brace_after_an_equals_sign_is_a_value_block() {
    passes(
        r#"    let join = 1
    let recv = 2
    let a = {
        let t = join + recv
        t * 2
    }
    let b = twice({
        a + 1
    })
    let here = in_fn() || (|| Fiber::current().is_none())()
    assert(a == 6 && b == 14 && here)"#,
        "fn twice(n: int) -> int {\n    return {\n        n * 2\n    }\n}\nfn in_fn() -> bool {\n    return Fiber::parent().is_none()\n}",
    );
    assert_eq!(
        body_errors(
            "    let f = Fiber::current(1)\n    @ui::say(\"${f.is_none()}\")",
            ""
        ),
        ["arg_count"]
    );
    // An arm with a wrong pattern is the only error: the match is not checked for the missing arms
    assert_eq!(
        body_errors(
            "    let n = 1\n    let s = match n {\n        \"a\" => 1,\n        2 => 2,\n    }\n    @ui::say(\"${s}\")",
            ""
        ),
        ["type_mismatch"]
    );
}

// @spec: builtin-trait.iterator-constraint
#[test]
fn a_dyn_iterator_names_its_item_and_does_not_take_a_builtin_iterator() {
    let counter = r#"struct Counter { n: int, max: int }
impl Iterator for Counter {
    type Item = int
    fn next(&mut self) -> Option<int> {
        if self.n >= self.max {
            return None
        }
        self.n += 1
        Some(self.n)
    }
}
fn total<I: Iterator<Item = int>>(it: I) -> int {
    let mut s = 0
    for x in it {
        s += x
    }
    s
}"#;
    passes(
        r#"    let mut any: dyn Iterator<Item = int> = Counter { n: 0, max: 3 }
    let first = any.next()
    let mut rest = 0
    for x in any {
        rest += x
    }
    assert(first == Some(1) && rest == 5 && total(Counter { n: 0, max: 4 }) == 10)"#,
        counter,
    );
    assert_eq!(
        body_errors(
            "    let any: dyn Iterator = Counter { n: 0, max: 3 }",
            counter
        ),
        ["invalid_dyn"]
    );
    assert_eq!(
        body_errors(
            "    let any: dyn Iterator<Item = int> = [1, 2].iter()",
            counter
        ),
        ["type_mismatch"]
    );
}

fn game_registry() -> Registry {
    use yomi_core::{Identity, YomiMap};
    ui_registry(&[], |r| {
        r.stop::<(), Option<i64>>("game::next").unwrap();
        r.stop::<(), i64>("game::ping").unwrap();
        r.stop::<(), Vec<String>>("game::items").unwrap();
        r.stop::<(), YomiMap<String, i64>>("game::prices").unwrap();
        r.stop::<(), Identity>("game::who").unwrap();
    })
}

/// Runs `src`, answering each command from `answers` in order, and gives the names of the commands called and the
/// texts shown.
fn play(src: &str, answers: Vec<yomi_core::Value>) -> (Vec<String>, Vec<String>) {
    use yomi_core::{FromValue, Input, Value, Yield};
    let reg = game_registry();
    let prog = compile_modules(&[("main", src)], &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let (mut called, mut shown) = (Vec::new(), Vec::new());
    let mut answers = answers.into_iter();
    while let Yield::Stop { command, args, .. } = vm.run().unwrap() {
        let name = reg.command(command).name.clone();
        let answer = if name == "ui::say" {
            shown.push(String::from_value(&args[0]).unwrap());
            Value::Unit
        } else {
            called.push(name);
            answers.next().expect("an answer for every command")
        };
        vm.resume(Input::Return(answer)).unwrap();
    }
    (called, shown)
}

// @spec: stop-position.once
#[test]
fn a_command_in_a_condition_is_called_once_each_time_the_condition_is_looked_at() {
    use yomi_core::IntoValue;
    let src = r#"label start {
    let mut total = 0
    while let Some(n) = @game::next() {
        total += n
    }
    if total == 3 {
        @ui::say("three")
    } else if let Some(n) = @game::next() {
        @ui::say("more ${n}")
    }
    if total == 0 {
        @ui::say("zero")
    } else if let Some(n) = @game::next() {
        @ui::say("more ${n}")
    }
}
"#;
    let answers = vec![
        Some(1i64).into_value(),
        Some(2i64).into_value(),
        None::<i64>.into_value(),
        Some(9i64).into_value(),
    ];
    let (called, shown) = play(src, answers);
    // Three turns of the loop, none for the `else if let` after a branch that was taken, one for the other
    assert_eq!(called, ["game::next"; 4]);
    assert_eq!(shown, ["three", "more 9"]);
}

// @spec: command-line.at-call let.command-result
#[test]
fn a_call_statement_drops_the_value_and_let_takes_it() {
    use yomi_core::{Identity, IntoValue, YomiMap};
    let src = r#"fn double(n: int) -> int {
    return n * 2
}

label start {
    @game::ping()
    @double(2)
    @assert(double(2) == 4)
    let n = @game::ping()
    let items = @game::items()
    let prices = @game::prices()
    let who = @game::who()
    let next = @game::next()
    @ui::say("${n} ${items.len()} ${prices["薬草"]} ${who} ${next.unwrap_or(0)}")
}
"#;
    let answers = vec![
        1i64.into_value(),
        7i64.into_value(),
        vec!["剣".to_string(), "盾".to_string()].into_value(),
        YomiMap(vec![("薬草".to_string(), 30i64)]).into_value(),
        Identity::new("guide", "案内人").into_value(),
        Some(5i64).into_value(),
    ];
    let (called, shown) = play(src, answers);
    assert_eq!(called.len(), 6);
    assert_eq!(shown, ["7 2 30 案内人 5"]);
}

// @spec: tuple.default-and-nesting
#[test]
fn the_default_of_a_tuple_is_the_defaults_of_its_elements() {
    passes(
        r#"    let t: (int, (str, bool), Option<int>) = make()
    let (n, (s, b), o) = t
    assert(n == 0 && s == "" && !b && o.is_none())"#,
        "fn make<T: Default>() -> T {\n    return T::default()\n}",
    );
}

// @spec: tuple.default-and-nesting
#[test]
fn a_tuple_counts_as_one_level_of_nesting_like_a_struct() {
    let deepest = |decls: &str, wrap: &str| -> i64 {
        let src = format!(
            "{decls}\nlabel start {{\n    let mut c = Chain::End\n    for i in 0..200 {{\n        c = {wrap}\n        @ui::say(\"${{i}}\")\n    }}\n}}\n"
        );
        let reg = registry();
        let prog = compile_modules(&[("main", &src)], &reg).unwrap_or_else(|d| panic!("{d:?}"));
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let mut last = -1;
        loop {
            match vm.run() {
                Ok(yomi_core::Yield::Stop { .. }) => {
                    last += 1;
                    vm.resume(yomi_core::Input::Return(yomi_core::Value::Unit))
                        .unwrap();
                }
                Ok(_) => panic!("the nesting has a limit"),
                Err(e) => {
                    assert_eq!(e.kind.code(), "value_too_deep");
                    return last;
                }
            }
        }
    };
    let by_struct = deepest(
        "struct Pair { n: int, rest: list<Chain> }\nenum Chain { End, Link(Pair) }",
        "Chain::Link(Pair { n: i, rest: [c] })",
    );
    let by_tuple = deepest(
        "enum Chain { End, Link((int, list<Chain>)) }",
        "Chain::Link((i, [c]))",
    );
    assert_eq!(by_struct, by_tuple);
}

// @spec: iter.work
#[test]
fn an_iterator_counts_work_for_each_element_and_collect_checks_the_size() {
    let fails = |body: &str, cfg: VmConfig| -> &'static str {
        let src = format!("label start {{\n{body}\n    @ui::say(\"ok\")\n}}\n");
        let reg = registry();
        let prog = compile_modules(&[("main", &src)], &reg).unwrap_or_else(|d| panic!("{d:?}"));
        let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
        vm.run().unwrap_err().kind.code()
    };
    // One call makes all the elements, so the work is not that of a few instructions
    assert_eq!(
        fails(
            "    let n = (0..100000).iter().skip(1).count()\n    @ui::say(\"${n}\")",
            VmConfig::default().max_cost_per_run(Some(10_000))
        ),
        "cost_limit_exceeded"
    );
    assert_eq!(
        fails(
            "    let xs: list<int> = (0..100000).iter().collect()\n    @ui::say(\"${xs.len()}\")",
            VmConfig::default().max_value_bytes(1024)
        ),
        "value_too_large"
    );
}

// @spec: num.float-determinism
#[test]
fn float_functions_give_the_same_digits_everywhere_and_fixed_rounds_them_to_the_nearest() {
    // The digits of the software calculation: this test runs on every platform of the CI, so a platform's own `exp`
    // (which gives 2.718281828459045) would show here
    passes(
        r#"    let one = 1.0
    let two = 2.0
    assert("${two.sqrt()} ${two.powf(0.5)} ${3.0.hypot(4.0)}" == "1.4142135623730951 1.4142135623730951 5.0")
    assert("${one.exp()} ${two.ln()}" == "2.7182818284590455 0.6931471805599453")
    assert("${one.sin()} ${one.cos()} ${one.tan()}" == "0.8414709848078965 0.5403023058681398 1.5574077246549023")
    assert("${0.5.asin()} ${0.5.acos()} ${one.atan()} ${one.atan2(one)}" == "0.5235987755982989 1.0471975511965979 0.7853981633974483 0.7853981633974483")
    let f = 1.0fx
    assert(f.sin().to_bits() == 55147 && f.cos().to_bits() == 35409 && f.exp().to_bits() == 178145)
    assert(2.0fx.ln().to_bits() == 45426 && 2.0fx.powf(0.5fx).to_bits() == 92682 && f.atan2(f).to_bits() == 51472)"#,
        "",
    );
}

// @spec: builtin-trait.list
#[test]
fn the_builtin_traits_are_known_without_a_declaration() {
    passes(
        r#"    assert(same(1, 1) && larger(1, 2) == 2 && keyed("a") == 1 && empty::<str>() == "")
    let w: Wide = widen(2)
    assert("${w}" == "<2>" && narrow(w) == 2 && w.lerp(Wide { n: 6 }, 0.5).n == 4)
    assert(total(Countdown { left: 3 }) == 6)"#,
        r#"struct Wide { n: int }
impl From<int> for Wide {
    fn from(n: int) -> Wide {
        return Wide { n: n }
    }
}
impl Into<int> for Wide {
    fn into(self) -> int {
        return self.n
    }
}
impl Display for Wide {
    fn fmt(self) -> str {
        return "<${self.n}>"
    }
}
impl Lerp for Wide {
    fn lerp(self, other: Self, x: float) -> Self {
        return Wide { n: self.n.lerp(other.n, x) }
    }
}
struct Countdown { left: int }
impl Iterator for Countdown {
    type Item = int
    fn next(&mut self) -> Option<int> {
        if self.left == 0 {
            return None
        }
        self.left -= 1
        return Some(self.left + 1)
    }
}
fn same<T: Eq>(a: T, b: T) -> bool { a == b }
fn larger<T: Ord>(a: T, b: T) -> T { if a > b { a } else { b } }
fn keyed<T: Key>(k: T) -> int { map { k: 1 }.len() }
fn empty<T: Default>() -> T { T::default() }
fn total<I: Iterator<Item = int>>(it: I) -> int {
    let mut sum = 0
    for n in it {
        sum += n
    }
    return sum
}
fn widen<T: From<int>>(n: int) -> T { T::from(n) }
fn narrow<T: Into<int>>(v: T) -> int { v.into() }"#,
    );
}

#[test]
fn a_loop_inside_a_labeled_block_keeps_its_own_break_and_continue() {
    passes(
        r#"    let mut got = []
    for i in 0..3 {
        let v = 'a: {
            let mut n = 0
            'b: for j in 0..5 {
                if j == 1 { continue }
                if j == 2 { continue 'b }
                if j == 4 { break }
                if i == 1 { break 'a -1 }
                n = n * 10 + j + 1
            }
            n + i
        }
        got.push(v)
    }
    assert(got == [14, -1, 16])"#,
        "",
    );
}
