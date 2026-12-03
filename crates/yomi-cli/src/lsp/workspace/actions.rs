//! Code actions: adding stable IDs (the quick fix of a missing ID, and all lines of a file).

use super::*;
use lsp_types::{CodeAction, CodeActionKind, WorkspaceEdit};
use yomi_core::{IdRng, Insertion, plan_ids};

/// The kind of the action that adds IDs to every line of a file without one.
pub const ASSIGN_IDS_KIND: &str = "source.assignIds";

impl Workspace {
    /// The actions at a file: for each diagnostic of a missing ID, a quick fix that adds the ID, and an action that adds IDs
    /// to all the lines of the file that can have one. Nothing when the scripts have errors other than missing IDs.
    pub fn code_actions(&mut self, path: &Path, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        self.snapshot();
        let snap = self.snapshot.as_ref().expect("作った");
        let Some(file) = snap.file_of(path).filter(|f| f.is_module()) else {
            return Vec::new();
        };
        let sources: Vec<(&str, &str)> = snap
            .files
            .iter()
            .filter(|f| f.is_module())
            .map(|f| (f.module.as_str(), f.source.as_str()))
            .collect();
        // A fixed seed from the contents: the same scripts always get the same IDs
        let seed = sources
            .iter()
            .flat_map(|(m, s)| m.bytes().chain(s.bytes()))
            .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
        let Ok(plan) = plan_ids(
            &sources,
            &self.registry,
            &File::compile_options(&snap.files),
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
