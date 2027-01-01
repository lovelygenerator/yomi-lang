//! Rules of statements and names that hold in every kind of body (a label, a `fn`, a lambda, a block with a value): calls
//! that do not return, loops with a label, fields of tuple structs, `fn`s in blocks, and methods passed on with `by`.

use yomi_core::{CompileOptions, Diagnostic, Source, Vm, VmConfig, compile};

use crate::util::{compile_modules, error_codes, run_all, ui_registry};

/// Runs core modules (the first is `main`, with the label `start`) and returns what is said.
fn said(modules: &[(&str, &str)]) -> Vec<String> {
    let reg = ui_registry(&[], |_| {});
    let p =
        compile_modules(modules, &reg).unwrap_or_else(|d| panic!("{d:?}\nfor\n{}", modules[0].1));
    let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::start")).unwrap();
    let mut out = run_all(&mut vm, 20);
    out.pop();
    out
}

/// The value of `f()` of a module, as text.
fn value_of(src: &str) -> String {
    let src = format!("{src}\nlabel start {{\n    @ui::say(\"${{f()}}\")\n    end\n}}\n");
    said(&[("main", &src)]).concat()
}

fn diagnostics(src: &str) -> Vec<Diagnostic> {
    let reg = ui_registry(&[], |_| {});
    match compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    ) {
        Ok((_, d)) | Err(d) => d,
    }
}

// @spec: let.else label-end.called label-end.never fn.never.statement-call assert.todo assert.at-statement
#[test]
fn a_call_that_does_not_return_leaves_in_every_body() {
    let calls = [
        "todo()",
        "todo(\"x\")",
        "@todo(\"x\")",
        "fail(\"x\")",
        "@fail(\"x\")",
        "m::fail(\"x\")",
        "@m::fail(\"x\")",
    ];
    // `call` is for labels only
    let label_calls = ["call over()", "call m::over()"];
    let m = "pub fn fail(s: str) -> ! {\n    todo(s)\n}\n\npub label over() -> ! {\n    fail(\"m\")\n}\n";
    for (k, call) in calls.iter().chain(&label_calls).enumerate() {
        for exit in [
            format!("else {{ {call} }}"),
            format!("else {{\n        {call}\n    }}"),
            format!(
                "else {{\n        if o == None {{\n            {call}\n        }} else {{\n            {call}\n        }}\n    }}"
            ),
            format!(
                "else {{\n        {call}\n        let after = 1\n        let _ = after\n    }}"
            ),
        ] {
            let head = "use m\n\nfn fail(s: str) -> ! { todo(s) }\n\nlabel over() -> ! { fail(\"z\") }\n\nlabel over_at() -> ! {\n    @todo(\"z\")\n}\n";
            let label = format!(
                "{head}\nlabel get(o: Option<int>) -> int {{\n    let Some(v) = o {exit}\n    if v > 0 {{\n        return v\n    }}\n    {call}\n}}\n\nlabel start {{\n    let n = call get(Some(3))\n    @ui::say(\"${{n}}\")\n    end\n}}\n"
            );
            assert_eq!(said(&[("main", &label), ("m", m)]), ["3"], "{label}");
            if k < calls.len() {
                let f = format!(
                    "{head}\nfn get(o: Option<int>) -> int {{\n    let Some(v) = o {exit}\n    if v > 0 {{\n        return v\n    }}\n    {call}\n}}\n\nlabel start {{\n    @ui::say(\"${{get(Some(3))}}\")\n    end\n}}\n"
                );
                assert_eq!(said(&[("main", &f), ("m", m)]), ["3"], "{f}");
            }
        }
    }
    // Calls that return do not leave: `assert`, a declaration that hides `todo`, and a call inside an expression
    let reg = ui_registry(&[], |_| {});
    for (decl, call) in [
        ("", "assert(false)"),
        ("fn todo(s: str) {}\n", "todo(\"x\")"),
        ("fn fail() -> ! { todo() }\n", "let n: int = fail()"),
    ] {
        let src = format!(
            "{decl}\nlabel start {{\n    let o: Option<int> = Some(3)\n    let Some(v) = o else {{\n        {call}\n    }}\n    @ui::say(\"${{v}}\")\n    end\n}}\n"
        );
        assert!(
            error_codes(&src, &reg).contains(&"let_else_not_diverging"),
            "{src}"
        );
    }
}

