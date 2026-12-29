//! The rules of the formatter (`spec/language/15-format.md`), one test for each group of rules.
#![cfg(feature = "fmt")]

use yomi_core::tools::format::format_source;
use yomi_core::{
    CompileOptions, Input, LoadPolicy, Registry, ResolvedBy, Source, Value, Vm, VmConfig,
};

fn fmt(src: &str) -> String {
    match format_source(&[Source::core("main", src)], "main") {
        Ok(t) => t,
        Err(e) => panic!("{e}\n{src}"),
    }
}

/// `src` is formatted into `want`, and `want` is left as it is.
fn becomes(src: &str, want: &str) {
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.idempotent fmt.line-count
#[test]
fn formatting_twice_gives_the_same_text_and_keeps_the_lines() {
    let src = "fn f(a:int)->int{\n      let b=a+1   // one more\n  if b>3{\n return b\n  }\n\n\n\n  // the rest\n  b*2\n}\n";
    let once = fmt(src);
    assert_eq!(
        once,
        "fn f(a: int) -> int {\n    let b = a + 1  // one more\n    if b > 3 {\n        return b\n    }\n\n    // the rest\n    b * 2\n}\n"
    );
    assert_eq!(fmt(&once), once);
    let lines = |t: &str| t.lines().filter(|l| !l.trim().is_empty()).count();
    assert_eq!(lines(src), lines(&once));
}

// @spec: fmt.meaning-preserved fmt.align.not-in-hash
#[test]
fn a_save_made_before_formatting_is_found_by_the_hash_after_it() {
    let src = "fn pick(m: map<str, str>) -> str {\n  \"x\"\n}\nlabel start {\n  @ui::say(\"first\")  // greeting\n  @ui::say(pick(map {\n    \"a\": \"x\", // short\n    \"long\": \"y\",\n  }))\n  end\n}\n";
    let formatted = fmt(src);
    assert!(
        formatted.contains("\"a\":    \"x\",  // short\n"),
        "{formatted}"
    );
    assert_eq!(formatted.matches("//").count(), src.matches("//").count());

    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    let compile = |text: &str| {
        yomi_core::compile(
            &[Source::core("main", text)],
            &reg,
            &CompileOptions::default(),
        )
        .unwrap()
        .0
    };
    let (old, new) = (compile(src), compile(&formatted));
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let cfg = VmConfig::default().load_policy(LoadPolicy::Lenient);
    let (_, report) = Vm::load(&new, &reg, cfg, &bytes).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::Hash);
}

// @spec: fmt.indent.comments fmt.block.multi-line-kept
#[test]
fn comments_take_the_depth_of_their_block_and_open_blocks_stay_open() {
    becomes(
        "fn f() {\n  if a { g() }\n  if a {\n    g()\n  }\n  // c\n      // d\n  while a { g() }\n}\n",
        "fn f() {\n    if a { g() }\n    if a {\n        g()\n    }\n    // c\n    // d\n    while a { g() }\n}\n",
    );
}

// @spec: fmt.decl.one-line fmt.decl.first-last-line fmt.decl.one-per-line fmt.decl.align-types fmt.align.struct-types
#[test]
fn declarations_are_written_on_one_line_or_one_field_a_line() {
    becomes(
        "struct  P{x:int,yy:float}\nenum E{A,B(int)}\nstruct Q {\n  pub a:int,\n  long_name:str\n}\nenum F {\n  A{x:int,\n  yy:str},\n  B\n}\n",
        "struct P { x: int, yy: float }\nenum E { A, B(int) }\nstruct Q {\n    pub a:     int,\n    long_name: str,\n}\nenum F {\n    A {\n        x:  int,\n        yy: str,\n    },\n    B,\n}\n",
    );
}

