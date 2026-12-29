//! Dialects: files and blocks that a converter written in Yomi turns into the core language (feature `unstable-dialect`).

use crate::prelude::*;
use crate::value::OptionValue;

use crate::base::ident::{is_identifier, normalize_name};
use crate::compile::{CompileOptions, Source, SourceKind, prepare};
use crate::diag::{DiagArg, DiagCode, Diagnostic, Severity};
use crate::host::package::{Package, PackageReg};
use crate::host::registry::Registry;
use crate::program::{IdSite, Program};
use crate::value::{Shared, StructValue, Value};
use crate::vm::{Vm, VmConfig, VmErrorKind};

mod cache;
mod converter;
mod lower;
mod mapping;
mod positions;
mod read;

pub(crate) use cache::*;
use converter::*;
pub(crate) use lower::*;
pub(crate) use mapping::*;
pub(crate) use read::*;

/// The package `dialect`: the types converters use (`dialect::Lowered`, `dialect::Problem`, `dialect::Token`,
/// `dialect::TokenKind`). Register it in the registry of a host that compiles dialect files
/// (`registry.package::<Dialect>()`).
pub struct Dialect;

impl Package for Dialect {
    const NAME: &'static str = "dialect";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source(include_str!("dialect/dialect.yomi"));
    }
}

/// A range of a dialect file to highlight ([`dialect_tokens`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialectToken {
    /// The line (1-based).
    pub line: u32,
    /// The column (1-based, in characters).
    pub col: u32,
    /// The length in characters.
    pub len: u32,
    /// What the range is.
    pub kind: DialectTokenKind,
}

/// What a highlighted range is (`dialect::TokenKind`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialectTokenKind {
    /// A keyword.
    Keyword,
    /// A name.
    Name,
    /// A string.
    Str,
    /// A number.
    Number,
    /// An operator.
    Operator,
    /// A comment.
    Comment,
}

impl DialectTokenKind {
    /// The stable lowercase name: `keyword`, `name`, `str`, `number`, `operator` or `comment`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keyword => "keyword",
            Self::Name => "name",
            Self::Str => "str",
            Self::Number => "number",
            Self::Operator => "operator",
            Self::Comment => "comment",
        }
    }

    fn from_variant(name: &str) -> Option<Self> {
        let name = name.rsplit("::").next().unwrap_or(name);
        Some(match name {
            "Keyword" => Self::Keyword,
            "Name" => Self::Name,
            "Str" => Self::Str,
            "Number" => Self::Number,
            "Operator" => Self::Operator,
            "Comment" => Self::Comment,
            _ => return None,
        })
    }
}

/// Dialect names that cannot be used: the built-in DSL names and the package's name.
const RESERVED: &[&str] = &["script", "migrations", "schema", "contract", "dialect"];

/// Formats the dialect file `name` among `sources` with its converter's `fn format(input: dialect::Input) -> Option<str>`.
/// `Ok(None)` when the converter has no `format`, it returns `None`, or `name` is not a dialect file. `Err` when the
/// converter does not compile, or `format` stops with a runtime error (`dialect_failed`).
pub fn format_dialect(
    sources: &[Source<'_>],
    registry: &Registry,
    options: &CompileOptions,
    name: &str,
) -> Result<Option<String>, Vec<Diagnostic>> {
    DialectCache::default().format(sources, registry, options, name)
}

/// The ranges to highlight in the dialect file `name` among `sources`, from its converter's
/// `fn tokens(input: dialect::Input) -> list<dialect::Token>`. Empty when the converter has no `tokens`, does not compile or stops
/// with a runtime error, or `name` is not a dialect file. Ranges with a line, column or length below 1 are left out.
pub fn dialect_tokens(
    sources: &[Source<'_>],
    registry: &Registry,
    options: &CompileOptions,
    name: &str,
) -> Vec<DialectToken> {
    DialectCache::default().tokens(sources, registry, options, name)
}

/// What the converter's `fn lower(input: dialect::Input) -> dialect::Lowered` returned for one dialect file, as it returned it
/// (nothing is dropped or clamped; `spec/host/20-dialects.md` 20.7a). Columns and lengths are in grapheme clusters.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DialectLowered {
    /// `core`.
    pub core: String,
    /// `lines`.
    pub lines: Vec<i64>,
    /// `spans`.
    pub spans: Vec<DialectSpan>,
    /// `problems`.
    pub problems: Vec<DialectProblem>,
}

/// A `dialect::Span`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialectSpan {
    /// The line of `core` (from 1).
    pub core_line: i64,
    /// The column of `core` (from 1).
    pub core_col: i64,
    /// The length on the side of `core`.
    pub core_len: i64,
    /// The line of the dialect file (from 1).
    pub line: i64,
    /// The column of the dialect file (from 1).
    pub col: i64,
    /// The length.
    pub len: i64,
}

