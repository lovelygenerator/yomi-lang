//! Diagnostics (errors and warnings). Only codes and arguments; no message text.

use crate::prelude::*;

pub(crate) mod codes;
pub(crate) mod suggest;
mod table;

pub use table::DiagCode;

/// Severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The script cannot run.
    Error,
    /// It can run, but there may be a mistake.
    Warning,
}

impl Severity {
    /// The stable English name: `error` or `warning` (for JSON and machine-readable output; for people, use
    /// [`Messages::severity`](crate::messages::Messages::severity)).
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

/// The value of a diagnostic argument.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagArg {
    /// A string.
    Str(String),
    /// An integer.
    Int(i64),
    /// A list of strings (such as candidate close names, closest first).
    List(Vec<String>),
}

impl From<&str> for DiagArg {
    fn from(s: &str) -> Self {
        DiagArg::Str(s.to_string())
    }
}

impl From<String> for DiagArg {
    fn from(s: String) -> Self {
        DiagArg::Str(s)
    }
}

impl From<i64> for DiagArg {
    fn from(n: i64) -> Self {
        DiagArg::Int(n)
    }
}

impl From<usize> for DiagArg {
    /// Values that do not fit in `i64` become `i64::MAX`.
    fn from(n: usize) -> Self {
        DiagArg::Int(i64::try_from(n).unwrap_or(i64::MAX))
    }
}

/// Writes only the value in a human-readable form (strings as is, integers in decimal, lists separated by `,`). Not a
/// message.
impl core::fmt::Display for DiagArg {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DiagArg::Str(s) => write!(f, "{s}"),
            DiagArg::Int(n) => write!(f, "{n}"),
            DiagArg::List(l) => write!(f, "{}", l.join(",")),
        }
    }
}

/// One diagnostic.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Module name.
    pub module: String,
    /// Line (1-based).
    pub line: u32,
    /// Column (1-based, in characters).
    pub col: u32,
    /// Severity.
    pub severity: Severity,
    /// Code.
    pub code: DiagCode,
    /// Named arguments determined by each code.
    pub args: Vec<(&'static str, DiagArg)>,
}

impl Diagnostic {
    /// Looks up an argument that is a list of strings.
    pub fn arg_list(&self, name: &str) -> Option<&[String]> {
        self.args.iter().find_map(|(n, v)| match v {
            DiagArg::List(l) if *n == name => Some(l.as_slice()),
            _ => None,
        })
    }

    /// Looks up a string argument.
    pub fn arg_str(&self, name: &str) -> Option<&str> {
        self.args.iter().find_map(|(n, v)| match v {
            DiagArg::Str(s) if *n == name => Some(s.as_str()),
            _ => None,
        })
    }
}
