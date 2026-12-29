//! Contract files (`*.contract.yomi`) in the Language Server: diagnostics, completion, hover, definition, formatting, the
//! outline and renaming (`spec/host/06-cli/12-lsp.md`). The names are resolved against the compiled scripts of the same
//! workspace.

use std::path::{Path, PathBuf};

use lsp_types::{
    CompletionItem, CompletionItemKind, Diagnostic, DiagnosticSeverity, DocumentSymbol, Hover,
    HoverContents, Location, MarkupContent, MarkupKind, NumberOrString, Position, Range,
    SymbolKind as LspSymbolKind, TextEdit,
};
use yomi_contract::editor::{self as contract, Place, Token, TokenKind};
use yomi_core::CommandKind;
use yomi_core::tools::editor::{self, Pos, SymbolKind};

use super::text::{char_col, utf16_col};
use super::workspace::Workspace;

/// Whether the file is a contract file.
pub fn is_contract(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".contract.yomi"))
}

/// A contract file of the workspace.
pub(super) struct ContractFile {
    pub path: PathBuf,
    pub text: String,
}

impl ContractFile {
    fn line(&self, line: u32) -> &str {
        self.text
            .split('\n')
            .nth(line.saturating_sub(1) as usize)
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .unwrap_or("")
    }

    fn position(&self, line: u32, col: u32) -> Position {
        Position::new(line.saturating_sub(1), utf16_col(self.line(line), col))
    }

    fn token_range(&self, t: &Token) -> Range {
        Range::new(
            self.position(t.line, t.col),
            self.position(t.line, t.col + t.len),
        )
    }

    /// The token under an LSP position.
    fn token_at(&self, pos: Position) -> Option<Token> {
        let line = pos.line + 1;
        let col = char_col(self.line(line), pos.character);
        contract::tokens(&self.text)
            .into_iter()
            .find(|t| t.line == line && col >= t.col && col <= t.col + t.len)
    }
}

/// The edit that replaces the whole of `text` with `new`.
fn whole(text: &str, new: String) -> TextEdit {
    let last_line = text.split('\n').count() - 1;
    let last_len = text
        .rsplit('\n')
        .next()
        .map_or(0, |l| l.encode_utf16().count());
    TextEdit::new(
        Range::new(
            Position::new(0, 0),
            Position::new(last_line as u32, last_len as u32),
        ),
        new,
    )
}

fn markdown(value: String) -> Hover {
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: None,
    }
}

fn item(label: String, kind: CompletionItemKind, detail: Option<String>) -> CompletionItem {
    CompletionItem {
        label,
        kind: Some(kind),
        detail,
        ..CompletionItem::default()
    }
}

/// The keywords that can start a line at a place.
fn line_keywords(module: &Option<String>, in_label: bool) -> &'static [&'static str] {
    match (module, in_label) {
        (None, _) => &["contract"],
        (Some(_), true) => &["uses", "modifies", "requires"],
        (Some(_), false) => &[
            "invariant",
            "ensures",
            "protocol",
            "reach",
            "terminates within",
            "can always end",
            "uses",
            "modifies",
            "label",
            "input",
            "event",
        ],
    }
}

/// The command's signature as a script would call it.
fn command_signature(c: &yomi_core::CommandDecl) -> String {
    let params: Vec<String> = c
        .args
        .iter()
        .enumerate()
        .map(|(i, t)| match c.params.get(i).cloned().flatten() {
            Some(n) => format!("{n}: {}", t.name()),
            None => t.name(),
        })
        .collect();
    format!("@{}({}) -> {}", c.name, params.join(", "), c.ret.name())
}

impl Workspace {
    /// The contract file at `path`, if the workspace has it.
    fn contract(&mut self, path: &Path) -> Option<&ContractFile> {
        self.refresh_files();
        self.contracts().iter().find(|c| c.path == path)
    }

    /// Where a name of a contract file is declared in the scripts: the script's name and the range of the name.
    fn declaration_of(&mut self, t: &Token) -> Option<(String, editor::Range)> {
        if self.is_param(t) {
            return None;
        }
        let (module, kind) = match t.kind {
            TokenKind::Label => (t.module.clone()?, SymbolKind::Label),
            TokenKind::Variable => (t.module.clone()?, SymbolKind::Var),
            TokenKind::Module => {
                let start = Pos::new(1, 1);
                return Some((t.text.clone(), editor::Range { start, end: start }));
            }
            TokenKind::StopId => (t.module.clone()?, SymbolKind::Label),
            _ => return None,
        };
        let name = match t.kind {
            TokenKind::StopId => t.label.clone()?,
            _ => t.text.clone(),
        };
        self.queries_mut()
            .outline(&module)
            .into_iter()
            .find(|i| i.kind == kind && i.name == name)
            .map(|i| (module, i.range))
    }

