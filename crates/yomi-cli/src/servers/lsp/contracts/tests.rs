//! Unit tests of the LSP for contract files: diagnostics, completion, hover, definition, formatting and symbols.

use std::path::{Path, PathBuf};

use lsp_types::{CompletionItem, HoverContents, Position};

use super::super::workspace::Workspace;
use lingokit::Localizer;

const SCRIPT: &str = "\
use std::flow

save var gold: int = 0

label start {
    gold += 1
    @flow::wait(1.0) #rest
    jump pay
}

label pay {
    end
}
";

const CONTRACT: &str = "\
contract shop for shop {
    invariant gold >= 0
    modifies gold
    reach pay
    reach start#rest

    label pay {
        uses flow::wait
    }
}
";

fn workspace(contract: &str) -> (Workspace, PathBuf, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("shop.script.yomi");
    let file = dir.path().join("shop.contract.yomi");
    std::fs::write(&script, SCRIPT).unwrap();
    std::fs::write(&file, contract).unwrap();
    let mut ws = Workspace::new(
        Some(dir.path().to_path_buf()),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(script.clone(), SCRIPT.to_string());
    ws.set_document(file.clone(), contract.to_string());
    (ws, script, file, dir)
}

fn labels(items: &[CompletionItem]) -> Vec<&str> {
    items.iter().map(|i| i.label.as_str()).collect()
}

fn hover_text(ws: &mut Workspace, file: &Path, pos: Position) -> String {
    match ws.hover(file, pos).expect("a hover").contents {
        HoverContents::Markup(m) => m.value,
        other => panic!("{other:?}"),
    }
}

#[test]
fn contract_files_have_no_diagnostics_when_their_names_exist() {
    let (mut ws, _, file, _dir) = workspace(CONTRACT);
    let found = ws.diagnostics();
    let of_file = found.iter().find(|(p, _)| *p == file);
    assert!(of_file.is_none_or(|(_, d)| d.is_empty()), "{found:?}");
}

#[test]
fn contract_files_report_unknown_names_and_syntax_errors() {
    let (mut ws, _, file, _dir) = workspace(&CONTRACT.replace("reach pay", "reach nowhere"));
    let found = ws.diagnostics();
    let (_, d) = found
        .iter()
        .find(|(p, _)| *p == file)
        .expect("diagnostics of the file");
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].range.start.line, 3);

    let (mut ws, _, file, _dir) = workspace(&CONTRACT.replace("modifies gold", "modifies"));
    let found = ws.diagnostics();
    let (_, d) = found
        .iter()
        .find(|(p, _)| *p == file)
        .expect("diagnostics of the file");
    assert!(!d.is_empty());
    assert_eq!(d[0].range.start.line, 2);
}

#[test]
fn contract_completion_offers_names_of_the_scripts() {
    let (mut ws, _, file, _dir) = workspace(CONTRACT);
    let reach = labels(&ws.completion(&file, Position::new(3, 10))).join(",");
    assert!(reach.contains("pay") && reach.contains("start"), "{reach}");
    let items = ws.completion(&file, Position::new(2, 13));
    assert!(labels(&items).contains(&"gold"), "{:?}", labels(&items));
    let items = ws.completion(&file, Position::new(4, 16));
    assert!(labels(&items).contains(&"rest"), "{:?}", labels(&items));
    let items = ws.completion(&file, Position::new(7, 13));
    assert!(
        labels(&items).contains(&"flow::wait"),
        "{:?}",
        labels(&items)
    );
    let items = ws.completion(&file, Position::new(1, 4));
    assert!(
        labels(&items).contains(&"invariant"),
        "{:?}",
        labels(&items)
    );
}

#[test]
fn contract_hover_explains_keywords_and_names() {
    let (mut ws, _, file, _dir) = workspace(CONTRACT);
    assert!(hover_text(&mut ws, &file, Position::new(1, 6)).contains("invariant"));
    assert!(hover_text(&mut ws, &file, Position::new(2, 15)).contains("gold"));
    assert!(hover_text(&mut ws, &file, Position::new(7, 18)).contains("flow::wait"));
}

#[test]
fn contract_definition_goes_to_the_script() {
    let (mut ws, _, file, _dir) = workspace(CONTRACT);
    let def = ws
        .definition(&file, Position::new(3, 11))
        .expect("a definition");
    assert!(
        def.uri.as_str().ends_with("/shop.script.yomi"),
        "{}",
        def.uri.as_str()
    );
    assert_eq!(def.range.start.line, 10);
    let def = ws
        .definition(&file, Position::new(2, 14))
        .expect("a definition");
    assert_eq!(def.range.start.line, 2);
}

#[test]
fn contract_formatting_gives_the_standard_form() {
    let messy = "contract shop for shop {\n  invariant gold >= 0\n\n\n  modifies gold ,gold\n}\n";
    let (mut ws, _, file, _dir) = workspace(messy);
    let edits = ws.formatting(&file).expect("edits");
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].new_text,
        "contract shop for shop {\n    invariant gold >= 0\n\n    modifies gold, gold\n}\n"
    );
}

#[test]
fn contract_symbols_list_contracts_and_labels() {
    let (mut ws, _, file, _dir) = workspace(CONTRACT);
    let symbols = ws.document_symbols(&file);
    assert_eq!(symbols.len(), 1);
    assert_eq!(symbols[0].name, "shop");
    let children: Vec<_> = symbols[0]
        .children
        .iter()
        .flatten()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(children, ["pay"]);
}

#[test]
#[expect(clippy::mutable_key_type)]
fn renaming_in_a_script_renames_the_contract_file_too() {
    let (mut ws, script, file, _dir) = workspace(CONTRACT);
    let edit = ws
        .rename(&script, Position::new(10, 7), "checkout")
        .expect("a rename");
    let changes = edit.changes.expect("changes");
    let in_contract = changes
        .iter()
        .find(|(u, _)| u.as_str().ends_with("/shop.contract.yomi"))
        .map(|(_, e)| e.clone())
        .expect("edits in the contract file");
    let mut lines: Vec<_> = in_contract
        .iter()
        .map(|e| (e.range.start.line, e.new_text.as_str()))
        .collect();
    lines.sort();
    assert_eq!(lines, [(3, "checkout"), (6, "checkout")]);
    assert!(
        changes
            .keys()
            .any(|u| u.as_str().ends_with("/shop.script.yomi"))
    );

    let edit = ws
        .rename(&file, Position::new(2, 14), "coins")
        .expect("a rename");
    let changes = edit.changes.expect("changes");
    let total: usize = changes.values().map(Vec::len).sum();
    // The declaration and the use in the script, the two lines of the contract file
    assert_eq!(total, 4, "{changes:?}");
    assert!(ws.prepare_rename(&file, Position::new(2, 14)).is_some());
}
