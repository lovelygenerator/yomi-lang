//! Queries for editors on scripts in memory (feature `editor`): completion, hover, navigation, renaming and code actions.

use crate::prelude::*;

use crate::compile::migrate::{MIGRATIONS_MODULE, schema_module};
use crate::tooling::analysis::{Analysis, Symbol, analyze};
use crate::{
    CONTEXTUAL_KEYWORDS, CompileOptions, Diagnostic, KEYWORDS, KeywordKind, Registry, Source,
    SourceKind, is_name_char, is_reserved,
};

pub use crate::tooling::analysis::SymbolKind;

use text::{Written, find_written, name_len_at};

#[cfg(feature = "unstable-dialect")]
use crate::dialect::{CandidateKind, Lowered as LoweredFile, Mapped};
#[cfg(not(feature = "unstable-dialect"))]
use no_dialects::{Candidate, CandidateKind, LoweredFile, Mapped};

/// Stand-ins for the lowering of dialect files when the feature `unstable-dialect` is off (no file is lowered).
#[cfg(not(feature = "unstable-dialect"))]
mod no_dialects {
    use crate::prelude::*;

    pub(super) enum LoweredFile {}

    impl LoweredFile {
        pub(super) fn core(&self) -> &str {
            match *self {}
        }

        pub(super) fn core_pos(&self, _: &str, _: u32, _: u32) -> Option<(u32, u32)> {
            match *self {}
        }

        pub(super) fn dialect_range(
            &self,
            _: &str,
            _: (u32, u32),
            _: (u32, u32),
        ) -> ((u32, u32), (u32, u32), Mapped) {
            match *self {}
        }
    }

    #[expect(dead_code)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Mapped {
        Exact,
        Span,
        Line,
    }

    pub(super) struct Candidate {
        pub(super) label: String,
        pub(super) kind: CandidateKind,
        pub(super) detail: Option<String>,
    }

    #[expect(dead_code)]
    #[derive(Clone, Copy)]
    pub(super) enum CandidateKind {
        Keyword,
        Name,
        Value,
        Snippet,
    }
}

mod actions;
mod calls;
mod completion;
mod hover;
mod literals;
mod methods;
mod navigate;
mod text;

/// A position in a script: a 1-based line and a 1-based column counted in characters (Unicode scalar values).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Pos {
    /// The line (1-based).
    pub line: u32,
    /// The column (1-based, in characters).
    pub col: u32,
}

impl Pos {
    /// A position from a 1-based line and a 1-based character column.
    pub const fn new(line: u32, col: u32) -> Self {
        Pos { line, col }
    }
}

/// A range in a script (`end` excluded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Range {
    /// The first position.
    pub start: Pos,
    /// The position after the last character.
    pub end: Pos,
}

impl Range {
    /// A range from `start` to `end` (excluded).
    pub const fn new(start: Pos, end: Pos) -> Self {
        Range { start, end }
    }
}

/// A range in one of the scripts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// The script's name ([`Source::name`]: a module, or the path of the save migration file or a frozen schema).
    pub source: String,
    /// The range.
    pub range: Range,
}

/// An edit: replaces a range of a script with a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The script's name ([`Source::name`]).
    pub source: String,
    /// The range to replace (empty to insert).
    pub range: Range,
    /// The new text.
    pub text: String,
}

/// A completion candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionItem {
    /// The text to insert, also shown in the list.
    pub label: String,
    /// What the candidate is.
    pub kind: CompletionKind,
    /// A one-line description (the declaration's line, a command's signature).
    pub detail: Option<String>,
    /// A description in Markdown (the registry's description, an allowed value's description).
    pub documentation: Option<String>,
    /// The range that `label` replaces. `None` lets the editor decide (the name being written).
    pub replace: Option<Range>,
    /// Whether the candidate is declared `#[deprecated]`.
    pub deprecated: bool,
}

