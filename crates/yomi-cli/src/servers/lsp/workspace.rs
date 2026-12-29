//! The workspace (the script files under the root) for the Language Server: finds the files, keeps the contents opened in
//! the editor, and converts the queries of `yomi_core::tools::editor` to LSP types and UTF-16 columns.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lingokit::Localizer;
use lsp_types::{
    CodeAction, CodeActionKind, CompletionItem, CompletionItemKind, CompletionItemTag,
    CompletionTextEdit, Diagnostic, DiagnosticSeverity, DiagnosticTag, DocumentHighlight,
    DocumentSymbol, Documentation, Hover, HoverContents, InlayHint, InlayHintKind, InlayHintLabel,
    Location, MarkupContent, MarkupKind, NumberOrString, ParameterInformation, ParameterLabel,
    Position, Range, SignatureHelp, SignatureInformation, SymbolInformation,
    SymbolKind as LspSymbolKind, TextEdit, Uri, WorkspaceEdit,
};
use yomi_core::tools::editor::SymbolKind;
use yomi_core::tools::editor::{self, Pos};
use yomi_core::{DiagCode, Registry, Severity};

use super::contracts::{ContractFile, is_contract};
use super::text::{char_col, utf16_col};
use super::uri::path_to_uri;
use crate::diag::{diagnostic_message, messages};
use crate::modules::{module_name, scripts_under};
use crate::project::Lints;

/// The kind of the action that adds IDs to every line of a file without one.
pub const ASSIGN_IDS_KIND: &str = "source.assignIds";

/// One script file.
struct File {
    path: PathBuf,
    /// The name of the file as an input of the compiler (the module, or for the inputs of save migration the path
    /// relative to the root, such as `schema/v2.schema.yomi`).
    name: String,
    /// The module name that diagnostics give the file (`migrations`, `schema/v2`, or the module).
    diag_module: String,
    kind: yomi_core::SourceKind,
    /// The dialect's name for a file in a dialect.
    dialect: Option<String>,
    text: String,
}

impl File {
    fn new(path: PathBuf, root: &Path, text: String) -> File {
        let s = crate::modules::SourceFile {
            module: module_name(&path, root),
            path: path.display().to_string(),
            source: String::new(),
            kind: Default::default(),
            dialect: None,
            package: None,
        };
        let (kind, dialect) = crate::modules::file_kind(&path).unwrap_or_default();
        let s = crate::modules::SourceFile { kind, dialect, ..s };
        let (name, kind) = if s.is_migrations() {
            (s.relative_path(), yomi_core::SourceKind::Migrations)
        } else if s.is_frozen_schema() {
            (s.relative_path(), yomi_core::SourceKind::Schema)
        } else {
            (s.module.clone(), s.kind)
        };
        File {
            diag_module: s.diag_module(),
            name,
            kind,
            dialect: s.dialect.clone(),
            path,
            text,
        }
    }

    fn line(&self, line: u32) -> &str {
        self.text
            .split('\n')
            .nth(line.saturating_sub(1) as usize)
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .unwrap_or("")
    }

    fn pos(&self, p: Position) -> Pos {
        let line = p.line + 1;
        Pos::new(line, char_col(self.line(line), p.character))
    }

    fn position(&self, p: Pos) -> Position {
        Position::new(
            p.line.saturating_sub(1),
            utf16_col(self.line(p.line), p.col),
        )
    }

    fn range(&self, r: editor::Range) -> Range {
        Range::new(self.position(r.start), self.position(r.end))
    }
}

/// The semantic token types of dialect files, in the order `semantic_tokens` numbers them.
pub const SEMANTIC_TOKEN_TYPES: [&str; 6] = [
    "keyword", "variable", "string", "number", "operator", "comment",
];

/// The workspace.
pub struct Workspace {
    root: Option<PathBuf>,
    loc: Arc<Localizer>,
    lints: Lints,
    /// Whether files that belong to a `yomi.toml` are left out (for the files outside every project).
    outside_projects: bool,
    docs: BTreeMap<PathBuf, String>,
    /// The files as last given to `editor`; `None` when they must be found again.
    files: Option<Vec<File>>,
    queries: editor::Workspace,
    /// The dependencies of the project (and whether its own modules are named under its name).
    deps: Option<crate::deps::Loaded>,
    /// The registry the scripts are compiled with (for the commands named in contract files).
    registry: Registry,
    /// The contract files under the root, and those opened in the editor.
    contracts: Vec<ContractFile>,
}