// @spec: loop-label.scope block-arg.bracket value-block.statements block-expr.body
#[test]
fn a_loop_with_a_label_is_a_statement_in_every_block() {
    let loops = [
        "'o: for i in 0..n {\n    for j in 0..n {\n        if j == 2 {\n            break 'o\n        }\n        t += 1\n    }\n}",
        "'o: for i in 0..n { for j in 0..n { if j == 2 { break 'o } t += 1 } }",
        "'o: while true {\n    'i: loop {\n        t += 1\n        if t == 2 {\n            break 'o\n        }\n        continue 'o\n    }\n}",
        "'o: loop {\n    while true {\n        t += 1\n        if t == 2 {\n            break 'o\n        }\n    }\n}",
    ];
    let bodies = [
        "let n = 5\nlet mut t = 0\n#\nt",
        "let v = {\n    let n = 5\n    let mut t = 0\n    #\n    t\n}\nv",
        "let v = if true {\n    let n = 5\n    let mut t = 0\n    #\n    t\n} else {\n    0\n}\nv",
        "let g = |n: int| {\n    let mut t = 0\n    #\n    t\n}\ng(5)",
        "ap(5) { n =>\n    let mut t = 0\n    #\n    t\n}",
        "let v = 'b: {\n    let n = 5\n    let mut t = 0\n    #\n    t\n}\nv",
        "let v = list_of {\n    let n = 5\n    let mut t = 0\n    #\n    t\n}\nv[0]",
    ];
    for l in loops {
        for b in bodies {
            // A `loop` with a label is a value where values are collected
            if b.contains("list_of") && l.contains("loop {") {
                continue;
            }
            let src = format!(
                "fn ap(n: int, g: fn(int) -> int) -> int {{ g(n) }}\nfn list_of(xs: list<int>) -> list<int> {{ xs }}\nfn f() -> int {{\n{}\n}}\n",
                b.replace('#', l)
            );
            assert_eq!(value_of(&src), "2", "{src}");
        }
    }
    // The last `loop` with a label is still the value
    let last = "fn f() -> int {\n    let g = |n: int| {\n        let mut t = n\n        'o: loop {\n            t += 1\n            if t > 6 { break 'o t }\n        }\n    }\n    g(5)\n}\n";
    assert_eq!(value_of(last), "7");
}

// @spec: tuple-struct.value assign.line
#[test]
fn the_elements_of_a_tuple_struct_are_places() {
    // What is done to the place `#` of type `int`, which holds 5, and the value after it
    let writes = [
        ("# = 7", 7),
        ("# += 2", 7),
        ("# |= 2", 7),
        ("bump(&mut #)", 6),
        ("for k in 0..2 { # *= 2 }", 20),
    ];
    let places = [
        ("Id(5)", "v.0"),
        ("Pair(1, 5)", "v.1"),
        ("Deep(Id(5), [Id(5)])", "v.0.0"),
        ("Deep(Id(5), [Id(5)])", "v.1[0].0"),
        ("Held { id: Id(5) }", "v.id.0"),
        ("[Id(1), Id(5)]", "v[1].0"),
        ("(1, Id(5))", "v.1.0"),
    ];
    let types = "struct Id(int)\n\nstruct Pair<T>(T, T)\n\nstruct Deep(Id, list<Id>)\n\nstruct Held { id: Id }\n\nfn bump(n: &mut int) { n += 1 }\n";
    for (value, place) in places {
        for (write, want) in writes {
            let write = write.replace('#', place);
            let local = format!(
                "{types}\nfn f() -> int {{\n    let mut v = {value}\n    {write}\n    {place}\n}}\n"
            );
            assert_eq!(value_of(&local), want.to_string(), "{local}");
            // (three uses of `v.1` of a tuple are warned about)
            let warned = diagnostics(&local);
            assert!(
                value.starts_with('(') || warned.is_empty(),
                "{warned:?}\n{local}"
            );
        }
    }
    for (write, want) in writes {
        let write = write.replace('#', "self.0");
        let method = format!(
            "{types}\nimpl Id {{\n    fn go(&mut self) {{\n        {write}\n    }}\n}}\n\nfn f() -> int {{\n    let mut v = Id(5)\n    v.go()\n    v.0\n}}\n"
        );
        assert_eq!(value_of(&method), want.to_string(), "{method}");
        let write = write.replace("self", "v");
        let label = format!(
            "{types}\nsave var v: Id = Id(5)\n\nlabel start {{\n    {write}\n    @ui::say(\"${{v.0}}\")\n    end\n}}\n"
        );
        assert_eq!(said(&[("main", &label)]), [want.to_string()], "{label}");
    }
    let methods = "struct Bag(list<int>, str, map<str, int>, Option<int>)\n\nfn f() -> str {\n    let mut b = Bag([1], \"a\", map { \"k\": 1 }, Some(2))\n    b.0.push(3)\n    b.0[0] = 9\n    b.1.push_str(\"b\")\n    b.2[\"k\"] += 4\n    let o = b.3.take()\n    \"${b} ${o}\"\n}\n";
    assert_eq!(
        value_of(methods),
        "Bag([9, 3], ab, map { k: 5 }, None) Some(2)"
    );
    let reg = ui_registry(&[], |_| {});
    for (write, code) in [
        ("v.0 = \"a\"", "type_mismatch"),
        ("v.4 = 1", "unknown_field"),
        ("n.0 = 1", "invalid_operation"),
    ] {
        let src = format!(
            "struct Id(int)\n\nlabel start {{\n    let mut v = Id(5)\n    let mut n = 1\n    {write}\n    @ui::say(\"${{v}} ${{n}}\")\n    end\n}}\n"
        );
        assert_eq!(error_codes(&src, &reg), [code], "{write}");
    }
}

