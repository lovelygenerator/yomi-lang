//! Unit tests of the LSP workspace: diagnostics, definition, references, hover, completion and rename over several files.

use super::*;

const MAIN: &str = "\
use std::flow

identity 案内人 = \"案内人\"

save var 信頼度: int = 0

fn double(n: int) -> int {
  return n * 2
}

label start {
  let a: int = double(2)
  信頼度 += a
  案内人「こんにちは」
  jump next
}

label next {
  @flow::wait(1.0)
  end
}
";

fn workspace() -> (Workspace, PathBuf) {
    let path = PathBuf::from("/virtual/main.script.yomi");
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(path.clone(), MAIN.to_string());
    (ws, path)
}

fn pos_of(needle: &str, nth: usize) -> Position {
    let mut seen = 0;
    for (i, line) in MAIN.lines().enumerate() {
        let mut from = 0;
        while let Some(at) = line[from..].find(needle) {
            let byte = from + at;
            if seen == nth {
                let col = line[..byte].encode_utf16().count() as u32;
                return Position::new(i as u32, col + 1);
            }
            seen += 1;
            from = byte + needle.len();
        }
    }
    panic!("{needle} がない");
}

#[test]
fn diagnostics_are_empty_for_valid_scripts_and_per_file_for_broken_ones() {
    let (mut ws, path) = workspace();
    let ok = ws.diagnostics();
    assert_eq!(ok.len(), 1);
    assert!(
        ok[0]
            .1
            .iter()
            .all(|d| d.severity != Some(DiagnosticSeverity::ERROR)),
        "{:?}",
        ok[0].1
    );
    ws.set_document(path, "label start {\n  jump nowhere\n}\n".into());
    let bad = ws.diagnostics();
    let err = bad[0]
        .1
        .iter()
        .find(|d| d.severity == Some(DiagnosticSeverity::ERROR))
        .expect("エラーがある");
    assert_eq!(err.range.start.line, 1);
    assert_eq!(err.source.as_deref(), Some("yomi"));
    assert!(err.message.contains("nowhere"), "{}", err.message);
}

#[test]
fn definition_jumps_to_label_variable_and_function_declarations() {
    let (mut ws, path) = workspace();
    // next in `jump next` → `label next`
    let at = pos_of("next", 0);
    let target = ws.definition(&path, at).expect("定義がある");
    assert_eq!(target.range.start.line, 17);
    // `double(2)` → `fn double`
    let target = ws.definition(&path, pos_of("double", 1)).unwrap();
    assert_eq!(target.range.start.line, 6);
    // Even on the declaration, returns the declaration
    let target = ws.definition(&path, pos_of("信頼度", 0)).unwrap();
    assert_eq!(target.range.start.line, 4);
}

#[test]
fn references_can_include_or_exclude_declaration() {
    let (mut ws, path) = workspace();
    let at = pos_of("信頼度", 0);
    assert_eq!(ws.references(&path, at, false).len(), 1);
    assert_eq!(ws.references(&path, at, true).len(), 2);
}

#[test]
fn hover_returns_declaration_descriptions_command_signatures_and_keywords() {
    let (mut ws, path) = workspace();
    let text = |h: Hover| match h.contents {
        HoverContents::Markup(m) => m.value,
        _ => panic!("markup"),
    };
    let h = text(ws.hover(&path, pos_of("double", 1)).unwrap());
    assert!(h.contains("fn double(n: int) -> int"), "{h}");
    let h = text(ws.hover(&path, pos_of("flow::wait", 0)).unwrap());
    assert!(h.contains("@flow::wait("), "{h}");
    let h = text(ws.hover(&path, pos_of("jump", 0)).unwrap());
    assert!(h.contains("jump (statement)"), "{h}");
    assert!(ws.hover(&path, Position::new(1, 1)).is_none());
}

#[test]
fn completion_candidates_depend_on_context() {
    let (mut ws, path) = workspace();
    let labels = |items: &[CompletionItem]| -> Vec<String> {
        items.iter().map(|i| i.label.clone()).collect()
    };
    let mut set = |text: &str| {
        ws.set_document(path.clone(), format!("{MAIN}{text}"));
        let last = text.lines().last().unwrap_or("");
        let line = MAIN.lines().count() as u32 + text.lines().count() as u32 - 1;
        ws.completion(
            &path,
            Position::new(line, last.encode_utf16().count() as u32),
        )
    };
    let items = labels(&set("label x {\n  jump "));
    assert!(items.contains(&"next".to_string()) && items.contains(&"start".to_string()));
    assert!(!items.contains(&"if".to_string()));
    let items = labels(&set("label y {\n  @"));
    assert!(items.contains(&"flow::wait".to_string()));
    let items = labels(&set("label z {\n  flow::"));
    assert!(items.contains(&"wait".to_string()), "{items:?}");
    let items = labels(&set("label w {\n  let q: int = 1\n  "));
    assert!(items.contains(&"if".to_string()));
    assert!(items.contains(&"q".to_string()), "ローカルが出る");
    assert!(items.contains(&"double".to_string()));
    let items = labels(&set("use "));
    assert!(items.contains(&"std::flow".to_string()), "{items:?}");
}

#[test]
fn multiple_modules_give_definitions_and_references_in_other_files() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.yomi");
    let other = dir.path().join("story.yomi");
    std::fs::write(&other, "label intro {\n  end\n}\n").unwrap();
    let mut ws = Workspace::new(
        Some(dir.path().to_path_buf()),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(
        main.clone(),
        "use story\n\nlabel start {\n  call story::intro()\n  end\n}\n".into(),
    );
    let at = Position::new(3, 14);
    let def = ws.definition(&main, at).expect("定義がある");
    assert!(
        def.uri.as_str().ends_with("/story.yomi"),
        "{}",
        def.uri.as_str()
    );
    assert_eq!(def.range.start.line, 0);
    let refs = ws.references(&main, at, true);
    assert_eq!(refs.len(), 2);
}