/// What a completion candidate is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompletionKind {
    /// A reserved or contextual word.
    Keyword,
    /// A package or a module.
    Module,
    /// A label.
    Label,
    /// A `fn` or a command.
    Fn,
    /// A method.
    Method,
    /// A variable, a parameter, a local variable or a host variable.
    Var,
    /// An `identity`.
    Identity,
    /// A `struct`.
    Struct,
    /// An `enum`.
    Enum,
    /// A variant of an `enum`.
    Variant,
    /// A field.
    Field,
    /// A trait.
    Trait,
    /// An `impl`.
    Impl,
    /// A value a parameter allows.
    Value,
    /// A key a `map` parameter allows.
    Key,
    /// A fixed form of writing that a dialect's converter offers (`spec/host/20-dialects.md` 20.4a).
    Snippet,
}

/// The signature of the call being written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureHelp {
    /// The signature (`fn name(a: int, b: str) -> str`, `@say(text: str)`).
    pub label: String,
    /// The description in Markdown.
    pub documentation: Option<String>,
    /// The parameters, each as written in `label`.
    pub params: Vec<String>,
    /// The index of the argument being written (from 0).
    pub active: usize,
}

/// A hint shown inside a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlayHint {
    /// Where the hint is shown (before the character at this position).
    pub pos: Pos,
    /// The text (`name:`, `: int`, `≈ 0.1000061`).
    pub label: String,
    /// What the hint is.
    pub kind: InlayHintKind,
}

/// What an inlay hint is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InlayHintKind {
    /// The name of a parameter before its argument (shown with a space after it).
    Parameter,
    /// The inferred type of a binding.
    Type,
    /// The value a `fixed` literal rounds to (shown with a space before it).
    Rounded,
}

/// Why a name cannot be renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RenameError {
    /// The new name is not an identifier, or is a reserved word.
    InvalidName,
    /// The position is not on a name (including on an `impl`).
    NotAName,
    /// A dialect file's text cannot be rewritten correctly (`spec/host/20-dialects.md` 20.4a).
    Dialect,
}

impl core::fmt::Display for RenameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            RenameError::InvalidName => "the new name cannot be used as a name",
            RenameError::NotAName => "not on a name",
            RenameError::Dialect => "the dialect file's text cannot be rewritten correctly",
        })
    }
}

impl core::error::Error for RenameError {}

/// A declaration in the outline of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    /// The name (`impl Trait for Type` for an `impl`).
    pub name: String,
    /// The kind.
    pub kind: SymbolKind,
    /// The declaration's line, such as `label start(n: int) -> str`.
    pub detail: String,
    /// The range of the declared name.
    pub range: Range,
    /// The variants and fields of a type, the methods of a trait or an `impl`.
    pub children: Vec<OutlineItem>,
}

/// A top-level declaration found by [`Workspace::workspace_symbols`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceSymbol {
    /// The name.
    pub name: String,
    /// The kind.
    pub kind: SymbolKind,
    /// Where the name is declared.
    pub location: Location,
}

/// A fix or an edit offered for a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeAction {
    /// What the action does (the host makes its title from it).
    pub kind: CodeActionKind,
    /// The index, in the diagnostics passed to [`Workspace::code_actions`], of the diagnostic it fixes.
    pub diagnostic: Option<usize>,
    /// The edits.
    pub edits: Vec<Edit>,
    /// Whether it is the preferred fix of its diagnostic.
    pub preferred: bool,
}

/// What a code action does.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CodeActionKind {
    /// Replaces the written text with `with` (a suggestion, or the new form of an old way of writing).
    Replace {
        /// The text it is replaced with.
        with: String,
    },
    /// The fix of a diagnostic that `yomi fix` also makes (`spec/host/06-cli/25-fix.md`): its title says what the fix does
    /// for the code.
    Fix {
        /// The diagnostic code fixed.
        code: crate::DiagCode,
        /// The text inserted (empty when the fix only removes).
        insert: String,
    },
    /// Adds a stable ID to a line.
    AddId,
    /// Adds the arms a `match` is missing, each with an empty block as its body.
    AddMissingArms {
        /// The number of arms.
        count: usize,
    },
    /// Adds stable IDs to all the lines of a script without one.
    AddAllIds {
        /// The number of lines.
        count: usize,
    },
    /// A fix or a rewrite that a dialect's converter offers (`spec/host/20-dialects.md` 20.4a).
    Dialect {
        /// The title the converter gave (shown as it is).
        title: String,
    },
}

