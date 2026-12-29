//! Quote lines, identities, choices, seen, visited

use super::*;

pub(super) fn full_registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Option<yomi_core::Identity>, String), ()>("ui::say_as")
        .unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Quote, "ui::say_as").unwrap();
    r.bind(Sugar::Choice, "ui::choose").unwrap();
    r
}

pub(super) fn full_diags(src: &str) -> Vec<Diagnostic> {
    match crate::util::script_with_warnings(src, "m", &full_registry()) {
        Ok((_, warnings)) => warnings,
        Err(d) => d,
    }
}

pub(super) fn full_codes(src: &str) -> Vec<DiagCode> {
    full_diags(src).iter().map(|d| d.code).collect()
}

#[test]
fn quote_line_expression_diagnostics_point_to_original_line_and_column_across_lines() {
    let src = "identity 案内人 = \"案内人\"\nlabel start {\n  案内人「あ\n     ${nope}」\n}\n";
    let d = full_diags(src);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].code, DiagCode::UnknownName);
    // The `nope` in `     ${nope}」` (after 5 spaces and `${`)
    assert_eq!((d[0].line, d[0].col), (4, 8));
}

#[test]
fn quote_line_expressions_are_type_checked_even_when_sugar_ignored() {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.ignore(Sugar::Quote).unwrap();
    let src = "label start {\n  「${1 + \"a\"}」\n}\n";
    let d = match crate::util::script_with_warnings(src, "m", &r) {
        Ok((_, w)) => w,
        Err(d) => d,
    };
    assert!(
        d.iter()
            .any(|d| d.code == DiagCode::InvalidOperation || d.code == DiagCode::TypeMismatch),
        "{d:?}"
    );
}

#[test]
fn unbound_sugar_is_error() {
    let src = "label start {\n  「a」\n  choice {\n    「b」 => end\n  }\n}\n";
    let codes = errors(src);
    assert_eq!(codes, vec![DiagCode::UnboundSugar, DiagCode::UnboundSugar]);
}

#[test]
fn once_without_stable_id_is_error() {
    let src = "label start {\n  choice {\n    「a」 once => end\n  }\n}\n";
    assert_eq!(
        full_codes(src)
            .into_iter()
            .filter(|c| *c == DiagCode::OnceWithoutId)
            .count(),
        1
    );
}

#[test]
fn choice_option_stable_id_colliding_with_same_label_stop_point_is_error() {
    let src = "label start {\n  a #x\n  choice {\n    「a」 #x => end\n  }\n}\n";
    assert!(full_codes(src).contains(&DiagCode::DuplicateStableId));
}

// @spec: choice.if
#[test]
fn non_bool_option_condition_is_error() {
    let src = "label start {\n  choice {\n    「a」 if 1 => end\n  }\n}\n";
    assert!(full_codes(src).contains(&DiagCode::ConditionNotBool));
}

// @spec: script-plain.near-identity script-plain.undeclared-speaker
#[test]
fn plain_line_with_undeclared_name_and_bracket_warns_on_close_identity() {
    let src = "identity 案内人 = \"案内人\"\nlabel start {\n  案内入「おはよう」\n}\n";
    let d = full_diags(src);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].code, DiagCode::IdentityTypo);
    assert_eq!(d[0].severity, Severity::Warning);
    assert_eq!(d[0].arg_str("name"), Some("案内入"));
}

// @spec: script-seen.missing
#[test]
fn missing_seen_and_visited_literals_warn() {
    let src = "label start {\n  a #p\n  let _x = seen(\"start#p\") && visited(\"start\")\n  let _y = seen(\"start#q\") || visited(\"nowhere\")\n}\n";
    let d = full_diags(src);
    let got: Vec<_> = d.iter().map(|d| (d.code, d.line)).collect();
    assert_eq!(
        got,
        vec![
            (DiagCode::DeprecatedBuiltin, 3),
            (DiagCode::UnknownPosition, 4),
            (DiagCode::DeprecatedBuiltin, 4),
            (DiagCode::UnknownLabelLiteral, 4)
        ]
    );
}

// @spec: visited.label-name visited.label-value
#[test]
fn visited_takes_the_name_of_a_label_or_a_label_value() {
    let src = "label each() yields () {\n  yield\n}\nlabel shop {\n  return\n}\nlabel start {\n  let l = shop\n  let _a = visited(shop) || visited(self::shop) || visited(each) || visited(l)\n  call each() {\n  }\n}\n";
    assert_eq!(full_codes(src), vec![]);
    let unknown = "label start {\n  let _a = visited(shpo)\n}\n";
    assert_eq!(full_codes(unknown), vec![DiagCode::UnknownName]);
}

// @spec: visited.string-form script-seen.position
#[test]
fn seen_and_visited_take_string_and_return_bool() {
    let src = "label start {\n  let a = seen(1)\n  let b: int = visited(\"start\")\n}\n";
    let c = full_codes(src);
    assert!(c.contains(&DiagCode::TypeMismatch), "{c:?}");
}

// @spec: choice.nested
#[test]
fn nested_choice_and_break_inside_loop_compile() {
    let src = "label start {\n  while true {\n    choice {\n      「a」 => break\n      「b」 => choice {\n        「c」 => continue\n        「d」 => end\n      }\n    }\n  }\n}\n";
    assert_eq!(full_codes(src), vec![]);
}

// @spec: script-plain.ascii-word-head script-plain.variable-head script-plain.assignment-like script-plain.iter-next script-plain.other-language
#[test]
fn lines_that_look_like_statements_are_plain_lines_or_statements_by_their_head() {
    let diags = |line: &str| {
        let src = format!(
            "label start {{\n  let score = 1\n  let mut it = [score].iter()\n  {line}\n  ${{it.next() == None}}\n}}\n"
        );
        full_diags(&src)
            .iter()
            .map(|d| d.code.as_str())
            .collect::<Vec<_>>()
    };
    // A word close to a statement keyword, alone or before a name that can be read
    assert_eq!(diags("retrun score"), ["possible_mistyped_statement"]);
    assert_eq!(diags("edn"), ["possible_mistyped_statement"]);
    assert_eq!(diags("retrun to the village"), [] as [&str; 0]);
    // A variable followed by an operator
    assert_eq!(diags("score + 1 は二"), ["possible_mistyped_statement"]);
    assert_eq!(diags("score は高い"), [] as [&str; 0]);
    assert_eq!(diags("\\score + 1 は二"), [] as [&str; 0]);
    // A name and an assignment operator make a statement; `\=` and the full-width sign do not
    assert_eq!(diags("朝 = 昼"), ["unknown_name", "unknown_name"]);
    assert_eq!(diags("朝 \\= 昼のはじまり"), [] as [&str; 0]);
    assert_eq!(diags("朝 ＝ 昼のはじまり"), [] as [&str; 0]);
    // The ways of other languages are text in a label
    for line in ["await h", "val x = 1", "def f(a) {", "it.next()"] {
        assert_eq!(diags(line), [] as [&str; 0], "{line}");
    }
    let in_fn = full_diags("fn f() {\n  await h\n}\n\nlabel start {\n  end\n}\n");
    assert!(
        in_fn.iter().any(|d| d.code.as_str() == "foreign_syntax"),
        "{in_fn:?}"
    );
}
