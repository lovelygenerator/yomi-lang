//! Tools built on the compiler and the VM: analysis for editors, exploration, stable IDs, source maps, frozen schemas and the REPL.

#[cfg(feature = "editor")]
pub(crate) mod analysis;
// The editor plans IDs for its code action without making them public
#[cfg(any(feature = "dev", feature = "editor"))]
pub(crate) mod assign_ids;
pub(crate) mod clock;
pub(crate) mod draws;
#[cfg(feature = "dev")]
pub(crate) mod explore;
#[cfg(any(feature = "dev", feature = "editor"))]
pub(crate) mod fix;
#[cfg(feature = "repl")]
pub(crate) mod repl;
#[cfg(feature = "dev")]
pub(crate) mod schema_file;
pub(crate) mod source_map;