#[test]
fn rename_rewrites_declaration_and_all_uses() {
    let (mut ws, path) = workspace();
    let range = ws
        .prepare_rename(&path, pos_of("信頼度", 1))
        .expect("名前の上");
    assert_eq!(range.start.line, 12);
    let edit = ws.rename(&path, pos_of("信頼度", 0), "親密度").unwrap();
    let edits: Vec<_> = edit
        .changes
        .iter()
        .flat_map(|c| c.values())
        .flatten()
        .collect();
    assert_eq!(edits.len(), 2);
    assert!(edits.iter().all(|e| e.new_text == "親密度"));
    assert!(
        ws.rename(&path, pos_of("信頼度", 0), "if").is_err(),
        "予約語"
    );
    assert!(
        ws.rename(&path, pos_of("信頼度", 0), "1a").is_err(),
        "数字で始まる"
    );
    assert!(
        ws.rename(&path, Position::new(1, 0), "x").is_err(),
        "名前の上ではない"
    );
}

#[test]
fn rename_also_rewrites_variables_before_fields_and_methods() {
    let src = "\
struct P { name: str, xs: list<int> }

label start {
  let p = P { name: \"a\", xs: [] }
  ${p.name}
  p.xs.push(1)
  let n = p.xs.len()
  end
}
";
    let path = PathBuf::from("/virtual/main.yomi");
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(path.clone(), src.to_string());
    let edit = ws.rename(&path, Position::new(3, 7), "q").unwrap();
    let mut at: Vec<(u32, u32)> = edit
        .changes
        .iter()
        .flat_map(|c| c.values())
        .flatten()
        .map(|e| (e.range.start.line, e.range.start.character))
        .collect();
    at.sort();
    assert_eq!(at, [(3, 6), (4, 4), (5, 2), (6, 10)]);
}

#[test]
fn declaration_tree_and_workspace_search() {
    let (mut ws, path) = workspace();
    let symbols = ws.document_symbols(&path);
    let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["案内人", "信頼度", "start", "next", "double"]
            .iter()
            .copied()
            .filter(|n| names.contains(n))
            .collect::<Vec<_>>()
    );
    assert!(names.contains(&"start") && names.contains(&"double"));
    let found = ws.workspace_symbols("ST");
    assert!(found.iter().any(|s| s.name == "start"));
    assert!(!found.iter().any(|s| s.name == "next"));
    let highlights = ws.highlights(&path, pos_of("信頼度", 0));
    assert_eq!(highlights.len(), 2);
}

#[test]
fn completion_after_value_lists_fields_and_methods_of_declared_type() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let path = PathBuf::from("/virtual/t.yomi");
    let head = "struct Item { name: str, qty: int }\nstruct Bag { items: list<Item>, owner: Item }\n\nlabel start {\n  let bag: Bag = Bag { items: [], owner: Item { name: \"a\", qty: 1 } }\n";
    let labels = |ws: &mut Workspace, tail: &str| -> Vec<String> {
        ws.set_document(path.clone(), format!("{head}{tail}"));
        let line = head.matches('\n').count() as u32;
        let col = tail.encode_utf16().count() as u32;
        ws.completion(&path, Position::new(line, col))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    let fields = labels(&mut ws, "  bag.");
    assert!(
        fields.contains(&"items".to_string()) && fields.contains(&"owner".to_string()),
        "{fields:?}"
    );
    let nested = labels(&mut ws, "  bag.owner.");
    assert!(
        nested.contains(&"qty".to_string()) && !nested.contains(&"items".to_string()),
        "{nested:?}"
    );
    let list = labels(&mut ws, "  bag.items.");
    assert!(
        list.contains(&"push".to_string()) && list.contains(&"len".to_string()),
        "{list:?}"
    );
    assert!(labels(&mut ws, "  unknown.").is_empty());
}

#[test]
fn completion_after_call_uses_declared_return_type() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let path = PathBuf::from("/virtual/t.yomi");
    let head = "struct Item { name: str, qty: int }\nfn make(n: int) -> Item {\n  return Item { name: \"a\", qty: n }\n}\nfn all(n: int) -> list<Item> {\n  return []\n}\n\nlabel start {\n";
    let labels = |ws: &mut Workspace, tail: &str| -> Vec<String> {
        ws.set_document(path.clone(), format!("{head}{tail}"));
        let line = head.matches('\n').count() as u32;
        let col = tail.encode_utf16().count() as u32;
        ws.completion(&path, Position::new(line, col))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    let fields = labels(&mut ws, "  let q = make(1).");
    assert!(
        fields.contains(&"qty".to_string()) && !fields.contains(&"push".to_string()),
        "{fields:?}"
    );
    let nested = labels(&mut ws, "  let q = make(all(2).len()).na");
    assert!(nested.contains(&"name".to_string()), "{nested:?}");
    let list = labels(&mut ws, "  let q = all(1).");
    assert!(
        list.contains(&"len".to_string()) && !list.contains(&"qty".to_string()),
        "{list:?}"
    );
    assert!(labels(&mut ws, "  let q = nothing(1).").is_empty());
}

