//! Syntax: the syntax tree, expression parsing and line parsing.

#[cfg(feature = "compiler")]
pub(crate) mod ast;
#[cfg(feature = "compiler")]
pub(crate) mod canon;
#[cfg(feature = "compiler")]
pub(crate) mod expr;
#[cfg(any(feature = "compiler", feature = "messages"))]
pub(crate) mod foreign_words;
pub(crate) mod keywords;
#[cfg(feature = "compiler")]
pub(crate) mod parser;
#[cfg(feature = "compiler")]
pub(crate) mod visit;

#[cfg(test)]
mod tests;
