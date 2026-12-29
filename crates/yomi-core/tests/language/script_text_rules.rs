//! How the text of plain lines, quotes and choices is read in a script DSL file
//! (`spec/dsl/script/01-lines.md`, `02-sugar.md`, `03-choice.md`).

use crate::util::{text_of, ui_registry};
use yomi_core::{
    CompileOptions, Input, Registry, Severity, Source, Sugar, Value, Vm, VmConfig, Yield,
};

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote, Sugar::Choice], |_| {})
}

fn errors(src: &str) -> Vec<&'static str> {
    match yomi_core::compile(
        &[Source::script("main", src)],
        &registry(),
        &CompileOptions::default(),
    ) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code.as_str())
            .collect(),
    }
}

/// The stops of `src` in order: the command and its text (the options of a choice joined with `|`). Choices take
/// option 0.
fn stops(src: &str) -> Vec<(String, String)> {
    let reg = registry();
    let (program, _) = yomi_core::compile(
        &[Source::script("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{src}\n{d:?}"));
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    while let Ok(y) = vm.run() {
        let Yield::Stop { command, args, .. } = &y else {
            break;
        };
        let (text, answer) = match &args[0] {
            Value::List(options) => (
                options
                    .iter()
                    .map(|o| o.to_text())
                    .collect::<Vec<_>>()
                    .join("|"),
                Value::Int(0),
            ),
            _ => (text_of(&y), Value::Unit),
        };
        out.push((reg.command(*command).name.to_string(), text));
        vm.resume(Input::Return(answer)).unwrap();
    }
    out
}

fn texts(src: &str) -> Vec<String> {
    stops(src).into_iter().map(|(_, t)| t).collect()
}

// @spec: script-text.block-comment script-text.line-head-comment script-text.fullwidth-space script-stop.semicolon
#[test]
fn comments_start_at_the_head_of_a_text_line_only() {
    let src = "label start {\n  /* skipped\n     too */\n  // skipped\n  見て https://example.com /* ここも */\n  全角　の　空白;\n  let n = 0\n  match n {\n    0 => 詳しくは https://example.com\n    _ => {}\n  }\n}\n";
    assert_eq!(
        texts(src),
        [
            "見て https://example.com /* ここも */",
            "全角　の　空白;",
            "詳しくは https://example.com"
        ]
    );
}

// @spec: script-stop.like-stop-command script-stop.where-not script-quote.no-mut-ref
#[test]
fn a_text_line_is_a_stop_and_cannot_be_written_where_a_stop_cannot() {
    let src = "label start {\n  let xs = [1, 2]\n  for x in xs {\n    ${x} つめ\n  }\n  if true { はい; いいえ }\n}\n";
    let all = stops(src);
    assert!(all.iter().all(|(c, _)| c == "ui::say"), "{all:?}");
    let said: Vec<&str> = all.iter().map(|(_, t)| t.as_str()).collect();
    assert_eq!(said, ["1 つめ", "2 つめ", "はい", "いいえ"]);

    assert_eq!(
        errors("fn f() {\n  ここには 書けない。\n}\nlabel start {\n}\n"),
        ["not_allowed_in_fn"]
    );
    assert_eq!(
        errors("label start {\n  defer {\n    あとで 片づける。\n  }\n}\n"),
        ["not_allowed_in_defer"]
    );
    assert_eq!(
        errors("label start {\n  let mut xs = [1]\n  for x in &mut xs {\n    すすむ\n  }\n}\n"),
        ["stop_in_mut_head"]
    );
}

// @spec: script-quote.closing script-quote.body-opaque script-quote.no-identity-trailing
#[test]
fn a_quote_runs_to_its_closing_bracket_and_its_text_is_not_read() {
    let src = "identity 案内人 = \"案内人\"\nlabel start {\n  案内人「一行目 (\n  二行目 }」\n  「ようこそ」と案内人が言った。\n  「ようこそ」\n}\n";
    assert_eq!(
        stops(src),
        [
            ("ui::say_as".to_string(), "「一行目 (二行目 }」".to_string()),
            (
                "ui::say".to_string(),
                "「ようこそ」と案内人が言った。".to_string()
            ),
            ("ui::say_as".to_string(), "「ようこそ」".to_string()),
        ]
    );
}

// @spec: script-choice.one-line-body script-choice.once-only-here script-choice.text-options
#[test]
fn an_option_takes_a_one_line_body_and_once_is_a_name_elsewhere() {
    let src = "label start {\n  let once = 2\n  choice {\n    「進む[br]（${once} 歩）」 => { 進んだ; ついた }\n    「戻る」 once #back => end\n  }\n}\n";
    assert_eq!(
        texts(src),
        ["「進む[br]（2 歩）」|「戻る」", "進んだ", "ついた"]
    );
    assert_eq!(
        errors("label start {\n  choice {\n    「進む\\n二行」 => end\n  }\n}\n"),
        ["invalid_escape"]
    );
}

// @spec: script-escape.invalid script-escape.no-newline-tab script-escape.markup-opaque script-escape.interpolation
#[test]
fn body_text_has_seven_escapes_and_passes_markup_through() {
    for bad in ["道は\\q続く", "一行目\\n二行目", "左\\t右"] {
        let codes = errors(&format!("label start {{\n  {bad}\n}}\n"));
        assert_eq!(codes, ["invalid_escape"], "{bad}");
    }
    let said =
        texts("label start {\n  let n = 3\n  [b]太字[/b][br]$100 と ${n} 枚、\\${n} #a\n}\n");
    assert_eq!(said, ["[b]太字[/b][br]$100 と 3 枚、${n}"]);
}

// @spec: script-line.bare-call script-line.fullwidth-space-line script-block.name-brace script-text.string-in-interpolation
#[test]
fn a_call_without_at_is_a_text_line_and_a_line_of_full_width_spaces_is_text() {
    let src = "fn f(n: int) -> int { n }\nlabel start {\n  let mut xs = [1]\n  f(1)\n  xs.push(2)\n　\n  ${xs.len()}\n  f {\n}\n";
    assert_eq!(texts(src), ["f(1)", "　", "2", "f {"]);
    // A string literal inside `${}` of a text line does not go on to the next line
    assert!(!errors("label start {\n  ${\"a\n  b\"}\n}\n").is_empty());
}

// @spec: script-label.pub-default script-identity.counts-as-use
#[test]
fn labels_of_a_script_file_are_public_and_naming_a_speaker_uses_the_identity() {
    let reg = registry();
    let main =
        "use cast::案内人\nuse shop\nlabel start {\n  call shop::open()\n  案内人「どうぞ」\n}\n";
    let shop = "label open {\n  開店\n}\n";
    let cast = "pub identity 案内人 = \"案内人\"\n";
    let (program, warnings) = yomi_core::compile(
        &[
            Source::script("main", main),
            Source::script("shop", shop),
            Source::script("cast", cast),
        ],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    assert!(
        warnings.iter().all(|d| d.code.as_str() != "unused_import"),
        "{warnings:?}"
    );
    let mut vm = Vm::new(&program, &reg, VmConfig::default().start("main::start")).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "開店");
}

// @spec: script-quote.in-collect-block script-block.collect
#[test]
fn quotes_in_a_collecting_block_stop_and_are_not_collected() {
    let src = "identity 村人 = \"村人\"\nfn total(xs: list<int>) -> int {\n  return xs.len()\n}\nlabel start {\n  let n = total {\n    1\n    村人「いらっしゃい」\n    if true {\n            「奥へどうぞ」\n    }\n    2\n  }\n  「${n}」\n}\n";
    assert_eq!(texts(src), ["「いらっしゃい」", "「奥へどうぞ」", "「2」"]);
    // A line starting with `"` is a string expression there, and a bare line is not read as text
    let strings = "fn count(xs: list<str>) -> int {\n  return xs.len()\n}\nlabel start {\n  let n = count {\n    \"a\"\n    \"b\"\n  }\n  「${n}」\n}\n";
    assert_eq!(texts(strings), ["「2」"]);
    let bare = "fn total(xs: list<int>) -> int {\n  return xs.len()\n}\nlabel start {\n  let n = total {\n    1\n    ようこそ\n  }\n  「${n}」\n}\n";
    assert!(!errors(bare).is_empty());
}

// @spec: script-stop.continuation
#[test]
fn a_text_line_is_not_continued_and_an_expression_goes_on_for_256_lines() {
    // The second line starts with an operator, and is still a line of its own
    assert_eq!(
        texts("label start {\n  ようこそ\n  + また\n}\n"),
        ["ようこそ", "+ また"]
    );
    // A line that has a `.` and an `=` but does not assign to a place is text, whose open bracket joins nothing
    assert_eq!(
        texts("label start {\n  v.=f(\n  a.b c=(\n  a.b(1).c = [\n  おわり\n}\n"),
        ["v.=f(", "a.b c=(", "a.b(1).c = [", "おわり"]
    );
    assert_eq!(
        texts("label start {\n  案 甲=call {\n  おわり\n}\n"),
        ["案 甲=call {", "おわり"]
    );
    let list = |lines: usize| {
        format!(
            "label start {{\n  let xs = [\n{}  ]\n  「${{xs.len()}}」\n}}\n",
            "    1,\n".repeat(lines - 1)
        )
    };
    assert_eq!(texts(&list(256)), ["「255」"]);
    assert_eq!(errors(&list(257))[0], "unclosed_bracket");
}