    /// Diagnostics of the contract files: the errors of reading them and, when the scripts compile, of checking their
    /// names.
    pub(super) fn contract_diagnostics(&mut self) -> Vec<(PathBuf, Vec<Diagnostic>)> {
        self.refresh_files();
        let program = self.queries_mut().program();
        let registry = self.registry().clone();
        let loc = self.loc_arc();
        let mut out = Vec::new();
        for c in self.contracts() {
            let errors = match yomi_contract::parse(&c.text) {
                Err(errors) => errors,
                Ok(contracts) => match &program {
                    Some(p) => contracts
                        .iter()
                        .flat_map(|k| yomi_contract::validate(p, &registry, k))
                        .collect(),
                    None => Vec::new(),
                },
            };
            let items = errors
                .iter()
                .map(|e| {
                    let text = c.line(e.line);
                    let end = text.trim_end().chars().count() as u32 + 1;
                    Diagnostic {
                        range: Range::new(
                            c.position(e.line, e.col),
                            c.position(e.line, end.max(e.col)),
                        ),
                        severity: Some(DiagnosticSeverity::ERROR),
                        code: Some(NumberOrString::String(e.kind.code().into())),
                        source: Some("yomi".into()),
                        message: crate::commands::verify::contract_error_message(&loc, &e.kind),
                        ..Diagnostic::default()
                    }
                })
                .collect();
            out.push((c.path.clone(), items));
        }
        out
    }

    /// The edits that format a contract file. `None` when it cannot be read.
    pub(super) fn contract_formatting(&mut self, path: &Path) -> Option<Vec<TextEdit>> {
        let c = self.contract(path)?;
        let text = yomi_contract::format(&c.text).ok()?;
        Some(if text == c.text {
            Vec::new()
        } else {
            vec![whole(&c.text, text)]
        })
    }

