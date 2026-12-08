//! The workspace (a collection of script modules) and queries on it. Independent of communication.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lingokit::Localizer;
use lsp_types::{
    CompletionItem, CompletionItemKind, Diagnostic, DiagnosticSeverity, DocumentHighlight,
    DocumentSymbol, Documentation, Hover, HoverContents, Location, MarkupContent, MarkupKind,
    NumberOrString, Position, Range, SymbolInformation, SymbolKind as LspSymbolKind, TextEdit, Uri,
};
use yomi_core::{
    Analysis, CONTEXTUAL_KEYWORDS, CompileOptions, KEYWORDS, Registry, Severity, Symbol,
    SymbolKind, analyze, infer, is_name_char,
};

use super::text::{Written, char_col, find_written, name_len_at, utf16_col};
use super::uri::path_to_uri;
use crate::diag::diagnostic_message;
use crate::modules::{module_name, scripts_under};
use yomi_core::is_reserved;

/// One script file.
struct File {
    /// The module name, or for the inputs of save migration the name diagnostics give them (`migrations`, `schema/v2`).
    module: String,
    path: PathBuf,
    source: String,
    kind: yomi_core::SourceKind,
    /// The path relative to the root (`schema/v2.schema.yomi`).
    rel: String,
    input: Input,
}

/// Whether a file is a module or an input of save migration.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Input {
    Module,
    Migrations,
    Schema,
}

impl File {
    fn new(path: PathBuf, root: &Path, source: String) -> File {
        let s = crate::modules::SourceFile {
            module: module_name(&path, root),
            path: path.display().to_string(),
            source: String::new(),
            kind: crate::modules::file_kind(&path).unwrap_or_default(),
        };
        let input = if s.is_migrations() {
            Input::Migrations
        } else if s.is_frozen_schema() {
            Input::Schema
        } else {
            Input::Module
        };
        File {
            module: s.diag_module(),
            rel: s.relative_path(),
            kind: s.kind,
            path,
            source,
            input,
        }
    }

    /// Whether the file is a module (not the save migration file or a frozen schema).
    fn is_module(&self) -> bool {
        self.input == Input::Module
    }

    /// The file as an input of the compiler (the inputs of save migration by their paths).
    fn source(&self) -> yomi_core::Source<'_> {
        match self.input {
            Input::Module => yomi_core::Source::new(self.kind, self.module.as_str(), &self.source),
            Input::Migrations => yomi_core::Source::new(
                yomi_core::SourceKind::Migrations,
                self.rel.as_str(),
                &self.source,
            ),
            Input::Schema => yomi_core::Source::new(
                yomi_core::SourceKind::Schema,
                self.rel.as_str(),
                &self.source,
            ),
        }
    }

    /// Every file as an input of the compiler.
    fn sources(files: &[File]) -> Vec<yomi_core::Source<'_>> {
        files.iter().map(File::source).collect()
    }

    fn line(&self, line: u32) -> &str {
        self.source
            .split('\n')
            .nth(line.saturating_sub(1) as usize)
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .unwrap_or("")
    }
}

/// A collection of modules at some point, and their analysis.
struct Snapshot {
    files: Vec<File>,
    analysis: Analysis,
    /// The collecting blocks as the compiler decided them (which module's names can be written without `module.`).
    blocks: Vec<yomi_core::BlockModule>,
    /// Where the compiler expected an `enum` and found a bare name (variants can be completed there).
    variant_hints: Vec<yomi_core::VariantHint>,
    /// The literals read as `fixed` (inexact ones get a hint with the value they round to).
    fixed_literals: Vec<yomi_core::FixedLiteral>,
}

impl Snapshot {
    fn file_of(&self, path: &Path) -> Option<&File> {
        self.files.iter().find(|f| f.path == path)
    }

    fn file_of_module(&self, module: &str) -> Option<&File> {
        self.files.iter().find(|f| f.module == module)
    }

