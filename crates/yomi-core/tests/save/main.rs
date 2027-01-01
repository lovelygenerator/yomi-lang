//! Saves and compatibility: finding positions again, reloading, migrations and compiled programs as bytes.

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/util.rs"]
mod util;

mod adapt;
mod assign_across_stop;
mod dyn_values;
mod load_rules;
mod migrate;
mod migrate_codes;
mod migrate_rules;
mod migrate_structure;
mod migrate_types;
mod needed_locals;
mod package_migrations;
mod pending_stop;
mod persistence;
mod position_resolution;
mod program_bytes;
mod program_bytes_run;
mod read_points;
mod released;
mod reload;
mod schema;
mod shown;
