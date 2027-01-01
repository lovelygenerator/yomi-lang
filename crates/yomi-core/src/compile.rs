//! Compilation: turns the syntax tree into bytecode while checking types.

use crate::prelude::*;

use crate::base::hash::{HashMap, HashSet};
use alloc::borrow::Cow;

use crate::base::source_pos::{SourcePos, SourceRange, TextSpan};

use crate::backend::Backend as _;
use crate::backend::register::{MAX_REGS, RegBackend, TooManyRegisters};
use crate::diag::suggest::{suggest, suggest_call};
use crate::diag::{DiagArg, DiagCode, Diagnostic, Severity};
use crate::host::registry::{Binding, CommandKind, Registry};
use crate::ir::{
    Body, Builtin, Choice, ChoiceOpt as IrChoiceOpt, ExprId, ExprKind, ForKind, IfArm, Ir,
    MatchArm as IrArm, Method, Operand, Pat, StmtId, StmtKind, Stop, StopArg, Tail, TextPiece,
};
use crate::program::{
    Action, ArithOp, BodyMap, CallSite, ChoiceInfo, ChoiceOptInfo, FnCode, GlobalInfo, IdSite,
    IdentityInfo, LabelCode, LocalInfo, PartMap, PathStep, PlaceRef, Program, RegCode, StopInfo,
    StopKind, TextArg, TextPart, fnv1a,
};
use crate::syntax::ast::{
    AssignOp, BinOp, CallSpans, ChoiceOpt, CommandCall, Expr, FieldBind, FieldInit, IdentRef,
    IdentityDecl, ImplDecl, LabelCall, LabelDecl, LabelRef, LoopLabel, MatchArm, Module, Param,
    PathElem, Pattern, Pos, Sep, StableId, Stmt, StrPart, SugarLine, SugarLineKind, TyName,
    TypeDeclKind, TypeParamAst, TypeRef, UnOp, VarDecl,
};
use crate::syntax::foreign_words::{Use, foreign_word};
use crate::syntax::keywords::is_reserved;
use crate::syntax::parser::{IdentMap, parse_with_kind, scan_identities};
use crate::value::{
    Constraint, Identity, MAX_DEFAULT_VALUES, MAX_TYPE_DEPTH, MAX_TYPE_PARTS, TOO_LARGE, Ty,
    TypeDecl, TypeKind, TypeParam, Value, VariantDecl, find_type, finite_float,
};

/// Compiles the sources (modules of the core language and scripts, the save migration file and frozen schemas) into one
/// program. On success, returns the program and the warnings; if there is any error, `Err` with the errors and the
/// warnings. Diagnostics are in the order the sources were given, and in position order within each.
///
/// Each [`Source`] has its kind, so kinds can be mixed. Module names are identifiers and must not collide. Cyclic `use`s
/// can be written, because they are resolved after all modules are read. Reading files is done by the host.
pub fn compile(
    sources: &[Source<'_>],
    registry: &Registry,
    options: &CompileOptions,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let (modules, options) = prepare(sources, options);
    compile_modules_with_options(&modules, registry, &options)
}

/// One input of the compiler: a name, a kind and the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source<'a> {
    /// The module name, or for the save migration file and frozen schemas, the path relative to the project root
    /// (separated by `/`, such as `save.migrations.yomi` or `schema/v2.schema.yomi`).
    pub name: Cow<'a, str>,
    /// The kind of the file.
    pub kind: SourceKind,
    /// The text.
    pub text: &'a str,
    /// The dialect's name, for [`SourceKind::Dialect`].
    dialect: Option<Cow<'a, str>>,
}

impl<'a> Source<'a> {
    /// A module of the core language (`name.yomi`).
    pub fn core(module: impl Into<Cow<'a, str>>, text: &'a str) -> Self {
        Self::new(SourceKind::Core, module, text)
    }

    /// A module of the script DSL (`name.script.yomi`: plain lines, quote lines, stable IDs and `「text」` options).
    pub fn script(module: impl Into<Cow<'a, str>>, text: &'a str) -> Self {
        Self::new(SourceKind::Script, module, text)
    }

    /// A source of the given kind.
    pub fn new(kind: SourceKind, name: impl Into<Cow<'a, str>>, text: &'a str) -> Self {
        Self {
            name: name.into(),
            kind,
            text,
            dialect: None,
        }
    }

