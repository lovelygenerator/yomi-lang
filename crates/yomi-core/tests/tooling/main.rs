//! The core side of the tools: debugging, exploring, stable IDs, the source map and hints for editors.

#[path = "../common/mod.rs"]
mod common;

mod assign_ids;
mod debug;
mod explore;
mod format_rules;
mod source_map;
mod source_map_edges;
mod source_map_strings;
mod source_map_units;
mod variant_hints;
