//! Code actions: replacing a name with a suggestion of its diagnostic, and adding stable IDs (the quick fix of a missing
//! ID, and all lines of a file).

use super::calls::scan_calls;
use super::*;
use lsp_types::{CodeAction, CodeActionKind, WorkspaceEdit};
use yomi_core::{DiagCode, IdRng, Insertion, plan_ids};

/// The kind of the action that adds IDs to every line of a file without one.
pub const ASSIGN_IDS_KIND: &str = "source.assignIds";

impl Workspace {
    /// The actions at a file: for each diagnostic with suggestions, a quick fix per suggestion that replaces the written
    /// name with it; for each diagnostic of a missing ID, a quick fix that adds the ID, and an action that adds IDs to all
    /// the lines of the file that can have one. The ID actions are left out while the scripts have errors other than
    /// missing IDs.
    pub fn code_actions(&mut self, path: &Path, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        let mut out = self.suggestion_fixes(path, diagnostics);
        out.extend(self.id_actions(path, diagnostics));
        out
    }

    fn suggestion_fixes(&mut self, path: &Path, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        let compiled = self.compiler_diagnostics();
        let snap = self.snapshot.as_ref().expect("作った");
        let Some(file) = snap.file_of(path) else {
            return Vec::new();
        };
        let Some(uri) = path_to_uri(&file.path) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for d in diagnostics {
            let Some(NumberOrString::String(code)) = &d.code else {
                continue;
            };
            let found = compiled.iter().find_map(|c| {
                if c.module != file.module || c.code.as_str() != code {
                    return None;
                }
                let text = file.line(c.line);
                let w = written_at(text, c)?;
                let at = Position::new(c.line - 1, utf16_col(text, w.shown.0));
                (at == d.range.start).then_some((c, text, w))
            });
            let Some((c, text, w)) = found else {
                continue;
            };
            let range = |from: u32, to: u32| {
                Range::new(
                    Position::new(c.line - 1, utf16_col(text, from)),
                    Position::new(c.line - 1, utf16_col(text, to)),
                )
            };
            let replacements: Vec<(Range, String)> = match c.code {
                DiagCode::LegacyPathDot => c
                    .arg_str("suggestion")
                    .map(|s| (range(w.name.0, w.name.1), s.to_string()))
                    .into_iter()
                    .collect(),
                DiagCode::LegacyMathFunction => c
                    .arg_str("suggestion")
                    .and_then(|s| legacy_math_rewrite(text, w, s))
                    .map(|(from, to, s)| (range(from, to), s))
                    .into_iter()
                    .collect(),
                _ => c
                    .arg_list("suggestions")
                    .unwrap_or_default()
                    .iter()
                    .map(|s| (range(w.name.0, w.name.1), s.clone()))
                    .collect(),
            };
            for (i, (range, s)) in replacements.into_iter().enumerate() {
                let mut args = lingokit::FluentArgs::new();
                args.set("name", s.clone());
                out.push(CodeAction {
                    title: self.loc.fmt("lsp-action-replace", Some(&args)),
                    kind: Some(CodeActionKind::QUICKFIX),
                    diagnostics: Some(vec![d.clone()]),
                    edit: Some(WorkspaceEdit {
                        changes: Some(
                            [(uri.clone(), vec![TextEdit::new(range, s)])]
                                .into_iter()
                                .collect(),
                        ),
                        ..WorkspaceEdit::default()
                    }),
                    is_preferred: Some(i == 0),
                    ..CodeAction::default()
                });
            }
        }
        out
    }

