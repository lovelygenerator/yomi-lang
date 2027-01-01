//! Statements continued over several physical lines (an open bracket at the end of a line)

use super::*;
use crate::diag::DiagArg;
use crate::syntax::ast::Pos;

fn body(src: &str) -> Vec<Stmt> {
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    m.labels[0].body.clone()
}

// @spec: continuation.open-bracket line.open-bracket-continues continuation.counted
#[test]
fn list_map_and_struct_literals_continue_over_lines() {
    let src = "struct C { name: str, hp: int }\nlabel a {\n  let xs = [\n    1,\n    2,\n  ]\n  let m = map {\n    \"a\": 1,\n  }\n  let c = C {\n    name: \"x\",\n    hp: 1,\n  }\n}\n";
    assert_eq!(body(src).len(), 3);
}

// @spec: continuation.trailing-comma
#[test]
fn call_arguments_continue_and_allow_a_trailing_comma() {
    let src = "label a {\n  @f(\n    1,\n    2,\n  )\n  @f(1, 2,)\n}\n";
    assert_eq!(body(src).len(), 2);
}

#[test]
fn blank_and_comment_lines_between_continuation_lines_are_skipped() {
    let src = "label a {\n  let xs = [ // first\n\n    // note\n    1, // one\n    2\n  ]\n}\n";
    assert_eq!(body(src).len(), 1);
}

// @spec: continuation.not-in-strings
#[test]
fn brackets_inside_strings_and_comments_are_not_counted() {
    let src = "label a {\n  let s = \"(((\" // [[\n  let t = f(\"]\")\n}\n";
    assert_eq!(body(src).len(), 2);
}

// @spec: continuation.ends
#[test]
fn block_header_continues_but_its_brace_does_not() {
    let src =
        "label a {\n  if f(\n      1, 2) {\n    end\n  }\n  xs.each { x =>\n    end\n  }\n}\n";
    assert_eq!(body(src).len(), 2);
}

#[test]
fn plain_and_quote_lines_are_not_continued() {
    let src = "label a {\n  こんにちは（笑\n  次の行\n}\n";
    assert_eq!(body(src).len(), 2);
}

// @spec: continuation.diag-position
#[test]
fn diagnostics_keep_the_physical_line_and_column() {
    let src = "label a {\n  let xs = [\n    1,\n    ?,\n  ]\n}\n";
    let (_, d) = parse(src, "m");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!((d[0].line, d[0].col), (4, 5));
}

// @spec: continuation.stops.eof
#[test]
fn unclosed_bracket_at_the_end_of_the_file_is_reported_at_the_bracket() {
    let src = "label a {\n  let xs = [\n    1,\n";
    let (_, d) = parse(src, "m");
    let d: Vec<_> = d
        .iter()
        .filter(|d| d.code == DiagCode::UnclosedBracket)
        .collect();
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(
        Pos {
            line: d[0].line,
            col: d[0].col
        },
        Pos { line: 2, col: 12 }
    );
}

#[test]
fn continuation_in_a_script_dsl_file_is_limited_to_256_lines() {
    let mut src = String::from("label a {\n  let xs = [\n");
    for _ in 0..300 {
        src.push_str("    1,\n");
    }
    src.push_str("  ]\n}\n");
    assert!(codes(&src).contains(&DiagCode::UnclosedBracket));
    let mut ok = String::from("label a {\n  let xs = [\n");
    for _ in 0..255 {
        ok.push_str("    1,\n");
    }
    ok.push_str("  ]\n}\n");
    assert!(codes(&ok).is_empty());
}

