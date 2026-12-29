//! Positions in the source used by [`crate::tooling::source_map`]. A leaf module, so that the compiled program can hold them.

/// A position in a module's source. `line` and `col` are 1-based; `col` counts characters (Unicode scalar values), as in
/// [`Diagnostic`](crate::Diagnostic).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct SourcePos {
    /// Line (1-based).
    pub line: u32,
    /// Column (1-based, in characters).
    pub col: u32,
}

impl SourcePos {
    /// A position.
    pub const fn new(line: u32, col: u32) -> Self {
        Self { line, col }
    }
}

/// A range in a module's source. `end` is the position right after the range (not included). It may span lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SourceRange {
    /// The first position.
    pub start: SourcePos,
    /// The position right after the range.
    pub end: SourcePos,
}

impl SourceRange {
    /// A range.
    pub const fn new(start: SourcePos, end: SourcePos) -> Self {
        Self { start, end }
    }
}

/// A run of characters of [`BodyPart::Text`](crate::BodyPart::Text) and where it is in the source.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TextSpan {
    /// The first character of the run in `text` (in characters, 0-based).
    pub offset: u32,
    /// The number of characters of the run.
    pub len: u32,
    /// The position of the first character in the source.
    pub at: SourcePos,
    /// Whether the run is one escape (`\「` and so on): `len` is 1, `at` is the position of `\`, and it takes two characters
    /// in the source (more for `\x41` and `\u{3042}`; see `width`). Otherwise character `offset + i` is at column `at.col + i`
    /// of line `at.line`.
    pub escaped: bool,
    /// The number of characters the run takes in the source (`len` unless it is an escape).
    pub width: u32,
}

impl TextSpan {
    /// A run (an escape of two source characters if `escaped`).
    pub const fn new(offset: u32, len: u32, at: SourcePos, escaped: bool) -> Self {
        Self {
            offset,
            len,
            at,
            escaped,
            width: if escaped { 2 } else { len },
        }
    }

    /// One escape that takes `width` characters in the source (`\u{3042}` takes 8).
    pub const fn escape(offset: u32, at: SourcePos, width: u32) -> Self {
        Self {
            offset,
            len: 1,
            at,
            escaped: true,
            width,
        }
    }
}