    fn id_actions(&mut self, path: &Path, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        self.snapshot();
        let snap = self.snapshot.as_ref().expect("作った");
        let Some(file) = snap.file_of(path).filter(|f| f.is_module()) else {
            return Vec::new();
        };
        let sources = File::sources(&snap.files);
        // A fixed seed from the contents of the modules: the same scripts always get the same IDs
        let seed = sources
            .iter()
            .filter(|s| s.kind.is_module())
            .flat_map(|s| s.name.bytes().chain(s.text.bytes()))
            .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
        let Ok(plan) = plan_ids(
            &sources,
            &self.registry,
            &CompileOptions::default(),
            &mut IdRng::new(seed),
        ) else {
            return Vec::new();
        };
        let mine: Vec<&Insertion> = plan.iter().filter(|i| i.module == file.module).collect();
        if mine.is_empty() {
            return Vec::new();
        }
        let edit_of = |insertions: &[&Insertion]| -> Option<WorkspaceEdit> {
            let edits = insertions
                .iter()
                .map(|i| {
                    let line = i.line.saturating_sub(1);
                    let at = Position::new(line, utf16_col(file.line(i.line), i.col));
                    TextEdit::new(Range::new(at, at), i.text.clone())
                })
                .collect();
            Some(WorkspaceEdit {
                changes: Some([(path_to_uri(&file.path)?, edits)].into_iter().collect()),
                ..WorkspaceEdit::default()
            })
        };
        let mut out = Vec::new();
        for d in diagnostics {
            let missing = matches!(
                &d.code,
                Some(NumberOrString::String(c)) if c == "once_without_id" || c == "missing_text_id"
            );
            if !missing {
                continue;
            }
            let line = d.range.start.line + 1;
            let here: Vec<&Insertion> = mine.iter().copied().filter(|i| i.line == line).collect();
            if let Some(edit) = (!here.is_empty()).then(|| edit_of(&here)).flatten() {
                out.push(CodeAction {
                    title: self.loc.fmt("lsp-action-add-id", None),
                    kind: Some(CodeActionKind::QUICKFIX),
                    diagnostics: Some(vec![d.clone()]),
                    edit: Some(edit),
                    is_preferred: Some(true),
                    ..CodeAction::default()
                });
            }
        }
        if let Some(edit) = edit_of(&mine) {
            let mut args = lingokit::FluentArgs::new();
            args.set("count", mine.len() as i64);
            out.push(CodeAction {
                title: self.loc.fmt("lsp-action-add-all-ids", Some(&args)),
                kind: Some(CodeActionKind::new(ASSIGN_IDS_KIND)),
                edit: Some(edit),
                ..CodeAction::default()
            });
        }
        out
    }
}

/// The rewrite of an old function of `math` into the new form `suggestion` (such as `a.min(b)`): the character columns
/// (1-based, end exclusive) to replace on `line` and the new text. A call `math::old(a, b)` becomes `a.new(b)`, with the
/// first argument in `( )` unless it is simple; a method call `x.old()` only has its name replaced. `None` for a call
/// that does not end on the line or whose argument count differs from the new form.
fn legacy_math_rewrite(line: &str, w: Written, suggestion: &str) -> Option<(u32, u32, String)> {
    let (_, method) = suggestion.split_once('.')?;
    let (method, params) = method.split_once('(')?;
    let params = params.strip_suffix(')')?;
    let wanted = 1 + params.split(',').filter(|p| !p.trim().is_empty()).count();
    let chars: Vec<char> = line.chars().collect();
    let (from, to) = (w.name.0 as usize - 1, w.name.1 as usize - 1);
    if !chars[from..to].contains(&':') {
        return Some((w.name.0, w.name.1, method.to_string()));
    }
    let start = if from > 0 && chars[from - 1] == '@' {
        from - 1
    } else {
        from
    };
    let lines = [chars.clone()];
    let (calls, _) = scan_calls(&lines, &|callee| {
        callee == chars[start..to].iter().collect::<String>()
    });
    let call = calls.into_iter().find(|c| c.open == (0, to))?;
    let (_, close) = call.close?;
    if call.args.len() != wanted {
        return None;
    }
    let arg = |&((_, a), (_, b)): &((usize, usize), (usize, usize))| {
        chars[a..b].iter().collect::<String>()
    };
    let first = arg(&call.args[0]);
    let receiver = if is_simple_receiver(&first) {
        first
    } else {
        format!("({first})")
    };
    let rest: Vec<String> = call.args[1..].iter().map(arg).collect();
    Some((
        start as u32 + 1,
        close as u32 + 2,
        format!("{receiver}.{method}({})", rest.join(", ")),
    ))
}

/// Whether an expression can take `.method()` without `( )`: names, paths, non-negative number literals and string
/// literals, followed by calls and indexing.
fn is_simple_receiver(expr: &str) -> bool {
    let chars: Vec<char> = expr.chars().collect();
    let Some(&first) = chars.first() else {
        return false;
    };
    if first == '-' {
        return false;
    }
    let mut depth = 0usize;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                if i >= chars.len() {
                    return false;
                }
            }
            '(' | '[' => depth += 1,
            ')' | ']' => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return false,
            },
            c if depth == 0 && !(is_name_char(c) || c == '.' || c == ':') => return false,
            _ => {}
        }
        i += 1;
    }
    depth == 0
}