// @spec: fmt.align.literal-values fmt.multi.align-values fmt.indent.continued
#[test]
fn the_values_of_multi_line_literals_start_at_the_same_column() {
    becomes(
        "fn f() -> int {\n  let m = map {\n    \"a\": 1,\n    \"long\": 2\n  }\n  let p = P {\n x: 1,\n yy: 2.0\n }\n  1\n}\n",
        "fn f() -> int {\n    let m = map {\n        \"a\":    1,\n        \"long\": 2,\n    }\n    let p = P {\n        x:  1,\n        yy: 2.0,\n    }\n    1\n}\n",
    );
}

// @spec: fmt.width.wide fmt.width.zero fmt.width.other
#[test]
fn alignment_counts_the_display_width() {
    becomes(
        "struct S {\n  あ: int,\n  ab: int,\n  x: int,\n}\nfn f() -> int {\n  let m = map {\n    \"α\": 1,\n    \"😀\": 2,\n    \"漢字\": 3,\n    \"a\u{200b}b\": 4,\n    \"abcd\": 5,\n    \"e\u{301}x\": 6,\n  }\n  1\n}\n",
        "struct S {\n    あ: int,\n    ab: int,\n    x:  int,\n}\nfn f() -> int {\n    let m = map {\n        \"α\":    1,\n        \"😀\":   2,\n        \"漢字\": 3,\n        \"a\u{200b}b\":   4,\n        \"abcd\": 5,\n        \"e\u{301}x\":   6,\n    }\n    1\n}\n",
    );
}

// @spec: fmt.align.choice-arrow
#[test]
fn the_arrows_of_a_choice_are_aligned() {
    becomes(
        "label main {\n  choice {\n    \"はい\" => { go() }\n    \"いいえ、やめる\" if ok => { stop() }\n    \"x\" => {\n      go()\n    }\n  }\n}\n",
        "label main {\n    choice {\n        \"はい\"                 => { go() }\n        \"いいえ、やめる\" if ok => { stop() }\n        \"x\"                    => {\n            go()\n        }\n    }\n}\n",
    );
}

// @spec: fmt.multi.empty fmt.multi.grouping-parens
#[test]
fn empty_brackets_and_grouping_parentheses_over_lines_go_on_one_line() {
    becomes(
        "fn f() -> int {\n  let e: list<int> = [\n  ]\n  let m: map<str, int> = map {\n  }\n  let z = g(\n  )\n  let s = (\n 1 + 2\n ) * 3\n  1\n}\n",
        "fn f() -> int {\n    let e: list<int> = []\n    let m: map<str, int> = map {}\n    let z = g()\n    let s = (1 + 2) * 3\n    1\n}\n",
    );
    // A comment between the brackets keeps them open
    becomes(
        "fn f() {\n  let c: list<int> = [\n    // none yet\n  ]\n}\n",
        "fn f() {\n    let c: list<int> = [\n        // none yet\n    ]\n}\n",
    );
}

/// The right-hand side of `let v = …` in the standard form.
fn expr(e: &str) -> String {
    let out = fmt(&format!("fn f() {{\n    let v = {e}\n}}\n"));
    let line = out.lines().nth(1).unwrap();
    line.strip_prefix("    let v = ").unwrap().to_string()
}

// @spec: fmt.expr.parens.lower-precedence fmt.expr.parens.left-assoc fmt.expr.parens.range fmt.expr.parens.compare
#[test]
fn parentheses_stay_only_where_the_operators_need_them() {
    for (src, want) in [
        ("(a + b) * c + (a * b)", "(a + b) * c + a * b"),
        ("a * (b + c)", "a * (b + c)"),
        ("a && (b || c)", "a && (b || c)"),
        ("1 + (|x| x)", "1 + (|x| x)"),
        ("a - (b + c) - (d - e)", "a - (b + c) - (d - e)"),
        ("(a - b) - c", "a - b - c"),
        ("(1..2)..3", "(1..2)..3"),
        ("(a + 1)..(b * 2)", "a + 1..b * 2"),
        ("(1 == 2) == true", "(1 == 2) == true"),
        ("a < (b < c)", "a < (b < c)"),
        ("(a < b) == (c < d)", "a < b == c < d"),
    ] {
        assert_eq!(expr(src), want);
    }
}