    #[cfg(feature = "unstable-dialect")]
    /// A module in a dialect (`name.<dialect>.yomi`; `spec/host/20-dialects.md`), lowered to the core language by the
    /// converter that [`CompileOptions::dialect`] names. Unstable.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn dialect(
        module: impl Into<Cow<'a, str>>,
        dialect: impl Into<Cow<'a, str>>,
        text: &'a str,
    ) -> Self {
        Self::new(SourceKind::Dialect, module, text).with_dialect(Some(dialect))
    }

    /// The dialect's name of a [`SourceKind::Dialect`] source (`None` for other kinds).
    pub fn dialect_name(&self) -> Option<&str> {
        match self.kind {
            SourceKind::Dialect => Some(self.dialect.as_deref().unwrap_or("")),
            _ => None,
        }
    }

    /// Sets the dialect's name.
    #[cfg_attr(
        not(any(feature = "unstable-dialect", feature = "editor")),
        allow(dead_code)
    )]
    pub(crate) fn with_dialect(mut self, dialect: Option<impl Into<Cow<'a, str>>>) -> Self {
        self.dialect = dialect.map(Into::into);
        self
    }

    /// A source named by its path relative to the project root (separated by `/`), with the name and the kind decided by
    /// the file name as [`module_from_path`] does (`story/ch1.script.yomi` is the script module `story::ch1`; the save
    /// migration file and frozen schemas keep the path as their name). `None` for a path that does not end in `.yomi` and
    /// for a contract file (`name.contract.yomi`, read by `yomi-contract`). A
    /// module name that is not an identifier, an unknown DSL name and the old names `migrations.yomi` and `schema/vN.yomi`
    /// are diagnostics.
    pub fn from_path(path: &'a str, text: &'a str) -> Option<Result<Self, Diagnostic>> {
        let file = path.rsplit('/').next().unwrap_or(path);
        let legacy_migrations = file == "migrations.yomi" && !path.contains('/');
        let legacy_schema = path.starts_with("schema/") && !file.ends_with(".schema.yomi");
        if legacy_migrations || legacy_schema {
            return Some(Err(Diagnostic {
                module: if legacy_migrations {
                    migrate::MIGRATIONS_MODULE.to_string()
                } else {
                    path.trim_end_matches(".yomi").to_string()
                },
                line: 1,
                col: 1,
                severity: Severity::Error,
                code: DiagCode::LegacyMigrationFile,
                args: vec![("path", DiagArg::Str(path.to_string()))],
            }));
        }
        #[cfg(feature = "unstable-dialect")]
        if let Some(found) = dialect_from_path(path, text) {
            return Some(found);
        }
        Some(module_from_path(path)?.map(|(module, kind)| {
            if kind.is_module() {
                Self::new(kind, module, text)
            } else {
                Self::new(kind, path, text)
            }
        }))
    }
}

#[cfg(feature = "unstable-dialect")]
/// A path whose DSL name is an identifier that is not a built-in DSL: a dialect file (`spec/host/20-dialects.md` 20.3).
fn dialect_from_path<'a>(path: &'a str, text: &'a str) -> Option<Result<Source<'a>, Diagnostic>> {
    let stem = path.strip_suffix(".yomi")?;
    let (dir, file) = match stem.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, stem),
    };
    let (base, dsl) = file.split_once('.')?;
    if SourceKind::from_dsl_name(dsl).is_some()
        || dsl == modules::CONTRACT_DSL
        || !crate::base::ident::is_identifier(dsl)
        || is_reserved(dsl)
    {
        return None;
    }
    let core_path = match dir {
        Some(d) => format!("{d}/{base}.yomi"),
        None => format!("{base}.yomi"),
    };
    Some(module_from_path(&core_path)?.map(|(module, _)| Source::dialect(module, dsl, text)))
}

/// The diagnostic for the dialect file `module` that cannot be used: `code` is `dialect_converter_missing`,
/// `dialect_feature_disabled` or `dialect_not_formattable`.
pub(crate) fn dialect_unusable(module: &str, dialect: &str, code: DiagCode) -> Diagnostic {
    Diagnostic {
        module: crate::base::ident::normalize_name(module),
        line: 1,
        col: 1,
        severity: Severity::Error,
        code,
        args: vec![("name", DiagArg::Str(dialect.to_string()))],
    }
}

/// Splits the sources into modules and the internal options (kinds, the save migration file and frozen schemas).
pub(crate) fn prepare<'s>(
    sources: &'s [Source<'_>],
    options: &CompileOptions,
) -> (Vec<(&'s str, &'s str)>, CompileOptions) {
    let mut options = options.clone();
    let mut modules = Vec::new();
    for s in sources {
        match s.kind {
            SourceKind::Migrations => options = options.migrations_file(&s.name, s.text),
            SourceKind::Schema => options = options.frozen_schema_file(&s.name, s.text),
            _ => {
                modules.push((&*s.name, s.text));
                if s.kind != SourceKind::Core {
                    options = options.source_kind(&s.name, s.kind);
                } else if crate::syntax::parser::embed::has_dialect_embeds(s.text) {
                    options.embed_files.retain(|m| *m != *s.name);
                    options.embed_files.push(s.name.to_string());
                }
                if let Some(d) = s.dialect_name() {
                    options.dialect_files.retain(|(m, _)| *m != *s.name);
                    options
                        .dialect_files
                        .push((s.name.to_string(), d.to_string()));
                }
            }
        }
    }
    (modules, options)
}

