//! Unit test that the descriptions of the MCP tools and their arguments have every translation key.

use super::*;

fn server() -> Server {
    Server::new(Localizer::from_env(&crate::LOCALES, Some("en")))
}

#[test]
fn translation_keys_for_tool_descriptions_and_args_are_complete() {
    lingokit::rmcp::assert_keys(
        &(Server::tool_router() + Server::play_router() + Server::texts_router()),
        &crate::LOCALES,
    );
}

#[tokio::test]
async fn check_returns_ok_for_valid_and_diagnostics_for_broken_script() {
    let s = server();
    let ok = s
        .check(Parameters(CheckParams {
            source: Some("label start {\n    こんにちは\n}\n".into()),
            dsl: Some("script".into()),
            modules: None,
            path: None,
            root: None,
            decls: None,
        }))
        .await
        .unwrap()
        .0;
    assert!(ok.ok, "{:?}", ok.diagnostics);
    let bad = s
        .check(Parameters(CheckParams {
            source: Some("label start {\n    jump nowhere\n}\n".into()),
            dsl: None,
            modules: None,
            path: None,
            root: None,
            decls: None,
        }))
        .await
        .unwrap()
        .0;
    assert!(!bad.ok);
    assert_eq!(bad.errors as usize, bad.diagnostics.len());
    assert_eq!(bad.diagnostics[0].severity, "error");
    assert!(!bad.diagnostics[0].code.is_empty());
    assert!(!bad.diagnostics[0].message.is_empty());
}

#[tokio::test]
async fn check_accepts_exactly_one_of_path_and_source() {
    let s = server();
    for (path, source) in [
        (None, None),
        (Some("a.yomi".to_string()), Some(String::new())),
    ] {
        let e = s
            .check(Parameters(CheckParams {
                source,
                dsl: None,
                modules: None,
                path,
                root: None,
                decls: None,
            }))
            .await
            .err()
            .expect("誤りになる");
        assert!(e.message.contains("path"), "{}", e.message);
    }
}

#[tokio::test]
async fn reserved_words_match_keyword_table() {
    let r = server().reserved_words().await.unwrap().0;
    assert_eq!(r.keywords.len(), KEYWORDS.len());
    assert!(
        r.keywords
            .iter()
            .any(|k| k.word == "label" && k.kind == "declaration")
    );
    assert_eq!(r.contextual.len(), CONTEXTUAL_KEYWORDS.len());
    assert!(r.contextual.iter().any(|k| k.word == "once"));
}

#[tokio::test]
async fn diagnostic_codes_adds_command_codes_with_packages() {
    let s = server();
    let base = s
        .diagnostic_codes(Parameters(CodesParams { packages: None }))
        .await
        .unwrap()
        .0;
    assert_eq!(base.codes.len(), all_codes().len());
    assert!(
        base.codes
            .iter()
            .all(|c| c.kind == "language" && !c.message.is_empty())
    );
    let all = s
        .diagnostic_codes(Parameters(CodesParams {
            packages: Some(true),
        }))
        .await
        .unwrap()
        .0;
    assert!(all.codes.len() > base.codes.len());
    assert!(all.codes.iter().any(|c| c.kind == "package"));
    assert!(all.codes.iter().any(|c| c.kind == "core"));
}

#[tokio::test]
async fn spec_returns_list_and_text_and_rejects_unknown_document() {
    let s = server();
    let list = s
        .spec(Parameters(SpecParams { part: None }))
        .await
        .unwrap()
        .0;
    assert_eq!(list.parts.len(), spec::PARTS.len());
    assert!(list.text.is_none());
    let one = s
        .spec(Parameters(SpecParams {
            part: Some("language/01-lexical".into()),
        }))
        .await
        .unwrap()
        .0;
    assert!(one.text.unwrap().contains("予約語"));
    let e = s
        .spec(Parameters(SpecParams {
            part: Some("nothing".into()),
        }))
        .await
        .err()
        .expect("誤りになる");
    assert!(e.message.contains("language/01-lexical"), "{}", e.message);
}

