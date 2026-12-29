//! Host integration: the registry, packages, declaration files and text tables.

#[cfg(feature = "json")]
pub(crate) mod decls;
pub(crate) mod package;
pub(crate) mod registry;
pub(crate) mod texts;
pub(crate) mod type_expand;