/// The lines (1-based) of a module (its normalized name) that replaced each of its block embeddings in a dialect.
pub(crate) type LoweredLines = (String, Vec<core::ops::Range<u32>>);

/// Compile options. Built from `Default` with methods.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct CompileOptions {
    /// Labels that the host starts from outside (`module::label`; if there is only one module, just the label name also works).
    /// They are excluded from the warning `label_falls_through` (spec 10.5). When empty, labels named `start` are excluded as
    /// start labels (the default of `VmConfig::start`).
    pub entry_labels: Vec<String>,
    /// Makes plain lines, quote lines and option texts without a stable ID a compile error (`missing_text_id`). Without
    /// it, text replacement (localization; `spec/host/05-texts.md`) finds such lines by derived keys, which change when the
    /// text is edited; enable it to require explicit keys. Disabled by default. It is checked as a writing rule even with a
    /// registry that ignores the sugar.
    pub require_text_ids: bool,
    /// Keeps every local variable's value until the end of its scope, so a debugger can show it. By default, the value of a
    /// variable that is never read again may be moved out (faster, but the variable looks empty while stopped in a `fn`).
    pub keep_variables: bool,
    /// Reports what was written for an earlier meaning of the language, for `yomi fix --migrate` to rewrite
    /// (`str_unit_changed`: `s.len()`, `s.chars()`, `s.find(x)`, `s.rfind(x)` of a `str`). Every such call is reported,
    /// as the compiler cannot tell code written before the change from code written after it. Disabled by default.
    pub migrate: bool,
    /// From the sources given to [`compile`]: the save migration files (path, text).
    pub(crate) migration_files: Vec<(String, String)>,
    /// From the sources: the frozen schemas (path, text).
    pub(crate) frozen_schemas: Vec<(String, String)>,
    /// From the sources: the kinds of the modules that are not the core language.
    pub(crate) source_kinds: Vec<(String, SourceKind)>,
    /// The dialects (name, converter module; `spec/host/20-dialects.md` 20.3).
    pub(crate) dialects: Vec<(String, String)>,
    /// From the sources: the dialect files (module, dialect name).
    pub(crate) dialect_files: Vec<(String, String)>,
    /// From the sources: the core language modules with block embeddings in a dialect (`spec/host/20-dialects.md` 20.9).
    pub(crate) embed_files: Vec<String>,
    /// The lines that replaced the block embeddings, in the modules already lowered.
    pub(crate) lowered_lines: Vec<LoweredLines>,
    /// The packages whose modules are named under them ([`CompileOptions::package`]).
    pub(crate) packages: Vec<String>,
    /// The package that is the program's own ([`CompileOptions::root_package`]).
    pub(crate) root_package: Option<String>,
}

pub use crate::base::ops::SourceKind;

impl CompileOptions {
    /// Makes the modules named `name` and `name::…` a package of their own: `pub(crate)` and `crate::` in them mean that
    /// package (`spec/language/09-modules/` 9.5). The CLI calls it for each dependency, and for the root package
    /// when it is a library. Without it, every module of the program is one package.
    pub fn package(mut self, name: impl Into<String>) -> Self {
        self.packages.push(name.into());
        self
    }

    /// Makes the modules named `name` and `name::…` a package of their own, as [`CompileOptions::package`] does, that is
    /// the program's own (the root package): its `migrations` and frozen schemas are given without a package's prefix,
    /// and its schema version is [`Program::schema_version`] (`spec/language/14-migrate.md` 14.6). The CLI calls it for
    /// the root package when it is a library.
    pub fn root_package(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.packages.push(name.clone());
        self.root_package = Some(name);
        self
    }

    /// The packages with schema versions of their own: those given with [`CompileOptions::package`], in that order.
    pub(crate) fn migration_packages(&self) -> Vec<String> {
        self.packages
            .iter()
            .filter(|p| self.root_package.as_ref() != Some(*p))
            .cloned()
            .collect()
    }

    /// Sets whether every local variable keeps its value ([`CompileOptions::keep_variables`]).
    pub fn keep_variables(mut self, on: bool) -> Self {
        self.keep_variables = on;
        self
    }

    /// Sets whether what was written for an earlier meaning is reported ([`CompileOptions::migrate`]).
    pub fn migrate(mut self, on: bool) -> Self {
        self.migrate = on;
        self
    }

