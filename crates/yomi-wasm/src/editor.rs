//! The queries for editors (completion, hover, signatures, definitions, renaming, code actions) on `Yomi`.

use serde_json::{Value as Json, json};
use wasm_bindgen::prelude::*;
use yomi_core::tools::editor::{
    CodeAction, CodeActionKind, CompletionItem, Edit, InlayHint, InlayHintKind, Location,
    OutlineItem, Pos, Range,
};

use crate::{Sources, Yomi, diagnostic_json, error, to_js};

/// The name of a kind for JavaScript: its Rust name with a lowercase first letter (`Fn` → `fn`, `AddId` → `addId`).
pub(super) fn kind_name(kind: &impl std::fmt::Debug) -> String {
    let name = format!("{kind:?}");
    let name = name.split([' ', '{']).next().unwrap_or_default();
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_lowercase().chain(chars).collect())
        .unwrap_or_default()
}

fn pos_json(p: Pos) -> Json {
    json!({ "line": p.line, "col": p.col })
}

pub(super) fn range_json(r: Range) -> Json {
    json!({ "start": pos_json(r.start), "end": pos_json(r.end) })
}

fn location_json(l: &Location) -> Json {
    json!({ "source": l.source, "range": range_json(l.range) })
}

fn edits_json(edits: &[Edit]) -> Json {
    edits
        .iter()
        .map(|e| json!({ "source": e.source, "range": range_json(e.range), "text": e.text }))
        .collect()
}

fn completion_json(c: &CompletionItem) -> Json {
    json!({
        "label": c.label,
        "kind": kind_name(&c.kind),
        "detail": c.detail,
        "documentation": c.documentation,
        "replace": c.replace.map(range_json),
    })
}

pub(super) fn hint_json(h: &InlayHint) -> Json {
    let kind = match h.kind {
        InlayHintKind::Parameter => "parameter",
        InlayHintKind::Type => "type",
        _ => "rounded",
    };
    json!({ "line": h.pos.line, "col": h.pos.col, "label": h.label, "kind": kind })
}

fn outline_json(o: &OutlineItem) -> Json {
    json!({
        "name": o.name,
        "kind": kind_name(&o.kind),
        "detail": o.detail,
        "range": range_json(o.range),
        "children": o.children.iter().map(outline_json).collect::<Vec<_>>(),
    })
}

impl Yomi {
    /// Gives the sources to the editor queries (the analysis is kept when they are the same as before).
    fn editor(
        &mut self,
        sources: &JsValue,
    ) -> Result<&mut yomi_core::tools::editor::Workspace, JsValue> {
        let src = Sources::read(sources)?;
        self.editor.set_sources(&src.sources());
        Ok(&mut self.editor)
    }

    fn code_action_json(&self, a: &CodeAction, diagnostics: &[yomi_core::Diagnostic]) -> Json {
        let kind = match a.kind {
            CodeActionKind::Replace { .. } => "replace",
            CodeActionKind::Fix { .. } => "fix",
            CodeActionKind::AddId => "addId",
            CodeActionKind::AddMissingArms { .. } => "addMissingArms",
            CodeActionKind::Dialect { .. } => "dialect",
            _ => "addAllIds",
        };
        json!({
            "title": self.messages.code_action(&a.kind),
            "kind": kind,
            "diagnostic": a.diagnostic.map(|i| diagnostic_json(&self.messages, &diagnostics[i])),
            "edits": edits_json(&a.edits),
            "preferred": a.preferred,
        })
    }
}

#[wasm_bindgen]
impl Yomi {
    /// Completion candidates at a position (1-based line and character column) of the source `name`.
    pub fn complete(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
    ) -> Result<JsValue, JsValue> {
        let items = self.editor(&sources)?.completion(name, Pos::new(line, col));
        Ok(to_js(&items.iter().map(completion_json).collect()))
    }

    /// The description (Markdown) of the name at a position, or `null`.
    pub fn hover(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
    ) -> Result<Option<String>, JsValue> {
        Ok(self.editor(&sources)?.hover(name, Pos::new(line, col)))
    }

    /// The signature of the call being written at a position, or `null`.
    #[wasm_bindgen(js_name = signatureHelp)]
    pub fn signature_help(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
    ) -> Result<JsValue, JsValue> {
        let sig = self
            .editor(&sources)?
            .signature_help(name, Pos::new(line, col));
        Ok(to_js(&sig.map_or(Json::Null, |s| {
            json!({ "label": s.label, "documentation": s.documentation, "params": s.params, "active": s.active })
        })))
    }