#[test]
fn untyped_let_gets_completion_and_hover_with_inferred_type() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let path = PathBuf::from("/virtual/u.yomi");
    let head = "struct Item { name: str, qty: int }\n\nlabel start {\n  let item = Item { name: \"a\", qty: 1 }\n  let xs = [item]\n";
    let at = |ws: &mut Workspace, tail: &str| {
        ws.set_document(path.clone(), format!("{head}{tail}"));
        (
            head.matches('\n').count() as u32,
            tail.encode_utf16().count() as u32,
        )
    };
    let (line, col) = at(&mut ws, "  item.");
    let labels: Vec<String> = ws
        .completion(&path, Position::new(line, col))
        .into_iter()
        .map(|i| i.label)
        .collect();
    assert!(labels.contains(&"qty".to_string()), "{labels:?}");
    let (line, col) = at(&mut ws, "  xs.");
    let labels: Vec<String> = ws
        .completion(&path, Position::new(line, col))
        .into_iter()
        .map(|i| i.label)
        .collect();
    assert!(labels.contains(&"push".to_string()), "{labels:?}");
    let hover = ws.hover(&path, Position::new(3, 7)).expect("宣言の上");
    let HoverContents::Markup(m) = hover.contents else {
        panic!("markup")
    };
    assert!(m.value.contains("item: Item"), "{}", m.value);
}

#[test]
fn option_methods_and_functions_taking_the_value_are_completed_after_a_dot() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let path = PathBuf::from("/virtual/m.yomi");
    let head = "use std::text\n\nfn shout(s: str) -> str {\n  return s\n}\nfn twice(n: int) -> int {\n  return n * 2\n}\n\nlabel start {\n  let name: str = \"a\"\n  let found: Option<int> = None\n";
    let complete = |ws: &mut Workspace, tail: &str| -> Vec<String> {
        ws.set_document(path.clone(), format!("{head}{tail}"));
        ws.completion(
            &path,
            Position::new(
                head.matches('\n').count() as u32,
                tail.encode_utf16().count() as u32,
            ),
        )
        .into_iter()
        .map(|i| i.label)
        .collect()
    };
    let labels = complete(&mut ws, "  found.");
    assert!(labels.contains(&"unwrap_or".to_string()), "{labels:?}");
    assert!(labels.contains(&"and_then".to_string()), "{labels:?}");
    assert!(!labels.contains(&"push".to_string()), "{labels:?}");
    let labels = complete(&mut ws, "  name.");
    // A `fn` of this module and a query command of an imported package, both taking a `str` first
    assert!(labels.contains(&"shout".to_string()), "{labels:?}");
    assert!(labels.contains(&"trim".to_string()), "{labels:?}");
    assert!(!labels.contains(&"twice".to_string()), "{labels:?}");
}

const CHOICE: &str = "\
label start {
  choice {
    「はい」 once => jump a
    「いいえ」 => jump a
  }
}

label a {
  end
}
";

fn workspace_with(source: &str) -> (Workspace, PathBuf) {
    let path = PathBuf::from("/virtual/main.script.yomi");
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(path.clone(), source.to_string());
    (ws, path)
}

#[expect(clippy::mutable_key_type)]
fn apply_edit(source: &str, action: &lsp_types::CodeAction) -> String {
    let changes = action.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let mut edits: Vec<&TextEdit> = changes.values().flatten().collect();
    edits.sort_by_key(|e| std::cmp::Reverse((e.range.start.line, e.range.start.character)));
    let mut lines: Vec<String> = source.split('\n').map(str::to_string).collect();
    for e in edits {
        let line = &mut lines[e.range.start.line as usize];
        let at: usize = line
            .char_indices()
            .map(|(i, _)| i)
            .chain([line.len()])
            .nth(e.range.start.character as usize)
            .unwrap();
        line.insert_str(at, &e.new_text);
    }
    lines.join("\n")
}

#[test]
fn a_missing_id_gets_a_quick_fix_that_makes_the_scripts_compile() {
    let (mut ws, path) = workspace_with(CHOICE);
    let diags = ws.diagnostics().remove(0).1;
    assert_eq!(diags.len(), 1, "{diags:?}");
    let actions = ws.code_actions(&path, &diags);
    let fix = actions
        .iter()
        .find(|a| a.kind == Some(lsp_types::CodeActionKind::QUICKFIX))
        .expect("a quick fix");
    assert_eq!(fix.diagnostics.as_ref().unwrap(), &diags);
    let fixed = apply_edit(CHOICE, fix);
    assert!(fixed.contains("once #"), "{fixed}");
    ws.set_document(path, fixed);
    assert!(ws.diagnostics().remove(0).1.is_empty());
}

#[test]
fn a_match_with_missing_arms_gets_a_quick_fix_that_adds_them() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let path = PathBuf::from("/virtual/main.yomi");
    let src = "enum Button {\n    Left,\n    Right,\n}\n\nfn press(b: Button) {\n    match b {\n        Button::Left => {}\n    }\n}\n";
    ws.set_document(path.clone(), src.to_string());
    let diags = ws.diagnostics().remove(0).1;
    let actions = ws.code_actions(&path, &diags);
    let fix = actions
        .iter()
        .find(|a| a.title == "add the missing arm")
        .expect("a quick fix");
    assert_eq!(fix.kind, Some(lsp_types::CodeActionKind::QUICKFIX));
    let fixed = apply_edit(src, fix);
    assert!(
        fixed.contains("        Button::Right => todo()\n    }"),
        "{fixed}"
    );
    ws.set_document(path, fixed);
    assert!(ws.diagnostics().remove(0).1.is_empty());
}

#[test]
fn the_same_scripts_always_get_the_same_ids() {
    let (mut ws, path) = workspace_with(CHOICE);
    let diags = ws.diagnostics().remove(0).1;
    let a = apply_edit(CHOICE, &ws.code_actions(&path, &diags)[0]);
    let b = apply_edit(CHOICE, &ws.code_actions(&path, &diags)[0]);
    assert_eq!(a, b);
}

#[test]
fn an_action_adds_ids_to_every_line_without_one() {
    let (mut ws, path) = workspace();
    let actions = ws.code_actions(&path, &[]);
    assert_eq!(actions.len(), 1);
    assert_eq!(
        actions[0].kind.as_ref().unwrap().as_str(),
        "source.assignIds"
    );
    let done = apply_edit(MAIN, &actions[0]);
    assert!(done.contains("案内人「こんにちは」 #"), "{done}");
    ws.set_document(path.clone(), done);
    assert!(ws.code_actions(&path, &[]).is_empty());
}