    /// Sets whether text lines without a stable ID are errors ([`CompileOptions::require_text_ids`]).
    pub fn require_text_ids(mut self, on: bool) -> Self {
        self.require_text_ids = on;
        self
    }

    pub(crate) fn migrations_file(mut self, path: &str, source: &str) -> Self {
        self.migration_files
            .push((path.to_string(), source.to_string()));
        self
    }

    pub(crate) fn frozen_schema_file(mut self, path: &str, source: &str) -> Self {
        self.frozen_schemas
            .push((path.to_string(), source.to_string()));
        self
    }

    /// Setting a module twice keeps the last kind.
    pub(crate) fn source_kind(mut self, module: &str, kind: SourceKind) -> Self {
        self.source_kinds.retain(|(m, _)| m != module);
        self.source_kinds.push((module.to_string(), kind));
        self
    }

    #[cfg(feature = "unstable-dialect")]
    /// Makes the module `module` the converter of the dialect `name` (`spec/host/20-dialects.md` 20.3). Setting a name
    /// twice keeps the last module. Unstable.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn dialect(mut self, name: &str, module: &str) -> Self {
        self.dialects.retain(|(n, _)| n != name);
        self.dialects.push((name.to_string(), module.to_string()));
        self
    }

    /// Adds one start label (`module::label`).
    pub fn entry_label(mut self, label: &str) -> Self {
        self.entry_labels.push(label.to_string());
        self
    }
}

/// The type of a local variable (bound by `let`, `for` or `match`) as decided by the compiler. For editors and tools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalType {
    /// Module name.
    pub module: String,
    /// The line of the name (1-based).
    pub line: u32,
    /// The column of the name (1-based, in characters).
    pub col: u32,
    /// The type (`int`, `list<str>`, `module.TypeName`).
    pub ty: String,
}

/// A collecting block (a block argument that collects a `list`) and the module whose names can be written in it without
/// `module.`, as decided by the compiler. For editors and tools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockModule {
    /// Module name.
    pub module: String,
    /// The line of `{` (1-based).
    pub line: u32,
    /// The column of `{` (1-based, in characters).
    pub col: u32,
    /// The module or package (as written in the script) whose `fn`, query commands and `const` can be written without
    /// `module.`. `None` when no names can be written that way.
    pub omit: Option<String>,
}

/// A receiver block (a function block whose first parameter is `&mut T`) and the receiver's type, as decided by the
/// compiler. For editors and tools (the methods of the type can be called in it without the receiver).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiverBlock {
    /// Module name.
    pub module: String,
    /// The line of `{` (1-based).
    pub line: u32,
    /// The column of `{` (1-based, in characters).
    pub col: u32,
    /// The receiver's type, as diagnostics name it (`game::Pen`).
    pub ty: String,
}

/// What the compiler decided about a script, for editors and tools: the types of local variables and the collecting
/// blocks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inference {
    /// The types of local variables (bound by `let`, `for` or `match`).
    pub locals: Vec<LocalType>,
    /// The collecting blocks, in source order.
    pub blocks: Vec<BlockModule>,
    /// The receiver blocks, in source order.
    pub receivers: Vec<ReceiverBlock>,
    /// The bare names written where the type is an `enum` (where a variant can be written by name alone), in source
    /// order. Recorded whether or not the name is one of its variants, so that editors can complete it.
    pub variant_hints: Vec<VariantHint>,
    /// The numeric literals read as `fixed` (where a `fixed` is expected), in source order.
    pub fixed_literals: Vec<FixedLiteral>,
}

/// A numeric literal read as `fixed`, as decided by the compiler. For editors and tools (to show the value it rounds to).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixedLiteral {
    /// Module name.
    pub module: String,
    /// The line of the literal (1-based; for a negative literal, of its `-`).
    pub line: u32,
    /// The column of the literal (1-based, in characters).
    pub col: u32,
    /// The value.
    pub value: crate::value::Fixed,
    /// Whether the written number is exactly the value (`0.5` is; `0.1` is rounded to `0.100006103515625`).
    pub exact: bool,
}

/// A bare name written where the type is an `enum`, as decided by the compiler. For editors and tools.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantHint {
    /// Module name.
    pub module: String,
    /// The line of the name (1-based).
    pub line: u32,
    /// The column of the name (1-based, in characters).
    pub col: u32,
    /// The `enum` type (written as in [`LocalType::ty`]).
    pub ty: String,
    /// For a pattern in a core language file, where the variant is written with its type: the type as it can be written
    /// there (`Type` or `module::Type`). `None` for a value, in the script DSL, and where `use Type::*` brings the
    /// variants in.
    pub qualify: Option<String>,
}

