//! A lowered file, and positions between it and its dialect file.

use super::*;

/// A dialect file lowered to the core language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lowered {
    /// The core source.
    pub(super) core: String,
    /// The dialect line of each core line.
    pub(super) lines: Vec<i64>,
    /// The column mapping (`dialect::Span`; the ones out of range are dropped).
    pub(super) spans: Vec<SpanMap>,
    /// For a core language file, the core lines (1-based) of each block embedding.
    pub(super) blocks: Vec<core::ops::Range<u32>>,
}

/// `core_len` grapheme clusters from `core_col` of the core line `core_line` came from `len` clusters from `col` of the
/// dialect line `line` (`dialect::Span`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SpanMap {
    pub(super) core_line: u32,
    pub(super) core_col: u32,
    pub(super) core_len: u32,
    pub(super) line: u32,
    pub(super) col: u32,
    pub(super) len: u32,
}

/// How a position or a range of the core source was put back into the dialect file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mapped {
    /// Through a span whose two sides have the same length (an edit there rewrites the same characters).
    Exact,
    /// Through a span whose two sides have different lengths.
    Span,
    /// No span: to column 1 of the line that `lines` gives.
    Line,
}

impl Lowered {
    /// The core source.
    #[cfg(feature = "editor")]
    pub(crate) fn core(&self) -> &str {
        &self.core
    }

    /// The dialect line of the core line `line` (1 when there is none).
    pub(crate) fn dialect_line(&self, line: u32) -> u32 {
        self.lines
            .get((line as usize).wrapping_sub(1))
            .map_or(1, |&n| n as u32)
    }

    /// The core position (column in Unicode scalar values) of the position `(line, col)` of the dialect file `src`, by the
    /// shortest span that includes it (`spec/host/20-dialects.md` 20.4a). `None` when no span includes it.
    #[cfg(feature = "editor")]
    pub(crate) fn core_pos(&self, src: &str, line: u32, col: u32) -> Option<(u32, u32)> {
        let c = grapheme_col(line_of(src, line), col);
        let (_, s) = self
            .spans
            .iter()
            .enumerate()
            .filter(|(_, s)| s.line == line && s.col <= c && c <= s.col.saturating_add(s.len))
            .min_by_key(|(i, s)| (s.len, *i))?;
        let core_col = s.core_col.saturating_add((c - s.col).min(s.core_len));
        Some((
            s.core_line,
            scalar_col(line_of(&self.core, s.core_line), core_col),
        ))
    }

    /// The range of the dialect file `src` of the core range from `start` to `end` (columns in Unicode scalar values),
    /// by the shortest span that includes both ends; otherwise the empty range at column 1 of the line `lines` gives.
    pub(crate) fn dialect_range(
        &self,
        src: &str,
        start: (u32, u32),
        end: (u32, u32),
    ) -> ((u32, u32), (u32, u32), Mapped) {
        let row = |line| line_of(src, line);
        self.put_back(line_of(&self.core, start.0), row, &self.spans, start, end)
    }

    /// [`Lowered::dialect_range`] with the core line `core_line` of `start`, the lines of the dialect file and the spans to
    /// look in (at least those of that core line, in order).
    pub(super) fn put_back<'a, 's>(
        &self,
        core_line: &str,
        row: impl Fn(u32) -> &'a str,
        spans: impl IntoIterator<Item = &'s SpanMap>,
        start: (u32, u32),
        end: (u32, u32),
    ) -> ((u32, u32), (u32, u32), Mapped) {
        let (a, b) = (
            grapheme_col(core_line, start.1),
            grapheme_col(core_line, end.1),
        );
        let found = spans
            .into_iter()
            .filter(|s| {
                start.0 == end.0
                    && s.core_line == start.0
                    && s.core_col <= a
                    && b <= s.core_col.saturating_add(s.core_len)
            })
            .min_by_key(|s| s.core_len);
        let Some(s) = found else {
            let line = self.dialect_line(start.0);
            return ((line, 1), (line, 1), Mapped::Line);
        };
        let row = row(s.line);
        let back = |c: u32| {
            scalar_col(
                row,
                s.col
                    .saturating_add(c.saturating_sub(s.core_col).min(s.len)),
            )
        };
        let mapped = if s.len == s.core_len {
            Mapped::Exact
        } else {
            Mapped::Span
        };
        ((s.line, back(a)), (s.line, back(b)), mapped)
    }
}

/// The line `line` (1-based) of `text`, without its line break (empty past the end).
pub(super) fn line_of(text: &str, line: u32) -> &str {
    text.lines()
        .nth((line as usize).wrapping_sub(1))
        .unwrap_or("")
}

/// The lines of a text, split once for the many lookups of one result.
pub(super) struct Rows<'a>(Vec<&'a str>);

impl<'a> Rows<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Rows(text.lines().collect())
    }

    /// The number of lines (as `line_count`).
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    /// As `line_of`.
    pub(super) fn get(&self, line: u32) -> &'a str {
        self.0
            .get((line as usize).wrapping_sub(1))
            .copied()
            .unwrap_or("")
    }
}

/// The 1-based column in grapheme clusters of the 1-based column `col` in Unicode scalar values of `line` (the inverse
/// of `scalar_col`; a column inside a cluster is the cluster's column).
pub(super) fn grapheme_col(line: &str, col: u32) -> u32 {
    let mut scalars = 1u32;
    let mut out = 1u32;
    let mut clusters = crate::text::graphemes(line);
    while scalars < col {
        let n = clusters.next().map_or(1, |c| c.chars().count() as u32);
        if scalars + n > col {
            break;
        }
        scalars += n;
        out += 1;
    }
    out
}

/// The number of lines of `text` (an empty line after the last line break is not counted).
pub(super) fn line_count(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }
    text.split('\n').count() - usize::from(text.ends_with('\n'))
}

/// The 1-based column in Unicode scalar values of the 1-based column `col` in grapheme clusters (how Yomi's `str`
/// counts) of `line`. A column past the end counts the clusters past it as one scalar value each.
pub(super) fn scalar_col(line: &str, col: u32) -> u32 {
    let mut scalars = 1u32;
    let mut clusters = crate::text::graphemes(line);
    for _ in 1..col {
        scalars = scalars.saturating_add(clusters.next().map_or(1, |c| c.chars().count() as u32));
    }
    scalars
}

/// A completion candidate of a converter's `complete` (`dialect::Completion`).
#[cfg(feature = "editor")]
pub(crate) struct Candidate {
    pub(crate) label: String,
    pub(crate) kind: CandidateKind,
    pub(crate) detail: Option<String>,
}