// @spec: fmt.expr.parens.unary fmt.expr.parens.postfix fmt.expr.parens.fn-value-call fmt.expr.parens.lambda
#[test]
fn parentheses_stay_around_the_targets_that_need_them() {
    for (src, want) in [
        ("!(a && b)", "!(a && b)"),
        ("-(a + b)", "-(a + b)"),
        ("-(a)", "-a"),
        ("(a + b).abs()", "(a + b).abs()"),
        ("(-x).f", "(-x).f"),
        ("(a..b).len()", "(a..b).len()"),
        ("(xs)[0]", "xs[0]"),
        ("(f)(1)", "(f)(1)"),
        ("(x.f)(1)", "(x.f)(1)"),
        ("(|x| x + 1)(2)", "(|x| x + 1)(2)"),
        ("xs.map((|x| x))", "xs.map(|x| x)"),
        ("[(|x| x)]", "[|x| x]"),
        ("Some((|x| x))", "Some(|x| x)"),
        ("(|x| x)", "|x| x"),
    ] {
        assert_eq!(expr(src), want);
    }
}

// @spec: fmt.stmt.expr-standard fmt.expr.one-line
#[test]
fn expressions_are_written_in_the_standard_form_on_one_line() {
    becomes(
        "fn f() -> int {\n  let o = if (a) { 1 } else { 2 }\n  while (a) {\n  }\n  for x in (xs) {\n  }\n  let l = a + (\n    b)\n  let k = g( 1,2 , )\n  o\n}\n",
        "fn f() -> int {\n    let o = if a { 1 } else { 2 }\n    while a {\n    }\n    for x in xs {\n    }\n    let l = a + b\n    let k = g(1, 2)\n    o\n}\n",
    );
}

// @spec: fmt.expr.syntax-only fmt.expr.tree-kept
#[test]
fn the_standard_form_keeps_the_order_and_does_not_look_at_names() {
    // No name here is declared, and nothing is put in another order
    for (src, want) in [
        ("b+a", "b + a"),
        ("unknown::g(z,y,x)", "unknown::g(z, y, x)"),
        ("Nowhere{b:1,a:2}", "Nowhere { b: 1, a: 2 }"),
        ("a+(b+c)", "a + (b + c)"),
        ("2*1+0", "2 * 1 + 0"),
    ] {
        assert_eq!(expr(src), want);
    }
}

// @spec: fmt.value-block.one-line.inner fmt.value-block.inner-statements
#[test]
fn value_blocks_fold_with_their_inner_expressions_or_keep_their_statements() {
    becomes(
        "fn f(a: bool, k: Option<int>) -> int {\n  let c = if a {\n      let x = if a {\n      1\n    } else {\n      2\n    }\n    x\n  } else { 0 }\n  let d = if a {\n    let x  =  1\n\n\n\n    g( x )\n    x\n  } else {\n    // why\n    2\n  }\n  let e = match k {\n    Some(n) => if n > 0 {\n      1\n    } else {\n      2\n    },\n    None => 0,\n  }\n  c\n}\n",
        "fn f(a: bool, k: Option<int>) -> int {\n    let c = if a { let x = if a { 1 } else { 2 }; x } else { 0 }\n    let d = if a {\n        let x = 1\n\n        g(x)\n        x\n    } else {\n        // why\n        2\n    }\n    let e = match k { Some(n) => if n > 0 { 1 } else { 2 }, None => 0 }\n    c\n}\n",
    );
}

// @spec: fmt.value-block.width
#[test]
fn an_if_expression_folds_up_to_a_width_of_100() {
    // `    let v = if c { "…" } else { "b" }` is 36 columns wide without the first string
    let line = |s: &str| {
        format!("fn f() {{\n    let v = if c {{ \"{s}\" }} else {{ \"b\" }}  // note\n}}\n")
    };
    let folded = |s: &str| fmt(&line(s)).lines().count() == 3;
    assert!(folded(&"a".repeat(64)));
    assert!(!folded(&"a".repeat(65)));
    // A wide character counts as 2, and the comment at the end of the line is not counted
    assert!(folded(&"あ".repeat(32)));
    assert!(!folded(&format!("{}a", "あ".repeat(32))));
}