struct File {
    name: String,
    /// The module that analysis and diagnostics give the file (`migrations`, `schema/v2`, or the module itself).
    module: String,
    kind: SourceKind,
    /// The dialect's name for a file in a dialect.
    dialect: Option<String>,
    text: String,
    /// For a dialect file lowered for the queries (`text` is then the core source, and `kind` is `Core`): the dialect
    /// file's text and the lowering.
    lowered: Option<Box<(String, LoweredFile)>>,
}

impl File {
    fn new(s: &Source<'_>) -> File {
        let module = match s.kind {
            SourceKind::Migrations => MIGRATIONS_MODULE.to_string(),
            SourceKind::Schema => schema_module(&s.name).to_string(),
            _ => s.name.to_string(),
        };
        File {
            name: s.name.to_string(),
            module,
            kind: s.kind,
            dialect: s.dialect_name().map(str::to_string),
            text: s.text.to_string(),
            lowered: None,
        }
    }

    /// The position in `text` of a position in the file as the editor has it (`None` in a dialect file when no span of
    /// the lowering includes it, or when the file could not be lowered).
    fn to_text(&self, at: Pos) -> Option<Pos> {
        match &self.lowered {
            Some(l) => {
                let (line, col) = l.1.core_pos(&l.0, at.line, at.col)?;
                Some(Pos::new(line, col))
            }
            None if self.kind == SourceKind::Dialect => None,
            None => Some(at),
        }
    }

    /// The range in the file as the editor has it of a range of `text`, and, in a lowered dialect file, how it was put
    /// back.
    fn range_in_source(&self, range: Range) -> (Range, Option<Mapped>) {
        let Some(l) = &self.lowered else {
            return (range, None);
        };
        let (start, end, mapped) = l.1.dialect_range(
            &l.0,
            (range.start.line, range.start.col),
            (range.end.line, range.end.col),
        );
        (
            Range::new(Pos::new(start.0, start.1), Pos::new(end.0, end.1)),
            Some(mapped),
        )
    }

    /// Whether the line `line` (1-based) of the file as the editor has it is in a block embedding in a dialect (from its
    /// `script` line to its closing line).
    fn in_blocks(&self, line: u32) -> bool {
        #[cfg(feature = "unstable-dialect")]
        if let Some(l) = &self.lowered
            && self.kind == SourceKind::Core
        {
            return crate::dialect::block_lines(&l.0)
                .iter()
                .any(|r| r.contains(&line));
        }
        let _ = line;
        false
    }

    /// Whether the file is a module that the editor queries read (dialect files are not).
    fn is_module(&self) -> bool {
        self.kind.is_module() && self.kind != SourceKind::Dialect
    }

    fn source(&self) -> Source<'_> {
        Source::new(self.kind, self.name.as_str(), &self.text).with_dialect(self.dialect.as_deref())
    }

    fn sources(files: &[File]) -> Vec<Source<'_>> {
        files.iter().map(File::source).collect()
    }

    fn line(&self, line: u32) -> &str {
        self.text
            .split('\n')
            .nth(line.saturating_sub(1) as usize)
            .map(|l| l.strip_suffix('\r').unwrap_or(l))
            .unwrap_or("")
    }
}

/// The scripts at some point, and their analysis.
struct Snapshot {
    files: Vec<File>,
    analysis: Analysis,
    /// The collecting blocks as the compiler decided them (which module's names can be written without `module.`).
    blocks: Vec<crate::BlockModule>,
    /// The receiver blocks as the compiler decided them (whose receiver's methods can be called without it).
    receivers: Vec<crate::ReceiverBlock>,
    /// Where the compiler expected an `enum` and found a bare name (variants can be completed there).
    variant_hints: Vec<crate::VariantHint>,
    /// The literals read as `fixed` (inexact ones get a hint with the value they round to).
    fixed_literals: Vec<crate::FixedLiteral>,
}