impl Workspace {
    /// A new workspace. `root` is the base for module names (if absent, the directory of the first file opened).
    pub fn new(
        root: Option<PathBuf>,
        mut registry: Registry,
        loc: Arc<Localizer>,
        lints: Lints,
        outside_projects: bool,
    ) -> Self {
        crate::diag::localize(&loc, &mut registry);
        Workspace {
            root,
            loc,
            lints,
            outside_projects,
            docs: BTreeMap::new(),
            files: None,
            queries: editor::Workspace::new(registry.clone()),
            deps: None,
            registry,
            contracts: Vec::new(),
        }
    }

    /// Sets the dependencies of the project.
    pub fn set_dependencies(&mut self, deps: Option<crate::deps::Loaded>) {
        self.deps = deps;
        self.files = None;
    }

    /// Sets the dialects of the project (dialect name, converter module).
    pub fn set_dialects(&mut self, dialects: &[(String, String)]) {
        let options = crate::project::options_with(dialects);
        let options = match &self.deps {
            Some(deps) => crate::project::with_packages(options, deps),
            None => options,
        };
        self.queries.set_options(options);
        self.files = None;
    }

    /// Records the contents of a file opened or changed in the editor.
    pub fn set_document(&mut self, path: PathBuf, text: String) {
        self.docs.insert(path, text);
        self.files = None;
    }

    /// A file closed in the editor (from then on, the contents on disk are used).
    pub fn close_document(&mut self, path: &Path) {
        self.docs.remove(path);
        self.files = None;
    }

    /// Notifies that a file on disk changed.
    pub fn invalidate(&mut self) {
        self.files = None;
    }

    fn refresh(&mut self) {
        if self.files.is_some() {
            return;
        }
        if self.root.is_none() {
            self.root = self
                .docs
                .keys()
                .next()
                .and_then(|p| p.parent().map(Path::to_path_buf));
        }
        let mut paths: Vec<PathBuf> = match &self.root {
            Some(root) => scripts_under(root).unwrap_or_default(),
            None => Vec::new(),
        };
        if self.outside_projects {
            let mut found: HashMap<PathBuf, bool> = HashMap::new();
            paths.retain(|p| {
                let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
                !*found
                    .entry(dir)
                    .or_insert_with_key(|d| crate::project::find(d).is_some())
            });
        }
        for p in self.docs.keys() {
            if !is_contract(p) && !paths.contains(p) {
                paths.push(p.clone());
            }
        }
        paths.sort();
        let root = self.root.clone().unwrap_or_default();
        let mut files: Vec<File> = paths
            .into_iter()
            .filter_map(|path| {
                let text = match self.docs.get(&path) {
                    Some(s) => s.clone(),
                    None => std::fs::read_to_string(&path).ok()?,
                };
                Some(File::new(path, &root, text))
            })
            .collect();
        if let Some(deps) = &self.deps {
            if deps.root_lib {
                for f in &mut files {
                    if f.kind.is_module() {
                        f.name = format!("{}::{}", deps.root_name, f.name);
                        f.diag_module = f.name.clone();
                    }
                }
            }
            for d in &deps.files {
                let path = PathBuf::from(&d.path);
                let text = self
                    .docs
                    .get(&path)
                    .cloned()
                    .unwrap_or_else(|| d.source.clone());
                files.push(File {
                    path,
                    name: d.module.clone(),
                    diag_module: d.module.clone(),
                    kind: d.kind,
                    dialect: d.dialect.clone(),
                    text,
                });
            }
        }
        let sources: Vec<yomi_core::Source<'_>> = files
            .iter()
            .map(|f| match &f.dialect {
                Some(d) => yomi_core::Source::dialect(f.name.as_str(), d.as_str(), &f.text),
                None => yomi_core::Source::new(f.kind, f.name.as_str(), &f.text),
            })
            .collect();
        self.queries.set_sources(&sources);
        self.files = Some(files);
        let mut contract_paths = Vec::new();
        if let Some(root) = &self.root {
            crate::commands::verify::contract_files(root, None, &mut contract_paths);
        }
        for p in self.docs.keys() {
            if is_contract(p) && !contract_paths.contains(p) {
                contract_paths.push(p.clone());
            }
        }
        contract_paths.sort();
        self.contracts = contract_paths
            .into_iter()
            .filter_map(|path| {
                let text = match self.docs.get(&path) {
                    Some(s) => s.clone(),
                    None => std::fs::read_to_string(&path).ok()?,
                };
                Some(ContractFile { path, text })
            })
            .collect();
    }