#[test]
fn nothing_is_offered_when_other_errors_remain() {
    let (mut ws, path) = workspace_with("label start {\n  jump nowhere\n}\n");
    let diags = ws.diagnostics().remove(0).1;
    assert!(!diags.is_empty());
    assert!(ws.code_actions(&path, &diags).is_empty());
}

const CALLS: &str = "\
fn add(a: int, b: int) -> int {
  return a + b
}

label start {
  let x = add(1, 2)
  let y: int = add(x, 3)
  let a = 5
  let z = add(a, add(4, 5))
  @flow::wait(1.0)
  end
}
";

fn calls_workspace() -> (Workspace, PathBuf) {
    let path = PathBuf::from("/virtual/calls.yomi");
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(path.clone(), CALLS.to_string());
    (ws, path)
}

#[test]
fn signature_help_names_the_function_and_the_argument_being_written() {
    let (mut ws, path) = calls_workspace();
    // Just after `add(` on line 6 (0-based 5), then after the comma.
    let at = |col| Position::new(5, col);
    let first = ws.signature_help(&path, at(14)).unwrap();
    assert_eq!(first.signatures[0].label, "fn add(a: int, b: int) -> int");
    assert_eq!(first.active_parameter, Some(0));
    assert_eq!(
        ws.signature_help(&path, at(16)).unwrap().active_parameter,
        Some(1)
    );
    // Nested call: the inner one answers.
    let inner = ws.signature_help(&path, Position::new(8, 21)).unwrap();
    assert_eq!(inner.active_parameter, Some(0));
    let params = inner.signatures[0].parameters.as_ref().unwrap();
    assert_eq!(params.len(), 2);
    // A command.
    let wait = ws.signature_help(&path, Position::new(9, 14)).unwrap();
    assert!(
        wait.signatures[0].label.starts_with("@flow::wait("),
        "{wait:?}"
    );
    // Outside any call.
    assert!(ws.signature_help(&path, Position::new(5, 5)).is_none());
}

#[test]
fn inlay_hints_show_parameter_names_and_inferred_let_types() {
    let (mut ws, path) = calls_workspace();
    let hints = ws.inlay_hints(&path, 0, 20);
    let labels: Vec<(u32, u32, String)> = hints
        .iter()
        .map(|h| {
            let lsp_types::InlayHintLabel::String(s) = &h.label else {
                panic!("文字列のラベル")
            };
            (h.position.line, h.position.character, s.clone())
        })
        .collect();
    // `add(1, 2)`: both names. `add(x, 3)`: only `b:` for 3 is not hidden, `a:` is shown for x too (x != a).
    assert!(labels.contains(&(5, 14, "a:".into())), "{labels:?}");
    assert!(labels.contains(&(5, 17, "b:".into())), "{labels:?}");
    // `add(a, add(4, 5))`: the argument named like the parameter has no hint.
    assert!(!labels.iter().any(|l| l.0 == 8 && l.1 == 14), "{labels:?}");
    // Types of `let` without a type.
    assert!(labels.contains(&(5, 7, ": int".into())), "{labels:?}");
    // `let y: int` has its type already.
    assert!(
        !labels.iter().any(|l| l.0 == 6 && l.2 == ": int"),
        "{labels:?}"
    );
}

const MULTI: &str = "\
fn add(a: int, b: int) -> int {
  return a + b
}

label start {
  let x = add(
    1,
    add(2, 3) // comment (
  )
  let xs = [1, 2]
  for v in xs {
    let w = add(v, 1)
  }
  案内人「ええと(笑)」
  end
}
";

fn multi_workspace() -> (Workspace, PathBuf) {
    let path = PathBuf::from("/virtual/multi.yomi");
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(path.clone(), MULTI.to_string());
    (ws, path)
}

#[test]
fn calls_that_continue_on_the_next_lines_get_hints() {
    let (mut ws, path) = multi_workspace();
    let hints = ws.inlay_hints(&path, 0, 20);
    let at: Vec<(u32, u32, String)> = hints
        .iter()
        .map(|h| {
            let lsp_types::InlayHintLabel::String(s) = &h.label else {
                panic!("文字列のラベル")
            };
            (h.position.line, h.position.character, s.clone())
        })
        .collect();
    // `1` and the inner call are on their own lines.
    assert!(at.contains(&(6, 4, "a:".into())), "{at:?}");
    assert!(at.contains(&(7, 4, "b:".into())), "{at:?}");
    assert!(at.contains(&(7, 8, "a:".into())), "{at:?}");
    // The type of a `for` variable.
    assert!(at.contains(&(10, 7, ": int".into())), "{at:?}");
    // A bracket in a text line does not swallow the lines after it.
    assert!(!at.iter().any(|h| h.0 >= 13), "{at:?}");
}

#[test]
fn signature_help_works_on_a_line_inside_a_multi_line_call() {
    let (mut ws, path) = multi_workspace();
    // After the `,` of `1,` on the second line of the call: the second argument.
    let help = ws.signature_help(&path, Position::new(6, 6)).unwrap();
    assert_eq!(help.active_parameter, Some(1));
    // After the call is closed, nothing.
    assert!(ws.signature_help(&path, Position::new(9, 3)).is_none());
}

#[test]
fn traits_appear_in_symbols_hover_completion_and_rename() {
    let src = "\
trait Describe {
  fn name(self) -> str
}

struct Item {
  title: str,
}

impl Describe for Item {
  fn name(self) -> str {
    return self.title
  }
}

