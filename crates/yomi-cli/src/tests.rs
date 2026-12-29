//! Unit tests of the CLI texts: translation keys in every language, the list of codes, and the prompts of the REPL.

use lingokit::Localizer;

use super::*;

const LANGS: [&str; 2] = ["en", "ja"];

#[test]
fn translation_keys_are_complete() {
    lingokit::clap::assert_keys::<Cli>(&LOCALES);
}

/// Reads the output of `yomi codes --json` and returns the `codes` array (also checks `format` and `version`).
fn codes_json_items(text: &str) -> Vec<serde_json::Value> {
    let root: serde_json::Value = serde_json::from_str(text).expect("JSON として読める");
    assert_eq!(root["format"], "yomi-codes");
    assert_eq!(root["version"], 1);
    assert!(text.ends_with("}\n"));
    root["codes"].as_array().expect("codes は配列").clone()
}

#[test]
fn code_list_json_has_all_codes_and_is_language_independent() {
    let items = codes_json_items(&crate::commands::codes::json(&yomi_core::all_codes()));
    let codes = yomi_core::all_codes();
    assert_eq!(items.len(), codes.len());
    for (item, c) in items.iter().zip(&codes) {
        assert_eq!(item["group"], c.group.name(), "{}", c.code);
        assert_eq!(item["code"], c.code);
        assert_eq!(item["args"], serde_json::json!(c.args), "{}", c.code);
    }
    // Diagnostic warnings appear as warnings
    let shadowed = items
        .iter()
        .find(|i| i["code"] == "shadowed_builtin")
        .expect("shadowed_builtin がある");
    assert_eq!(shadowed["severity"], "warning");
}

/// Runs a REPL without a script with in-memory input and output (standard output, standard error, exit code).
fn repl_with(interactive: bool, input: &str) -> (String, String, i32) {
    let loc = Localizer::only(&LOCALES, "en");
    let options = crate::commands::repl::ReplOptions {
        interactive,
        seed: Some(1),
        ..Default::default()
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::commands::repl::run_repl(
        &loc,
        None,
        &options,
        &mut std::io::Cursor::new(input.as_bytes().to_vec()),
        &mut out,
        &mut err,
    );
    (
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
        code,
    )
}

#[test]
fn repl_shows_prompts_only_when_stdin_is_terminal() {
    let input = "1 + 2\nif true {\n  let a = 1\n}\n";
    let (out, err, code) = repl_with(true, input);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out, "yomi> 3\nyomi> ...> ...> yomi> ");
    let (out, _, code) = repl_with(false, input);
    assert_eq!((code, out.as_str()), (0, "3\n"));
}

#[test]
fn repl_cancel_returns_from_continuation_prompt_to_first_prompt() {
    let (out, err, code) = repl_with(true, "if true {\n:cancel\n7\n");
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(out, "yomi> ...> yomi> 7\nyomi> ");
}

#[test]
fn no_prompt_while_waiting_at_stop_point_in_repl() {
    let (out, _, code) = repl_with(true, ":dsl script\n\\あ\n\n1\n");
    assert_eq!(code, 0);
    assert_eq!(out, "yomi> yomi> あ\nyomi> 1\nyomi> ");
}

#[test]
fn packages_list_matches_all_error_codes_and_core_codes_with_descriptions() {
    let expected: Vec<&str> = yomi_std::error_codes()
        .iter()
        .chain(yomi_present::error_codes())
        .chain(yomi_sketch::error_codes())
        .chain(yomi_ui::error_codes())
        .chain(yomi_store::error_codes())
        .chain(yomi_core::core_command_error_codes())
        .map(|c| c.code)
        .collect();
    let listed: Vec<&str> = crate::commands::codes::command_codes()
        .iter()
        .map(|(_, c)| c.code)
        .collect();
    assert_eq!(listed, expected);
    assert_eq!(expected.len(), 105 + 17);
    for lang in LANGS {
        let loc = Localizer::only(&LOCALES, lang);
        for (kind, c) in crate::commands::codes::command_codes() {
            let line = crate::commands::codes::command_human_line(&loc, kind, c);
            let cols: Vec<&str> = line.split('\t').collect();
            assert_eq!(cols.len(), 5, "{line}");
            assert_eq!(cols[0], kind.name());
            assert_eq!(cols[1], c.code);
            assert_eq!(cols[3], c.args.join(","));
            assert!(!cols[4].is_empty() && !line.contains("{$"), "{lang} {line}");
        }
    }
}

#[test]
fn packages_json_has_kind_and_differs_from_json_without_packages() {
    let items = codes_json_items(&crate::commands::codes::json_with_commands(
        &yomi_core::all_codes(),
    ));
    let of = |kind: &str| items.iter().filter(|i| i["kind"] == kind).count();
    let seconds = items
        .iter()
        .find(|i| i["code"] == "flow.negative_seconds")
        .expect("flow.negative_seconds がある");
    assert_eq!(
        *seconds,
        serde_json::json!({
            "kind": "package",
            "code": "flow.negative_seconds",
            "severity": "error",
            "args": ["seconds"],
        })
    );
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "core" && i["code"] == "core.bad_args")
    );
    assert!(
        items
            .iter()
            .any(|i| i["kind"] == "language" && i["group"] == "diag")
    );
    assert_eq!(of("language"), yomi_core::all_codes().len());
    assert_eq!(
        of("package"),
        yomi_std::error_codes().len()
            + yomi_present::error_codes().len()
            + yomi_sketch::error_codes().len()
            + yomi_ui::error_codes().len()
            + yomi_store::error_codes().len()
    );
    assert_eq!(of("core"), yomi_core::core_command_error_codes().len());
    assert_eq!(items.len(), of("language") + of("package") + of("core"));
    // The form without `--packages` has no `kind`
    let plain = codes_json_items(&crate::commands::codes::json(&yomi_core::all_codes()));
    assert!(plain.iter().all(|i| i.get("kind").is_none()));
}