    pub(super) fn refresh_files(&mut self) {
        self.refresh();
    }

    pub(super) fn contracts(&self) -> &[ContractFile] {
        &self.contracts
    }

    pub(super) fn queries_mut(&mut self) -> &mut editor::Workspace {
        &mut self.queries
    }

    pub(super) fn registry(&self) -> &Registry {
        &self.registry
    }

    pub(super) fn loc_arc(&self) -> Arc<Localizer> {
        self.loc.clone()
    }

    /// The modules of the scripts (for `for` in contract files).
    pub(super) fn script_modules(&mut self) -> Vec<String> {
        self.refresh();
        self.files()
            .iter()
            .filter(|f| f.kind.is_module())
            .map(|f| f.name.clone())
            .collect()
    }

    pub(super) fn location_pub(&self, l: &editor::Location) -> Option<Location> {
        self.location(l)
    }

    fn files(&self) -> &[File] {
        self.files.as_deref().unwrap_or_default()
    }

    /// The file at `path`, its name and the position in characters.
    fn at(&mut self, path: &Path, pos: Position) -> Option<(String, Pos)> {
        self.refresh();
        let file = self.files().iter().find(|f| f.path == path)?;
        Some((file.name.clone(), file.pos(pos)))
    }

    fn file_named(&self, name: &str) -> Option<&File> {
        self.files().iter().find(|f| f.name == name)
    }

    fn location(&self, l: &editor::Location) -> Option<Location> {
        let file = self.file_named(&l.source)?;
        Some(Location::new(path_to_uri(&file.path)?, file.range(l.range)))
    }