label start {
  let it: Item = Item { title: \"剣\" }
  ${Describe::name(it)}
  end
}
";
    let path = PathBuf::from("/virtual/main.yomi");
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(path.clone(), src.to_string());
    let tree = ws.document_symbols(&path);
    let names: Vec<&str> = tree.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["Item", "Describe", "impl Describe for Item", "start"]
    );
    let methods = |i: usize| -> Vec<String> {
        tree[i]
            .children
            .iter()
            .flatten()
            .map(|c| c.name.clone())
            .collect()
    };
    assert_eq!(methods(1), ["name"]);
    assert_eq!(methods(2), ["name"]);
    let hover = ws.hover(&path, Position::new(0, 7)).expect("トレイトの上");
    assert!(format!("{hover:?}").contains("trait Describe"));
    // Completion after a value of a type with an `impl`, and after `Trait::`
    let labels = |items: Vec<CompletionItem>| -> Vec<String> {
        items.into_iter().map(|i| i.label).collect()
    };
    ws.set_document(
        path.clone(),
        format!("{src}label more {{\n  let x: Item = Item {{ title: \"盾\" }}\n  ${{x."),
    );
    let items = labels(ws.completion(&path, Position::new(21, 6)));
    assert!(
        items.contains(&"name".to_string()) && items.contains(&"title".to_string()),
        "{items:?}"
    );
    ws.set_document(path.clone(), format!("{src}label more {{\n  ${{Describe::"));
    let items = labels(ws.completion(&path, Position::new(20, 14)));
    assert!(items.contains(&"name".to_string()), "{items:?}");
    // Renaming the trait's method also renames the method of the `impl` and `Trait::method(…)`
    ws.set_document(path.clone(), src.to_string());
    let edit = ws.rename(&path, Position::new(1, 6), "label_text").unwrap();
    let mut lines: Vec<u32> = edit
        .changes
        .iter()
        .flat_map(|c| c.values())
        .flatten()
        .map(|e| e.range.start.line)
        .collect();
    lines.sort();
    assert_eq!(lines, [1, 9, 16]);
    assert!(
        ws.prepare_rename(&path, Position::new(8, 1)).is_none(),
        "impl は名前でない"
    );
}

#[test]
fn completion_in_a_collecting_block_offers_names_of_the_element_module() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.yomi");
    std::fs::write(
        dir.path().join("shapes.yomi"),
        "pub struct Shape {\n  pub size: int,\n}\n\npub const BIG = 10\n\npub fn rect(size: int) -> Shape {\n  return Shape { size: size }\n}\n\npub fn group(name: str, items: list<Shape>) -> Shape {\n  return Shape { size: items.len() }\n}\n\npub fn add(f: fn(int) -> int) -> int {\n  return f(1)\n}\n",
    )
    .unwrap();
    let mut ws = Workspace::new(
        Some(dir.path().to_path_buf()),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let labels = |items: Vec<CompletionItem>| -> Vec<String> {
        items.into_iter().map(|i| i.label).collect()
    };
    let src = "use shapes\nuse sketch::gfx\n\npub fn draw() -> list<gfx::Shape> {\n  let s = shapes::group(\"g\") {\n    group(\"in\") {\n      \n    }\n    \n  }\n  return gfx::scene() {\n    place(1, 2) {\n      polygon() {\n        \n      }\n      \n    }\n  }\n}\n";
    ws.set_document(main.clone(), src.into());
    let at = |line: u32| Position::new(line, 6);
    // Inside `shapes.group`, and inside `group` (written without `shapes.`) nested in it
    for line in [6, 8] {
        let items = labels(ws.completion(&main, at(line)));
        assert!(items.contains(&"rect".to_string()), "{line}: {items:?}");
        assert!(items.contains(&"BIG".to_string()), "{line}: {items:?}");
        assert!(!items.contains(&"circle".to_string()), "{line}: {items:?}");
    }
    // `gfx` blocks: query commands only, also inside a block of points
    let items = labels(ws.completion(&main, at(13)));
    assert!(items.contains(&"pt".to_string()), "{items:?}");
    let items = labels(ws.completion(&main, at(15)));
    assert!(items.contains(&"circle".to_string()), "{items:?}");
    // Outside any block: none of them
    let items = labels(ws.completion(&main, Position::new(18, 2)));
    assert!(!items.contains(&"circle".to_string()), "{items:?}");
}

#[test]
fn completion_in_a_collecting_block_uses_the_element_type_the_compiler_decided() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.yomi");
    std::fs::write(
        dir.path().join("shapes.yomi"),
        "pub struct Shape {\n  pub size: int,\n}\n\npub fn rect(size: int) -> Shape {\n  return Shape { size: size }\n}\n\npub fn pack<T>(first: T, items: list<T>) -> list<T> {\n  return items\n}\n",
    )
    .unwrap();
    let mut ws = Workspace::new(
        Some(dir.path().to_path_buf()),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let src = "use shapes\n\nlabel start {\n  let xs = shapes::pack(shapes::rect(1)) {\n    \n  }\n  let ns = shapes::pack(1) {\n    \n  }\n}\n";
    ws.set_document(main.clone(), src.into());
    let labels = |items: Vec<CompletionItem>| -> Vec<String> {
        items.into_iter().map(|i| i.label).collect()
    };
    let items = labels(ws.completion(&main, Position::new(4, 4)));
    assert!(items.contains(&"rect".to_string()), "{items:?}");
    let items = labels(ws.completion(&main, Position::new(7, 4)));
    assert!(!items.contains(&"rect".to_string()), "{items:?}");
}

