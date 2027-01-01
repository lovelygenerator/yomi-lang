//! The host API (`spec/host/`): registering commands and types, running, packages with a source, and dialects.

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/util.rs"]
mod util;

mod add_decls;
mod allowed_values;
mod command_results;
mod command_warnings;
mod const_queries;
mod cost;
mod decls_format;
mod derive;
mod dialect;
mod feature_rules;
mod field_allowed_values;
mod fixed;
mod generic_stops;
mod host_data;
mod host_entry;
mod host_jump;
mod identifiers;
mod int_ranges;
mod interrupt;
mod messages_rules;
mod namespaces;
mod no_history;
mod package_modules;
mod package_source;
mod public_types;
mod random_draws;
mod recursive_values;
mod registry_rules;
mod same_names;
mod shared_vm;
mod skip_on_replay;
mod stability_rules;
mod texts;
mod texts_derived;
mod texts_names;
mod value_shapes;
mod vm_rules;