// @spec: fmt.block-arg.with-params fmt.block-arg.without-params
#[test]
fn block_arguments_fold_by_their_parameters_and_items() {
    becomes(
        "fn f(xs: list<int>) -> int {\n  let a = xs.fold(0) { acc, x =>\n    acc + x\n  }\n  let b = xs.fold(0) { acc, x =>\n    let y = x * 2\n    acc + y\n  }\n  a + b\n}\n",
        "fn f(xs: list<int>) -> int {\n    let a = xs.fold(0) { acc, x => acc + x }\n    let b = xs.fold(0) { acc, x => let y = x * 2; acc + y }\n    a + b\n}\n",
    );
    becomes(
        "fn f() {\n  gfx::turned(a) {\n    blade(80)\n  }\n  gfx::turned(a) { blade(80); blade(90) }\n  gfx::turned(a) {\n  }\n  gfx::turned(a) {\n    .. xs\n  }\n  gfx::turned(a) {\n    // c\n    blade(80)\n  }\n}\n",
        "fn f() {\n    gfx::turned(a) { blade(80) }\n    gfx::turned(a) {\n        blade(80)\n        blade(90)\n    }\n    gfx::turned(a) {}\n    gfx::turned(a) {\n        ..xs\n    }\n    gfx::turned(a) {\n        // c\n        blade(80)\n    }\n}\n",
    );
}

// @spec: fmt.yields.decl fmt.yields.yield fmt.yields.call
#[test]
fn yields_yield_and_call_blocks_are_written_in_the_standard_form() {
    becomes(
        "label gen(n: int) -> int   yields(int,str) {\n  yield (1, \"a\")\n  1\n}\nlabel gen2()  yields  {\n  yield\n}\nlabel main() {\n  call gen(1) { a, b =>\n  print(a)\n  }\n  call gen2() {\n  print(1)\n  }\n}\n",
        "label gen(n: int) -> int yields(int, str) {\n    yield(1, \"a\")\n    1\n}\nlabel gen2() yields {\n    yield\n}\nlabel main {\n    call gen(1) { a, b =>\n        print(a)\n    }\n    call gen2() {\n        print(1)\n    }\n}\n",
    );
}

// @spec: fmt.embed.blank-lines fmt.embed.check script-embed.format
#[test]
fn an_embedding_keeps_its_comments_and_one_blank_line_around_it() {
    becomes(
        "identity 案内人 = \"案内人\"\nfn g() {}\n\n\n\nscript {\n  label start {\n  案内人「ようこそ」  // hi\n  end\n  }\n}\n\n\n\nfn f()->int {\n1\n}\n",
        "identity 案内人 = \"案内人\"\nfn g() {}\n\nscript {\n    label start {\n        案内人「ようこそ」  // hi\n        end\n    }\n}\n\nfn f() -> int {\n    1\n}\n",
    );
}

#[test]
fn a_one_line_scope_block_stays_on_one_line() {
    becomes(
        "label s{\nscope{}\nscope { spawn  f(); g( 1 ) }\n}\n",
        "label s {\n    scope {}\n    scope { spawn f(); g(1) }\n}\n",
    );
}