impl Snapshot {
    fn file_of(&self, source: &str) -> Option<&File> {
        self.files.iter().find(|f| f.name == source)
    }

    fn file_of_module(&self, module: &str) -> Option<&File> {
        self.files.iter().find(|f| f.module == module)
    }

    fn location(&self, module: &str, span: crate::tooling::analysis::Span) -> Option<Location> {
        self.location_mapped(module, span).map(|(l, _)| l)
    }

    /// The location of a span of a module, and, in a lowered dialect file, how it was put back.
    fn location_mapped(
        &self,
        module: &str,
        span: crate::tooling::analysis::Span,
    ) -> Option<(Location, Option<Mapped>)> {
        let file = self.file_of_module(module)?;
        let (range, mapped) = file.range_in_source(span_range(span));
        Some((
            Location {
                source: file.name.clone(),
                range,
            },
            mapped,
        ))
    }
}

fn span_range(span: crate::tooling::analysis::Span) -> Range {
    Range::new(
        Pos::new(span.line, span.col),
        Pos::new(span.line, span.col + span.len),
    )
}

/// Scripts and their analysis, kept until the scripts change.
pub struct Workspace {
    registry: Registry,
    files: Vec<File>,
    snapshot: Option<Snapshot>,
    /// Results of compiling the same sources again (diagnostics are asked for after every change), and the converters
    /// and lowered dialect files kept for the queries too.
    cache: crate::ProgramCache,
    /// The options for diagnostics, the program, formatting, dialect highlighting and lowering.
    options: CompileOptions,
}

impl Workspace {
    /// A workspace with no scripts, using `registry` for commands, variables and types.
    pub fn new(registry: Registry) -> Self {
        Workspace {
            registry,
            files: Vec::new(),
            snapshot: None,
            cache: crate::ProgramCache::new(),
            options: CompileOptions::default(),
        }
    }

    /// Sets the compile options for diagnostics, the program, formatting and dialect highlighting (by default
    /// `CompileOptions::default()`).
    pub fn set_options(&mut self, options: CompileOptions) {
        if self.options != options {
            self.options = options;
            self.snapshot = None;
        }
    }

    #[cfg(feature = "unstable-dialect")]
    /// The ranges to highlight in the dialect file `source` (`spec/host/20-dialects.md` 20.6). Empty for other files.
    /// Unstable.
    pub fn dialect_tokens(&mut self, source: &str) -> Vec<crate::dialect::DialectToken> {
        self.cache.dialects().tokens(
            &File::sources(&self.files),
            &self.registry,
            &self.options,
            source,
        )
    }

