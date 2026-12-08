//! The command registry and sugar bindings (stop commands, and bindings of plain lines, quote lines and choices).

mod bind;
mod decl;
mod error;
mod lookup;
mod meta;
mod register;
#[cfg(test)]
mod tests;
mod types;

pub use decl::*;
pub use error::RegistryError;
pub use types::{
    ArgOf, FromArgs, FromValue, IntoValue, Mut, YomiArgs, YomiDecl, YomiMap, YomiType,
};

use std::sync::Arc;

use crate::host::package::{CommandError, Env, Package, PackageEntry, PackageReg};
use crate::syntax::keywords::is_reserved;
use crate::value::{Identity, MAX_TYPE_DEPTH, Ty, TypeDecl, TypeKind, Value, find_type};

/// The reference to the registry that a `Vm` (and a `Repl`) holds: borrowed from the host, or shared through an `Arc`
/// ([`Vm::new_shared`](crate::Vm::new_shared)).
#[derive(Debug, Clone)]
pub(crate) enum RegRef<'a> {
    Borrowed(&'a Registry),
    Shared(Arc<Registry>),
}

impl std::ops::Deref for RegRef<'_> {
    type Target = Registry;

    fn deref(&self) -> &Registry {
        match self {
            RegRef::Borrowed(r) => r,
            RegRef::Shared(r) => r,
        }
    }
}

/// The command registry.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    pub(crate) stops: Vec<StopDecl>,
    /// Argument validation, in the same order as `stops`.
    stop_checks: Vec<Option<StopCheck>>,
    /// Return value validation, in the same order as `stops`.
    stop_ret_checks: Vec<Option<RetCheck>>,
    pub(crate) natives: Vec<NativeDecl>,
    /// Operators of host types (their functions are queries in `natives` with hidden names).
    pub(crate) operators: Vec<OperatorEntry>,
    pub(crate) packages: Vec<PackageEntry>,
    pub(crate) vars: Vec<VarDecl>,
    /// Registered `struct`s and `enum`s (in registration order; used types come before the types that use them).
    pub(crate) types: Vec<TypeDecl>,
    /// Descriptions, in the same order as `types`.
    pub(crate) type_docs: Vec<Option<String>>,
    /// Old names of commands (old name, official name).
    pub(crate) aliases: Vec<(String, String)>,
    /// The values allowed for marked `str` parameters (command name and parameter index).
    pub(crate) allowed: std::collections::BTreeMap<(String, usize), AllowedValues>,
    /// The keys allowed for marked `map<str, T>` parameters (command name and parameter index), by the value of another
    /// parameter.
    pub(crate) allowed_keys: std::collections::BTreeMap<(String, usize), AllowedKeys>,
    pub(crate) plain: Option<Binding>,
    pub(crate) quote: Option<Binding>,
    pub(crate) choice: Option<Binding>,
    /// Whether the registry was made from a declaration file (it has no functions to run commands).
    pub(crate) decl_only: bool,
    /// Changes whenever the registry changes, and differs between registries (a key for [`crate::ProgramCache`]).
    revision: Revision,
}

/// A number that is new for every value made, copied or touched.
#[derive(Debug)]
struct Revision(u64);

static NEXT_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Default for Revision {
    fn default() -> Self {
        Revision(NEXT_REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl Clone for Revision {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Registry {
    /// A number that changes whenever something is registered, and differs between registries (and between a registry and
    /// its clones). While it is the same, compiling the same sources gives the same result.
    pub fn revision(&self) -> u64 {
        self.revision.0
    }

    pub(crate) fn touch(&mut self) {
        self.revision = Revision::default();
    }
}

/// Whether `name` is an identifier that is not a reserved word.
fn is_plain_ident(name: &str) -> bool {
    // A UAX #31 identifier normalized to NFC (names that are not normalized cannot be looked up from scripts, so they are
    // rejected at registration)
    crate::base::ident::is_identifier(name)
        && crate::base::ident::is_nfc(name)
        && !is_reserved(name)
}

/// Whether `name` is an identifier (reserved words allowed). Used for the name after `namespace::`.
fn is_member_ident(name: &str) -> bool {
    crate::base::ident::is_identifier(name) && crate::base::ident::is_nfc(name)
}

/// Whether it has the form `namespace::name`, where the namespace is an identifier that is not a reserved word and the name
/// is an identifier (reserved words allowed).
fn is_qualified_name(name: &str) -> bool {
    crate::base::ident::split_first(name)
        .is_some_and(|(ns, m)| is_plain_ident(ns) && is_member_ident(m))
}

/// Whether it is valid as the name of a command not belonging to a package: `namespace::name`, or a single identifier
/// without a namespace.
fn is_command_name(name: &str) -> bool {
    if name.contains(crate::base::ident::PATH_SEP) {
        is_qualified_name(name)
    } else {
        is_plain_ident(name)
    }
}

/// Extracts the second half (an identifier) of `package::name`. `None` if the first half differs or the second half is not
/// an identifier.
fn member_of<'n>(package: &str, name: &'n str) -> Option<&'n str> {
    let rest = name
        .strip_prefix(package)?
        .strip_prefix(crate::base::ident::PATH_SEP)?;
    is_member_ident(rest).then_some(rest)
}

/// Collects the key types of `map`s in a type.
fn collect_map_keys<'a>(ty: &'a Ty, out: &mut Vec<&'a Ty>) {
    match ty {
        Ty::List(t) | Ty::Option(t) => collect_map_keys(t, out),
        Ty::Result(t, e) => {
            collect_map_keys(t, out);
            collect_map_keys(e, out);
        }
        Ty::Map(k, v) => {
            out.push(k);
            collect_map_keys(k, out);
            collect_map_keys(v, out);
        }
        Ty::Tuple(ts) => ts.iter().for_each(|t| collect_map_keys(t, out)),
        _ => {}
    }
}

/// Whether a type contains `()` (it cannot be a field or variable).
fn contains_unit(ty: &Ty) -> bool {
    match ty {
        Ty::Unit => true,
        Ty::List(t) | Ty::Option(t) => contains_unit(t),
        Ty::Map(k, v) | Ty::Result(k, v) => contains_unit(k) || contains_unit(v),
        Ty::Tuple(ts) => ts.iter().any(contains_unit),
        _ => false,
    }
}