    fn location(&self, module: &str, span: yomi_core::Span) -> Option<Location> {
        let file = self.file_of_module(module)?;
        let text = file.line(span.line);
        let start = Position::new(span.line - 1, utf16_col(text, span.col));
        let end = Position::new(span.line - 1, utf16_col(text, span.col + span.len));
        Some(Location::new(
            path_to_uri(&file.path)?,
            Range::new(start, end),
        ))
    }
}

/// The workspace.
pub struct Workspace {
    root: Option<PathBuf>,
    registry: Registry,
    loc: Localizer,
    docs: BTreeMap<PathBuf, String>,
    snapshot: Option<Snapshot>,
    /// Results of compiling the same sources again (diagnostics are asked for after every notification).
    cache: yomi_core::ProgramCache,
}

mod actions;
pub use actions::ASSIGN_IDS_KIND;
mod calls;
mod completion;
mod hover;
mod literals;
mod navigate;

impl Workspace {
    /// A new workspace. `root` is the base for module names (if absent, the directory of the first file opened).
    pub fn new(root: Option<PathBuf>, registry: Registry, loc: Localizer) -> Self {
        Workspace {
            root,
            registry,
            loc,
            docs: BTreeMap::new(),
            snapshot: None,
            cache: yomi_core::ProgramCache::new(),
        }
    }

    /// Records the contents of a file opened or changed in the editor.
    pub fn set_document(&mut self, path: PathBuf, text: String) {
        self.docs.insert(path, text);
        self.snapshot = None;
    }

    /// A file closed in the editor (from then on, the contents on disk are used).
    pub fn close_document(&mut self, path: &Path) {
        self.docs.remove(path);
        self.snapshot = None;
    }

    /// Notifies that a file on disk changed.
    pub fn invalidate(&mut self) {
        self.snapshot = None;
    }

    fn snapshot(&mut self) -> &Snapshot {
        if self.snapshot.is_none() {
            self.snapshot = Some(self.build());
        }
        self.snapshot.as_ref().expect("作った")
    }

    fn build(&mut self) -> Snapshot {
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
        for p in self.docs.keys() {
            if !paths.contains(p) {
                paths.push(p.clone());
            }
        }
        paths.sort();
        let root = self.root.clone().unwrap_or_default();
        let files: Vec<File> = paths
            .into_iter()
            .filter_map(|path| {
                let source = match self.docs.get(&path) {
                    Some(s) => s.clone(),
                    None => std::fs::read_to_string(&path).ok()?,
                };
                Some(File::new(path, &root, source))
            })
            .collect();
        let sources = File::sources(&files);
        let mut analysis = analyze(&sources);
        let yomi_core::Inference {
            locals: types,
            blocks,
            variant_hints,
            fixed_literals,
        } = infer(&sources, &self.registry);
        for s in analysis
            .symbols
            .iter_mut()
            .filter(|s| matches!(s.kind, SymbolKind::Local | SymbolKind::Param))
            .filter(|s| !s.detail.contains(": "))
        {
            let found = types
                .iter()
                .find(|t| t.module == s.module && t.line == s.span.line && t.col == s.span.col);
            if let Some(t) = found {
                // Types of the same module are written without the module name
                let ty = t.ty.replace(&format!("{}::", s.module), "");
                s.detail = format!("{}: {ty}", s.name);
            }
        }
        Snapshot {
            files,
            analysis,
            blocks,
            variant_hints,
            fixed_literals,
        }
    }

    /// The compiler's errors, or its warnings when the scripts compile.
    fn compiler_diagnostics(&mut self) -> Vec<yomi_core::Diagnostic> {
        self.snapshot();
        let snap = self.snapshot.as_ref().expect("作った");
        match self.cache.compile(
            &File::sources(&snap.files),
            &self.registry,
            &CompileOptions::default(),
        ) {
            Ok((_, warnings)) => warnings,
            Err(diags) => diags,
        }
    }