// @spec: script-fmt.line-kinds script-fmt.indent script-fmt.multi-line-quote script-fmt.stable-id-space script-fmt.trailing-comments script-fmt.align script-fmt.unchanged script-fmt.meaning-preserved script-fmt.align-not-body
#[test]
fn script_lines_keep_their_bodies_and_ids_when_formatted() {
    let src = "identity 案内人=\"リラ\"\nlabel start{\n      森の入口に着いた。   #arrive\n　全角で始まる行 // これは本文\n   案内人「ようこそ。\n            長い話の   \n   続きです」#hello//あいさつ\n 「だれ？」   #who\n  choice{\n  「進む」 once #go=>end\n   「もどる」 if true=>{\n  もどった。\n }\n }\n}\n";
    let want = "identity 案内人 = \"リラ\"\nlabel start {\n    森の入口に着いた。 #arrive\n    \u{3000}全角で始まる行 // これは本文\n    案内人「ようこそ。\n        長い話の   \n        続きです」 #hello  //あいさつ\n    「だれ？」 #who\n    choice {\n        「進む」 once #go  => end\n        「もどる」 if true => {\n            もどった。\n        }\n    }\n}\n";
    let fmt = |text: &str| {
        format_source(&[Source::script("main", text)], "main").unwrap_or_else(|e| panic!("{e}"))
    };
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);

    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.stop::<(Option<yomi_core::Identity>, String), ()>("ui::say_as")
        .unwrap();
    reg.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    reg.bind(yomi_core::Sugar::Plain, "ui::say").unwrap();
    reg.bind(yomi_core::Sugar::Quote, "ui::say_as").unwrap();
    reg.bind(yomi_core::Sugar::Choice, "ui::choose").unwrap();
    let compile = |text: &str| {
        yomi_core::compile(
            &[Source::script("main", text)],
            &reg,
            &CompileOptions::default(),
        )
        .unwrap_or_else(|d| panic!("{d:?}"))
        .0
    };
    let (old, new) = (compile(src), compile(want));
    // The bodies and the stable IDs of every stop are the same
    let stops = |program: &yomi_core::Program| {
        let mut vm = Vm::new(program, &reg, VmConfig::default()).unwrap();
        let mut out = Vec::new();
        while let yomi_core::Yield::Stop { args, id, .. } = vm.run().unwrap() {
            let answer = if args.len() == 2 && matches!(args[0], Value::List(_)) {
                Value::Int(1)
            } else {
                Value::Unit
            };
            out.push((format!("{args:?}"), id));
            vm.resume(Input::Return(answer)).unwrap();
        }
        out
    };
    let got = stops(&old);
    assert_eq!(got.len(), 6);
    assert_eq!(got, stops(&new));
    // The space that lines up `=>` is not in the hash: a save at the choice is found by it
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    for _ in 0..4 {
        vm.run().unwrap();
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let cfg = VmConfig::default().load_policy(LoadPolicy::Lenient);
    let (_, report) = Vm::load(&new, &reg, cfg, &bytes).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::Hash);
}

// @spec: method-call.fmt infix-call.not-constant lambda.fmt loop-expr.fmt labeled-block.fmt
#[test]
fn calls_keep_their_written_form_and_block_expressions_stay_as_written() {
    let src = r#"infix fn add(a: int, b: int) -> int { a + b }
fn twice(n: int, f: fn(int) -> int) -> int { f(f(n)) }
fn pick(n: int) -> int {
    let a = n.max(1)
    let b = max(n, 1)
    let c = a add b
    let d = add(a, b)
    let e = twice(c, |x| x + d)
    let f = twice(e, |x| {
        let y = x + 1
        y * 2
    })
    let g = loop {
        if f > 0 {
            break f
        }
    }
    let h = 'out: {
        if g > 3 { break 'out 1 }
        2
    }
    g + h
}
"#;
    assert_eq!(fmt(src), src);
    becomes(
        "fn twice(n: int, f: fn(int) -> int) -> int { f(f(n)) }\nfn pick(n: int) -> int {\n    twice(n, |x| {\n      let y = x+1\n          y * 2\n    })\n}\n",
        "fn twice(n: int, f: fn(int) -> int) -> int { f(f(n)) }\nfn pick(n: int) -> int {\n    twice(n, |x| {\n        let y = x + 1\n        y * 2\n    })\n}\n",
    );
}