#[test]
fn migration_file_names_lead_to_frozen_schemas_and_scripts() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.yomi"),
        "struct Item {\n  id: str,\n}\n\nsave var hp2: int = 1\nsave var bag: list<Item> = []\n",
    )
    .unwrap();
    std::fs::create_dir(dir.path().join("schema")).unwrap();
    std::fs::write(
        dir.path().join("schema/v1.schema.yomi"),
        "schema 1 hash \"0000000000000000\"\n\nmodule main {\n    struct Item { id: str }\n    save var bag: list<main::Item>\n    save var hp: int\n}\n",
    )
    .unwrap();
    let migrations = dir.path().join("save.migrations.yomi");
    let src = "migrate 2 {\n    rename v1::main::hp -> main::hp2\n    convert v1::main::bag: list<v1::main::Item> -> list<main::Item> = |xs| xs.map(|it| main::Item { id: it.id })\n}\n";
    std::fs::write(&migrations, src).unwrap();
    let mut ws = Workspace::new(
        Some(dir.path().to_path_buf()),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let file_of = |l: &Location| {
        std::path::PathBuf::from(l.uri.path().as_str())
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    };
    // `v1::main::hp` → the frozen schema, `main::hp2` → the script
    let at = ws.definition(&migrations, Position::new(1, 21)).unwrap();
    assert_eq!(
        (file_of(&at), at.range.start.line),
        ("v1.schema.yomi".into(), 5)
    );
    let at = ws.definition(&migrations, Position::new(1, 33)).unwrap();
    assert_eq!((file_of(&at), at.range.start.line), ("main.yomi".into(), 4));
    // Types: `v1::main::Item` → the frozen schema, `main::Item` → the script
    let line2 = src.lines().nth(2).unwrap();
    let col = |needle: &str| line2.find(needle).unwrap() as u32;
    let at = ws
        .definition(&migrations, Position::new(2, col("v1::main::Item>") + 10))
        .unwrap();
    assert_eq!(
        (file_of(&at), at.range.start.line),
        ("v1.schema.yomi".into(), 3)
    );
    let at = ws
        .definition(
            &migrations,
            Position::new(2, col("> list<main::Item>") + 13),
        )
        .unwrap();
    assert_eq!((file_of(&at), at.range.start.line), ("main.yomi".into(), 0));
    // The schema's variable is referred to from the migration file
    let schema = dir.path().join("schema/v1.schema.yomi");
    assert_eq!(ws.references(&schema, Position::new(5, 14), false).len(), 1);
    // Completion
    let labels = |items: Vec<CompletionItem>| -> Vec<String> {
        let mut l: Vec<String> = items.into_iter().map(|i| i.label).collect();
        l.sort();
        l
    };
    ws.set_document(
        migrations.clone(),
        "migrate 2 {\n    drop v1::\n    drop v1::main::\n    drop main::\n}\n".into(),
    );
    assert_eq!(
        labels(ws.completion(&migrations, Position::new(1, 13))),
        ["main"]
    );
    assert_eq!(
        labels(ws.completion(&migrations, Position::new(2, 19))),
        ["Item", "bag", "hp"]
    );
    assert_eq!(
        labels(ws.completion(&migrations, Position::new(3, 15))),
        ["Item", "bag", "hp2"]
    );
}

#[test]
fn bare_variants_are_completed_where_the_type_is_an_enum() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let path = PathBuf::from("/virtual/t.yomi");
    let src = "enum Button { Left, Right }\nenum Mood { Happy, Sad }\nfn press(b: Button) -> bool {\n  return b == Le\n}\nfn other(n: int) -> int {\n  return n + Le\n}\n";
    ws.set_document(path.clone(), src.to_string());
    let at = |ws: &mut Workspace, line: u32| -> Vec<String> {
        let col = src.lines().nth(line as usize).unwrap().len() as u32;
        ws.completion(&path, Position::new(line, col))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    let enum_pos = at(&mut ws, 3);
    assert!(
        enum_pos.contains(&"Left".to_string())
            && enum_pos.contains(&"Right".to_string())
            && !enum_pos.contains(&"Happy".to_string()),
        "{enum_pos:?}"
    );
    let int_pos = at(&mut ws, 6);
    assert!(!int_pos.contains(&"Left".to_string()), "{int_pos:?}");
}

#[test]
fn variants_in_core_patterns_are_completed_with_their_type() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let src = "enum Button { Left, Right }\nfn press(b: Button) -> int {\n  match b {\n    Le => 0,\n    _ => 1,\n  }\n}\n";
    let mut labels_in = |name: &str| -> Vec<String> {
        let path = PathBuf::from(format!("/virtual/{name}"));
        ws.set_document(path.clone(), src.to_string());
        ws.completion(&path, Position::new(3, 6))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    let core = labels_in("t.yomi");
    assert!(
        core.contains(&"Button::Left".to_string()) && !core.contains(&"Left".to_string()),
        "{core:?}"
    );
    let script = labels_in("s.script.yomi");
    assert!(script.contains(&"Left".to_string()), "{script:?}");
}

#[test]
fn bare_variants_are_completed_where_nothing_is_written_yet() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let path = PathBuf::from("/virtual/t.yomi");
    let src = "enum Button { Left, Right }\nenum Mood { Happy, Sad }\nfn press(b: Button) -> bool {\n  return b == \n}\nfn other(n: int) -> int {\n  return n + \n}\n";
    ws.set_document(path.clone(), src.to_string());
    let at = |ws: &mut Workspace, line: u32| -> Vec<String> {
        let col = src.lines().nth(line as usize).unwrap().len() as u32;
        ws.completion(&path, Position::new(line, col))
            .into_iter()
            .map(|i| i.label)
            .collect()
    };
    let enum_pos = at(&mut ws, 3);
    assert!(
        enum_pos.contains(&"Left".to_string())
            && enum_pos.contains(&"Right".to_string())
            && !enum_pos.contains(&"Happy".to_string()),
        "{enum_pos:?}"
    );
    let int_pos = at(&mut ws, 6);
    assert!(!int_pos.contains(&"Left".to_string()), "{int_pos:?}");
}