    /// The inlay hints of the lines `fromLine..=toLine` (1-based).
    #[wasm_bindgen(js_name = inlayHints)]
    pub fn inlay_hints(
        &mut self,
        sources: JsValue,
        name: &str,
        from_line: u32,
        to_line: u32,
    ) -> Result<JsValue, JsValue> {
        let hints = self
            .editor(&sources)?
            .inlay_hints(name, from_line..=to_line);
        Ok(to_js(&hints.iter().map(hint_json).collect()))
    }

    /// The declaration of the name at a position, or `null`.
    pub fn definition(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
    ) -> Result<JsValue, JsValue> {
        let l = self.editor(&sources)?.definition(name, Pos::new(line, col));
        Ok(to_js(&l.as_ref().map_or(Json::Null, location_json)))
    }

    /// Where the name at a position is used (with `includeDeclaration`, its declaration too).
    pub fn references(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
        include_declaration: Option<bool>,
    ) -> Result<JsValue, JsValue> {
        let found = self.editor(&sources)?.references(
            name,
            Pos::new(line, col),
            include_declaration.unwrap_or(false),
        );
        Ok(to_js(&found.iter().map(location_json).collect()))
    }

    /// The range of the name at a position that can be renamed, or `null`.
    #[wasm_bindgen(js_name = prepareRename)]
    pub fn prepare_rename(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
    ) -> Result<JsValue, JsValue> {
        let r = self
            .editor(&sources)?
            .prepare_rename(name, Pos::new(line, col));
        Ok(to_js(&r.map_or(Json::Null, range_json)))
    }

    /// The edits that rename the name at a position. Throws a `YomiError` (`rename`) if it cannot be renamed.
    pub fn rename(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
        new_name: &str,
    ) -> Result<JsValue, JsValue> {
        match self
            .editor(&sources)?
            .rename(name, Pos::new(line, col), new_name)
        {
            Ok(edits) => Ok(to_js(&edits_json(&edits))),
            Err(e) => Err(error("rename", &self.messages.rename_error(&e), &[])),
        }
    }

    /// The declaration and uses of the name at a position, within the same source.
    pub fn highlights(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
    ) -> Result<JsValue, JsValue> {
        let ranges = self.editor(&sources)?.highlights(name, Pos::new(line, col));
        Ok(to_js(&ranges.into_iter().map(range_json).collect()))
    }

    /// The tree of declarations of the source `name`.
    pub fn outline(&mut self, sources: JsValue, name: &str) -> Result<JsValue, JsValue> {
        let items = self.editor(&sources)?.outline(name);
        Ok(to_js(&items.iter().map(outline_json).collect()))
    }

    /// The top-level declarations whose names contain `query` (case-insensitive).
    #[wasm_bindgen(js_name = workspaceSymbols)]
    pub fn workspace_symbols(&mut self, sources: JsValue, query: &str) -> Result<JsValue, JsValue> {
        let found = self.editor(&sources)?.workspace_symbols(query);
        Ok(to_js(
            &found
                .iter()
                .map(|s| json!({ "name": s.name, "kind": kind_name(&s.kind), "location": location_json(&s.location) }))
                .collect(),
        ))
    }

    /// The fixes for the diagnostics of the source `name`, and the edits that add stable IDs.
    #[wasm_bindgen(js_name = codeActions)]
    pub fn code_actions(&mut self, sources: JsValue, name: &str) -> Result<JsValue, JsValue> {
        let editor = self.editor(&sources)?;
        let diagnostics = editor.diagnostics();
        let actions = editor.code_actions(name, &diagnostics);
        Ok(to_js(
            &actions
                .iter()
                .map(|a| self.code_action_json(a, &diagnostics))
                .collect(),
        ))
    }

    /// The rewrites that the converter's `actions` offers at a position (1-based line and character column) of the dialect
    /// file `name` (empty for other files).
    #[wasm_bindgen(js_name = dialectActions)]
    pub fn dialect_actions(
        &mut self,
        sources: JsValue,
        name: &str,
        line: u32,
        col: u32,
    ) -> Result<JsValue, JsValue> {
        let actions = self
            .editor(&sources)?
            .dialect_actions(name, Pos::new(line, col));
        Ok(to_js(
            &actions
                .iter()
                .map(|a| self.code_action_json(a, &[]))
                .collect(),
        ))
    }
}