/// Compiles the sources and returns what the compiler decided. Even if compilation fails, returns what was decided.
pub fn infer(sources: &[Source<'_>], registry: &Registry) -> Inference {
    infer_facts(sources, registry).inference
}

/// What the compiler decided about a script, with what only the editor queries use.
#[derive(Debug, Default)]
pub(crate) struct Facts {
    pub(crate) inference: Inference,
    /// Method calls (`x.name(…)`) of the `fn`s of inherent `impl`s.
    pub(crate) methods: Vec<MethodRef>,
}

/// A method call resolved to a `fn` of an inherent `impl`.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MethodRef {
    /// The module of the call.
    pub(crate) module: String,
    /// The line of the method name (1-based).
    pub(crate) line: u32,
    /// The column of the method name (1-based, in characters).
    pub(crate) col: u32,
    /// The module of the `impl`.
    pub(crate) owner: String,
    /// The type name without its module.
    pub(crate) ty: String,
    pub(crate) name: String,
}

/// [`infer`] with what only the editor queries use.
pub(crate) fn infer_facts(sources: &[Source<'_>], registry: &Registry) -> Facts {
    let mut facts = Facts::default();
    let (modules, options) = prepare(sources, &CompileOptions::default());
    let (modules, options) = without_dialects(&modules, &options);
    let _ = compile_modules_core(
        &modules,
        registry,
        &options,
        &mut Vec::new(),
        &mut facts,
        None,
        &mut None,
    );
    facts
}

/// Finds the types of local variables (the `locals` of [`infer`]). Even if compilation fails, returns those whose types
/// were decided.
pub fn infer_local_types(sources: &[Source<'_>], registry: &Registry) -> Vec<LocalType> {
    infer(sources, registry).locals
}

/// [`compile`] with the modules and the internal options already split.
pub(crate) fn compile_modules_with_options(
    modules: &[(&str, &str)],
    registry: &Registry,
    options: &CompileOptions,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    compile_modules_cached(
        modules,
        registry,
        options,
        &mut Dialects::default(),
        &mut Vec::new(),
    )
}

/// What [`ProgramCache`] keeps of dialect files between compilations (nothing without the feature `unstable-dialect`).
#[cfg(feature = "unstable-dialect")]
pub(crate) type Dialects = crate::dialect::DialectCache;
#[cfg(not(feature = "unstable-dialect"))]
pub(crate) type Dialects = ();

/// [`compile_modules_with_options`], taking the converters and the lowered dialect files from `dialects` when their
/// inputs are the same. When compilation fails, `failed_sites` gets the lines that can have stable IDs (for `assign-ids`).
pub(crate) fn compile_modules_cached(
    modules: &[(&str, &str)],
    registry: &Registry,
    options: &CompileOptions,
    dialects: &mut Dialects,
    failed_sites: &mut Vec<IdSite>,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    #[cfg(not(feature = "unstable-dialect"))]
    let _ = dialects;
    if !options.dialect_files.is_empty() || !options.embed_files.is_empty() {
        #[cfg(feature = "unstable-dialect")]
        return crate::dialect::compile(modules, registry, options, dialects, failed_sites);
        #[cfg(not(feature = "unstable-dialect"))]
        return Err(disabled_dialects(modules, options));
    }
    compile_modules_impl(modules, registry, options, failed_sites)
}

/// Without the feature `unstable-dialect`: `dialect_feature_disabled` for each dialect file and each block embedding in a
/// dialect.
#[cfg(not(feature = "unstable-dialect"))]
fn disabled_dialects(modules: &[(&str, &str)], options: &CompileOptions) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = options
        .dialect_files
        .iter()
        .map(|(m, d)| dialect_unusable(m, d, DiagCode::DialectFeatureDisabled))
        .collect();
    for m in &options.embed_files {
        let Some((_, text)) = modules.iter().find(|(n, _)| n == m) else {
            continue;
        };
        for (pos, dialect) in crate::syntax::parser::embed::dialect_heads(text) {
            let mut d = dialect_unusable(m, &dialect, DiagCode::DialectFeatureDisabled);
            (d.line, d.col) = (pos.line, pos.col);
            out.push(d);
        }
    }
    out
}

/// The modules and options without the dialect files (for what reads the modules alone: inference).
pub(crate) fn without_dialects<'s>(
    modules: &[(&'s str, &'s str)],
    options: &CompileOptions,
) -> (Vec<(&'s str, &'s str)>, CompileOptions) {
    let mut options = options.clone();
    let files = core::mem::take(&mut options.dialect_files);
    options.embed_files.clear();
    options
        .source_kinds
        .retain(|(_, k)| *k != SourceKind::Dialect);
    let modules = modules
        .iter()
        .filter(|(m, _)| !files.iter().any(|(f, _)| f == m))
        .copied()
        .collect();
    (modules, options)
}