#[test]
fn inlay_hints_show_the_values_inexact_fixed_literals_round_to() {
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        crate::session::registry(),
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let path = PathBuf::from("/virtual/t.yomi");
    let src = "const A: fixed = 0.1\nconst B: fixed = 0.5\nfn f(x: fixed) -> fixed {\n  return x * - 0.2 + 1.25\n}\nlabel start {\n  let y: float = 0.1\n}\n";
    ws.set_document(path.clone(), src.to_string());
    let labels: Vec<(u32, u32, String)> = ws
        .inlay_hints(&path, 0, 10)
        .iter()
        .filter_map(|h| match &h.label {
            lsp_types::InlayHintLabel::String(s) if s.starts_with('≈') => {
                Some((h.position.line, h.position.character, s.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        labels,
        [
            (0, 20, "≈ 0.100006103515625".to_string()),
            (3, 18, "≈ -0.1999969482421875".to_string()),
        ],
        "{labels:?}"
    );
}

#[test]
fn completion_in_strings_offers_allowed_values_and_keys() {
    use yomi_std::metrics::{self, MetricDecl};
    let mut reg = crate::session::registry();
    metrics::declare(
        &mut reg,
        &[
            MetricDecl::counter("quest.accepted")
                .unit("{quest}")
                .description("Quests accepted")
                .attribute("region", "Where it was accepted")
                .attributes(&["level"]),
            MetricDecl::counter("quest.cleared"),
            MetricDecl::gauge("shop.stock"),
        ],
    )
    .unwrap();
    let src = "use std::metrics\nlabel start {\n  @metrics::counter(\"quest.ac\n  @metrics::counter(\"quest.accepted\", 1, map { \"region\": Str(\"e\"), \"\n  @metrics::counter(name: \"q\n  let s = \"${\n}\n";
    let path = PathBuf::from("/virtual/main.script.yomi");
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        reg,
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    ws.set_document(path.clone(), src.to_string());
    let at = |line: u32| {
        let text = src.lines().nth(line as usize).unwrap();
        Position::new(line, text.encode_utf16().count() as u32)
    };
    let labels = |items: Vec<CompletionItem>| {
        let mut v: Vec<String> = items.into_iter().map(|i| i.label).collect();
        v.sort();
        v
    };
    let values = ws.completion(&path, at(2));
    let edit = match &values[0].text_edit {
        Some(lsp_types::CompletionTextEdit::Edit(e)) => e.range,
        other => panic!("{other:?}"),
    };
    assert_eq!(edit, Range::new(Position::new(2, 21), Position::new(2, 29)));
    assert_eq!(labels(values), ["quest.accepted", "quest.cleared"]);
    assert_eq!(labels(ws.completion(&path, at(3))), ["level"]);
    assert_eq!(
        labels(ws.completion(&path, at(4))),
        ["quest.accepted", "quest.cleared"]
    );
    // Inside `${` the usual completion applies
    assert!(ws.completion(&path, at(5)).len() > 2);
    let docs: Vec<Option<String>> = ws
        .completion(&path, at(2))
        .into_iter()
        .map(|i| match i.documentation {
            Some(Documentation::MarkupContent(m)) => Some(m.value),
            _ => None,
        })
        .collect();
    assert_eq!(
        docs,
        [
            Some("`counter` · `{quest}`\n\nQuests accepted".to_string()),
            Some("`counter`".to_string())
        ]
    );
    let mut hover = |line: u32, col: u32| match ws.hover(&path, Position::new(line, col)) {
        Some(Hover {
            contents: HoverContents::Markup(m),
            ..
        }) => m.value,
        other => panic!("{other:?}"),
    };
    let name = hover(3, 23);
    assert!(name.contains("quest.accepted"), "{name}");
    assert!(name.contains("Quests accepted"), "{name}");
    let key = hover(3, 51);
    assert!(key.contains("region"), "{key}");
    assert!(key.contains("Where it was accepted"), "{key}");
}

#[expect(clippy::mutable_key_type)]
fn replace_with(source: &str, action: &lsp_types::CodeAction) -> String {
    let changes = action.edit.as_ref().unwrap().changes.as_ref().unwrap();
    let [e] = changes.values().flatten().collect::<Vec<_>>()[..] else {
        panic!("one edit: {action:?}");
    };
    assert_eq!(e.range.start.line, e.range.end.line);
    let mut lines: Vec<String> = source.split('\n').map(str::to_string).collect();
    let line = &mut lines[e.range.start.line as usize];
    let chars: Vec<char> = line.chars().collect();
    let (from, to) = (
        e.range.start.character as usize,
        e.range.end.character as usize,
    );
    *line = chars[..from]
        .iter()
        .chain(e.new_text.chars().collect::<Vec<_>>().iter())
        .chain(chars[to..].iter())
        .collect();
    lines.join("\n")
}

#[test]
fn misspelled_metric_names_and_attributes_get_quick_fixes() {
    use yomi_std::metrics::{self, MetricDecl};
    let mut reg = crate::session::registry();
    metrics::declare(
        &mut reg,
        &[MetricDecl::counter("quest.accepted").attributes(&["region"])],
    )
    .unwrap();
    let path = PathBuf::from("/virtual/main.script.yomi");
    let mut ws = Workspace::new(
        Some(PathBuf::from("/virtual")),
        reg,
        std::sync::Arc::new(Localizer::from_env(&crate::LOCALES, Some("en"))),
        crate::project::Lints::default(),
        false,
    );
    let mut src = "use std::metrics\nlabel start {\n  @metrics::counter(\"quest.acepted\")\n  @metrics::counter(\"quest.accepted\", 1, map { \"regon\": Str(\"east\") })\n  end\n}\n".to_string();
    for (code, from, to) in [("value_not_allowed", 20, 35), ("key_not_allowed", 47, 54)] {
        ws.set_document(path.clone(), src.clone());
        let diags = ws.diagnostics().remove(0).1;
        let d = diags
            .iter()
            .find(|d| d.code == Some(NumberOrString::String(code.into())))
            .unwrap_or_else(|| panic!("{code}: {diags:?}"));
        assert_eq!((d.range.start.character, d.range.end.character), (from, to));
        let actions = ws.code_actions(&path, std::slice::from_ref(d));
        let [fix] = &actions[..] else {
            panic!("{actions:?}");
        };
        assert_eq!(fix.kind, Some(lsp_types::CodeActionKind::QUICKFIX));
        assert_eq!(fix.is_preferred, Some(true));
        src = replace_with(&src, fix);
    }
    assert!(src.contains("map { \"region\""), "{src}");
    ws.set_document(path, src);
    assert!(ws.diagnostics().remove(0).1.is_empty());
}

#[test]
fn quick_fixes_replace_names_even_with_other_errors() {
    let src = "label start {\n  let count = 1\n  let n = cont + 1\n  jump nowhere\n}\n";
    let (mut ws, path) = workspace_with(src);
    let diags = ws.diagnostics().remove(0).1;
    let d = diags
        .iter()
        .find(|d| d.code == Some(NumberOrString::String("unknown_name".into())))
        .unwrap_or_else(|| panic!("{diags:?}"));
    let actions = ws.code_actions(&path, std::slice::from_ref(d));
    let fix = actions.first().expect("a quick fix");
    assert!(fix.title.contains("count"), "{}", fix.title);
    assert!(replace_with(src, fix).contains("let n = count + 1"));
}

#[test]
fn diagnostics_without_suggestions_get_no_replacement() {
    let src = "label start {\n  let n = zzzzzz + 1\n}\n";
    let (mut ws, path) = workspace_with(src);
    let diags = ws.diagnostics().remove(0).1;
    assert!(!diags.is_empty());
    assert!(ws.code_actions(&path, &diags).is_empty());
}

#[test]
fn a_misspelled_command_is_replaced_with_its_full_name() {
    let src = "use std::metrics\nlabel start {\n  @metrics::countr(\"a\")\n}\n";
    let (mut ws, path) = workspace_with(src);
    let diags = ws.diagnostics().remove(0).1;
    let d = diags
        .iter()
        .find(|d| d.code == Some(NumberOrString::String("unknown_command".into())))
        .unwrap_or_else(|| panic!("{diags:?}"));
    let actions = ws.code_actions(&path, std::slice::from_ref(d));
    let fix = actions.first().unwrap_or_else(|| panic!("{d:?}"));
    assert!(
        replace_with(src, fix).contains("@metrics::counter(\"a\")"),
        "{fix:?}"
    );
}

fn first_fix(src: &str, code: &str) -> Option<(lsp_types::Diagnostic, lsp_types::CodeAction)> {
    let (mut ws, path) = workspace_with(src);
    let diags = ws.diagnostics().remove(0).1;
    let d = diags
        .iter()
        .find(|d| d.code == Some(NumberOrString::String(code.into())))
        .unwrap_or_else(|| panic!("{code}: {diags:?}"))
        .clone();
    let fix = ws
        .code_actions(&path, std::slice::from_ref(&d))
        .into_iter()
        .next()?;
    Some((d, fix))
}

#[test]
fn old_calls_of_math_are_rewritten_into_methods() {
    for (old, new) in [
        ("math::abs_f(hp)", "hp.abs()"),
        ("math::max(a, b + 1)", "a.max(b + 1)"),
        ("math::abs(a - b)", "(a - b).abs()"),
        ("math::abs(-a)", "(-a).abs()"),
        ("math::clamp(xs[0], 0, 10)", "xs[0].clamp(0, 10)"),
        ("a.max_f(b)", "a.max(b)"),
        ("math::pi() * 2.0", "float::PI * 2.0"),
        ("math::pi_fx()", "fixed::PI"),
    ] {
        let src = format!(
            "use std::math\nlabel start {{\n  let a = 1\n  let b = 2\n  let hp = 1.5\n  let xs = [1]\n  let n = {old}\n  end\n}}\n"
        );
        let (d, fix) = first_fix(&src, "legacy_math_function").unwrap_or_else(|| panic!("{old}"));
        assert_eq!(fix.is_preferred, Some(true));
        let fixed = replace_with(&src, &fix);
        assert!(
            fixed.contains(&format!("let n = {new}\n")),
            "{old}: {fixed}"
        );
        let written = &src.lines().nth(6).unwrap()
            [d.range.start.character as usize..d.range.end.character as usize];
        assert!(old.contains(written), "{old}: {written}");
    }
}

#[test]
fn old_math_calls_spanning_lines_or_with_other_arguments_are_left() {
    let src = "use std::math\nlabel start {\n  let n = math::max(1,\n    2)\n  let m = math::abs(1, 2)\n  end\n}\n";
    let (mut ws, path) = workspace_with(src);
    let diags = ws.diagnostics().remove(0).1;
    let legacy: Vec<_> = diags
        .iter()
        .filter(|d| d.code == Some(NumberOrString::String("legacy_math_function".into())))
        .cloned()
        .collect();
    assert_eq!(legacy.len(), 2, "{diags:?}");
    assert!(ws.code_actions(&path, &legacy).is_empty());
}

#[test]
fn dotted_paths_are_rewritten_with_double_colons() {
    let src = "enum Mood {\n  Calm,\n  Angry,\n}\nlabel start {\n  let m = Mood.Calm\n  end\n}\n";
    let (d, fix) = first_fix(src, "legacy_path_dot").expect("a quick fix");
    assert_eq!(
        d.range.end.character - d.range.start.character,
        "Mood.Calm".len() as u32
    );
    assert!(replace_with(src, &fix).contains("let m = Mood::Calm"));
}
