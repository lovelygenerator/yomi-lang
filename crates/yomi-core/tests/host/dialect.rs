//! Dialects lowered by converters written in Yomi (`spec/host/20-dialects.md`).
#![cfg(feature = "unstable-dialect")]

use yomi_core::tools::dialect::{Dialect, DialectTokenKind, dialect_tokens, format_dialect};
use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, Registry, Severity, Source, SourceKind, Value, Vm,
    VmConfig,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Dialect>().unwrap();
    r
}

/// A converter for `name = number` lines: each becomes `fn name() -> int { return number }`. Blank lines are left out.
/// The name and the number are mapped by spans; `complete` offers the names and a snippet.
const KV: &str = r#"use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut core = ""
    let mut lines: list<int> = []
    let mut spans: list<dialect::Span> = []
    let mut problems: list<dialect::Problem> = []
    let mut n = 0
    for line in input.src.lines() {
        n += 1
        let t = line.trim()
        if t == "" {
            continue
        }
        let parts = t.split("=")
        if parts.len() != 2 {
            problems.push(dialect::Problem::error(n, 1, "expected name = number"))
            continue
        }
        let name = parts[0].trim()
        let value = parts[1].trim()
        let at = lines.len() + 1
        let eq = line.find("=").unwrap_or(0)
        spans.push(dialect::Span::new(at, 8, name.len(), n, line.find(name).unwrap_or(0) + 1, name.len()))
        spans.push(dialect::Span::new(at + 1, 12, value.len(), n, eq + 2 + parts[1].find(value).unwrap_or(0), value.len()))
        core = "${core}pub fn ${name}() -> int {\n    return ${value}\n}\n"
        lines.push(n)
        lines.push(n)
        lines.push(n)
    }
    let mut b = dialect::Builder::new()
    b.core = core
    b.lines = lines
    b.spans = spans
    b.problems = problems
    return b.finish()
}

fn complete(input: dialect::Input, line: int, col: int) -> list<dialect::Completion> {
    let mut out: list<dialect::Completion> = [dialect::Completion::new("answer", dialect::CompletionKind::Snippet, "answer = 42")]
    for l in input.src.lines() {
        let parts = l.split("=")
        if parts.len() == 2 {
            out.push(dialect::Completion::new(parts[0].trim(), dialect::CompletionKind::Name, ""))
        }
    }
    return out
}

fn format(input: dialect::Input) -> Option<str> {
    let mut out = ""
    for line in input.src.lines() {
        let parts = line.split("=")
        if parts.len() == 2 {
            out = "${out}${parts[0].trim()} = ${parts[1].trim()}\n"
        } else {
            out = "${out}${line}\n"
        }
    }
    return Some(out)
}

fn tokens(input: dialect::Input) -> list<dialect::Token> {
    let mut out: list<dialect::Token> = []
    let mut n = 0
    for line in input.src.lines() {
        n += 1
        if line.len() > 0 {
            out.push(dialect::Token::new(n, 1, 1, dialect::TokenKind::Name))
        }
    }
    return out
}
"#;

const MAIN: &str = "use values\n\nfn total() -> int {\n    return values::a() + values::b()\n}\n";

fn options() -> CompileOptions {
    CompileOptions::default().dialect("kv", "kv")
}

fn compile_with(
    sources: &[Source<'_>],
    options: &CompileOptions,
) -> Result<(yomi_core::Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(sources, &registry(), options)
}

fn codes(diags: &[Diagnostic]) -> Vec<&'static str> {
    diags.iter().map(|d| d.code.as_str()).collect()
}

fn reason(d: &Diagnostic) -> String {
    d.args
        .iter()
        .find(|(n, _)| *n == "reason")
        .map(|(_, v)| format!("{v:?}"))
        .unwrap_or_default()
}

