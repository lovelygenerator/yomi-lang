//! Helpers shared by the unit tests of the parser and the formatter (the tests are in `tests/`).

use crate::prelude::*;

use super::ast::{Expr, IdentRef, StableId, Stmt, StrPart, SugarLineKind};
use super::parser::parse;
use crate::diag::DiagCode;

/// The body, stable ID and text as written of a plain line.
pub(super) fn as_plain(st: &Stmt) -> Option<(&Vec<StrPart>, &Option<StableId>, &str)> {
    match st {
        Stmt::Sugar(l) => match &l.kind {
            SugarLineKind::Plain { raw, .. } => Some((&l.parts, &l.id, raw.as_str())),
            SugarLineKind::Quote { .. } => None,
        },
        _ => None,
    }
}

/// The identity, body and stable ID of a quote line.
pub(super) fn as_quote(st: &Stmt) -> Option<(&Option<IdentRef>, &Vec<StrPart>, &Option<StableId>)> {
    match st {
        Stmt::Sugar(l) => match &l.kind {
            SugarLineKind::Quote { identity } => Some((identity, &l.parts, &l.id)),
            SugarLineKind::Plain { .. } => None,
        },
        _ => None,
    }
}

fn codes(src: &str) -> Vec<DiagCode> {
    parse(src, "m").1.iter().map(|d| d.code).collect()
}

mod canon;
mod command_returns;
mod continuation;
#[cfg(feature = "fmt")]
mod format;
mod imports;
mod parse;
mod quotes;