/// The result of [`ProgramCache::compile`]: the program and the warnings, or the diagnostics.
pub type CachedCompile = Result<(alloc::sync::Arc<Program>, Vec<Diagnostic>), Vec<Diagnostic>>;

/// Keeps the results of recent compilations in memory, and returns the same result when the registry, the sources and the
/// options are the same as in an earlier call. For hosts that compile the same sources many times (editors, tools).
///
/// The registry is identified by [`Registry::revision`], so a registry that was changed or built again is compiled again.
/// Nothing is written to disk.
///
/// With dialect files (feature `unstable-dialect`), the compiled converters and each lowered dialect file are also kept,
/// and used again while the modules they come from are the same, even when other sources changed.
#[derive(Debug, Default)]
pub struct ProgramCache {
    /// The most recently used entry is first.
    entries: Vec<CacheEntry>,
    /// The compiled converters and the lowered dialect files, used again when only other files changed.
    dialects: Dialects,
}

#[derive(Debug)]
struct CacheEntry {
    revision: u64,
    sources: Vec<(String, String)>,
    options: CompileOptions,
    result: CachedCompile,
}

/// The number of results kept.
const CACHE_ENTRIES: usize = 8;

impl ProgramCache {
    /// An empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Compiles `sources` as [`compile`] does, or returns the result kept from an earlier call.
    pub fn compile(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
    ) -> CachedCompile {
        let (modules, options) = prepare(sources, options);
        let (modules, options) = (&modules[..], &options);
        let found = self.entries.iter().position(|e| {
            e.revision == registry.revision()
                && e.options == *options
                && e.sources.len() == modules.len()
                && e.sources
                    .iter()
                    .zip(modules)
                    .all(|((m, s), (m2, s2))| m == m2 && s == s2)
        });
        if let Some(i) = found {
            self.entries[..=i].rotate_right(1);
            return self.entries[0].result.clone();
        }
        let result = compile_modules_cached(
            modules,
            registry,
            options,
            &mut self.dialects,
            &mut Vec::new(),
        )
        .map(|(program, warnings)| (alloc::sync::Arc::new(program), warnings));
        self.entries.insert(
            0,
            CacheEntry {
                revision: registry.revision(),
                sources: modules
                    .iter()
                    .map(|(m, s)| (m.to_string(), s.to_string()))
                    .collect(),
                options: options.clone(),
                result: result.clone(),
            },
        );
        self.entries.truncate(CACHE_ENTRIES);
        result
    }

    /// Forgets all results.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.dialects = Dialects::default();
    }

    /// The converters and the lowered dialect files kept, for the editor queries.
    #[cfg(feature = "editor")]
    pub(crate) fn dialects(&mut self) -> &mut Dialects {
        &mut self.dialects
    }
}

/// The body that compiles multiple modules in order. On success, the program and warnings. On failure, the diagnostics
/// (errors and warnings). When compilation fails, adds the lines that can have stable IDs to `failed_sites` (for
/// `assign-ids`).
fn compile_modules_impl(
    modules: &[(&str, &str)],
    registry: &Registry,
    options: &CompileOptions,
    failed_sites: &mut Vec<IdSite>,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    compile_modules_core(
        modules,
        registry,
        options,
        failed_sites,
        &mut Facts::default(),
        None,
        &mut None,
    )
}