    #[expect(
        clippy::mutable_key_type,
        reason = "WorkspaceEdit の編集の表は、lsp-types が `HashMap<Uri, _>` と決めている。`Uri` の中身は変えない"
    )]
    fn workspace_edit(&self, edits: &[editor::Edit]) -> WorkspaceEdit {
        let mut changes: HashMap<Uri, Vec<TextEdit>> = HashMap::new();
        for e in edits {
            let Some(file) = self.file_named(&e.source) else {
                continue;
            };
            let Some(uri) = path_to_uri(&file.path) else {
                continue;
            };
            changes
                .entry(uri)
                .or_default()
                .push(TextEdit::new(file.range(e.range), e.text.clone()));
        }
        WorkspaceEdit {
            changes: Some(changes),
            ..WorkspaceEdit::default()
        }
    }

    /// The type declarations of the compiled scripts, or `None` when they do not compile.
    pub fn types(&mut self) -> Option<Vec<yomi_core::TypeDecl>> {
        self.refresh();
        self.queries.program().map(|p| p.types().to_vec())
    }

    /// Diagnostics of all files (files without diagnostics get an empty list, to clear previous diagnostics).
    pub fn diagnostics(&mut self) -> Vec<(PathBuf, Vec<Diagnostic>)> {
        self.refresh();
        let mut diags = self
            .lints
            .apply(self.queries.diagnostics(), crate::deps::current());
        if let Some(deps) = &self.deps {
            diags
                .retain(|d| d.severity == Severity::Error || !deps.is_dependency_module(&d.module));
        }
        let mut out = Vec::new();
        for file in self.files.as_deref().unwrap_or_default() {
            let items = diags
                .iter()
                .filter(|d| d.module == file.diag_module)
                .filter_map(|d| {
                    let range = file.range(self.queries.diagnostic_range(d)?);
                    Some(Diagnostic {
                        range,
                        severity: Some(match d.severity {
                            Severity::Error => DiagnosticSeverity::ERROR,
                            _ => DiagnosticSeverity::WARNING,
                        }),
                        code: Some(NumberOrString::String(d.code.as_str().into())),
                        source: Some("yomi".into()),
                        message: diagnostic_message(&self.loc, d),
                        tags: matches!(
                            d.code,
                            DiagCode::DeprecatedItem
                                | DiagCode::DeprecatedBuiltin
                                | DiagCode::DeprecatedCommandName
                                | DiagCode::DeprecatedSyntax
                        )
                        .then(|| vec![DiagnosticTag::DEPRECATED]),
                        ..Diagnostic::default()
                    })
                })
                .collect();
            out.push((file.path.clone(), items));
        }
        out.extend(self.contract_diagnostics());
        out
    }

    /// The semantic tokens of a dialect file and of the block embeddings in a dialect of a core language file (`None` for
    /// other files; `spec/host/20-dialects.md` 20.6, 20.9). The token types
    /// are in the order of [`SEMANTIC_TOKEN_TYPES`].
    pub fn semantic_tokens(&mut self, path: &Path) -> Option<lsp_types::SemanticTokens> {
        use yomi_core::tools::dialect::DialectTokenKind as K;
        let (name, _) = self.at(path, Position::new(0, 0))?;
        let file = self.file_named(&name)?;
        let dialect_file = file.dialect.is_some();
        let text = file.text.clone();
        let mut tokens = self.queries.dialect_tokens(&name);
        // A core language file has ranges only in its block embeddings in a dialect (20.9)
        if !dialect_file && tokens.is_empty() {
            return None;
        }
        tokens.sort_by_key(|t| (t.line, t.col));
        let lines: Vec<&str> = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .collect();
        let mut data = Vec::new();
        let (mut prev_line, mut prev_start) = (0u32, 0u32);
        for t in tokens {
            let Some(line) = lines.get(t.line as usize - 1) else {
                continue;
            };
            let start = utf16_col(line, t.col);
            let length = utf16_col(line, t.col + t.len) - start;
            if length == 0 {
                continue;
            }
            let line_no = t.line - 1;
            let token_type = match t.kind {
                K::Keyword => 0,
                K::Name => 1,
                K::Str => 2,
                K::Number => 3,
                K::Operator => 4,
                _ => 5,
            };
            let delta_line = line_no - prev_line;
            let delta_start = if delta_line == 0 {
                start - prev_start
            } else {
                start
            };
            data.push(lsp_types::SemanticToken {
                delta_line,
                delta_start,
                length,
                token_type,
                token_modifiers_bitset: 0,
            });
            (prev_line, prev_start) = (line_no, start);
        }
        Some(lsp_types::SemanticTokens {
            result_id: None,
            data,
        })
    }

    /// The edits that format a file (one edit that replaces the whole text). `None` when the file has syntax errors; an
    /// empty list when it is already formatted.
    pub fn formatting(&mut self, path: &Path) -> Option<Vec<TextEdit>> {
        if is_contract(path) {
            return self.contract_formatting(path);
        }
        let (name, _) = self.at(path, Position::new(0, 0))?;
        let text = self.queries.format(&name)?;
        let file = self.file_named(&name)?;
        if text == file.text {
            return Some(Vec::new());
        }
        let last_line = file.text.split('\n').count() - 1;
        let last_len = file
            .text
            .rsplit('\n')
            .next()
            .map_or(0, |l| l.encode_utf16().count());
        let range = Range::new(
            Position::new(0, 0),
            Position::new(last_line as u32, last_len as u32),
        );
        Some(vec![TextEdit::new(range, text)])
    }

    /// Completion candidates.
    pub fn completion(&mut self, path: &Path, pos: Position) -> Vec<CompletionItem> {
        if is_contract(path) {
            return self.contract_completion(path, pos);
        }
        let Some((name, at)) = self.at(path, pos) else {
            return Vec::new();
        };
        let items = self.queries.completion(&name, at);
        let Some(file) = self.file_named(&name) else {
            return Vec::new();
        };
        items
            .into_iter()
            .map(|c| CompletionItem {
                kind: Some(completion_kind(c.kind)),
                detail: c.detail,
                documentation: c.documentation.map(markdown_doc),
                filter_text: c.replace.map(|_| c.label.clone()),
                text_edit: c.replace.map(|r| {
                    CompletionTextEdit::Edit(TextEdit::new(file.range(r), c.label.clone()))
                }),
                tags: c.deprecated.then(|| vec![CompletionItemTag::DEPRECATED]),
                label: c.label,
                ..CompletionItem::default()
            })
            .collect()
    }

    /// The description of the name at a position.
    pub fn hover(&mut self, path: &Path, pos: Position) -> Option<Hover> {
        if is_contract(path) {
            return self.contract_hover(path, pos);
        }
        let (name, at) = self.at(path, pos)?;
        let value = self.queries.hover(&name, at)?;
        Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value,
            }),
            range: None,
        })
    }

    /// The signature of the call that the position is inside, and the argument the position is at.
    pub fn signature_help(&mut self, path: &Path, pos: Position) -> Option<SignatureHelp> {
        let (name, at) = self.at(path, pos)?;
        let sig = self.queries.signature_help(&name, at)?;
        Some(SignatureHelp {
            signatures: vec![SignatureInformation {
                label: sig.label,
                documentation: sig.documentation.map(markdown_doc),
                parameters: Some(
                    sig.params
                        .into_iter()
                        .map(|p| ParameterInformation {
                            label: ParameterLabel::Simple(p),
                            documentation: None,
                        })
                        .collect(),
                ),
                active_parameter: None,
            }],
            active_signature: Some(0),
            active_parameter: Some(sig.active as u32),
        })
    }

    /// Hints in the lines `from..=to` (0-based).
    pub fn inlay_hints(&mut self, path: &Path, from: u32, to: u32) -> Vec<InlayHint> {
        let Some((name, _)) = self.at(path, Position::new(0, 0)) else {
            return Vec::new();
        };
        let hints = self.queries.inlay_hints(&name, from + 1..=to + 1);
        let Some(file) = self.file_named(&name) else {
            return Vec::new();
        };
        hints
            .into_iter()
            .map(|h| {
                let (kind, left, right) = match h.kind {
                    editor::InlayHintKind::Parameter => {
                        (Some(InlayHintKind::PARAMETER), None, Some(true))
                    }
                    editor::InlayHintKind::Type => (Some(InlayHintKind::TYPE), None, None),
                    _ => (None, Some(true), None),
                };
                InlayHint {
                    position: file.position(h.pos),
                    label: InlayHintLabel::String(h.label),
                    kind,
                    text_edits: None,
                    tooltip: None,
                    padding_left: left,
                    padding_right: right,
                    data: None,
                }
            })
            .collect()
    }

    /// The declaration of the symbol at a position.
    pub fn definition(&mut self, path: &Path, pos: Position) -> Option<Location> {
        if is_contract(path) {
            return self.contract_definition(path, pos);
        }
        let (name, at) = self.at(path, pos)?;
        let l = self.queries.definition(&name, at)?;
        self.location(&l)
    }

    /// Where the symbol at a position is used (with `include_declaration`, the declaration too).
    pub fn references(
        &mut self,
        path: &Path,
        pos: Position,
        include_declaration: bool,
    ) -> Vec<Location> {
        let Some((name, at)) = self.at(path, pos) else {
            return Vec::new();
        };
        let found = self.queries.references(&name, at, include_declaration);
        found.iter().filter_map(|l| self.location(l)).collect()
    }

    /// The range that can be renamed (the token of the name).
    pub fn prepare_rename(&mut self, path: &Path, pos: Position) -> Option<Range> {
        if is_contract(path) {
            return self.contract_target(path, pos).map(|(_, _, r)| r);
        }
        let (name, at) = self.at(path, pos)?;
        let r = self.queries.prepare_rename(&name, at)?;
        Some(self.file_named(&name)?.range(r))
    }

    /// Edits that rename (per file). If the new name cannot be used or the position is not a name, the reason.
    #[expect(
        clippy::mutable_key_type,
        reason = "the keys of `WorkspaceEdit::changes` are `Uri`s, which are not changed"
    )]
    pub fn rename(
        &mut self,
        path: &Path,
        pos: Position,
        new_name: &str,
    ) -> Result<WorkspaceEdit, String> {
        let loc = self.loc.clone();
        let not_a_name = || messages(&loc).rename_error(&editor::RenameError::NotAName);
        let (name, at) = if is_contract(path) {
            let (source, at, _) = self.contract_target(path, pos).ok_or_else(not_a_name)?;
            (source, at)
        } else {
            self.at(path, pos).ok_or_else(not_a_name)?
        };
        let edits = self
            .queries
            .rename(&name, at, new_name)
            .map_err(|e| messages(&self.loc).rename_error(&e))?;
        let mut edit = self.workspace_edit(&edits);
        // The declaration is the edit at the place `definition` gives; the contract files name it too
        if let Some(decl) = self.queries.definition(&name, at) {
            let more = self.contract_rename_edits(&decl.source, decl.range, new_name);
            let changes = edit.changes.get_or_insert_with(HashMap::new);
            for (p, e) in more {
                if let Some(uri) = path_to_uri(&p) {
                    changes.entry(uri).or_default().push(e);
                }
            }
        }
        Ok(edit)
    }

    /// Declarations and uses of the same name within the same file.
    pub fn highlights(&mut self, path: &Path, pos: Position) -> Vec<DocumentHighlight> {
        let Some((name, at)) = self.at(path, pos) else {
            return Vec::new();
        };
        let ranges = self.queries.highlights(&name, at);
        let Some(file) = self.file_named(&name) else {
            return Vec::new();
        };
        ranges
            .into_iter()
            .map(|r| DocumentHighlight {
                range: file.range(r),
                kind: None,
            })
            .collect()
    }

    /// The tree of declarations of a file (variants and fields of types are children of the type).
    pub fn document_symbols(&mut self, path: &Path) -> Vec<DocumentSymbol> {
        if is_contract(path) {
            return self.contract_symbols(path);
        }
        let Some((name, _)) = self.at(path, Position::new(0, 0)) else {
            return Vec::new();
        };
        let items = self.queries.outline(&name);
        let Some(file) = self.file_named(&name) else {
            return Vec::new();
        };
        items
            .into_iter()
            .map(|i| {
                let children = i
                    .children
                    .iter()
                    .map(|c| document_symbol(file, c, None))
                    .collect();
                document_symbol(file, &i, Some(children))
            })
            .collect()
    }

    /// Searches declarations across the whole workspace by part of the name (case-insensitive).
    pub fn workspace_symbols(&mut self, query: &str) -> Vec<SymbolInformation> {
        self.refresh();
        let found = self.queries.workspace_symbols(query);
        found
            .into_iter()
            .filter_map(|s| {
                let location = self.location(&s.location)?;
                let container = self.file_named(&s.location.source)?.diag_module.clone();
                #[expect(deprecated, reason = "lsp-types の構造体は、非推奨の `deprecated` フィールドも書かないと作れない（`tags` を使う）")]
                Some(SymbolInformation {
                    name: s.name,
                    kind: lsp_kind(s.kind),
                    tags: None,
                    deprecated: None,
                    location,
                    container_name: Some(container),
                })
            })
            .collect()
    }

    /// The actions of [`Self::code_actions`], and, in a dialect file, the rewrites that its converter's `actions` offers
    /// at the start of `range`.
    pub fn code_actions_in(
        &mut self,
        path: &Path,
        range: Range,
        diagnostics: &[Diagnostic],
    ) -> Vec<CodeAction> {
        let mut out = self.code_actions(path, diagnostics);
        let Some((name, at)) = self.at(path, range.start) else {
            return out;
        };
        let m = messages(&self.loc);
        let rewrites: Vec<editor::CodeAction> = self.queries.dialect_actions(&name, at);
        out.extend(rewrites.into_iter().map(|a| CodeAction {
            title: m.code_action(&a.kind),
            kind: Some(CodeActionKind::REFACTOR_REWRITE),
            edit: Some(self.workspace_edit(&a.edits)),
            ..CodeAction::default()
        }));
        out
    }

    /// The actions at a file for the diagnostics the client sent (matched to the compiler's diagnostics by code and
    /// start), and the action that adds IDs to all its lines.
    pub fn code_actions(&mut self, path: &Path, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        let Some((name, _)) = self.at(path, Position::new(0, 0)) else {
            return Vec::new();
        };
        let Some(diag_module) = self.file_named(&name).map(|f| f.diag_module.clone()) else {
            return Vec::new();
        };
        let compiled: Vec<yomi_core::Diagnostic> = self
            .queries
            .diagnostics()
            .into_iter()
            .filter(|c| c.module == diag_module)
            .collect();
        let mut matched: Vec<(&Diagnostic, yomi_core::Diagnostic)> = Vec::new();
        for d in diagnostics {
            let Some(NumberOrString::String(code)) = &d.code else {
                continue;
            };
            let found = compiled.iter().find(|c| {
                c.code.as_str() == code
                    && self
                        .queries
                        .diagnostic_range(c)
                        .and_then(|r| Some(self.file_named(&name)?.position(r.start)))
                        == Some(d.range.start)
            });
            if let Some(c) = found {
                matched.push((d, c.clone()));
            }
        }
        let core: Vec<yomi_core::Diagnostic> = matched.iter().map(|(_, c)| c.clone()).collect();
        let actions = self.queries.code_actions(&name, &core);
        let m = messages(&self.loc);
        actions
            .into_iter()
            .map(|a| {
                let diagnostic = a.diagnostic.map(|i| matched[i].0.clone());
                let (kind, preferred) = match a.kind {
                    editor::CodeActionKind::AddAllIds { .. } => {
                        (CodeActionKind::new(ASSIGN_IDS_KIND), None)
                    }
                    _ => (CodeActionKind::QUICKFIX, Some(a.preferred)),
                };
                CodeAction {
                    title: m.code_action(&a.kind),
                    kind: Some(kind),
                    diagnostics: diagnostic.map(|d| vec![d]),
                    edit: Some(self.workspace_edit(&a.edits)),
                    is_preferred: preferred,
                    ..CodeAction::default()
                }
            })
            .collect()
    }
}

