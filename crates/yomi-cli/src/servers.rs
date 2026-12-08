//! The servers that editors and agents talk to over standard input and output: LSP, MCP and DAP.

pub(crate) mod dap;
#[cfg(feature = "lsp")]
pub(crate) mod lsp;
#[cfg(feature = "mcp")]
pub(crate) mod mcp;