    /// Replaces the scripts with copies of `sources`. When every name, kind and text is the same as before, the analysis
    /// is kept.
    pub fn set_sources(&mut self, sources: &[Source<'_>]) {
        let same = self.files.len() == sources.len()
            && self.files.iter().zip(sources).all(|(f, s)| {
                f.name == s.name
                    && f.kind == s.kind
                    && f.dialect.as_deref() == s.dialect_name()
                    && f.text == s.text
            });
        if same {
            return;
        }
        self.files = sources.iter().map(File::new).collect();
        self.snapshot = None;
    }

    fn snapshot(&mut self) -> &Snapshot {
        if self.snapshot.is_none() {
            self.snapshot = Some(self.build());
        }
        self.snapshot.as_ref().expect("built")
    }

    fn build(&mut self) -> Snapshot {
        // Dialect files are read as the core source they are lowered to (`spec/host/20-dialects.md` 20.4a)
        #[cfg(feature = "unstable-dialect")]
        let lowered =
            self.cache
                .dialects()
                .lower(&File::sources(&self.files), &self.registry, &self.options);
        #[cfg(not(feature = "unstable-dialect"))]
        let lowered = self.files.iter().map(|_| None::<LoweredFile>);
        let files: Vec<File> = self
            .files
            .iter()
            .zip(lowered)
            .map(|(f, l)| match l {
                Some(l) => File {
                    name: f.name.clone(),
                    module: f.module.clone(),
                    kind: SourceKind::Core,
                    dialect: f.dialect.clone(),
                    text: l.core().to_string(),
                    lowered: Some(Box::new((f.text.clone(), l))),
                },
                None => File {
                    name: f.name.clone(),
                    module: f.module.clone(),
                    kind: f.kind,
                    dialect: f.dialect.clone(),
                    text: f.text.clone(),
                    lowered: None,
                },
            })
            .collect();
        // Dialect files that could not be lowered are left out
        let sources: Vec<Source<'_>> = File::sources(&files)
            .into_iter()
            .filter(|s| s.kind != SourceKind::Dialect)
            .collect();
        let mut analysis = analyze(&sources);
        let crate::compile::Facts {
            inference:
                crate::Inference {
                    locals: types,
                    blocks,
                    receivers,
                    variant_hints,
                    fixed_literals,
                },
            methods,
        } = crate::compile::infer_facts(&sources, &self.registry);
        link_methods(&mut analysis, &methods);
        link_bare_variants(&mut analysis, &variant_hints, &files, &self.registry);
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
        drop(sources);
        Snapshot {
            files,
            analysis,
            blocks,
            receivers,
            variant_hints,
            fixed_literals,
        }
    }

    /// The compiler's errors, or its warnings when the scripts compile.
    pub fn diagnostics(&mut self) -> Vec<Diagnostic> {
        match self
            .cache
            .compile(&File::sources(&self.files), &self.registry, &self.options)
        {
            Ok((_, warnings)) => warnings,
            Err(diags) => diags,
        }
    }

    /// The compiled program (the same compilation as [`Workspace::diagnostics`]), or `None` when the scripts do not
    /// compile.
    pub fn program(&mut self) -> Option<alloc::sync::Arc<crate::Program>> {
        self.cache
            .compile(&File::sources(&self.files), &self.registry, &self.options)
            .ok()
            .map(|(program, _)| program)
    }

    /// The range a diagnostic shows on its line: the text it names (`value`, `key`, `written`, otherwise `name`; with the
    /// quotes of a string literal), or the name at its position (at least 1 character). `None` when the diagnostic's
    /// module is not one of the scripts.
    pub fn diagnostic_range(&mut self, d: &Diagnostic) -> Option<Range> {
        let file = self.files.iter().find(|f| f.module == d.module)?;
        let text = file.line(d.line);
        let (from, to) =
            written_at(text, d).map_or((d.col, d.col + name_len_at(text, d.col)), |w| w.shown);
        Some(Range::new(Pos::new(d.line, from), Pos::new(d.line, to)))
    }

    /// The formatted text of a script. `None` when it has syntax errors or there is no such script.
    pub fn format(&mut self, source: &str) -> Option<String> {
        let file = self.files.iter().find(|f| f.name == source)?;
        #[cfg(feature = "unstable-dialect")]
        if file.kind == SourceKind::Dialect {
            return self
                .cache
                .dialects()
                .format(
                    &File::sources(&self.files),
                    &self.registry,
                    &self.options,
                    source,
                )
                .ok()
                .flatten();
        }
        #[cfg(feature = "unstable-dialect")]
        return crate::format::format_source_cached(
            &File::sources(&self.files),
            &file.source().name,
            &self.registry,
            &self.options,
            self.cache.dialects(),
        )
        .ok();
        #[cfg(not(feature = "unstable-dialect"))]
        crate::format::format_source_with(
            &File::sources(&self.files),
            &file.source().name,
            &self.registry,
            &self.options,
        )
        .ok()
    }

    /// The module and the position (column clamped to the line) of a position in a script. In a dialect file, the
    /// position in the core source it was lowered to (`None` when no span includes it).
    fn locate(&mut self, source: &str, at: Pos) -> Option<(String, u32, u32)> {
        let file = self.snapshot().file_of(source)?;
        if at.line == 0 {
            return None;
        }
        let at = file.to_text(at)?;
        let len = file.line(at.line).chars().count() as u32;
        Some((file.module.clone(), at.line, at.col.clamp(1, len + 1)))
    }

    /// Whether the script `source` is a core language file with block embeddings in a dialect.
    fn embeds_dialect(&self, source: &str) -> bool {
        self.files.iter().any(|f| {
            f.name == source
                && f.kind == SourceKind::Core
                && crate::syntax::parser::embed::has_dialect_embeds(&f.text)
        })
    }

    /// Completion candidates. In a dialect file, the candidates of its converter's `complete` come first
    /// (`spec/host/20-dialects.md` 20.4a).
    pub fn completion(&mut self, source: &str, at: Pos) -> Vec<CompletionItem> {
        let Some(original) = self.files.iter().find(|f| f.name == source) else {
            return Vec::new();
        };
        if original.kind != SourceKind::Dialect && !self.embeds_dialect(source) {
            return self.core_completion(source, at);
        }
        #[cfg(feature = "unstable-dialect")]
        let candidates = self.cache.dialects().complete(
            &File::sources(&self.files),
            &self.registry,
            &self.options,
            source,
            (at.line, at.col),
        );
        #[cfg(not(feature = "unstable-dialect"))]
        let candidates: Vec<Candidate> = Vec::new();
        let mut items: Vec<CompletionItem> = candidates
            .into_iter()
            .map(|c| CompletionItem {
                label: c.label,
                kind: match c.kind {
                    CandidateKind::Keyword => CompletionKind::Keyword,
                    CandidateKind::Name => CompletionKind::Var,
                    CandidateKind::Value => CompletionKind::Value,
                    CandidateKind::Snippet => CompletionKind::Snippet,
                },
                detail: c.detail,
                documentation: None,
                replace: None,
                deprecated: false,
            })
            .collect();
        let core = self.core_completion(source, at);
        let snap = self.snapshot.as_ref().expect("built");
        let Some(file) = snap.file_of(source) else {
            return items;
        };
        for mut c in core {
            if items.iter().any(|i| i.label == c.label) {
                continue;
            }
            c.replace = c.replace.and_then(|r| match file.range_in_source(r) {
                (r, Some(Mapped::Exact | Mapped::Span) | None) => Some(r),
                _ => None,
            });
            items.push(c);
        }
        items
    }

    /// Hints in the lines `lines` (1-based): the parameter names at the arguments, the types of `let` without one, and
    /// the values that `fixed` literals round to (when not exact). In a dialect file, the hints that a span of the
    /// lowering puts back (`spec/host/20-dialects.md` 20.4a).
    pub fn inlay_hints(
        &mut self,
        source: &str,
        lines: core::ops::RangeInclusive<u32>,
    ) -> Vec<InlayHint> {
        let lowered = match self.snapshot().file_of(source) {
            None => return Vec::new(),
            Some(f) if f.kind == SourceKind::Dialect => return Vec::new(),
            Some(f) => f.lowered.is_some(),
        };
        if !lowered {
            return self.core_inlay_hints(source, lines);
        }
        let hints = self.core_inlay_hints(source, 1..=u32::MAX);
        let snap = self.snapshot.as_ref().expect("built");
        let file = snap.file_of(source).expect("found");
        hints
            .into_iter()
            .filter_map(
                |mut h| match file.range_in_source(Range::new(h.pos, h.pos)) {
                    (r, Some(Mapped::Exact | Mapped::Span)) if lines.contains(&r.start.line) => {
                        h.pos = r.start;
                        Some(h)
                    }
                    _ => None,
                },
            )
            .collect()
    }
}

/// Adds the references of method calls that the compiler resolved to a `fn` of an inherent `impl`.
fn link_methods(
    analysis: &mut crate::tooling::analysis::Analysis,
    methods: &[crate::compile::MethodRef],
) {
    for m in methods {
        let target = analysis.symbols.iter().position(|s| {
            s.kind == SymbolKind::Method
                && s.module == m.owner
                && s.name == m.name
                && s.container
                    .as_deref()
                    .and_then(completion::inherent_impl_of)
                    == Some(m.ty.as_str())
        });
        if let Some(target) = target {
            analysis
                .references
                .push(crate::tooling::analysis::Reference {
                    module: m.module.clone(),
                    span: crate::tooling::analysis::Span {
                        line: m.line,
                        col: m.col,
                        len: m.name.chars().count() as u32,
                    },
                    target,
                });
        }
    }
}

/// Adds the references of the variant names written alone where the compiler expected an `enum` of a script
/// (`Inference::variant_hints`), where analysis did not resolve them (a type of another module).
fn link_bare_variants(
    analysis: &mut crate::tooling::analysis::Analysis,
    hints: &[crate::VariantHint],
    files: &[File],
    registry: &Registry,
) {
    for h in hints {
        let resolved = analysis
            .references
            .iter()
            .any(|r| r.module == h.module && r.span.line == h.line && r.span.col == h.col);
        if resolved {
            continue;
        }
        let Some(word) = bare_name_at(files, h) else {
            continue;
        };
        let base = h.ty.split('<').next().unwrap_or(&h.ty);
        let Some((ty_module, ty_name)) = completion::script_type(registry, base) else {
            continue;
        };
        let target = analysis.symbols.iter().position(|s| {
            s.kind == SymbolKind::Variant
                && s.module == ty_module
                && s.container.as_deref() == Some(ty_name)
                && s.name == word
        });
        if let Some(target) = target {
            analysis
                .references
                .push(crate::tooling::analysis::Reference {
                    module: h.module.clone(),
                    span: crate::tooling::analysis::Span {
                        line: h.line,
                        col: h.col,
                        len: word.chars().count() as u32,
                    },
                    target,
                });
        }
    }
}

/// The name written where the compiler recorded the variant hint `h`.
fn bare_name_at(files: &[File], h: &crate::VariantHint) -> Option<String> {
    let file = files.iter().find(|f| f.module == h.module)?;
    let line = file.text.lines().nth((h.line as usize).checked_sub(1)?)?;
    let word: String = line
        .chars()
        .skip((h.col as usize).checked_sub(1)?)
        .take_while(|c| crate::is_name_char(*c))
        .collect();
    (!word.is_empty()).then_some(word)
}

fn command_signature(c: &crate::CommandDecl) -> String {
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
            match c.ranges.get(i).copied().flatten() {
                Some(r) => format!("{name}: {} in {r}", ty.name()),
                None => format!("{name}: {}", ty.name()),
            }
        })
        .collect();
    let ret = match (c.ret.name().as_str(), c.returns_range) {
        ("()" | "", _) => String::new(),
        (r, Some(range)) => format!(" -> {r} in {range}"),
        (r, None) => format!(" -> {r}"),
    };
    format!("@{}{}({}){ret}", c.name, type_params(c), args.join(", "))
}