fn markdown_doc(value: String) -> Documentation {
    Documentation::MarkupContent(MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    })
}

fn completion_kind(kind: editor::CompletionKind) -> CompletionItemKind {
    use editor::CompletionKind as K;
    match kind {
        K::Keyword => CompletionItemKind::KEYWORD,
        K::Module | K::Label => CompletionItemKind::MODULE,
        K::Fn => CompletionItemKind::FUNCTION,
        K::Method => CompletionItemKind::METHOD,
        K::Var => CompletionItemKind::VARIABLE,
        K::Identity => CompletionItemKind::CONSTANT,
        K::Struct => CompletionItemKind::STRUCT,
        K::Enum => CompletionItemKind::ENUM,
        K::Variant => CompletionItemKind::ENUM_MEMBER,
        K::Field | K::Key => CompletionItemKind::FIELD,
        K::Trait => CompletionItemKind::INTERFACE,
        K::Impl => CompletionItemKind::CLASS,
        K::Value => CompletionItemKind::VALUE,
        K::Snippet => CompletionItemKind::SNIPPET,
        _ => CompletionItemKind::TEXT,
    }
}

fn lsp_kind(kind: SymbolKind) -> LspSymbolKind {
    match kind {
        SymbolKind::Label => LspSymbolKind::NAMESPACE,
        SymbolKind::Fn => LspSymbolKind::FUNCTION,
        SymbolKind::Var | SymbolKind::Local | SymbolKind::Param => LspSymbolKind::VARIABLE,
        SymbolKind::Identity => LspSymbolKind::CONSTANT,
        SymbolKind::Struct => LspSymbolKind::STRUCT,
        SymbolKind::Enum => LspSymbolKind::ENUM,
        SymbolKind::Variant => LspSymbolKind::ENUM_MEMBER,
        SymbolKind::Field => LspSymbolKind::FIELD,
        SymbolKind::Trait => LspSymbolKind::INTERFACE,
        SymbolKind::Impl => LspSymbolKind::CLASS,
        SymbolKind::Method => LspSymbolKind::METHOD,
    }
}

fn document_symbol(
    file: &File,
    i: &editor::OutlineItem,
    children: Option<Vec<DocumentSymbol>>,
) -> DocumentSymbol {
    let range = file.range(i.range);
    #[expect(
        deprecated,
        reason = "lsp-types の構造体は、非推奨の `deprecated` フィールドも書かないと作れない（`tags` を使う）"
    )]
    DocumentSymbol {
        name: i.name.clone(),
        detail: Some(i.detail.clone()),
        kind: lsp_kind(i.kind),
        tags: None,
        deprecated: None,
        range,
        selection_range: range,
        children,
    }
}

#[cfg(test)]
mod tests;
