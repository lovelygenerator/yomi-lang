//! Identities, quote lines and choices

use super::*;

#[test]
fn identity_declarations_and_quote_lines_can_be_parsed() {
    let src = "identity 案内人 = \"あんないにん\"\nlabel start {\n  案内人「やあ」 #hi\n  「ひとり」\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    assert_eq!(m.identities.len(), 1);
    let (identity, parts, id) = as_quote(&m.labels[0].body[0]).expect("a quote line");
    assert_eq!(identity.as_ref().map(|i| i.name.as_str()), Some("案内人"));
    assert_eq!(crate::syntax::canon::body(parts), "「やあ」");
    assert_eq!(id.as_ref().map(|i| i.id.as_str()), Some("hi"));
    assert!(matches!(as_quote(&m.labels[0].body[1]), Some((None, ..))));
}

#[test]
fn a_quote_line_can_name_its_identity_with_self() {
    let src = "identity 案内人 = \"案内人\"\nlabel start {\n  self::案内人「(」\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    let (identity, parts, _) = as_quote(&m.labels[0].body[0]).expect("a quote line");
    let identity = identity.as_ref().expect("an identity");
    assert_eq!(
        identity.module.as_ref().map(|(m, _)| m.as_str()),
        Some("self")
    );
    assert_eq!(identity.name, "案内人");
    assert_eq!(crate::syntax::canon::body(parts), "「(」");
}

#[test]
fn multiline_quotes_join_by_removing_newlines_and_leading_whitespace_and_tabs() {
    let src =
        "identity 案内人 = \"案内人\"\nlabel start {\n  案内人「あ\n     い\n\tう」\n  次\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    let (_, parts, _) = as_quote(&m.labels[0].body[0]).expect("a quote line");
    assert_eq!(crate::syntax::canon::body(parts), "「あいう」");
    assert!(as_plain(&m.labels[0].body[1]).is_some());
}

#[test]
fn line_starting_with_unclosed_bracket_is_plain_line() {
    // ⑤: if the matching `」` is not at the end of the line, it is not a quote line (`\」` is not counted)
    let src = "label start {\n  「a」と「b」\n  「a」 と\n  「\\」は数えない」\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    let body = &m.labels[0].body;
    assert!(as_plain(&body[0]).is_some());
    assert!(as_plain(&body[1]).is_some());
    assert!(as_quote(&body[2]).is_some());
}

// @spec: script-quote.unclosed
#[test]
fn unclosed_bracket_after_identity_and_text_after_close_are_errors() {
    let src = "identity 案内人 = \"案内人\"\nlabel start {\n  案内人「あ\n}\n";
    assert!(codes(src).contains(&DiagCode::UnterminatedQuote));
    let src = "identity 案内人 = \"案内人\"\nlabel start {\n  案内人「あ」う\n}\n";
    assert!(codes(src).contains(&DiagCode::TextAfterQuote));
}

// @spec: choice.grammar
#[test]
fn choice_options_can_be_parsed() {
    let src = "label start {\n  choice {\n    「a」 once #a => { x = 1; y = 2 }\n    「b」 if true #b => 本文\n    「c」 => {\n      jump start\n    }\n  }\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    match &m.labels[0].body[0] {
        Stmt::Choice { options, .. } => {
            assert_eq!(options.len(), 3);
            assert!(options[0].once.is_some() && options[0].cond.is_none());
            assert_eq!(options[0].body.len(), 2);
            assert!(options[1].cond.is_some() && options[1].once.is_none());
            assert_eq!(options[1].id.as_ref().map(|i| i.id.as_str()), Some("b"));
            assert_eq!(options[2].body.len(), 1);
        }
        other => panic!("{other:?}"),
    }
}

// @spec: choice.empty
#[test]
fn choice_without_options_is_error() {
    assert!(codes("label start {\n  choice {\n  }\n}\n").contains(&DiagCode::EmptyChoice));
}

// @spec: choice.body
#[test]
fn disallowed_statements_in_option_body_are_errors() {
    let src = "label start {\n  choice {\n    「a」 => if true { end }\n  }\n}\n";
    assert!(codes(src).contains(&DiagCode::UnexpectedToken));
}

#[test]
fn deeply_nested_choice_stops_with_error_without_exhausting_stack() {
    let mut src = String::from("label start {\n");
    for _ in 0..500 {
        src.push_str("choice {\n「a」 => ");
    }
    src.push_str("end\n");
    let (_, d) = parse(&src, "m");
    assert!(!d.is_empty());
}