// @spec: dialect.core-semantics dialect-types.input dialect-types.core dialect-types.lines
#[test]
fn a_dialect_file_is_lowered_and_called_from_other_modules() {
    let sources = [
        Source::core("kv", KV),
        Source::dialect("values", "kv", "a = 2\n\nb = 3\n"),
        Source::core("main", MAIN),
    ];
    let (program, warnings) =
        compile_with(&sources, &options()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let reg = registry();
    let mut cfg = VmConfig::default();
    cfg.start = String::new();
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    assert_eq!(vm.call_fn("main::total", vec![]).unwrap(), Value::Int(5));
}

fn has_fn(program: &yomi_core::Program, name: &str) -> bool {
    let reg = registry();
    let mut cfg = VmConfig::default();
    cfg.start = String::new();
    let mut vm = Vm::new(program, &reg, cfg).unwrap();
    !matches!(
        vm.call_fn(name, vec![Value::Str("".into())]),
        Err(e) if matches!(e.kind, yomi_core::VmErrorKind::EntryNotFound(_))
    )
}

#[test]
fn converters_that_no_module_uses_are_left_out_of_the_program() {
    // The converter uses a helper module; neither is used by the other modules
    let kv = KV
        .replacen("use dialect\n", "use dialect\nuse kvhelp\n", 1)
        .replacen("let t = line.trim()", "let t = kvhelp::clean(line)", 1);
    let help = "pub fn clean(s: str) -> str {\n    return s.trim()\n}\n";
    let sources = [
        Source::core("kv", &kv),
        Source::core("kvhelp", help),
        Source::dialect("values", "kv", "a = 2\n\nb = 3\n"),
        Source::core("main", MAIN),
    ];
    let (program, warnings) =
        compile_with(&sources, &options()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(has_fn(&program, "values::a"));
    assert!(!has_fn(&program, "kv::lower"));
    assert!(!has_fn(&program, "kvhelp::clean"));

    // A module that uses the helper keeps it (and not the converter)
    let main = "use values\nuse kvhelp\n\nfn total() -> int {\n    return values::a() + kvhelp::clean(\" 1\").len()\n}\n";
    let sources = [
        Source::core("kv", &kv),
        Source::core("kvhelp", help),
        Source::dialect("values", "kv", "a = 2\n"),
        Source::core("main", main),
    ];
    let (program, _) = compile_with(&sources, &options()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(has_fn(&program, "kvhelp::clean"));
    assert!(!has_fn(&program, "kv::lower"));

    // A module that uses the converter keeps it
    let main = "use values\nuse kv\nuse dialect\n\nfn total() -> int {\n    return values::a() + kv::lower(dialect::Input::new(\"\", \"main\")).lines.len()\n}\n";
    let sources = [
        Source::core("kv", &kv),
        Source::core("kvhelp", help),
        Source::dialect("values", "kv", "a = 2\n"),
        Source::core("main", main),
    ];
    let (program, _) = compile_with(&sources, &options()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(has_fn(&program, "kv::lower"));
    assert!(has_fn(&program, "kvhelp::clean"));
}

#[test]
fn warnings_of_a_left_out_converter_are_still_reported() {
    let kv = KV.replacen("let mut n = 0\n", "let mut n = 0\n    let unused = 1\n", 1);
    let sources = [
        Source::core("kv", &kv),
        Source::dialect("values", "kv", "a = 2\n\nb = 3\n"),
        Source::core("main", MAIN),
    ];
    let (program, warnings) =
        compile_with(&sources, &options()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!has_fn(&program, "kv::lower"));
    assert_eq!(codes(&warnings), ["unused_variable"], "{warnings:?}");
    assert_eq!(warnings[0].module, "kv");

    // With an error elsewhere, the converter's warning comes first (the order of the sources)
    let main = "use values\n\nfn total() -> int {\n    return values::a() + nope\n}\n";
    let sources = [
        Source::core("kv", &kv),
        Source::dialect("values", "kv", "a = 2\n"),
        Source::core("main", main),
    ];
    let diags = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(diags[0].module, "kv", "{diags:?}");
    assert!(diags.iter().any(|d| d.module == "main"), "{diags:?}");
}

// @spec: dialect-config.source
#[test]
fn from_path_makes_a_dialect_file_from_an_unknown_dsl_name() {
    let s = Source::from_path("data/values.kv.yomi", "")
        .unwrap()
        .unwrap();
    assert_eq!(s.kind, SourceKind::Dialect);
    assert_eq!(s.name, "data::values");
    assert_eq!(s.dialect_name(), Some("kv"));
    let s = Source::from_path("a.script.yomi", "").unwrap().unwrap();
    assert_eq!(s.kind, SourceKind::Script);
    assert_eq!(s.dialect_name(), None);
    let e = Source::from_path("a.k-v.yomi", "").unwrap().unwrap_err();
    assert_eq!(e.code, DiagCode::UnknownDsl);
}

// @spec: dialect-compile.diag-positions dialect-types.problem
#[test]
fn problems_are_reported_on_the_dialect_lines_and_stop_the_compile() {
    let sources = [
        Source::core("kv", KV),
        Source::dialect("values", "kv", "a = 2\nb 3\n"),
    ];
    let errs = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(codes(&errs), ["dialect_error"]);
    assert_eq!(
        (errs[0].module.as_str(), errs[0].line, errs[0].col),
        ("values", 2, 1)
    );
}

// @spec: dialect.error-positions dialect-compile.diag-positions
#[test]
fn errors_in_the_lowered_source_go_back_to_the_dialect_lines() {
    let sources = [
        Source::core("kv", KV),
        Source::dialect("values", "kv", "a = 2\n\nb = nope\n"),
    ];
    let errs = compile_with(&sources, &options()).unwrap_err();
    assert!(!errs.is_empty());
    // `nope` is mapped by a span: the column comes back too
    assert!(
        errs.iter()
            .all(|d| d.module == "values" && d.line == 3 && d.col == 5),
        "{errs:?}"
    );
}

/// Every line of the file becomes a use of the name in its first line, mapped to that first line.
const REPEAT: &str = r#"use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut b = dialect::Builder::new()
    let name = input.src.lines()[0]
    for line in dialect::lines(input.src) {
        let n = b.core_lines() + 1
        b.line(line.number, "pub fn f${line.number}() -> int { ${name} }")
        b.spans.push(dialect::Span::new(n, 1, 60, 1, 1, 1))
    }
    return b.finish()
}
"#;

#[test]
fn the_same_error_at_the_same_place_is_reported_once() {
    let sources = [
        Source::dialect("values", "kv", "missing\nx\ny\n"),
        Source::core("kv", REPEAT),
    ];
    let errors = yomi_core::compile(&sources, &registry(), &options())
        .err()
        .unwrap();
    assert_eq!(codes(&errors), ["unknown_name"], "{errors:?}");
    assert_eq!(errors[0].line, 1);
}

// @spec: dialect-config.missing
#[test]
fn a_dialect_without_a_converter_is_unknown() {
    let sources = [Source::dialect("values", "kv", "a = 1\n")];
    let errs = compile_with(&sources, &CompileOptions::default()).unwrap_err();
    assert_eq!(codes(&errs), ["dialect_converter_missing"]);
    let errs = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(codes(&errs), ["dialect_failed"]);
    assert!(reason(&errs[0]).contains("converter_not_found"));
    let sources = [Source::dialect("values", "script", "a = 1\n")];
    let errs =
        compile_with(&sources, &CompileOptions::default().dialect("script", "x")).unwrap_err();
    assert!(reason(&errs[0]).contains("reserved_name"));
}

// @spec: dialect-compile.failed
#[test]
fn converter_failures_are_dialect_failed() {
    let run = |conv: &str| {
        let sources = [
            Source::core("kv", conv),
            Source::dialect("values", "kv", "a = 1\n"),
        ];
        let errs = compile_with(&sources, &options()).unwrap_err();
        assert_eq!(codes(&errs), ["dialect_failed"], "{errs:?}");
        reason(&errs[0])
    };
    assert!(run("fn other() -> int {\n    return 1\n}\n").contains("no_lower"));
    // A `lower` that takes the text itself is not the converter's
    assert!(run("fn lower(src: str) -> int {\n    return 1\n}\n").contains("no_lower"));
    assert!(
        run("use dialect\n\nfn lower(input: dialect::Input) -> int {\n    return 1\n}\n")
            .contains("bad_result")
    );
    let mismatch = "use dialect\n\nfn lower(input: dialect::Input) -> dialect::Lowered {\n    let mut b = dialect::Builder::new()\n    b.core = \"fn a() -> int {\\n    return 1\\n}\\n\"\n    b.lines = [1]\n    return b.finish()\n}\n";
    assert!(run(mismatch).contains("lines_mismatch"));
    let crash = "use dialect\n\nfn lower(input: dialect::Input) -> dialect::Lowered {\n    let xs: list<int> = []\n    let x = xs[3]\n    let mut b = dialect::Builder::new()\n    b.core = \"${x}\"\n    return b.finish()\n}\n";
    assert!(run(crash).contains("runtime_error"));
}

#[test]
fn a_converter_that_uses_its_own_dialect_is_a_cycle() {
    let conv = format!("use values\n{KV}");
    let sources = [
        Source::core("kv", &conv),
        Source::dialect("values", "kv", "a = 1\n"),
    ];
    let errs = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(codes(&errs), ["dialect_cycle"]);
    assert_eq!(errs[0].module, "kv");
}

#[test]
fn converter_errors_stop_before_lowering() {
    let sources = [
        Source::core(
            "kv",
            "use dialect\n\nfn lower(input: dialect::Input) -> int {\n    return nope\n}\n",
        ),
        Source::dialect("values", "kv", "a = 1\n"),
    ];
    let errs = compile_with(&sources, &options()).unwrap_err();
    assert!(errs.iter().all(|d| d.module == "kv"), "{errs:?}");
}

// @spec: dialect.editor-and-format dialect-types.token dialect-format.fn dialect-format.format-source dialect-tokens.fn
#[test]
fn format_and_tokens_use_the_converter() {
    let sources = [
        Source::core("kv", KV),
        Source::dialect("values", "kv", "a=2\nb   =  3\n"),
    ];
    let reg = registry();
    assert_eq!(
        format_dialect(&sources, &reg, &options(), "values").unwrap(),
        Some("a = 2\nb = 3\n".to_string())
    );
    let tokens = dialect_tokens(&sources, &reg, &options(), "values");
    assert_eq!(tokens.len(), 2);
    assert_eq!(
        (tokens[1].line, tokens[1].kind),
        (2, DialectTokenKind::Name)
    );
    match yomi_core::tools::format::format_source(&sources, "values") {
        Err(yomi_core::tools::format::FormatError::Syntax(d)) => {
            assert_eq!(codes(&d), ["dialect_not_formattable"]);
        }
        other => panic!("{other:?}"),
    }
}

#[cfg(feature = "editor")]
// @spec: dialect-compile.editor dialect-tokens.workspace
#[test]
fn the_workspace_reports_dialect_diagnostics_and_tokens() {
    use yomi_core::tools::editor::Workspace;
    let mut ws = Workspace::new(registry());
    ws.set_options(options());
    ws.set_sources(&[
        Source::core("kv", KV),
        Source::dialect("values", "kv", "a = 2\nb 3\n"),
        Source::core("main", MAIN),
    ]);
    let d = ws.diagnostics();
    assert_eq!(codes(&d), ["dialect_error"]);
    assert_eq!(ws.dialect_tokens("values").len(), 2);
    assert_eq!(ws.format("values"), Some("a = 2\nb 3\n".to_string()));
}

#[cfg(feature = "editor")]
fn workspace(values: &str, kv: &str) -> yomi_core::tools::editor::Workspace {
    let mut ws = yomi_core::tools::editor::Workspace::new(registry());
    ws.set_options(options());
    ws.set_sources(&[
        Source::core("kv", kv),
        Source::dialect("values", "kv", values),
        Source::core("main", MAIN),
    ]);
    ws
}

#[cfg(feature = "editor")]
// @spec: editor.dialects
#[test]
fn other_modules_see_the_declarations_of_a_dialect_file() {
    use yomi_core::tools::editor::{Pos, Range};
    let mut ws = workspace("a = 2\n\nb = 3\n", KV);
    // `values::b()` in main goes to `b` on line 3 of the dialect file
    let def = ws.definition("main", Pos::new(4, 34)).expect("definition");
    assert_eq!(def.source, "values");
    assert_eq!(def.range, Range::new(Pos::new(3, 1), Pos::new(3, 2)));
    let labels: Vec<String> = ws
        .completion("main", Pos::new(4, 20))
        .into_iter()
        .map(|c| c.label)
        .collect();
    assert!(
        labels.contains(&"a".to_string()) && labels.contains(&"b".to_string()),
        "{labels:?}"
    );
}

#[cfg(feature = "editor")]
// @spec: dialect-editor.by-span dialect-types.spans dialect-editor.by-position dialect-editor.to-core dialect-editor.from-core editor.dialects
#[test]
fn queries_in_a_dialect_file_go_through_its_spans() {
    use yomi_core::tools::editor::{Pos, Range};
    let mut ws = workspace("a = 2\n\nb = 3\n", KV);
    let hover = ws.hover("values", Pos::new(1, 1)).expect("hover");
    assert!(hover.contains("fn a() -> int"), "{hover}");
    // No span at `=`
    assert_eq!(ws.hover("values", Pos::new(1, 3)), None);
    let refs = ws.references("values", Pos::new(3, 1), true);
    assert!(
        refs.iter()
            .any(|l| l.source == "values" && l.range == Range::new(Pos::new(3, 1), Pos::new(3, 2))),
        "{refs:?}"
    );
    assert!(refs.iter().any(|l| l.source == "main"), "{refs:?}");
    let outline: Vec<(String, Range)> = ws
        .outline("values")
        .into_iter()
        .map(|o| (o.name, o.range))
        .collect();
    assert_eq!(
        outline[1],
        ("b".to_string(), Range::new(Pos::new(3, 1), Pos::new(3, 2)))
    );
    assert!(ws.code_actions("values", &[]).is_empty());
    let edits = ws.rename("main", Pos::new(4, 20), "c").expect("rename");
    assert!(
        edits
            .iter()
            .any(|e| e.source == "values" && e.range == Range::new(Pos::new(1, 1), Pos::new(1, 2))),
        "{edits:?}"
    );
}

#[cfg(feature = "editor")]
// @spec: dialect-editor.rename
#[test]
fn renaming_stops_when_the_dialect_text_cannot_be_rewritten() {
    use yomi_core::tools::editor::{Pos, RenameError};
    // The spans of the names no longer have the same length on both sides
    let kv = KV.replace("at, 8, name.len()", "at, 8, name.len() + 1");
    let mut ws = workspace("a = 2\n\nb = 3\n", &kv);
    assert!(ws.hover("values", Pos::new(1, 1)).is_some());
    assert_eq!(
        ws.rename("main", Pos::new(4, 20), "c"),
        Err(RenameError::Dialect)
    );
    assert_eq!(ws.prepare_rename("values", Pos::new(1, 1)), None);
}

#[cfg(feature = "editor")]
// @spec: dialect-editor.completion dialect-editor.complete-fn dialect-types.completion
#[test]
fn completion_in_a_dialect_file_puts_the_converters_candidates_first() {
    use yomi_core::tools::editor::{CompletionKind, Pos};
    let mut ws = workspace("a = 2\n\nb = 3\n", KV);
    let items = ws.completion("values", Pos::new(2, 1));
    let first: Vec<(&str, CompletionKind)> = items
        .iter()
        .take(3)
        .map(|c| (c.label.as_str(), c.kind))
        .collect();
    assert_eq!(
        first,
        [
            ("answer", CompletionKind::Snippet),
            ("a", CompletionKind::Var),
            ("b", CompletionKind::Var)
        ]
    );
    assert_eq!(items[0].detail.as_deref(), Some("answer = 42"));
    // Inside the number's span, the core candidates follow (with no second `a`)
    let items = ws.completion("values", Pos::new(1, 5));
    assert!(items.len() > 3);
    assert_eq!(items.iter().filter(|c| c.label == "a").count(), 1);
    // A file that cannot be lowered still gets the converter's candidates, and no other query answers
    let mut ws = workspace("a = 2\nb 3\n", KV);
    assert_eq!(ws.completion("values", Pos::new(2, 1))[0].label, "answer");
    assert_eq!(ws.hover("values", Pos::new(1, 1)), None);
    assert!(ws.definition("main", Pos::new(4, 20)).is_none());
}

/// The result of compiling `sources` as diagnostics only, to compare compilations.
fn outcome<P>(result: Result<(P, Vec<Diagnostic>), Vec<Diagnostic>>) -> (bool, Vec<Diagnostic>) {
    match result {
        Ok((_, w)) => (true, w),
        Err(d) => (false, d),
    }
}

// @spec: dialect-compile.cache program-cache.dialects
#[test]
fn a_program_cache_gives_the_same_results_as_compile_while_files_change() {
    let kv_changed = KV.replace("fn complete(", "// unused\nfn complete(");
    let steps: [(&str, &str, &str); 6] = [
        (KV, "a = 2\nb = 3\n", MAIN),
        (
            KV,
            "a = 2\nb = 3\n",
            "use values\n\nfn total() -> int {\n    return values::a()\n}\n",
        ),
        (KV, "a = 2\nb 3\n", MAIN),
        (KV, "a = 2\nb = 3\n", MAIN),
        (&kv_changed, "a = 2\nb = 3\n", MAIN),
        (
            KV,
            "a = 2\nb = 3\n",
            "use values\n\nfn total() -> int {\n    return values::c()\n}\n",
        ),
    ];
    let reg = registry();
    let mut cache = yomi_core::ProgramCache::new();
    for (kv, values, main) in steps {
        let sources = [
            Source::core("kv", kv),
            Source::dialect("values", "kv", values),
            Source::core("main", main),
        ];
        assert_eq!(
            outcome(cache.compile(&sources, &reg, &options())),
            outcome(yomi_core::compile(&sources, &reg, &options())),
            "{values:?} {main:?}"
        );
    }
}

#[cfg(feature = "editor")]
// @spec: dialect-editor.reuse
#[test]
fn the_workspace_answers_from_the_current_files_after_changes() {
    let mut ws = workspace("a = 2\nb = 3\n", KV);
    assert!(ws.diagnostics().is_empty());
    assert_eq!(ws.dialect_tokens("values").len(), 2);
    ws.set_sources(&[
        Source::core("kv", KV),
        Source::dialect("values", "kv", "a = 2\nb = 3\nc = 4\n"),
        Source::core("main", MAIN),
    ]);
    assert_eq!(ws.dialect_tokens("values").len(), 3);
    let no_tokens = KV.replace("fn tokens(", "fn unused_tokens(");
    ws.set_sources(&[
        Source::core("kv", &no_tokens),
        Source::dialect("values", "kv", "a = 2\nb = 3\nc = 4\n"),
        Source::core("main", MAIN),
    ]);
    assert!(ws.dialect_tokens("values").is_empty());
    ws.set_sources(&[
        Source::core("kv", &no_tokens),
        Source::dialect("values", "kv", "a = 2\nb 3\n"),
        Source::core("main", MAIN),
    ]);
    assert_eq!(codes(&ws.diagnostics()), ["dialect_error"]);
}

#[cfg(feature = "editor")]
// @spec: dialect-editor.action.suggestions editor-action.dialects editor.dialects
#[test]
fn a_name_suggestion_maps_back_when_its_span_has_the_same_length() {
    use yomi_core::tools::editor::{CodeActionKind, Pos, Range};
    // `b = totl` lowers to `return totl`, mapped by a span of the same length
    let mut ws = workspace("total = 2\nb = totl()\n", KV);
    let diags = ws.diagnostics();
    let actions = ws.code_actions("values", &diags);
    let found: Vec<(CodeActionKind, Range)> = actions
        .iter()
        .map(|a| (a.kind.clone(), a.edits[0].range))
        .collect();
    assert_eq!(
        found.first(),
        Some(&(
            CodeActionKind::Replace {
                with: "total".to_string()
            },
            Range::new(Pos::new(2, 5), Pos::new(2, 9))
        )),
        "{diags:?} {actions:?}"
    );
    assert!(actions[0].preferred);
    // Not when the two sides of the span differ in length
    let kv = KV.replace("at + 1, 12, value.len()", "at + 1, 12, value.len() + 1");
    let mut ws = workspace("total = 2\nb = totl()\n", &kv);
    let diags = ws.diagnostics();
    assert!(ws.code_actions("values", &diags).is_empty(), "{diags:?}");
}

#[cfg(feature = "editor")]
// @spec: dialect-editor.action.fixes dialect-editor.actions-fn dialect-types.action dialect-types.edit dialect-editor.action.positions dialect-editor.fix-reading editor-action.dialects
#[test]
fn a_problem_carries_its_fixes_and_actions_offer_rewrites() {
    use yomi_core::tools::editor::{CodeActionKind, Pos, Range};
    let kv = KV.replace(
        r#"problems.push(dialect::Problem::error(n, 1, "expected name = number"))"#,
        r#"let mut p = dialect::Problem::error(n, 1, "expected name = number")
            p.fixes = [
                dialect::Action::new("Add `=`", [dialect::Edit::new(n, line.graphemes().count() + 1, 0, " = 0")]),
                dialect::Action::new("", [dialect::Edit::new(n, 1, 0, "x")]),
                dialect::Action::new("Past the end", [dialect::Edit::new(n, line.graphemes().count() + 1, 1, "")]),
                dialect::Action::new("Overlapping", [dialect::Edit::new(n, 1, 2, ""), dialect::Edit::new(n, 2, 0, "y")]),
                dialect::Action::new("Remove the line", [dialect::Edit::new(n, 1, line.graphemes().count(), "")]),
            ]
            problems.push(p)"#,
    ) + r#"
fn actions(input: dialect::Input, line: int, col: int) -> list<dialect::Action> {
    let l = input.src.lines()[line - 1]
    let eq = l.find("=")
    if eq == None {
        return []
    }
    return [dialect::Action::new("Double it", [dialect::Edit::new(line, l.graphemes().count() + 1, 0, " * 2")])]
}
"#;
    let mut ws = workspace("a = 2\nbé 3\n", &kv);
    let diags = ws.diagnostics();
    assert_eq!(codes(&diags), ["dialect_error"]);
    let actions = ws.code_actions("values", &diags);
    let found: Vec<(String, bool, Range, String)> = actions
        .iter()
        .map(|a| {
            let CodeActionKind::Dialect { title } = &a.kind else {
                panic!("{a:?}")
            };
            (
                title.clone(),
                a.preferred,
                a.edits[0].range,
                a.edits[0].text.clone(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "Add `=`".to_string(),
                true,
                Range::new(Pos::new(2, 5), Pos::new(2, 5)),
                " = 0".to_string()
            ),
            (
                "Remove the line".to_string(),
                false,
                Range::new(Pos::new(2, 1), Pos::new(2, 5)),
                String::new()
            ),
        ]
    );
    assert!(actions.iter().all(|a| a.diagnostic == Some(0)));
    // `actions` answers at a position, also while the file has problems
    let rewrites = ws.dialect_actions("values", Pos::new(1, 2));
    assert_eq!(rewrites.len(), 1);
    assert_eq!(
        rewrites[0].kind,
        CodeActionKind::Dialect {
            title: "Double it".to_string()
        }
    );
    assert_eq!(rewrites[0].diagnostic, None);
    assert!(!rewrites[0].preferred);
    assert_eq!(
        rewrites[0].edits[0].range,
        Range::new(Pos::new(1, 6), Pos::new(1, 6))
    );
    assert!(ws.dialect_actions("values", Pos::new(2, 1)).is_empty());
    assert!(ws.dialect_actions("main", Pos::new(1, 1)).is_empty());
}

// @spec: dialect-editor.lower dialect-lower.fn dialect-lower.mapping-errors
#[test]
fn lower_dialect_returns_the_raw_result_and_its_mapping_errors() {
    use yomi_core::tools::dialect::{
        DialectLowered, DialectMappingError, DialectSpan, lower_dialect,
    };
    let text = "a = 2\nb = 3\n";
    let sources = [
        Source::core("kv", KV),
        Source::dialect("values", "kv", text),
        Source::core("main", MAIN),
    ];
    let reg = registry();
    let lowered = lower_dialect(&sources, &reg, &options(), "values")
        .unwrap()
        .unwrap();
    assert!(
        lowered
            .core
            .starts_with("pub fn a() -> int {\n    return 2\n}\n")
    );
    assert_eq!(lowered.lines, vec![1, 1, 1, 2, 2, 2]);
    assert_eq!(lowered.spans.len(), 4);
    assert!(lowered.problems.is_empty());
    assert!(lowered.mapping_errors(text).is_empty());
    // Not a dialect file, and a converter's problems
    assert_eq!(
        lower_dialect(&sources, &reg, &options(), "main").unwrap(),
        None
    );
    let bad = [
        Source::core("kv", KV),
        Source::dialect("values", "kv", "x\n"),
    ];
    let lowered = lower_dialect(&bad, &reg, &options(), "values")
        .unwrap()
        .unwrap();
    assert_eq!(lowered.problems[0].message, "expected name = number");
    assert_eq!((lowered.problems[0].line, lowered.problems[0].col), (1, 1));
    // Mappings that do not fit the files
    let span = |core_line, core_col, core_len| DialectSpan {
        core_line,
        core_col,
        core_len,
        line: 1,
        col: 1,
        len: 1,
    };
    let broken = DialectLowered {
        core: "fn a() {\n}\n".to_string(),
        lines: vec![1, 3],
        spans: vec![span(1, 1, 2), span(1, 2, 2), span(1, 1, 99)],
        problems: vec![],
    };
    assert_eq!(
        broken.mapping_errors("x\n"),
        vec![
            DialectMappingError::LineOutOfRange { index: 2, line: 3 },
            DialectMappingError::SpanOutOfRange { index: 3 },
            DialectMappingError::SpansOverlap {
                first: 1,
                second: 2
            },
            DialectMappingError::SpansOverlap {
                first: 1,
                second: 3
            },
            DialectMappingError::SpansOverlap {
                first: 2,
                second: 3
            },
        ]
    );
    let short = DialectLowered {
        core: "fn a() {\n}\n".to_string(),
        lines: vec![1],
        ..DialectLowered::default()
    };
    assert_eq!(
        short.mapping_errors("x\n"),
        vec![DialectMappingError::LineCount {
            lines: 1,
            core_lines: 2
        }]
    );
}

/// A converter for `name = text` lines written with the helpers of the package `dialect` (20.2a).
const HELPED: &str = r#"use dialect

fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut out = dialect::Builder::new()
    for line in dialect::lines(input.src) {
        if line.body == "" {
            continue
        }
        let Some(eq) = line.find("=") else {
            out.problem(line.number, line.col, "write `name = text`")
            continue
        }
        let name = line.part(line.col, eq - line.col).trim()
        let text = line.part(eq + 1, line.text.len()).trim()
        out.line(line.number, "fn ${name}() -> str {")
        out.mark(4, line.col, name.len())
        out.line(line.number, "    return ${dialect::quote(text)}\n}")
    }
    return out.finish()
}
"#;

// @spec: dialect-helpers.builder-line dialect-helpers.builder-finish dialect-helpers.builder-problem dialect-helpers.builder-mark dialect-helpers.builder-core-lines dialect-helpers.quote
#[test]
fn the_helpers_build_a_lowered_result() {
    use yomi_core::tools::dialect::lower_dialect;
    let text = "  greet = Hi \"you\" $x\n\nbye=See\tyou\nnothing\n";
    let sources = [
        Source::core("conv", HELPED),
        Source::dialect("values", "kv", text),
    ];
    let reg = registry();
    let options = CompileOptions::default().dialect("kv", "conv");
    let lowered = lower_dialect(&sources, &reg, &options, "values")
        .unwrap_or_else(|e| panic!("{e:?}"))
        .unwrap();
    assert_eq!(
        lowered.core,
        "fn greet() -> str {\n    return \"Hi \\\"you\\\" \\$x\"\n}\nfn bye() -> str {\n    return \"See\\tyou\"\n}\n"
    );
    assert_eq!(lowered.lines, vec![1, 1, 1, 3, 3, 3]);
    let spans: Vec<_> = lowered
        .spans
        .iter()
        .map(|s| (s.core_line, s.core_col, s.core_len, s.line, s.col, s.len))
        .collect();
    assert_eq!(spans, vec![(1, 4, 5, 1, 3, 5), (4, 4, 3, 3, 1, 3)]);
    assert_eq!(lowered.problems.len(), 1);
    assert_eq!((lowered.problems[0].line, lowered.problems[0].col), (4, 1));
    assert!(lowered.mapping_errors(text).is_empty());
}

/// A converter that writes the words `dialect::Lexer` splits each line into (20.2a).
const LEXED: &str = r##"use dialect

fn kind(k: dialect::TokenKind) -> str {
    return match k {
        dialect::TokenKind::Keyword => "k",
        dialect::TokenKind::Name => "n",
        dialect::TokenKind::Str => "s",
        dialect::TokenKind::Number => "d",
        dialect::TokenKind::Operator => "o",
        dialect::TokenKind::Comment => "c",
    }
}

fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut lexer = dialect::Lexer::default()
    lexer.keywords = ["when"]
    lexer.operators = ["->", "=="]
    lexer.comment = "#"
    let mut out = dialect::Builder::new()
    for line in dialect::lines(input.src) {
        match lexer.split(line) {
            Ok(words) => {
                let shown = words.iter().map(|w| "${kind(w.kind)}${w.col}:${w.text}").collect::<list<str>>().join(" ")
                out.line(line.number, "fn l${line.number}() -> str { return ${dialect::quote(shown)} }")
            }
            Err(p) => {
                out.problems.push(p)
                out.line(line.number, "")
            }
        }
    }
    return out.finish()
}
"##;

// @spec: dialect-helpers.lexer-split dialect-helpers.lines
#[test]
fn the_lexer_splits_lines_into_words() {
    use yomi_core::tools::dialect::lower_dialect;
    let text = "when hp==0 -> 「負け」 \"a\\\"b\" # end\nx = 3.5+y_2\nsay \"open\n";
    let sources = [
        Source::core("conv", LEXED),
        Source::dialect("values", "lx", text),
    ];
    let reg = registry();
    let options = CompileOptions::default().dialect("lx", "conv");
    let lowered = lower_dialect(&sources, &reg, &options, "values")
        .unwrap_or_else(|e| panic!("{e:?}"))
        .unwrap();
    assert_eq!(
        lowered.core,
        "fn l1() -> str { return \"k1:when n6:hp o8:== d10:0 o12:-> o15:「 n16:負け o18:」 s20:\\\"a\\\\\\\"b\\\" c27:# end\" }\nfn l2() -> str { return \"n1:x o3:= d5:3.5 o8:+ n9:y_2\" }\n\n"
    );
    assert_eq!(lowered.problems.len(), 1);
    assert_eq!(
        (
            lowered.problems[0].line,
            lowered.problems[0].col,
            lowered.problems[0].message.as_str()
        ),
        (3, 5, "the string is not closed")
    );
}

/// A core language file with a block embedding in the dialect `kv` between two of its own items.
const HOST: &str = "fn before() -> int {\n    return 1\n}\n\nscript kv {\n    a = 2\n\n    b = 3\n}\n\nfn total() -> int {\n    return before() + a() + b()\n}\n";

// @spec: dialect-embed.lower embed.converted embed.decls-at-position
#[test]
fn a_block_embedding_is_lowered_into_items_of_its_module() {
    let sources = [Source::core("kv", KV), Source::core("main", HOST)];
    let (program, warnings) =
        compile_with(&sources, &options()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let reg = registry();
    let mut cfg = VmConfig::default();
    cfg.start = String::new();
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    assert_eq!(vm.call_fn("main::total", vec![]).unwrap(), Value::Int(6));
    // The converter is left out of the program, as for dialect files
    assert!(!has_fn(&program, "kv::lower"));
}

// @spec: dialect-embed.diag-positions
#[test]
fn errors_in_a_lowered_embedding_go_back_to_the_lines_of_its_content() {
    // `c` is not declared: the error of the lowered `total` is on the file's line 12, the one of `x` (in the content,
    // line 3 after the indentation of 4) on the file's line 8, column 9
    let host = HOST.replace("b = 3", "b = x").replace("b()", "b() + c()");
    let sources = [Source::core("kv", KV), Source::core("main", &host)];
    let d = compile_with(&sources, &options()).unwrap_err();
    let at: Vec<(&str, u32, u32)> = d.iter().map(|d| (d.code.as_str(), d.line, d.col)).collect();
    assert_eq!(
        at,
        [("unknown_name", 8, 9), ("unknown_function", 12, 35)],
        "{d:?}"
    );
}

#[test]
fn problems_of_an_embedding_are_moved_to_the_file() {
    let host = HOST.replace("b = 3", "b 3");
    let sources = [Source::core("kv", KV), Source::core("main", &host)];
    let d = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(codes(&d), ["dialect_error"]);
    assert_eq!((d[0].module.as_str(), d[0].line, d[0].col), ("main", 8, 5));
}

// @spec: dialect-embed.name
#[test]
fn an_embedding_without_a_converter_is_reported_at_its_script_line() {
    let sources = [Source::core("kv", KV), Source::core("main", HOST)];
    let d = compile_with(&sources, &CompileOptions::default()).unwrap_err();
    assert_eq!(codes(&d), ["dialect_converter_missing"]);
    assert_eq!((d[0].line, d[0].col), (5, 1));
    let host = HOST.replace("script kv", "script schema");
    let sources = [Source::core("kv", KV), Source::core("main", &host)];
    let d = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(
        (codes(&d), reason(&d[0])),
        (vec!["dialect_failed"], "Str(\"reserved_name\")".into())
    );
    let sources = [Source::core("main", HOST)];
    let d = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(
        (codes(&d), reason(&d[0])),
        (
            vec!["dialect_failed"],
            "Str(\"converter_not_found\")".into()
        )
    );
    assert_eq!((d[0].line, d[0].col), (5, 1));
}

#[test]
fn a_converter_that_reaches_an_embedding_is_a_cycle() {
    let kv = format!("use main\n\n{}", KV.trim_start_matches("use dialect\n"));
    let kv = format!("use dialect\n{kv}");
    let sources = [Source::core("kv", &kv), Source::core("main", HOST)];
    let d = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(codes(&d), ["dialect_cycle"]);
}

// @spec: dialect-compile.bad-lower
#[test]
fn a_lowering_that_writes_an_embedding_is_a_bad_result() {
    let kv = KV.replace(
        "return b.finish()",
        "b.core = \"script {\\n}\\n\"\n    b.lines = [1, 1]\n    b.spans = []\n    return b.finish()",
    );
    let sources = [Source::core("kv", &kv), Source::core("main", HOST)];
    let d = compile_with(&sources, &options()).unwrap_err();
    assert_eq!(
        (codes(&d), reason(&d[0])),
        (vec!["dialect_failed"], "Str(\"bad_result\")".into())
    );
    assert_eq!((d[0].line, d[0].col), (5, 1));
}

// @spec: script-embed.declarations
#[test]
fn the_script_dsl_embedding_needs_no_converter() {
    // `jump` and labels that are public without `pub` are script DSL
    let src = "script {\n    label start {\n        jump farewell\n    }\n\n    label farewell {\n        end\n    }\n}\n\nfn greeting() -> str {\n    \"ようこそ\"\n}\n";
    let sources = [Source::core("main", src)];
    let (_, warnings) =
        compile_with(&sources, &CompileOptions::default()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    // Outside the embedding, script syntax is still an error of a core language file
    let bad = format!("{src}\nlabel other {{\n    jump start\n}}\n");
    let d = compile_with(&[Source::core("main", &bad)], &CompileOptions::default()).unwrap_err();
    assert_eq!(codes(&d), ["script_syntax_in_core"]);
    assert_eq!(d[0].line, 16);
}

#[cfg(feature = "editor")]
fn host_workspace(host: &str) -> yomi_core::tools::editor::Workspace {
    let mut ws = yomi_core::tools::editor::Workspace::new(registry());
    ws.set_options(options());
    ws.set_sources(&[Source::core("kv", KV), Source::core("main", host)]);
    ws
}

#[cfg(feature = "editor")]
// @spec: dialect-embed.editor.outside dialect-embed.editor.workspace dialect-embed.editor.completion dialect-embed.editor.tokens
#[test]
fn queries_in_a_file_with_an_embedding_map_to_the_file() {
    use yomi_core::tools::editor::{CompletionKind, Pos, Range};
    let mut ws = host_workspace(HOST);
    assert!(ws.diagnostics().is_empty());
    // In the content: through the converter's spans, moved by the lines before it and the indentation
    let hover = ws.hover("main", Pos::new(6, 5)).expect("hover");
    assert!(hover.contains("fn a() -> int"), "{hover}");
    // From the file's own lines (after the embedding) to the content
    let def = ws.definition("main", Pos::new(12, 24)).expect("definition");
    assert_eq!(def.range, Range::new(Pos::new(6, 5), Pos::new(6, 6)));
    let def = ws.definition("main", Pos::new(12, 13)).expect("definition");
    assert_eq!(def.range, Range::new(Pos::new(1, 4), Pos::new(1, 10)));
    let edits = ws.rename("main", Pos::new(12, 24), "c").expect("rename");
    let mut at: Vec<Range> = edits.iter().map(|e| e.range).collect();
    at.sort_by_key(|r| (r.start.line, r.start.col));
    assert_eq!(
        at,
        [
            Range::new(Pos::new(6, 5), Pos::new(6, 6)),
            Range::new(Pos::new(12, 23), Pos::new(12, 24))
        ]
    );
    // The converter's candidates come first in the content, and only there
    let items = ws.completion("main", Pos::new(7, 5));
    assert_eq!(
        (items[0].label.as_str(), items[0].kind),
        ("answer", CompletionKind::Snippet)
    );
    assert!(
        ws.completion("main", Pos::new(12, 5))
            .iter()
            .all(|c| c.label != "answer")
    );
    // The content's ranges to highlight, and nothing else
    let tokens: Vec<(u32, u32)> = ws
        .dialect_tokens("main")
        .iter()
        .map(|t| (t.line, t.col))
        .collect();
    assert_eq!(tokens, [(6, 5), (8, 5)]);
    // The content is formatted by the converter (already in its form here)
    assert_eq!(ws.format("main").as_deref(), Some(HOST));
    // The workspace formats the content with the converter it keeps
    let mut ws = host_workspace(&HOST.replace("    a = 2", "  a=2"));
    assert_eq!(ws.format("main").as_deref(), Some(HOST));
}

#[cfg(feature = "editor")]
// @spec: dialect-embed.editor.actions
#[test]
fn a_problem_of_an_embedding_carries_its_fixes_moved_to_the_file() {
    use yomi_core::tools::editor::{Pos, Range};
    let kv = KV.replace(
        r#"problems.push(dialect::Problem::error(n, 1, "expected name = number"))"#,
        r#"let mut p = dialect::Problem::error(n, 1, "expected name = number")
            p.fixes = [
                dialect::Action::new("Add `=`", [dialect::Edit::new(n, line.graphemes().count() + 1, 0, " = 0")]),
            ]
            problems.push(p)"#,
    );
    let mut ws = yomi_core::tools::editor::Workspace::new(registry());
    ws.set_options(options());
    let host = HOST.replace("b = 3", "b 3");
    ws.set_sources(&[Source::core("kv", &kv), Source::core("main", &host)]);
    let diags = ws.diagnostics();
    assert_eq!(codes(&diags), ["dialect_error"]);
    let actions = ws.code_actions("main", &diags);
    assert_eq!(actions.len(), 1, "{actions:?}");
    assert_eq!(
        actions[0].edits[0].range,
        Range::new(Pos::new(8, 8), Pos::new(8, 8))
    );
    // The rest of the file is still read
    assert!(ws.hover("main", Pos::new(1, 4)).is_some());
}

#[test]
fn lower_dialect_of_a_file_with_an_embedding_gives_the_whole_file() {
    use yomi_core::tools::dialect::lower_dialect;
    let sources = [Source::core("kv", KV), Source::core("main", HOST)];
    let l = lower_dialect(&sources, &registry(), &options(), "main")
        .unwrap()
        .expect("a file with an embedding");
    assert_eq!(
        l.core,
        "fn before() -> int {\n    return 1\n}\n\npub fn a() -> int {\n    return 2\n}\npub fn b() -> int {\n    return 3\n}\n\nfn total() -> int {\n    return before() + a() + b()\n}\n"
    );
    assert_eq!(l.lines, [1, 2, 3, 4, 6, 6, 6, 8, 8, 8, 10, 11, 12, 13]);
    assert!(
        l.mapping_errors(HOST).is_empty(),
        "{:?}",
        l.mapping_errors(HOST)
    );
    // Without an embedding, nothing
    let sources = [Source::core("kv", KV), Source::core("main", MAIN)];
    assert_eq!(
        lower_dialect(&sources, &registry(), &options(), "main"),
        Ok(None)
    );
}

fn fmt_with(sources: &[Source<'_>], options: &CompileOptions) -> String {
    yomi_core::tools::format::format_source_with(sources, "main", &registry(), options)
        .unwrap_or_else(|e| panic!("{e:?}"))
}

// @spec: dialect-embed.editor.format dialect-format.embeds
#[test]
fn the_content_of_a_dialect_embedding_is_formatted_by_its_converter() {
    // Written two spaces deep and unformatted, with code outside that needs formatting too
    let host = "fn before()->int {\n  return 1\n}\n\nscript  kv {  // values\n  a=2\n\n      b   =  3\n}\n";
    let want = "fn before() -> int {\n    return 1\n}\n\nscript kv {  // values\n    a = 2\n\n    b = 3\n}\n";
    let sources = [Source::core("kv", KV), Source::core("main", host)];
    assert_eq!(fmt_with(&sources, &options()), want);
    let sources = [Source::core("kv", KV), Source::core("main", want)];
    assert_eq!(fmt_with(&sources, &options()), want);
}

#[test]
fn a_dialect_embedding_that_cannot_be_formatted_is_kept_as_written() {
    let content = "script kv {\n  a=2\n      b   =  3\n}\n";
    let host = format!("fn before()->int {{\n  return 1\n}}\n\n{content}");
    let want = format!("fn before() -> int {{\n    return 1\n}}\n\n{content}");
    let failing = KV.replace(
        "return Some(out)",
        "let xs: list<int> = []\n    return Some(\"${xs[1]}\")",
    );
    let none = KV.replace("return Some(out)", "return None");
    let no_format = KV.replace(
        "fn format(input: dialect::Input)",
        "fn unused_format(input: dialect::Input)",
    );
    for kv in [failing.as_str(), none.as_str(), no_format.as_str()] {
        let sources = [Source::core("kv", kv), Source::core("main", &host)];
        // The converter compiles: only `format` differs
        assert!(compile_with(&sources, &options()).is_ok(), "{kv}");
        assert_eq!(fmt_with(&sources, &options()), want, "{kv}");
    }
    // Without the dialect in the options, without the converter, and without converters at all
    let sources = [Source::core("kv", KV), Source::core("main", &host)];
    assert_eq!(fmt_with(&sources, &CompileOptions::default()), want);
    let sources = [Source::core("main", host.as_str())];
    assert_eq!(fmt_with(&sources, &options()), want);
    let sources = [Source::core("kv", KV), Source::core("main", &host)];
    assert_eq!(
        yomi_core::tools::format::format_source(&sources, "main").unwrap(),
        want
    );
}

/// A converter that writes three core lines for each line of the dialect file: a `fn` that divides 10 by its argument.
const DIV: &str = r#"use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut b = dialect::Builder::new()
    for l in dialect::lines(input.src) {
        if l.body == "" { continue }
        b.line(l.number, "pub fn ${l.body}(n: int) -> int {")
        b.mark(8, l.col, l.body.graphemes().count())
        b.line(l.number, "    return 10 / n")
        b.line(l.number, "}")
    }
    b.finish()
}
"#;

fn error_place(program: &yomi_core::Program, name: &str) -> (String, u32) {
    let reg = registry();
    let mut cfg = VmConfig::default();
    cfg.start = String::new();
    let mut vm = Vm::new(program, &reg, cfg).unwrap();
    let e = vm.call_fn(name, vec![Value::Int(0)]).unwrap_err();
    (e.module.unwrap_or_default(), e.line.unwrap_or_default())
}

// @spec: dialect-compile.program-positions
#[test]
fn runtime_errors_in_a_dialect_file_are_at_its_lines() {
    let sources = [
        Source::core("div", DIV),
        Source::dialect("calc", "div", "\n\none\n\n\n  two\n"),
        // `two` is small enough to be expanded into `run`
        Source::core(
            "main",
            "use calc\n\nfn run(n: int) -> int {\n    return calc::two(n)\n}\n\nfn own(n: int) -> int {\n    return 1 / n\n}\n",
        ),
    ];
    let options = CompileOptions::default().dialect("div", "div");
    let (program, _) = compile_with(&sources, &options).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(error_place(&program, "calc::one"), ("calc".into(), 3));
    assert_eq!(error_place(&program, "calc::two"), ("calc".into(), 6));
    assert_eq!(error_place(&program, "main::run"), ("calc".into(), 6));
    assert_eq!(error_place(&program, "main::own"), ("main".into(), 8));
    let at = |name: &str| {
        let u = program
            .units()
            .into_iter()
            .find(|u| u.name == name)
            .unwrap();
        (u.name_at.line, u.name_at.col)
    };
    assert_eq!(at("two"), (6, 3));
    assert_eq!(at("own"), (7, 4));
}

// @spec: dialect-embed.program-positions
#[test]
fn runtime_errors_after_an_embedding_are_at_the_lines_of_the_file() {
    let host =
        "script div {\n    one\n\n    two\n}\n\nfn own(n: int) -> int {\n    return 1 / n\n}\n";
    let sources = [Source::core("div", DIV), Source::core("main", host)];
    let options = CompileOptions::default().dialect("div", "div");
    let (program, _) = compile_with(&sources, &options).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(error_place(&program, "main::two"), ("main".into(), 4));
    assert_eq!(error_place(&program, "main::own"), ("main".into(), 8));
}

// @spec: dialect.builtin-dsls dialect-config.name contract-file.not-dialect-name
#[test]
fn a_built_in_dsl_name_is_not_a_dialect_name() {
    for name in ["script", "migrations", "schema", "contract", "dialect"] {
        let sources = [
            Source::core("kv", KV),
            Source::dialect("values", name, "a = 2\n"),
        ];
        let options = CompileOptions::default().dialect(name, "kv");
        let diags = compile_with(&sources, &options).unwrap_err();
        assert_eq!(codes(&diags), ["dialect_failed"], "{name}");
        assert!(reason(&diags[0]).contains("reserved_name"), "{name}");
    }
}

/// A converter that warns about `;`, offers to remove it, and writes the name of the module it was given.
const NOTES: &str = r#"use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut b = dialect::Builder::new()
    for l in dialect::lines(input.src) {
        if l.body == "" { continue }
        if l.body == "bad" {
            b.problem(l.number, l.col, "not a name")
            continue
        }
        let mut name = l.body
        if name.ends_with(";") {
            let len = name.graphemes().count()
            let edit = dialect::Edit::new(l.number, l.col + len - 1, 1, "")
            b.report(dialect::Problem::warning(l.number, l.col, "`;` is not needed").with_fix("Remove `;`", [edit]))
            name = name.replace(";", "")
        }
        b.line(l.number, "pub fn ${name}() -> str { ${dialect::quote(input.module)} }")
    }
    b.finish()
}

fn format(input: dialect::Input) -> Option<str> {
    Some("${input.module}\n")
}
"#;

fn note_options() -> CompileOptions {
    CompileOptions::default().dialect("note", "note")
}

// @spec: dialect-compile.warnings dialect-helpers.builder-report
#[test]
fn a_warning_of_a_converter_does_not_stop_the_compilation() {
    let sources = [
        Source::core("note", NOTES),
        Source::dialect("game::items", "note", "one\n  two;\n"),
    ];
    let (program, warnings) =
        compile_with(&sources, &note_options()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(codes(&warnings), ["dialect_warning"]);
    let w = &warnings[0];
    assert_eq!(w.severity, yomi_core::Severity::Warning);
    assert_eq!((w.module.as_str(), w.line, w.col), ("game::items", 2, 3));
    let reg = registry();
    let mut cfg = VmConfig::default();
    cfg.start = String::new();
    let mut vm = Vm::new(&program, &reg, cfg).unwrap();
    // The converter is given the name of the module
    assert_eq!(
        vm.call_fn("game::items::two", vec![]).unwrap(),
        Value::Str("game::items".into())
    );
    assert_eq!(
        format_dialect(&sources, &reg, &note_options(), "game::items").unwrap(),
        Some("game::items\n".to_string())
    );
}

#[test]
fn a_warning_is_returned_with_the_errors() {
    let sources = [
        Source::core("note", NOTES),
        Source::dialect("items", "note", "one;\nbad\n"),
    ];
    let errs = compile_with(&sources, &note_options()).unwrap_err();
    assert_eq!(codes(&errs), ["dialect_warning", "dialect_error"]);
    // An error of the whole compilation, in another file
    let sources = [
        Source::core("note", NOTES),
        Source::dialect("items", "note", "one;\n"),
        Source::core("main", "use items\n\nfn f() -> str { items::none() }\n"),
    ];
    let errs = compile_with(&sources, &note_options()).unwrap_err();
    assert_eq!(errs[0].code.as_str(), "dialect_warning", "{errs:?}");
    assert!(errs.iter().any(|d| d.module == "main"), "{errs:?}");
}

#[test]
fn a_warning_in_an_embedding_is_at_the_line_of_the_file() {
    use yomi_core::tools::dialect::lower_dialect;
    let sources = [
        Source::core("note", NOTES),
        Source::core(
            "main",
            "fn f() -> int { 1 }\n\nscript note {\n    one\n    two;\n}\n",
        ),
    ];
    let (_, warnings) = compile_with(&sources, &note_options()).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(codes(&warnings), ["dialect_warning"]);
    assert_eq!((warnings[0].line, warnings[0].col), (5, 5));
    let lowered = lower_dialect(&sources, &registry(), &note_options(), "main")
        .unwrap()
        .unwrap();
    assert_eq!(lowered.problems.len(), 1);
    assert_eq!(lowered.problems[0].severity, yomi_core::Severity::Warning);
}

#[cfg(feature = "editor")]
#[test]
fn a_warning_offers_its_fix() {
    use yomi_core::tools::editor::Workspace;
    let mut ws = Workspace::new(registry());
    ws.set_options(note_options());
    ws.set_sources(&[
        Source::core("note", NOTES),
        Source::dialect("items", "note", "one\ntwo;\n"),
    ]);
    let diags = ws.diagnostics();
    let fixes = ws.code_actions("items", &diags);
    assert_eq!(fixes.len(), 1, "{fixes:?}");
    assert_eq!(
        fixes[0].kind,
        yomi_core::tools::editor::CodeActionKind::Dialect {
            title: "Remove `;`".to_string()
        }
    );
}

/// A converter whose lowering starts with the line `use LINE1` and has a `fn` for each other line.
const USES: &str = r#"use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut b = dialect::Builder::new()
    for l in dialect::lines(input.src) {
        if l.number == 1 {
            b.line(l.number, "use ${l.body}")
            b.mark(5, l.col, l.body.len())
        } else if l.body.starts_with("use ") {
            b.line(l.number, l.body)
        } else {
            b.line(l.number, "pub fn ${l.body}() -> int { one() }")
        }
    }
    b.finish()
}
"#;

fn compile_uses(main: &str) -> Result<(yomi_core::Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let sources = [
        Source::core("conv", USES),
        Source::core(
            "a",
            "pub fn one() -> int { 1 }\npub fn two() -> int { 2 }\n",
        ),
        Source::core("b", "pub fn one() -> int { 10 }\n"),
        Source::core("main", main),
    ];
    compile_with(&sources, &CompileOptions::default().dialect("us", "conv"))
}

// @spec: dialect-embed.use embed.use
#[test]
fn a_lowered_embedding_can_start_with_uses_anywhere_in_the_file() {
    for main in [
        // After a declaration, in two embeddings, and with the file's own `use` of the same item
        "fn f() -> int { 0 }\nscript us {\n    a::one\n    x\n}\nscript us {\n    a::one\n    y\n}\nfn t() -> int { f() + x() + y() }\n",
        "use a::one\nscript us {\n    crate::a::one\n    x\n}\nfn t() -> int { x() + one() }\n",
        "use a::{one, two}\nfn f() -> int { 0 }\nscript us {\n    a::one\n    x\n}\nfn t() -> int { x() * two() }\n",
    ] {
        let (program, warnings) = compile_uses(main).unwrap_or_else(|e| panic!("{main}\n{e:?}"));
        assert!(warnings.is_empty(), "{main}\n{warnings:?}");
        let mut cfg = VmConfig::default();
        cfg.start = String::new();
        let reg = registry();
        let mut vm = Vm::new(&program, &reg, cfg).unwrap();
        assert_eq!(vm.call_fn("main::t", vec![]).unwrap(), Value::Int(2));
    }
}

// @spec: embed.any-number
#[test]
fn repeated_globs_and_modules_in_embeddings_are_one_use() {
    let main = "use a\nuse a::*\nscript us {\n    a::*\n    x\n}\nscript us {\n    a\n    use a::*\n    y\n}\nfn t() -> int { x() + y() + a::one() }\n";
    let (_, warnings) = compile_uses(main).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_use_of_an_embedding_that_does_not_fit_the_file_is_reported() {
    let at = |main: &str| -> Vec<(String, u32, u32)> {
        compile_uses(main)
            .unwrap_err()
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| (d.code.as_str().to_string(), d.line, d.col))
            .collect()
    };
    // The same name for another item
    assert_eq!(
        at("use a::one\nscript us {\n    b::one\n    x\n}\n"),
        [("duplicate_import".to_string(), 3, 5)]
    );
    // After a declaration of the same embedding
    assert_eq!(
        at("script us {\n    a::one\n    x\n    use b\n}\n"),
        [("import_not_first".to_string(), 4, 1)]
    );
    // The file's own `use` after an embedding with a declaration
    assert_eq!(
        at("script us {\n    a::one\n    x\n}\nuse b\n"),
        [("import_not_first".to_string(), 5, 1)]
    );
    // The file's own repeated `use`
    assert_eq!(
        at("use a::one\nuse a::one\n"),
        [("duplicate_import".to_string(), 2, 5)]
    );
}

/// A converter that makes a label with a stop line for each line.
#[cfg(feature = "dev")]
const LABELS: &str = r#"use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut b = dialect::Builder::new()
    for l in dialect::lines(input.src) {
        b.line(l.number, "pub label ${l.body}() {")
        b.line(l.number, "    @ui::say(\"x\")")
        b.line(l.number, "}")
    }
    b.finish()
}
"#;

#[cfg(feature = "dev")]
// @spec: assign-ids.dialects
#[test]
fn stable_ids_are_planned_with_the_labels_of_dialect_files() {
    use yomi_core::Sugar;
    use yomi_core::tools::ids::{IdRng, plan};
    let mut reg = registry();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    reg.bind(Sugar::Plain, "ui::say").unwrap();
    reg.bind(Sugar::Choice, "ui::choose").unwrap();
    let options = CompileOptions::default().dialect("lb", "conv");
    let host = "script lb {\n    two\n}\n\nlabel three() {\n    call two()\n}\n";
    // An option that is chosen once needs an ID: the plan is made after a compilation that fails
    let once = "use d\nuse host\n\nlabel start {\n    やあ\n    call d::one()\n    choice {\n        「はい」 once => {\n            うん\n        }\n        「いいえ」 => {\n        }\n    }\n    call host::two()\n}\n";
    for script in [once.replace(" once", ""), once.to_string()] {
        let sources = [
            Source::core("conv", LABELS),
            Source::dialect("d", "lb", "one\n"),
            Source::core("host", host),
            Source::script("main", &script),
        ];
        let found =
            plan(&sources, &reg, &options, &mut IdRng::new(1)).unwrap_or_else(|e| panic!("{e:?}"));
        let at = |m: &str| -> Vec<u32> {
            let mut lines: Vec<u32> = found
                .iter()
                .filter(|i| i.module == m)
                .map(|i| i.line)
                .collect();
            lines.sort_unstable();
            lines
        };
        assert_eq!(at("main"), [5, 6, 8, 9, 11, 14]);
        // Nothing for the lines that the converter wrote
        assert_eq!((at("d"), at("host")), (vec![], vec![]), "{found:?}");
    }
    // A dialect file that cannot be lowered is an error
    let sources = [
        Source::dialect("d", "lb", "one\n"),
        Source::script("main", "label start {\n    やあ\n}\n"),
    ];
    let d = plan(&sources, &reg, &options, &mut IdRng::new(1)).unwrap_err();
    assert_eq!(codes(&d), ["dialect_failed"]);
}

#[cfg(feature = "editor")]
#[test]
fn the_id_actions_know_the_labels_of_dialect_files() {
    use yomi_core::Sugar;
    use yomi_core::tools::editor::{CodeActionKind, Workspace};
    let mut reg = registry();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.bind(Sugar::Plain, "ui::say").unwrap();
    let mut ws = Workspace::new(reg);
    ws.set_options(CompileOptions::default().dialect("us", "conv"));
    ws.set_sources(&[
        Source::core("conv", USES),
        Source::core("a", "pub fn one() -> int { 1 }\n"),
        Source::dialect("d", "us", "a::one\nx\n"),
        Source::script("main", "use d\n\nlabel start {\n    ${d::x()}\n}\n"),
    ]);
    let actions = ws.code_actions("main", &[]);
    assert!(
        actions
            .iter()
            .any(|a| a.kind == CodeActionKind::AddAllIds { count: 1 }),
        "{actions:?}"
    );
    assert!(ws.code_actions("d", &[]).is_empty());
}

// @spec: dialect-tokens.kind-names
#[test]
fn token_kinds_have_fixed_lower_case_names() {
    use DialectTokenKind::*;
    let names = [Keyword, Name, Str, Number, Operator, Comment].map(|k| k.as_str());
    assert_eq!(
        names,
        ["keyword", "name", "str", "number", "operator", "comment"]
    );
}

#[cfg(feature = "messages")]
// @spec: dialect-lower.mapping-message
#[test]
fn a_mapping_error_has_a_text_in_each_language() {
    use yomi_core::messages::{Lang, Messages};
    use yomi_core::tools::dialect::DialectMappingError;
    let errors = [
        DialectMappingError::LineCount {
            lines: 1,
            core_lines: 2,
        },
        DialectMappingError::LineOutOfRange { index: 2, line: 3 },
        DialectMappingError::SpanOutOfRange { index: 3 },
        DialectMappingError::SpansOverlap {
            first: 1,
            second: 2,
        },
    ];
    let texts = |lang| -> Vec<String> {
        let m = Messages::new(lang);
        errors.iter().map(|e| m.dialect_mapping_error(e)).collect()
    };
    let (en, ja) = (texts(Lang::En), texts(Lang::Ja));
    for (e, j) in en.iter().zip(&ja) {
        assert!(!e.is_empty() && !j.is_empty() && e != j, "{e} / {j}");
        assert!(e.is_ascii() || e.contains('\u{2068}'), "{e}");
    }
    // Each kind of error has its own text
    let mut kinds = en.clone();
    kinds.sort();
    kinds.dedup();
    assert_eq!(kinds.len(), errors.len());
}

/// A converter that maps a name with `mark_at`, once before any line and once after one, and that highlights the
/// words of the lexer.
#[cfg(feature = "editor")]
const MARKED: &str = r#"use dialect

fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut out = dialect::Builder::new()
    out.mark_at(1, 1, 1, 1, 1)
    for line in dialect::lines(input.src) {
        let name = line.body.trim()
        if name == "" {
            continue
        }
        out.line(line.number, "fn f_${name}() -> int {")
        out.mark_at(6, name.len(), line.number, line.col, name.len())
        out.line(line.number, "    return 1\n}")
    }
    return out.finish()
}

fn tokens(input: dialect::Input) -> list<dialect::Token> {
    let mut out: list<dialect::Token> = []
    let lexer = dialect::Lexer::default()
    for line in dialect::lines(input.src) {
        if let Ok(words) = lexer.split(line) {
            for w in words {
                out.push(w.token(line.number))
            }
        }
    }
    return out
}
"#;

#[cfg(feature = "editor")]
// @spec: dialect-helpers.builder-mark-at dialect-helpers.lexeme-token
#[test]
fn mark_at_maps_a_part_of_another_length_and_a_word_gives_its_token() {
    use yomi_core::tools::dialect::lower_dialect;
    use yomi_core::tools::editor::Workspace;
    let text = "  open\n\nshut 2\n";
    let sources = [
        Source::core("conv", MARKED),
        Source::dialect("values", "mk", "  open\n\nshut\n"),
    ];
    let reg = registry();
    let options = CompileOptions::default().dialect("mk", "conv");
    let lowered = lower_dialect(&sources, &reg, &options, "values")
        .unwrap_or_else(|e| panic!("{e:?}"))
        .unwrap();
    let spans: Vec<_> = lowered
        .spans
        .iter()
        .map(|s| (s.core_line, s.core_col, s.core_len, s.line, s.col, s.len))
        .collect();
    // Nothing for the call before the first line; each of the others is on the line added last
    assert_eq!(spans, vec![(1, 6, 4, 1, 3, 4), (4, 6, 4, 3, 1, 4)]);

    let mut ws = Workspace::new(registry());
    ws.set_options(options);
    ws.set_sources(&[
        Source::core("conv", MARKED),
        Source::dialect("values", "mk", text),
    ]);
    let tokens: Vec<_> = ws
        .dialect_tokens("values")
        .iter()
        .map(|t| (t.line, t.col, t.len, t.kind))
        .collect();
    use yomi_core::tools::dialect::DialectTokenKind as K;
    assert_eq!(
        tokens,
        [(1, 3, 4, K::Name), (3, 1, 4, K::Name), (3, 6, 1, K::Number)]
    );
}

// @spec: dialect-types.non-exhaustive
#[test]
fn the_structs_of_the_package_are_made_by_their_functions_and_their_fields_are_open() {
    let conv = |body: &str| {
        format!(
            "use dialect\n\nfn lower(input: dialect::Input) -> dialect::Lowered {{\n    return dialect::Builder::new().finish()\n}}\n\nfn tokens(input: dialect::Input) -> list<dialect::Token> {{\n{body}\n}}\n"
        )
    };
    let compile = |body: &str| {
        let conv = conv(body);
        let sources = [
            Source::core("conv", &conv),
            Source::dialect("values", "ne", "x\n"),
        ];
        let options = CompileOptions::default().dialect("ne", "conv");
        compile_with(&sources, &options)
            .map(|_| ())
            .map_err(|d| codes(&d).join(" "))
    };
    assert_eq!(
        compile(
            "    let mut t = dialect::Token::new(1, 1, 1, dialect::TokenKind::Name)\n    t.len = t.len + 1\n    return [t]"
        ),
        Ok(())
    );
    assert_eq!(
        compile(
            "    return [dialect::Token { line: 1, col: 1, len: 1, kind: dialect::TokenKind::Name }]"
        ),
        Err("non_exhaustive_struct".to_string())
    );
}

// @spec: dialect-compile.diag-order
#[test]
fn diagnostics_of_a_dialect_file_come_at_its_place_among_the_sources() {
    let broken = "fn bad() -> int {\n    return \"x\"\n}\n";
    let order = |sources: &[Source<'_>]| -> Vec<String> {
        compile_with(sources, &options())
            .unwrap_err()
            .iter()
            .map(|d| d.module.clone())
            .collect()
    };
    let kv = Source::core("kv", KV);
    let first = Source::core("first", broken);
    let values = Source::dialect("values", "kv", "a = nope\n");
    let last = Source::core("last", broken);
    assert_eq!(
        order(&[kv.clone(), first.clone(), values.clone(), last.clone()]),
        ["first", "values", "last"]
    );
    assert_eq!(
        order(&[kv, values, last, first]),
        ["values", "last", "first"]
    );
}

// @spec: dialect-embed.cache
#[test]
fn a_program_cache_reuses_and_redoes_the_lowering_of_an_embedding() {
    let steps = [
        HOST.to_string(),
        HOST.replace("return before() + a() + b()", "return a()"),
        HOST.replace("    b = 3", "    b 3"),
        HOST.replace("    b = 3", "    b = 4"),
        HOST.to_string(),
    ];
    let reg = registry();
    let mut cache = yomi_core::ProgramCache::new();
    for host in &steps {
        let sources = [Source::core("kv", KV), Source::core("main", host)];
        assert_eq!(
            outcome(cache.compile(&sources, &reg, &options())),
            outcome(yomi_core::compile(&sources, &reg, &options())),
            "{host}"
        );
    }
}

// @spec: decls-load.dialects dialect-config.registry
#[test]
fn a_declaration_only_registry_runs_the_converters_with_the_registry_given_for_them() {
    let sources = [
        Source::core("kv", KV),
        Source::dialect("values", "kv", "a=2\nb = 3\n"),
        Source::core("main", MAIN),
    ];
    let mut decls = Registry::from_decls(&registry().export_decls()).unwrap();
    let errs = yomi_core::compile(&sources, &decls, &options()).unwrap_err();
    assert_eq!(codes(&errs), ["dialect_failed"], "{errs:?}");
    assert!(reason(&errs[0]).contains("runtime_error"));

    let before = decls.revision();
    decls.set_dialect_registry(registry());
    assert_ne!(decls.revision(), before);
    assert!(decls.is_decl_only());
    yomi_core::compile(&sources, &decls, &options()).unwrap();
    let formatted = format_dialect(&sources, &decls, &options(), "values").unwrap();
    assert_eq!(formatted.as_deref(), Some("a = 2\nb = 3\n"));
    assert_eq!(
        dialect_tokens(&sources, &decls, &options(), "values"),
        dialect_tokens(&sources, &registry(), &options(), "values")
    );
}

// @spec: dialect-config.registry
#[test]
fn the_converters_are_still_checked_with_the_declarations() {
    #[derive(Debug, Clone, Default)]
    struct Extra;
    impl yomi_core::Package for Extra {
        const NAME: &'static str = "extra";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut yomi_core::PackageReg<'_, Self>) {
            reg.query("extra::one", |_: &yomi_core::Ctx<Extra>| 1i64);
        }
    }
    let conv = format!("use extra\n{KV}\nfn one() -> int {{\n    return extra::one()\n}}\n");
    let sources = [
        Source::core("kv", &conv),
        Source::dialect("values", "kv", "a = 2\n"),
    ];
    let mut decls = Registry::from_decls(&registry().export_decls()).unwrap();
    let mut runner = registry();
    runner.package::<Extra>().unwrap();
    yomi_core::compile(&sources, &runner, &options()).unwrap();
    decls.set_dialect_registry(runner);
    let errs = yomi_core::compile(&sources, &decls, &options()).unwrap_err();
    assert!(errs.iter().all(|d| d.module == "kv"), "{errs:?}");
}