// @spec: continuation.module-head
#[test]
fn module_variable_and_option_lines_continue() {
    let src = "save var xs: list<int> = [\n  1,\n  2,\n]\nlabel a {\n  choice {\n    「はい」 => @f(\n      1,\n    )\n  }\n}\n";
    let (_, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
}

// @spec: ident.raw
#[test]
fn raw_identifiers_are_one_word_and_never_keywords() {
    use crate::syntax::expr::first_word;
    use crate::syntax::parser::continuation::is_bare_call_line;
    assert_eq!(first_word("r#jump(1)"), "r#jump");
    assert_eq!(first_word("r#(1)"), "r");
    assert!(is_bare_call_line("r#jump(1)"));
    assert!(is_bare_call_line("body::jump(1)"));
    assert!(!is_bare_call_line("jump(1)"));
}

#[test]
fn raw_self_and_underscore_are_rejected() {
    for src in [
        "label a {\n  let r#self = 1\n}\n",
        "label a {\n  let r#_ = 1\n}\n",
    ] {
        let (_, d) = parse(src, "m");
        assert_eq!(d.len(), 1, "{src}: {d:?}");
        assert_eq!(d[0].code, DiagCode::UnexpectedToken);
    }
}

/// Parses a core language file.
fn parse_core(src: &str) -> (crate::syntax::ast::Module, Vec<crate::diag::Diagnostic>) {
    crate::syntax::parser::parse_with_kind(src, "m", &Default::default(), true)
}

fn core_errors(src: &str) -> Vec<(DiagCode, u32, u32)> {
    let (_, d) = parse_core(src);
    d.iter().map(|d| (d.code, d.line, d.col)).collect()
}

#[test]
fn a_literal_in_a_core_file_can_have_any_number_of_lines_and_elements() {
    let rows = "    Item { name: \"a\", price: 1 + 2 },\n".repeat(3000);
    let calls = "    1 + 2,\n".repeat(3000);
    let entries: String = (0..3000).map(|i| format!("    {i}: [1, 2],\n")).collect();
    let src = format!(
        "const A: list<Item> = [\n{rows}]\nfn f() {{\n  let a = g(\n{calls}  ).h(1)\n  let m = map {{\n{entries}  }}\n}}\n"
    );
    assert_eq!(core_errors(&src), []);
    let one_line = format!("fn f() {{\n  let a = [{}]\n}}\n", "a.b + 1, ".repeat(3000));
    assert_eq!(core_errors(&one_line), []);
}

#[test]
fn an_element_counts_the_nodes_around_it_but_not_the_elements_beside_it() {
    let sum = |n: usize| vec!["1"; n].join(" + ");
    let list = |inner: String| format!("fn f() {{\n  let a = {inner}\n}}\n");
    // Two long elements are fine; one that is too long is not
    let (ok, long) = (sum(150), sum(300));
    assert_eq!(core_errors(&list(format!("[{ok}, {ok}, {ok}]"))), []);
    let codes = |src: &str| core_errors(src).iter().map(|e| e.0).collect::<Vec<_>>();
    assert_eq!(
        codes(&list(format!("[1, {long}]"))),
        [DiagCode::ExprTooLong]
    );
    // The sum before a call is around its argument
    let around = format!("{} + g({})", sum(150), sum(150));
    assert_eq!(codes(&list(around)), [DiagCode::ExprTooLong]);
    // A long chain is still too long, whatever its arguments
    assert_eq!(
        codes(&list(format!("a{}", ".f(1, 2)".repeat(300)))),
        [DiagCode::ExprTooLong]
    );
}

// @spec: continuation.stops.decl
#[test]
fn an_unclosed_bracket_in_a_core_file_ends_at_the_next_declaration() {
    let filler = "  1,\n".repeat(300);
    for head in [
        "fn g() -> int { 1 }",
        "pub fn g() -> int { 1 }",
        "pub(crate) fn g() -> int { 1 }",
        "const fn g() -> int { 1 }",
        "label g() {\n}",
        "struct G { a: int }",
        "save var g: int = 1",
        "use g::h",
        "type G = int",
        "#[test]\nfn g() {\n}",
    ] {
        // The declaration after it is read, and nothing else is reported
        let src = format!("const A: list<int> = [\n{filler}\n{head}\n");
        let found = core_errors(&src);
        assert_eq!(
            found[0],
            (DiagCode::UnclosedBracket, 1, 22),
            "{head}: {found:?}"
        );
        assert!(
            found.len() == 1 || head.starts_with("use"),
            "{head}: {found:?}"
        );
    }
    // In a body, the blocks around the statement are closed by their own `}`
    let src = "impl A {\n  fn a(self) {\n    if x {\n      let y = f(\n        1\n      g()\n    }\n    h()\n  }\n\n  fn b(self) {\n    let x = )\n  }\n}\n\nfn c() {\n  let x = )\n}\n";
    let found = core_errors(src);
    assert_eq!(
        found.iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(),
        [
            (DiagCode::UnclosedBracket, 4),
            (DiagCode::UnexpectedToken, 12),
            (DiagCode::UnexpectedToken, 17)
        ]
    );
}

#[test]
fn fields_named_like_declarations_do_not_end_a_literal() {
    let src = "fn f() {\n  let a = A {\n    label: 1,\n    save: 2,\n    use: 3,\n    const: 4,\n    type: 5,\n  }\n  let s = [\"x\n  fn g() {\n\"]\n}\n";
    assert_eq!(core_errors(src), []);
}

/// The bodies of the same script written with leading dots and on one line are the same.
fn same(lines: &str, joined: &str) {
    let wrap = |b: &str| format!("fn f() {{\n{b}\n}}\n");
    let read = |src: &str| {
        let (m, d) = parse_core(src);
        assert!(d.is_empty(), "{src}: {d:?}");
        let mut out = String::new();
        for s in &m.fns[0].body {
            out.push_str(&format!("{s:?}\n"));
        }
        // The positions differ
        out.split("Pos {")
            .map(|p| p.split_once('}').map_or(p, |(_, r)| r))
            .collect::<String>()
    };
    assert_eq!(read(&wrap(lines)), read(&wrap(joined)));
}

// @spec: line.dot-continues
#[test]
fn a_line_that_starts_with_a_dot_continues_the_expression() {
    same("  let a = xs\n    .f(1)\n    .g()", "  let a = xs.f(1).g()");
    same(
        "  let a = xs // note\n\n    // note\n    .f()",
        "  let a = xs.f()",
    );
    same("  let a = t\n    .1", "  let a = t.1");
    same(
        "  let a = xs.map { x =>\n    x + 1\n  }\n    .sorted()",
        "  let a = xs.map { x =>\n    x + 1\n  }.sorted()",
    );
    same(
        "  if xs\n    .is_empty() {\n    g()\n  }",
        "  if xs.is_empty() {\n    g()\n  }",
    );
    same("  let a = (xs.f()\n    .g())", "  let a = (xs.f().g())");
}

// @spec: continuation.dot.not-after
#[test]
fn a_leading_dot_does_not_continue_a_finished_statement() {
    for src in [
        "fn f() {\n  let a = xs;\n    .g()\n}\n",
        "fn f() {\n  if a {\n    g()\n  }\n    .g()\n}\n",
    ] {
        let (_, d) = parse_core(src);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].code, DiagCode::UnexpectedToken);
        assert_eq!(d[0].args, [("found", DiagArg::Str(".".into()))]);
    }
}

// @spec: script-plain.leading-dot
#[test]
fn in_a_script_label_a_leading_dot_is_a_plain_line_but_a_fn_body_continues() {
    let src = "label a {\n  let n = xs\n  .f()\n}\nfn g() {\n  let n = xs\n    .f()\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(m.labels[0].body.len(), 2);
    assert_eq!(m.fns[0].body.len(), 1);
}

#[test]
fn leading_dots_are_limited_to_256_lines() {
    let src = |n: usize| format!("fn f() {{\n  let a = xs{}\n}}\n", "\n    .g()".repeat(n));
    assert!(parse_core(&src(100)).1.is_empty());
    let codes: Vec<DiagCode> = (parse_core(&src(257)).1.iter()).map(|d| d.code).collect();
    assert_eq!(codes, [DiagCode::ExprTooLong]);
}