// @spec: script-quote.double-quote script-sugar.double-quote
#[test]
fn straight_quotes_delimit_quote_lines_and_are_not_part_of_the_body() {
    let src = "identity guide = \"The guide\"\nlabel start {\n  guide \"Hi, ${1 + 1}!\" #hi\n  guide\"No space.\"\n  \"Alone.\"\n  guide \"Say \\\"yes\\\".\"\n  guide \"${\"a\" + \"b\"}\"\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    let body = &m.labels[0].body;
    let (identity, parts, id) = as_quote(&body[0]).expect("a quote line");
    assert_eq!(identity.as_ref().map(|i| i.name.as_str()), Some("guide"));
    assert_eq!(crate::syntax::canon::body(parts), "Hi, ${1 + 1}!");
    assert_eq!(id.as_ref().map(|i| i.id.as_str()), Some("hi"));
    let (_, parts, _) = as_quote(&body[1]).expect("a quote line");
    assert_eq!(crate::syntax::canon::body(parts), "No space.");
    assert!(matches!(as_quote(&body[2]), Some((None, ..))));
    assert!(as_quote(&body[3]).is_some());
    assert!(as_quote(&body[4]).is_some());
}

#[test]
fn straight_quotes_join_lines_and_text_after_them_follows_bracket_rules() {
    let src = "identity guide = \"The guide\"\nlabel start {\n  guide \"a\n     b\"\n  \"Hi,\" she said.\n  Bob \"Hi\"\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    let body = &m.labels[0].body;
    let (_, parts, _) = as_quote(&body[0]).expect("a quote line");
    assert_eq!(crate::syntax::canon::body(parts), "ab");
    assert!(as_plain(&body[1]).is_some());
    assert!(as_plain(&body[2]).is_some());
    let src = "identity guide = \"The guide\"\nlabel start {\n  guide \"a\n}\n";
    assert!(codes(src).contains(&DiagCode::UnterminatedQuote));
    let src = "identity guide = \"The guide\"\nlabel start {\n  guide \"a\" b\n}\n";
    assert!(codes(src).contains(&DiagCode::TextAfterQuote));
}

// @spec: script-choice.single-string
#[test]
fn lone_straight_quoted_option_in_script_is_a_body_and_other_options_are_expressions() {
    let src = "label start {\n  choice {\n    \"a ${1}\" #a => end\n    \"b\" once #b => end\n    \"c\" if true => end\n    \"d\" + \"e\" => end\n    \"f\"=> end\n  }\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    let Stmt::Choice { options, .. } = &m.labels[0].body[0] else {
        panic!("a choice");
    };
    let texts: Vec<bool> = options.iter().map(|o| o.expr_text).collect();
    assert_eq!(texts, [false, false, false, true, false]);
    assert_eq!(crate::syntax::canon::body(&options[0].parts), "a ${1}");
    assert_eq!(crate::syntax::canon::body(&options[1].parts), "b");
    let (m, d) = crate::syntax::parser::parse_with_kind(src, "m", &Default::default(), true);
    assert!(d.is_empty(), "{d:?}");
    let Stmt::Choice { options, .. } = &m.labels[0].body[0] else {
        panic!("a choice");
    };
    assert!(
        options.iter().all(|o| o.expr_text),
        "a core file keeps expressions"
    );
}

// @spec: script-quote.after-close
#[test]
fn a_comment_can_follow_a_quote_line_and_its_stable_id() {
    let src = "identity 案内人 = \"案内人\"\nlabel start {\n  案内人「あ」 // c\n  「い」 #i // c\n  「う」// c\n  「え」と言った // c\n}\n";
    let (m, d) = parse(src, "m");
    assert!(d.is_empty(), "{d:?}");
    let body = &m.labels[0].body;
    assert!(as_quote(&body[0]).is_some());
    let (_, _, id) = as_quote(&body[1]).expect("a quote line");
    assert_eq!(id.as_ref().map(|i| i.id.as_str()), Some("i"));
    assert!(as_quote(&body[2]).is_some());
    // Text after `」` that is not a stable ID or a comment: a plain line, with the `//` in its body
    let (_, _, raw) = as_plain(&body[3]).expect("a plain line");
    assert!(raw.ends_with("// c"));
}
