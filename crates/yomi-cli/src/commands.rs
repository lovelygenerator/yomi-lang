//! The subcommands of `yomi` that run once and exit (and the interactive `repl` and `debug`).

pub(crate) mod allowed;
pub(crate) mod assign_ids;
pub(crate) mod build;
pub(crate) mod codes;
pub(crate) mod compat;
pub(crate) mod debugcmd;
pub(crate) mod decls;
pub(crate) mod dialect;
pub(crate) mod eval;
pub(crate) mod fix;
pub(crate) mod fmt;
pub(crate) mod model;
pub(crate) mod new;
pub(crate) mod release;
pub(crate) mod repl;
pub(crate) mod report;
pub(crate) mod reportcmd;
#[cfg(feature = "runs")]
pub(crate) mod runs;
pub(crate) mod schema;
pub(crate) mod storecmd;
pub(crate) mod testcmd;
pub(crate) mod texts;
pub(crate) mod verify;
pub(crate) mod watch;