// @spec: script-fmt.blocks-with-quotes
#[test]
fn a_block_with_a_quote_line_is_always_written_over_several_lines() {
    let src = "fn total(xs: list<int>) -> int {\n    return xs.len()\n}\n\nlabel start {\n    let n = total {\n      1\n        「どうぞ   こちらへ」\n    }\n    「${n}」\n}\n";
    let want = "fn total(xs: list<int>) -> int {\n    return xs.len()\n}\n\nlabel start {\n    let n = total {\n        1\n        「どうぞ   こちらへ」\n    }\n    「${n}」\n}\n";
    let fmt = |text: &str| {
        format_source(&[Source::script("main", text)], "main").unwrap_or_else(|e| panic!("{e}"))
    };
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: comment.fmt number.fmt string.continuation-fmt char.fmt
#[test]
fn comments_numbers_strings_and_chars_keep_what_was_written() {
    // A line of comments moves to its indent, and a line with code and a block comment stays as it is
    becomes(
        "fn f(a: int /* 値 */)   ->   int {\n          /* only\n             comment */\n    let   b = a   /* mid */ +   1\n    return b\n}\n",
        "fn f(a: int /* 値 */)   ->   int {\n    /* only\n       comment */\n    let   b = a   /* mid */ +   1\n    return b\n}\n",
    );
    becomes(
        "fn g() -> float {\n    let x = 1.5e3   +  2f64 + 1E+2\n    let s = \"first\n      second   line\"\n    return x\n}\n",
        "fn g() -> float {\n    let x = 1.5e3 + 2f64 + 1E+2\n    let s = \"first\n      second   line\"\n    return x\n}\n",
    );
    becomes(
        "fn h() -> char {\n    let c = '\\\"'\n    let d = '\\$'\n    let e = '\t'\n    return '\\u{9}'\n}\n",
        "fn h() -> char {\n    let c = '\"'\n    let d = '$'\n    let e = '\\u{9}'\n    return '\\u{9}'\n}\n",
    );
}

// @spec: fmt.align.literal-values
#[test]
fn a_map_key_over_several_lines_goes_on_one_line() {
    let head = "struct Pos { x: int, y: int }\n\n";
    becomes(
        &format!(
            "{head}save var s: map<Pos, str> = map {{ Pos {{ x: 1, // 横\n  y: 2 }}: \"\", Pos {{\n x: 10, y: 2 }}: \"a\" }}\n"
        ),
        &format!(
            "{head}save var s: map<Pos, str> = map {{\n    Pos {{ x: 1, y: 2 }}:  \"\",  // 横\n    Pos {{ x: 10, y: 2 }}: \"a\",\n}}\n"
        ),
    );
}

// @spec: fmt.value-block.over-lines
#[test]
fn blocks_and_loops_over_lines_in_an_expression_are_laid_out_inside() {
    becomes(
        "fn f(n: int) -> int {\n  let a = {\n  let b =  1 // c1\n        // c2\n\n            b   // c3\n      }  // c4\n    let c: int = 'out:   {\n        if n > 1 {   break 'out  1 }\n          2\n      } + g( loop   { // open\n       if a>1 {\n       break  2\n         }\n     } , 3)\n    return {\n      loop {\n   break  c\n }\n  }\n}\nfn g(a: int, b: int) -> int {\n    'out: \t{\n  let z = { a  }\n            z +  b\n    }\n}\n",
        "fn f(n: int) -> int {\n    let a = {\n        let b = 1  // c1\n        // c2\n\n        b  // c3\n    }  // c4\n    let c: int = 'out: {\n        if n > 1 { break 'out 1 }\n        2\n    } + g(loop {  // open\n        if a > 1 {\n            break 2\n        }\n    }, 3)\n    return {\n        loop {\n            break c\n        }\n    }\n}\nfn g(a: int, b: int) -> int {\n    'out: {\n        let z = { a }\n        z + b\n    }\n}\n",
    );
}

#[test]
fn a_block_after_a_word_that_leaves_is_no_struct_literal() {
    becomes(
        "fn e(n: int) -> int {\n    if n > 1 { return n }\n    return{2\n}\n}\n",
        "fn e(n: int) -> int {\n    if n > 1 { return n }\n    return { 2 }\n}\n",
    );
}
