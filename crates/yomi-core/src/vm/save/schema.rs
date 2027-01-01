//! The schema of variables in saves and persistent data: type strings, expansion of declared types, and the comparison of
//! saved variables with the current scripts.

use crate::prelude::*;

use super::{LoadError, LoadErrorKind, SavedValue, fail, global_name};
use crate::host::registry::{Kind, Registry};
use crate::host::type_expand::Expander;
use crate::program::Program;
use crate::value::Ty;

/// One variable whose saved type differs from the type in the scripts. Both types are expanded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaDiff {
    /// The variable (`module.variable`).
    pub name: String,
    /// The type when saved.
    pub saved: String,
    /// The type in the scripts.
    pub current: String,
}

/// Checks that the saved variables have the same names as their types.
pub(in crate::vm) fn consistent(
    var_types: &[(String, String)],
    vars: &[(String, SavedValue)],
    host_vars: &[(String, SavedValue)],
) -> bool {
    var_types.len() == vars.len() + host_vars.len()
        && var_types
            .iter()
            .zip(vars.iter().chain(host_vars))
            .all(|(t, v)| t.0 == v.0)
}

/// Saved variables by name.
type NamedValues<'a> = &'a [(String, SavedValue)];

/// Compares the saved variables with the declarations: the scripts' (`persistent var`s for persistent data, `save var`s
/// for saves) and the host's of the same kind in `registry`. Returns the variables whose types differ. A saved value that
/// does not fit its own saved type, or a value that does not fit an unchanged type, is broken (`Corrupt`).
pub(in crate::vm) fn script_var_diffs(
    program: &Program,
    registry: &Registry,
    saved_types: &[(String, String)],
    saved_var_types: &[(String, String)],
    (vars, host_vars): (NamedValues<'_>, NamedValues<'_>),
    persistent: bool,
    handles: &super::Handles<'_>,
) -> Result<Vec<SchemaDiff>, LoadError> {
    let kind = if persistent {
        Kind::Persistent
    } else {
        Kind::Save
    };
    let globals: Vec<(String, &Ty, bool)> = program
        .globals
        .iter()
        .filter(|g| g.persistent == persistent)
        .map(|g| (global_name(program, g.module, &g.name), &g.ty, false))
        .chain(
            registry
                .vars()
                .iter()
                .filter(|d| d.kind == kind)
                .map(|d| (d.name.clone(), &d.ty, true)),
        )
        .collect();
    let current_sigs = super::type_signatures(program, globals.iter().map(|(_, t, _)| *t));
    let saved = Expander::new(saved_types);
    let current = Expander::new(&current_sigs);
    let mut diffs = Vec::new();
    for (name, ty, host) in globals {
        let found = if host { host_vars } else { vars };
        let Some((_, value)) = found.iter().find(|(n, _)| *n == name) else {
            continue;
        };
        let Some((_, saved_ty)) = saved_var_types.iter().find(|(n, _)| *n == name) else {
            return fail(LoadErrorKind::Corrupt);
        };
        let saved_ty = saved.expand(saved_ty);
        let current_ty = current.expand(&ty.name());
        // A function value whose `fn` is gone or changed its type, and a `dyn` value of a kind that no longer implements its
        // trait, and a handle whose flow or channel has values of another type, are treated like a changed type
        if saved_ty == current_ty
            && let Some(value) = super::typed_value(program, value, ty)
        {
            if !value.matches_in(ty, &program.types) {
                return fail(LoadErrorKind::Corrupt);
            }
            if handles.fits(&value, ty) {
                continue;
            }
        }
        diffs.push(SchemaDiff {
            name,
            saved: saved_ty,
            current: current_ty,
        });
    }
    Ok(diffs)
}

/// Checks the saved schema version against the scripts (`SaveFromNewerVersion`, `SaveVersionUnsupported`).
pub(in crate::vm) fn check_version(program: &Program, saved: u32) -> Result<(), LoadError> {
    let current = program.schema_version();
    if saved > current {
        return fail(LoadErrorKind::SaveFromNewerVersion {
            saved,
            current,
            package: None,
        });
    }
    let min = program.min_save_version();
    if saved < min {
        return fail(LoadErrorKind::SaveVersionUnsupported {
            saved,
            min,
            package: None,
        });
    }
    Ok(())
}