/// `<T: Bound>` of a generic command (with `U` when a parameter uses it), or nothing.
fn type_params(c: &crate::CommandDecl) -> String {
    let Some(tp) = c.type_params.first() else {
        return String::new();
    };
    let mut out = tp.name.to_string();
    if !tp.constraints.is_empty() {
        let names: Vec<&str> = tp.constraints.iter().map(crate::Constraint::name).collect();
        out.push_str(": ");
        out.push_str(&names.join(" + "));
    }
    if c.args
        .iter()
        .any(|a| a.mentions_param(crate::host::package::INFERRED_PARAM))
    {
        out.push_str(", ");
        out.push_str(crate::host::package::INFERRED_PARAM);
    }
    format!("<{out}>")
}

fn keyword_kind_name(k: KeywordKind) -> &'static str {
    match k {
        KeywordKind::Declaration => "declaration",
        KeywordKind::Statement => "statement",
        KeywordKind::Modifier => "modifier",
        KeywordKind::Type => "type",
        KeywordKind::Value => "value",
        KeywordKind::Reserved => "reserved",
    }
}

/// Where the text a compiler diagnostic names (`value`, `key`, `written`, otherwise `name`) was written on its line.
/// For `legacy_math_function` called as a method (`x.abs_f()`), the old name alone.
fn written_at(line: &str, d: &Diagnostic) -> Option<Written> {
    use crate::DiagCode;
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

#[cfg(test)]
mod tests;
