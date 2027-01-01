//! Compilation: declarations of a module (registering names, types, constants, generics and traits).

pub(super) mod aliases;
pub(in crate::compile) mod assoc_types;
pub(super) mod const_command;
pub(in crate::compile) mod const_dyn;
pub(super) mod const_eval;
pub(super) mod const_fn;
pub(super) mod consts;
pub(super) mod declare;
pub(super) mod generic;
pub(super) mod globs;
pub(super) mod inherent;
pub(super) mod local_names;
pub(super) mod reexports;
pub(super) mod supertraits;
pub(super) mod traits;
pub(super) mod types;