// @spec: fn.where-declared
#[test]
fn blocks_of_one_body_can_have_fns_of_one_name() {
    let one = "fn t(n: int) -> int { n + 1 }\n";
    let two = "fn t(n: int) -> int {\n    fn u() -> int { 20 }\n    if n > 0 { t(n - 1) } else { u() }\n}\n";
    // Two blocks, each with its own `fn t`, and the value of `a * 100 + b`
    let bodies = [
        "let mut a = 0\nlet mut b = 0\nif true {\n    ONE    a = t(1)\n}\nif true {\n    TWO    b = t(1)\n}\na * 100 + b",
        "let a = if true {\n    ONE    t(1)\n} else {\n    TWO    t(5)\n}\nlet b = match a {\n    2 => {\n        TWO        t(1)\n    }\n    _ => 0\n}\na * 100 + b",
        "let a = {\n    ONE    t(1)\n}\nlet b = {\n    TWO    t(1)\n}\na * 100 + b",
        "let g = |n: int| {\n    ONE    t(n)\n}\nlet h = |n: int| {\n    TWO    t(n)\n}\ng(1) * 100 + h(1)",
        "ap(1) { n =>\n    ONE    t(n)\n} * 100 + ap(1) { n =>\n    TWO    t(n)\n}",
        "TWO\nlet mut a = 0\nfor i in 0..1 {\n    ONE    a = t(1)\n}\na * 100 + t(1)",
    ];
    for b in bodies {
        let body = b.replace("ONE", one).replace("TWO", two);
        let src = format!(
            "fn ap(n: int, g: fn(int) -> int) -> int {{ g(n) }}\n\nfn f() -> int {{\n{body}\n}}\n"
        );
        assert_eq!(value_of(&src), "220", "{src}");
    }
    let label = "label start {\n    if false {\n        fn t() -> int { 1 }\n        @ui::say(\"${t()}\")\n    } else {\n        fn t() -> int { 2 }\n        @ui::say(\"${t()}\")\n    }\n    end\n}\n";
    assert_eq!(said(&[("main", label)]), ["2"]);
    let reg = ui_registry(&[], |_| {});
    let same = "fn f() -> int {\n    fn t() -> int { 1 }\n    fn t() -> int { 2 }\n    t()\n}\n";
    assert_eq!(error_codes(same, &reg), ["duplicate_name"]);
}

// @spec: trait.delegate.default-methods trait.delegate.assoc-fn
#[test]
fn a_method_without_a_return_value_is_passed_on() {
    let m = "pub trait Count<T> {\n    fn add(&mut self, n: T)\n    fn see(&self, n: T)\n    fn eat(self, n: T)\n    fn plus(mut self, n: T) -> int\n    fn unit(&mut self) -> ()\n    fn log(n: T)\n    fn twice(&mut self, n: T) {\n        self.add(n)\n        self.add(n)\n    }\n}\n\npub struct Inner { pub n: int }\n\nimpl Count<int> for Inner {\n    fn add(&mut self, n: int) { self.n += n }\n    fn see(&self, n: int) { let _ = n }\n    fn eat(self, n: int) { let _ = n }\n    fn plus(mut self, n: int) -> int {\n        self.n += n\n        self.n\n    }\n    fn unit(&mut self) -> () { self.n += 100 }\n    fn log(n: int) { let _ = n }\n}\n";
    let main = "use m::{Count, Inner}\n\nstruct Wrap { inner: Inner }\n\nimpl Count<int> for Wrap by self.inner {}\n\nstruct Outer { wrap: Wrap, k: int }\n\nimpl Count<int> for Outer by self.wrap {}\n\nfn f() -> str {\n    let mut w = Outer { wrap: Wrap { inner: Inner { n: 1 } }, k: 7 }\n    w.add(4)\n    w.see(1)\n    w.eat(1)\n    w.twice(10)\n    w.unit()\n    Outer::log(3)\n    \"${w.plus(1000)} ${w.wrap.inner.n} ${w.k}\"\n}\n\nlabel start {\n    @ui::say(f())\n    end\n}\n";
    assert_eq!(said(&[("main", main), ("m", m)]), ["1125 125 7"]);
    let reg = ui_registry(&[], |_| {});
    let sources = [Source::core("main", main), Source::core("m", m)];
    let (_, warnings) = compile(&sources, &reg, &CompileOptions::default()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
}