#[tokio::test]
async fn allowed_values_lists_declared_metrics() {
    use std::io::Write;
    use yomi_std::metrics::{self, MetricDecl};
    let mut reg = crate::session::registry();
    metrics::declare(
        &mut reg,
        &[MetricDecl::counter("quest.accepted").attribute("region", "Where it was accepted")],
    )
    .unwrap();
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(reg.export_decls().as_bytes()).unwrap();
    let decls = Some(file.path().display().to_string());
    let s = server();
    let r = s
        .allowed_values(Parameters(AllowedParams {
            command: Some("metrics::counter".into()),
            decls: decls.clone(),
        }))
        .await
        .unwrap()
        .0;
    assert_eq!(r.entries.len(), 1);
    let e = &r.entries[0];
    assert_eq!(
        (e.param.as_str(), e.value.as_str()),
        ("name", "quest.accepted")
    );
    let keys = e.keys.as_ref().unwrap();
    assert_eq!(keys[0].key, "region");
    assert_eq!(keys[0].doc.as_deref(), Some("Where it was accepted"));
    let err = s
        .allowed_values(Parameters(AllowedParams {
            command: Some("nope".into()),
            decls,
        }))
        .await
        .err()
        .expect("an error");
    assert!(err.message.contains("nope"), "{}", err.message);
}

#[tokio::test]
async fn reference_describes_commands_types_and_packages_with_examples() {
    let s = server();
    let one = |name: &str| ReferenceParams {
        name: name.into(),
        decls: None,
    };
    let r = s.reference(Parameters(one("color::rgb"))).await.unwrap().0;
    assert_eq!(r.items.len(), 1);
    let c = &r.items[0];
    assert_eq!(c.kind, "command");
    assert_eq!(
        c.signature,
        "color::rgb(r: float, g: float, b: float) -> color::Color"
    );
    assert!(!c.doc.is_empty());
    assert!(!c.examples.is_empty());

    let r = s.reference(Parameters(one("tween::Ease"))).await.unwrap().0;
    assert_eq!(r.items[0].kind, "type");
    assert!(r.items[0].parts.iter().any(|p| p.name == "OutBack"));

    let r = s.reference(Parameters(one("tween::to"))).await.unwrap().0;
    assert_eq!(r.items[0].kind, "command");
    assert!(!r.items[0].examples.is_empty());

    let r = s.reference(Parameters(one("time"))).await.unwrap().0;
    assert!(r.items.iter().any(|i| i.name == "time::date"));
    assert!(r.items.iter().any(|i| i.name == "time::Weekday"));

    let r = s.reference(Parameters(one("list::push"))).await.unwrap().0;
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.items[0].kind, "method");
    assert_eq!(r.items[0].signature, "list.push(x: T)");
    assert!(!r.items[0].examples.is_empty());

    let r = s.reference(Parameters(one("str"))).await.unwrap().0;
    assert!(r.items.iter().any(|i| i.name == "str::split"));

    assert!(
        s.reference(Parameters(one("nothing::here")))
            .await
            .unwrap()
            .0
            .items
            .is_empty()
    );
}

// @spec: mcp.internal-error
#[test]
fn a_panic_in_a_tool_ends_its_call_only() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let broken = async {
        if std::hint::black_box(true) {
            panic!("a bug for the test");
        }
        1
    };
    assert_eq!(runtime.block_on(CatchUnwind(Box::pin(broken))), None);
    assert_eq!(
        runtime.block_on(CatchUnwind(Box::pin(async { 2 }))),
        Some(2)
    );
    // The text of the error is in both languages
    for lang in ["en", "ja"] {
        let loc = Localizer::from_env(&crate::LOCALES, Some(lang));
        assert!(!loc.fmt("mcp-error-panic", None).contains("mcp-error-panic"));
    }
}