/// A `dialect::Problem`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectProblem {
    /// The line of the dialect file (from 1).
    pub line: i64,
    /// The column of the dialect file (from 1).
    pub col: i64,
    /// The message.
    pub message: String,
    /// An error or a warning.
    pub severity: Severity,
    /// `fixes`.
    pub fixes: Vec<DialectFix>,
}

/// A `dialect::Action`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectFix {
    /// The title.
    pub title: String,
    /// The edits.
    pub edits: Vec<DialectEdit>,
}

/// A `dialect::Edit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialectEdit {
    /// The line of the dialect file (from 1).
    pub line: i64,
    /// The column of the dialect file (from 1).
    pub col: i64,
    /// The length.
    pub len: i64,
    /// The text that replaces the range.
    pub text: String,
}

/// A mapping in a [`DialectLowered`] that does not fit the files (`spec/host/20-dialects.md` 20.7a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DialectMappingError {
    /// `lines` does not have one item for each line of `core`.
    LineCount {
        /// The number of items of `lines`.
        lines: usize,
        /// The number of lines of `core`.
        core_lines: usize,
    },
    /// An item of `lines` is not a line of the dialect file.
    LineOutOfRange {
        /// The place of the item in `lines` (from 1).
        index: usize,
        /// The item.
        line: i64,
    },
    /// A span reaches outside the core source or the dialect file, or has a length below 1.
    SpanOutOfRange {
        /// The place of the span in `spans` (from 1).
        index: usize,
    },
    /// Two spans overlap on the side of `core`.
    SpansOverlap {
        /// The place of the first span in `spans` (from 1).
        first: usize,
        /// The place of the second span.
        second: usize,
    },
}

impl core::fmt::Display for DialectMappingError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DialectMappingError::LineCount { lines, core_lines } => {
                write!(f, "line_count ({lines} items for {core_lines} lines)")
            }
            DialectMappingError::LineOutOfRange { index, line } => {
                write!(f, "line_out_of_range (item {index}: {line})")
            }
            DialectMappingError::SpanOutOfRange { index } => {
                write!(f, "span_out_of_range (span {index})")
            }
            DialectMappingError::SpansOverlap { first, second } => {
                write!(f, "spans_overlap (spans {first} and {second})")
            }
        }
    }
}

impl core::error::Error for DialectMappingError {}

impl DialectLowered {
    /// The mappings that do not fit `core` and the dialect file `src`, in the order of the checks: `lines`, then each
    /// span, then the overlaps.
    pub fn mapping_errors(&self, src: &str) -> Vec<DialectMappingError> {
        let mut out = Vec::new();
        let (core_rows, src_rows) = (Rows::new(&self.core), Rows::new(src));
        let core_lines = core_rows.len();
        let dialect_lines = src_rows.len().max(1) as i64;
        if self.lines.len() != core_lines {
            out.push(DialectMappingError::LineCount {
                lines: self.lines.len(),
                core_lines,
            });
        }
        for (i, &line) in self.lines.iter().enumerate() {
            if !(1..=dialect_lines).contains(&line) {
                out.push(DialectMappingError::LineOutOfRange { index: i + 1, line });
            }
        }
        let width = |rows: &Rows<'_>, line: i64| -> Option<i64> {
            let count = rows.len().max(1) as i64;
            (1..=count)
                .contains(&line)
                .then(|| crate::text::graphemes(rows.get(line as u32)).count() as i64)
        };
        let fits = |rows: &Rows<'_>, line: i64, col: i64, len: i64| {
            width(rows, line).is_some_and(|w| {
                col >= 1 && len >= 1 && col.checked_add(len).is_some_and(|end| end <= w + 1)
            })
        };
        for (i, sp) in self.spans.iter().enumerate() {
            if !fits(&core_rows, sp.core_line, sp.core_col, sp.core_len)
                || !fits(&src_rows, sp.line, sp.col, sp.len)
            {
                out.push(DialectMappingError::SpanOutOfRange { index: i + 1 });
            }
        }
        for (i, a) in self.spans.iter().enumerate() {
            for (j, b) in self.spans.iter().enumerate().skip(i + 1) {
                if a.core_line == b.core_line
                    && a.core_col < b.core_col.saturating_add(b.core_len)
                    && b.core_col < a.core_col.saturating_add(a.core_len)
                {
                    out.push(DialectMappingError::SpansOverlap {
                        first: i + 1,
                        second: j + 1,
                    });
                }
            }
        }
        out
    }
}

/// Runs the converter's `lower` on the dialect file `name` among `sources` and returns what it returned, without the
/// checks of compiling (`spec/host/20-dialects.md` 20.7a). `Ok(None)` when `name` is not a dialect file. `Err` when its
/// dialect cannot be used, the converter does not compile, has no `lower`, stops with a runtime error or returns a value
/// of another shape (`dialect_failed`).
pub fn lower_dialect(
    sources: &[Source<'_>],
    registry: &Registry,
    options: &CompileOptions,
    name: &str,
) -> Result<Option<DialectLowered>, Vec<Diagnostic>> {
    DialectCache::default().lower_raw(sources, registry, options, name)
}

#[cfg(test)]
mod tests;