    /// The contracts of a contract file and their `label` blocks.
    pub(super) fn contract_symbols(&mut self, path: &Path) -> Vec<DocumentSymbol> {
        let Some(c) = self.contract(path) else {
            return Vec::new();
        };
        #[expect(
            deprecated,
            reason = "lsp-types の構造体は、非推奨の `deprecated` フィールドも書かないと作れない（`tags` を使う）"
        )]
        fn symbol(
            c: &ContractFile,
            o: &contract::Outline,
            kind: LspSymbolKind,
            children: Option<Vec<DocumentSymbol>>,
        ) -> DocumentSymbol {
            let name_end = o.col + o.name.chars().count() as u32;
            let end = c.position(o.end_line, c.line(o.end_line).chars().count() as u32 + 1);
            DocumentSymbol {
                name: o.name.clone(),
                detail: None,
                kind,
                tags: None,
                deprecated: None,
                range: Range::new(c.position(o.line, 1), end),
                selection_range: Range::new(
                    c.position(o.line, o.col),
                    c.position(o.line, name_end),
                ),
                children,
            }
        }
        contract::outline(&c.text)
            .iter()
            .map(|o| {
                let children = o
                    .children
                    .iter()
                    .map(|l| symbol(c, l, LspSymbolKind::NAMESPACE, None))
                    .collect();
                symbol(c, o, LspSymbolKind::OBJECT, Some(children))
            })
            .collect()
    }

    /// The declaration of the name at a position of a contract file.
    pub(super) fn contract_definition(&mut self, path: &Path, pos: Position) -> Option<Location> {
        let t = self.contract(path)?.token_at(pos)?;
        let (source, range) = self.declaration_of(&t)?;
        self.location_of(&source, range)
    }

    /// The description of the name or keyword at a position of a contract file.
    pub(super) fn contract_hover(&mut self, path: &Path, pos: Position) -> Option<Hover> {
        let t = self.contract(path)?.token_at(pos)?;
        match t.kind {
            TokenKind::Keyword => {
                let key = format!("lsp-contract-keyword-{}", t.text);
                let loc = self.loc_arc();
                let text = loc.get(&key, None)?;
                Some(markdown(format!("`{}`\n\n{text}", t.text)))
            }
            TokenKind::Command => {
                let registry = self.registry();
                let c = registry.commands().into_iter().find(|c| c.name == t.text)?;
                let mut value = format!("```yomi\n{}\n```", command_signature(&c));
                if let Some(doc) = &c.doc {
                    value.push_str(&format!("\n\n{doc}"));
                }
                Some(markdown(value))
            }
            TokenKind::Contract => None,
            _ => {
                let (source, range) = self.declaration_of(&t)?;
                let value = self.queries_mut().hover(&source, range.start)?;
                Some(markdown(value))
            }
        }
    }

    /// Completion candidates at a position of a contract file.
    pub(super) fn contract_completion(
        &mut self,
        path: &Path,
        pos: Position,
    ) -> Vec<CompletionItem> {
        let Some(c) = self.contract(path) else {
            return Vec::new();
        };
        let line = pos.line + 1;
        let col = char_col(c.line(line), pos.character);
        let place = contract::place_at(&c.text, line, col);
        match place {
            Place::LineStart { module, in_label } => line_keywords(&module, in_label)
                .iter()
                .map(|k| item(k.to_string(), CompletionItemKind::KEYWORD, None))
                .collect(),
            Place::Module => self
                .script_modules()
                .into_iter()
                .map(|m| item(m, CompletionItemKind::MODULE, None))
                .collect(),
            Place::Label { module } => self
                .outline_of(&module, SymbolKind::Label)
                .into_iter()
                .map(|(n, d)| item(n, CompletionItemKind::MODULE, Some(d)))
                .collect(),
            Place::StopId { module, label } => {
                let Some(p) = self.queries_mut().program() else {
                    return Vec::new();
                };
                let mut ids: Vec<String> = yomi_core::tools::explore::stop_names(&p)
                    .into_iter()
                    .filter_map(|s| {
                        s.strip_prefix(&format!("{module}::{label}#"))
                            .map(str::to_string)
                    })
                    .collect();
                ids.sort();
                ids.dedup();
                ids.into_iter()
                    .map(|i| item(i, CompletionItemKind::CONSTANT, None))
                    .collect()
            }
            Place::Command { stop_only } => self
                .registry()
                .commands()
                .into_iter()
                .filter(|c| !stop_only || c.kind == CommandKind::Stop)
                .map(|c| {
                    let detail = command_signature(&c);
                    item(c.name, CompletionItemKind::FUNCTION, Some(detail))
                })
                .collect(),
            Place::Variable { module } => self
                .outline_of(&module, SymbolKind::Var)
                .into_iter()
                .filter(|(_, d)| !d.starts_with("const "))
                .map(|(n, d)| item(n, CompletionItemKind::VARIABLE, Some(d)))
                .collect(),
            Place::Expression { module, label } => {
                let mut items: Vec<CompletionItem> = self
                    .outline_of(&module, SymbolKind::Var)
                    .into_iter()
                    .map(|(n, d)| item(n, CompletionItemKind::VARIABLE, Some(d)))
                    .chain(
                        self.outline_of(&module, SymbolKind::Fn)
                            .into_iter()
                            .map(|(n, d)| item(n, CompletionItemKind::FUNCTION, Some(d))),
                    )
                    .collect();
                if let Some(label) = label
                    && let Some(p) = self.queries_mut().program()
                {
                    for u in p.units() {
                        if u.module == module && u.name == label {
                            items.extend(u.params.iter().map(|a| {
                                item(
                                    a.name.clone(),
                                    CompletionItemKind::VARIABLE,
                                    Some(a.ty.clone()),
                                )
                            }));
                        }
                    }
                }
                items
            }
            _ => Vec::new(),
        }
    }

    /// The top-level declarations of a kind in a module: names and their lines.
    fn outline_of(&mut self, module: &str, kind: SymbolKind) -> Vec<(String, String)> {
        self.queries_mut()
            .outline(module)
            .into_iter()
            .filter(|i| i.kind == kind)
            .map(|i| (i.name, i.detail))
            .collect()
    }

    /// The edits in the contract files for renaming the label or module variable declared at `range` of the script
    /// `source` to `new_name`.
    pub(super) fn contract_rename_edits(
        &mut self,
        source: &str,
        range: editor::Range,
        new_name: &str,
    ) -> Vec<(PathBuf, TextEdit)> {
        let Some(kind) = self
            .queries_mut()
            .outline(source)
            .into_iter()
            .find(|i| i.range == range)
            .map(|i| (i.kind, i.name))
        else {
            return Vec::new();
        };
        let (kind, old) = match kind {
            (SymbolKind::Label, n) => (TokenKind::Label, n),
            (SymbolKind::Var, n) => (TokenKind::Variable, n),
            _ => return Vec::new(),
        };
        self.refresh_files();
        let mut found = Vec::new();
        for c in self.contracts() {
            for t in contract::tokens(&c.text) {
                if t.kind == kind && t.text == old && t.module.as_deref() == Some(source) {
                    found.push((c.path.clone(), c.token_range(&t), t));
                }
            }
        }
        found
            .into_iter()
            .filter(|(_, _, t)| !self.is_param(t))
            .map(|(p, r, _)| (p, TextEdit::new(r, new_name.to_string())))
            .collect()
    }

    /// Whether a variable of a `requires` line is a parameter of its label.
    fn is_param(&mut self, t: &Token) -> bool {
        let (Some(module), Some(label)) = (&t.module, &t.label) else {
            return false;
        };
        let Some(p) = self.queries_mut().program() else {
            return false;
        };
        p.units().iter().any(|u| {
            &u.module == module && &u.name == label && u.params.iter().any(|a| a.name == t.text)
        })
    }

    /// The declaration in the scripts of the name at a position of a contract file (for renaming from a contract file).
    pub(super) fn contract_target(
        &mut self,
        path: &Path,
        pos: Position,
    ) -> Option<(String, Pos, Range)> {
        let c = self.contract(path)?;
        let t = c.token_at(pos)?;
        if !matches!(t.kind, TokenKind::Label | TokenKind::Variable) {
            return None;
        }
        let range = c.token_range(&t);
        if self.is_param(&t) {
            return None;
        }
        let (source, r) = self.declaration_of(&t)?;
        Some((source, r.start, range))
    }

    /// The location of a range of a script.
    fn location_of(&self, source: &str, range: editor::Range) -> Option<Location> {
        let l = editor::Location {
            source: source.to_string(),
            range,
        };
        self.location_pub(&l)
    }
}

#[cfg(test)]
mod tests;