    /// Diagnostics of all files (files without diagnostics get an empty list, to clear previous diagnostics).
    pub fn diagnostics(&mut self) -> Vec<(PathBuf, Vec<Diagnostic>)> {
        let diags = self.compiler_diagnostics();
        let snap = self.snapshot.as_ref().expect("作った");
        snap.files
            .iter()
            .map(|file| {
                let items = diags
                    .iter()
                    .filter(|d| d.module == file.module)
                    .map(|d| {
                        let text = file.line(d.line);
                        let (from, to) = written_at(text, d)
                            .map_or((d.col, d.col + name_len_at(text, d.col)), |w| w.shown);
                        let start = Position::new(d.line.saturating_sub(1), utf16_col(text, from));
                        let end = Position::new(start.line, utf16_col(text, to));
                        Diagnostic {
                            range: Range::new(start, end),
                            severity: Some(match d.severity {
                                Severity::Error => DiagnosticSeverity::ERROR,
                                _ => DiagnosticSeverity::WARNING,
                            }),
                            code: Some(NumberOrString::String(d.code.as_str().into())),
                            source: Some("yomi".into()),
                            message: diagnostic_message(&self.loc, d),
                            ..Diagnostic::default()
                        }
                    })
                    .collect();
                (file.path.clone(), items)
            })
            .collect()
    }

    /// The edits that format a file (one edit that replaces the whole text). `None` when the file has syntax errors; an
    /// empty list when it is already formatted.
    pub fn formatting(&mut self, path: &Path) -> Option<Vec<TextEdit>> {
        self.snapshot();
        let snap = self.snapshot.as_ref().expect("作った");
        let file = snap.file_of(path)?;
        let text =
            yomi_core::format_source(&File::sources(&snap.files), &file.source().name).ok()?;
        if text == file.source {
            return Some(Vec::new());
        }
        let last_line = file.source.split('\n').count() - 1;
        let last_len = file
            .source
            .rsplit('\n')
            .next()
            .map_or(0, |l| l.encode_utf16().count());
        let range = Range::new(
            Position::new(0, 0),
            Position::new(last_line as u32, last_len as u32),
        );
        Some(vec![TextEdit::new(range, text)])
    }

    /// The character position from a file and an LSP position.
    fn locate(&mut self, path: &Path, pos: Position) -> Option<(String, u32, u32)> {
        let file = self.snapshot().file_of(path)?;
        let line = pos.line + 1;
        let col = char_col(file.line(line), pos.character);
        Some((file.module.clone(), line, col))
    }
}

fn command_signature(c: &yomi_core::CommandDecl) -> String {
    let args: Vec<String> = c
        .args
        .iter()
        .enumerate()
        .map(|(i, ty)| {
            let name = c
                .params
                .get(i)
                .and_then(|n| n.clone())
                .unwrap_or_else(|| format!("arg{}", i + 1));
            format!("{name}: {}", ty.name())
        })
        .collect();
    let ret = match c.ret.name().as_str() {
        "()" | "" => String::new(),
        r => format!(" -> {r}"),
    };
    format!("@{}({}){ret}", c.name, args.join(", "))
}

#[cfg(test)]
mod tests;

/// Where the text a compiler diagnostic names (`value`, `key`, `written`, otherwise `name`) was written on its line.
/// For `legacy_math_function` called as a method (`x.abs_f()`), the old name alone.
pub(super) fn written_at(line: &str, d: &yomi_core::Diagnostic) -> Option<Written> {
    use yomi_core::DiagCode;
    let (arg, quoted) = match d.code {
        DiagCode::ValueNotAllowed => ("value", true),
        DiagCode::KeyNotAllowed => ("key", true),
        DiagCode::LegacyPathDot => ("written", false),
        _ => ("name", false),
    };
    let written = d.arg_str(arg)?;
    find_written(line, d.col, written, quoted).or_else(|| {
        let old = written.strip_prefix("math::")?;
        (d.code == DiagCode::LegacyMathFunction)
            .then(|| find_written(line, d.col, old, false))
            .flatten()
    })
}