impl Compiler<'_> {
    /// The table of declarations of the module being read.
    fn md(&self) -> &ModDecl {
        &self.modules[self.cur_mod]
    }

    /// Returns the declarations of the current module in a mutable form.
    fn md_mut(&mut self) -> &mut ModDecl {
        &mut self.modules[self.cur_mod]
    }

    /// Adds a diagnostic (error or warning) with its position, code and arguments.
    fn diag(
        &mut self,
        severity: Severity,
        pos: Pos,
        code: DiagCode,
        mut args: Vec<(&'static str, DiagArg)>,
    ) {
        if !self.open.is_empty() && self.settle_diag(severity, pos, &mut args) {
            return;
        }
        let d = Diagnostic {
            module: self.modules[self.cur_mod].name.clone(),
            line: pos.line,
            col: pos.col,
            severity,
            code,
            args,
        };
        if self.by_sites.contains(&(self.cur_mod, pos)) && self.diags.contains(&d) {
            return;
        }
        self.diags.push(d);
    }

    /// Adds an error diagnostic.
    fn error(&mut self, pos: Pos, code: DiagCode, args: Vec<(&'static str, DiagArg)>) {
        self.diag(Severity::Error, pos, code, args);
    }

    /// A type mismatch error (`expected` and `found` are type names).
    fn type_mismatch(&mut self, pos: Pos, expected: &str, found: &str) {
        self.error(
            pos,
            DiagCode::TypeMismatch,
            vec![("expected", s(expected)), ("found", s(found))],
        );
    }

    /// An error for a wrong number of arguments.
    fn arg_count_error(&mut self, name: &str, expected: usize, found: usize, pos: Pos) {
        self.error(
            pos,
            DiagCode::ArgCount,
            vec![
                ("name", s(name)),
                ("expected", DiagArg::Int(expected as i64)),
                ("found", DiagArg::Int(found as i64)),
            ],
        );
    }

    /// An error whose only argument is a name (`name`).
    fn name_error(&mut self, pos: Pos, code: DiagCode, name: &str) {
        let mut args = vec![("name", s(name))];
        if code == DiagCode::UnknownType
            && let Some((_, Use::Type(new))) = foreign_word(name)
        {
            args.push(("new", s(new)));
        }
        self.error(pos, code, args);
    }

    /// `private_item` for `written`, with where `pub` would go in module `midx` (`decl`, when known).
    fn private_item_error(&mut self, pos: Pos, written: &str, decl: Option<(usize, Pos)>) {
        // `pub(…)` limits where the item is seen (its scope is kept by the name in its module)
        let restricted = decl.is_some_and(|(midx, _)| {
            let scopes = &self.modules[midx].scopes;
            let mut rest = written;
            loop {
                if scopes.contains_key(rest) {
                    break true;
                }
                match rest.split_once("::") {
                    Some((_, tail)) => rest = tail,
                    None => break false,
                }
            }
        });
        let vis = if restricted { "restricted" } else { "private" };
        let mut args = vec![("name", s(written)), ("vis", s(vis))];
        args.extend(self.decl_args(decl));
        self.error(pos, DiagCode::PrivateItem, args);
    }

    /// The arguments `decl_module`, `decl_line` and `decl_col` of `private_item` / `private_field`: where `pub` would go.
    fn decl_args(&self, decl: Option<(usize, Pos)>) -> Vec<(&'static str, DiagArg)> {
        let Some((m, p)) = decl else {
            return Vec::new();
        };
        let Some(module) = self.modules.get(m) else {
            return Vec::new();
        };
        vec![
            ("decl_module", s(&module.name)),
            ("decl_line", DiagArg::Int(i64::from(p.line))),
            ("decl_col", DiagArg::Int(i64::from(p.col))),
        ]
    }

    /// `module_not_imported` for `name`, with the path to write in the `use` (`std::text` for a package, the whole path
    /// for a module of the program).
    fn module_not_imported(&mut self, pos: Pos, name: &str) {
        let path = if let Some(i) = self.module_last.get(name) {
            self.modules[*i].name.clone()
        } else if let Some(ns) = self.registry.package_namespace(name) {
            // A package in a namespace (`std::text`, `present::audio`)
            format!("{ns}::{name}")
        } else {
            name.to_string()
        };
        self.error(
            pos,
            DiagCode::ModuleNotImported,
            vec![("name", s(name)), ("path", s(&path))],
        );
    }

    /// Compares the type of argument `i` (counted from 0) of `callee` with the expected type (`arg_type_mismatch`, naming the
    /// parameter, or its position counted from 1 when it has no name). Does nothing if either is unknown (the error is
    /// already reported).
    fn check_arg_type(
        &mut self,
        (callee, i, param): (&str, usize, Option<&str>),
        arg: &Expr,
        want: Option<&Ty>,
        got: Option<&Ty>,
    ) {
        if let (Some(w), Some(g)) = (want, got)
            && g != w
        {
            let param = param.map_or_else(|| (i + 1).to_string(), str::to_string);
            self.error(
                arg.pos(),
                DiagCode::ArgTypeMismatch,
                vec![
                    ("name", s(callee)),
                    ("arg", s(&param)),
                    ("expected", s(&w.name())),
                    ("found", s(&g.name())),
                ],
            );
        }
    }

    /// Adds a warning diagnostic. Warnings about unreachable patterns at the same position are not repeated.
    fn warn(&mut self, pos: Pos, code: DiagCode, args: Vec<(&'static str, DiagArg)>) {
        // Even if a pattern is unreachable for two reasons (already exhaustive, or a repeated pattern), there is only one warning
        if code == DiagCode::UnreachablePattern
            && self.diags.iter().any(|d| {
                d.code == code
                    && d.line == pos.line
                    && d.col == pos.col
                    && d.module == self.modules[self.cur_mod].name
            })
        {
            return;
        }
        self.diag(Severity::Warning, pos, code, args);
    }

    /// The warning for declaring a variable with the same name as a built-in function.
    fn warn_if_builtin(&mut self, name: &str, pos: Pos) {
        if is_builtin_fn(name) {
            self.warn(pos, DiagCode::ShadowedBuiltin, vec![("name", s(name))]);
        }
    }

    /// Returns the state of the label being compiled (not called outside a label).
    fn ctx(&mut self) -> &mut LabelCtx {
        self.cur.as_mut().expect("ラベルの中")
    }

    /// Makes an IR expression.
    fn node(&mut self, kind: ExprKind, line: u32) -> ExprId {
        self.contract_calls |= self.in_contract && contracts::may_run_fn(&kind);
        self.ctx().ir.expr(kind, line)
    }

    /// Adds the depth check to an expression that makes a value of type `ty`, when values of that type may nest deeply.
    /// `room` is the number of levels above the place where the value goes (0 for a value of its own).
    fn depth_checked(&mut self, (ty, id): Typed, room: u32) -> Typed {
        let ty = self.settled_opt(ty);
        match &ty {
            Some(t) if t.may_nest_deeply(&self.types) => {
                let line = self.ctx().ir.exprs[id].line;
                let limit = crate::value::MAX_VALUE_DEPTH.saturating_sub(room);
                let checked = self.node(ExprKind::CheckDepth { expr: id, limit }, line);
                (ty, checked)
            }
            _ => (ty, id),
        }
    }

    /// An expression that produced a diagnostic (not turned into code).
    fn error_node(&mut self) -> ExprId {
        self.node(ExprKind::Error, 0)
    }

    /// The value `()` of a call without a return value whose value is received: warns (`call_without_value`), runs the
    /// call, and gives `()`.
    fn unit_of_call(&mut self, pos: Pos, name: &str, call: ExprId) -> Typed {
        self.warn(pos, DiagCode::CallWithoutValue, vec![("name", s(name))]);
        let mut stmts = Vec::new();
        self.push_stmt(&mut stmts, StmtKind::Eval(call), pos.line);
        let value = self.node(ExprKind::Const(Value::Unit), pos.line);
        let id = self.node(ExprKind::Block { stmts, value }, pos.line);
        (Some(Ty::Unit), id)
    }

    /// Makes an IR statement and adds it to `out`.
    fn push_stmt(&mut self, out: &mut Vec<StmtId>, kind: StmtKind, line: u32) {
        let id = self.ctx().ir.stmt(kind, line);
        out.push(id);
    }

    /// The stop point information of a stop point expression.
    fn stop_info_mut(&mut self, id: ExprId) -> &mut StopInfo {
        match &mut self.ctx().ir.exprs[id].kind {
            ExprKind::Stop(stop) => &mut stop.info,
            other => unreachable!("停止点の式のはず: {other:?}"),
        }
    }
}

mod attrs;
pub(crate) mod builtin_methods;
mod contracts;
mod decl;
mod delegate;
mod expr;
pub(crate) mod heads;
mod lower;
mod stmt;

/// Short forms of [`compile`] for the crate's own tests.
#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// The modules as scripts.
    pub(crate) fn scripts<'a>(modules: &[(&'a str, &'a str)]) -> Vec<Source<'a>> {
        modules.iter().map(|(m, s)| Source::script(*m, s)).collect()
    }

    pub(crate) fn compile_script_modules(
        modules: &[(&str, &str)],
        registry: &Registry,
    ) -> Result<Program, Vec<Diagnostic>> {
        compile(&scripts(modules), registry, &CompileOptions::default()).map(|(p, _)| p)
    }

    pub(crate) fn compile_script_with_warnings(
        source: &str,
        module: &str,
        registry: &Registry,
    ) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
        compile(
            &[Source::script(module, source)],
            registry,
            &CompileOptions::default(),
        )
    }

    pub(crate) fn compile_script(
        source: &str,
        module: &str,
        registry: &Registry,
    ) -> Result<Program, Vec<Diagnostic>> {
        compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
    }

    /// The modules as the core language.
    pub(crate) fn compile_modules(
        modules: &[(&str, &str)],
        registry: &Registry,
    ) -> Result<Program, Vec<Diagnostic>> {
        compile_modules_with_options(modules, registry, &CompileOptions::default()).map(|(p, _)| p)
    }

    impl CompileOptions {
        /// The save migration file, as `save.migrations.yomi`.
        pub(crate) fn migrations(self, source: &str) -> Self {
            self.migrations_file("save.migrations.yomi", source)
        }
    }
}
#[cfg(test)]
pub(crate) use test_support::*;

pub(crate) mod migrate;
#[cfg(feature = "dev")]
pub(crate) use migrate::signature as signature_of;
mod model;
mod modules;
pub use modules::module_from_path;
pub(crate) mod repl;

use crate::program::MigrateCode;
pub(crate) use model::is_builtin_fn;
use model::*;
use modules::*;
use stmt::shape::*;
