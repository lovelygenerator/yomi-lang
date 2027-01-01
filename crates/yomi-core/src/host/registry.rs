//! The command registry and sugar bindings (stop commands, and bindings of plain lines, quote lines and choices).

use crate::prelude::*;

mod bind;
mod decl;
mod error;
mod fingerprint;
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

use alloc::sync::Arc;

use crate::host::package::{CommandError, Env, Package, PackageEntry, PackageReg};
use crate::syntax::keywords::is_reserved;
use crate::value::{
    Identity, MAX_DEFAULT_VALUES, MAX_TYPE_DEPTH, TOO_LARGE, Ty, TypeDecl, TypeKind, Value,
    find_type,
};

/// The reference to the registry that a `Vm` (and a `Repl`) holds: borrowed from the host, or shared through an `Arc`
/// ([`Vm::new_shared`](crate::Vm::new_shared)).
#[derive(Debug, Clone)]
pub(crate) enum RegRef<'a> {
    Borrowed(&'a Registry),
    Shared(Arc<Registry>),
}

impl core::ops::Deref for RegRef<'_> {
    type Target = Registry;

    fn deref(&self) -> &Registry {
        match self {
            RegRef::Borrowed(r) => r,
            RegRef::Shared(r) => r,
        }
    }
}

/// A `struct` or `enum` declared by a package's source.
#[derive(Debug, Clone)]
pub(crate) struct SourceType {
    /// `package::Type`.
    pub name: String,
    pub is_struct: bool,
    /// The number of type parameters.
    pub params: usize,
}

/// The command registry.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    pub(crate) stops: Vec<StopDecl>,
    /// Argument validation, in the same order as `stops`.
    stop_checks: Vec<Option<StopCheck>>,
    /// Return value validation, in the same order as `stops`.
    stop_ret_checks: Vec<Option<RetCheck>>,
    pub(crate) natives: Vec<alloc::sync::Arc<NativeDecl>>,
    /// Operators of host types (their functions are queries in `natives` with hidden names).
    pub(crate) operators: Vec<OperatorEntry>,
    pub(crate) packages: Vec<PackageEntry>,
    pub(crate) vars: Vec<VarDecl>,
    /// Registered `struct`s and `enum`s (in registration order; used types come before the types that use them).
    pub(crate) types: Vec<TypeDecl>,
    /// The depths of types found while checking registered types ([`Ty::depth_in`]), valid while `types` is unchanged
    /// (emptied whenever a type is added or removed). Many commands use the same types; they are followed once.
    pub(crate) depth_memo: crate::base::hash::HashMap<Ty, u32>,
    /// Descriptions, in the same order as `types`.
    pub(crate) type_docs: Vec<Option<String>>,
    /// The private fields of registered `struct`s, by type name.
    pub(crate) private_fields: alloc::collections::BTreeMap<String, Vec<String>>,
    /// The checks of the type arguments of registered types ([`crate::PackageReg::check_type_args`]), by type name.
    pub(crate) type_arg_checks: alloc::collections::BTreeMap<String, TypeArgCheck>,
    /// Old names of commands (old name, official name).
    pub(crate) aliases: Vec<(String, String)>,
    /// Deprecated commands, with what to write instead.
    pub(crate) deprecated: alloc::collections::BTreeMap<String, String>,
    /// The values allowed for marked `str` parameters (command name and parameter index).
    pub(crate) allowed: alloc::collections::BTreeMap<(String, usize), AllowedValues>,
    /// The keys allowed for marked `map<str, T>` parameters (command name and parameter index), by the value of another
    /// parameter.
    pub(crate) allowed_keys: alloc::collections::BTreeMap<(String, usize), AllowedKeys>,
    /// The values allowed for marked `str` fields of registered `struct`s (type name and field name).
    pub(crate) field_allowed: alloc::collections::BTreeMap<(String, String), AllowedValues>,
    /// The ranges of marked `int` fields of registered `struct`s (type name and field name).
    pub(crate) field_ranges: alloc::collections::BTreeMap<(String, String), IntRange>,
    pub(crate) plain: Option<Binding>,
    pub(crate) quote: Option<Binding>,
    pub(crate) choice: Option<Binding>,
    /// Whether the registry was made from a declaration file (it has no functions to run commands).
    pub(crate) decl_only: bool,
    /// What runs the converters of dialects in place of this registry ([`Registry::set_dialect_registry`]).
    #[cfg(feature = "unstable-dialect")]
    pub(crate) dialect_registry: Option<alloc::sync::Arc<Registry>>,
    /// Changes whenever the registry changes, and differs between registries (a key for [`crate::ProgramCache`]).
    revision: Revision,
    /// Descriptions in a display language, used in place of the registered ones (`Registry::set_reference`). Not part of
    /// `revision`: descriptions do not change what compiles.
    pub(crate) docs: Option<alloc::sync::Arc<dyn LocalizedDocs>>,
}

/// Checks the type arguments of a type registered with type parameters ([`crate::PackageReg::check_type_args`]): given
/// the declarations of the program's types and the type arguments (none contains a type parameter), the problem with
/// them, if any. Scripts get the problem as the compile error `invalid_type_arg`.
pub type TypeArgCheck = fn(&[TypeDecl], &[Ty]) -> Option<TypeArgProblem>;

/// Why a type argument does not fit ([`TypeArgCheck`]; the `reason` of `invalid_type_arg`).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeArgProblem {
    /// Must be a `struct` (`not_struct`).
    NotStruct,
    /// Must be a type without type parameters (`generic`).
    Generic,
    /// Must have the field (`missing_field`; written as `name: type`, as in `id: int`).
    MissingField(String),
}

impl TypeArgProblem {
    /// The `reason` of the diagnostic.
    pub fn reason(&self) -> &'static str {
        match self {
            Self::NotStruct => "not_struct",
            Self::Generic => "generic",
            Self::MissingField(_) => "missing_field",
        }
    }
}

/// Descriptions in a display language (the reference texts). A trait so that this module does not depend on them.
#[cfg_attr(not(feature = "reference"), allow(dead_code))]
pub(crate) trait LocalizedDocs: core::fmt::Debug + Send + Sync {
    /// The description of an item, or `registered` where the texts give way to it.
    fn localized<'a>(
        &'a self,
        table: DocTable,
        key: &str,
        registered: Option<&'a str>,
    ) -> Option<&'a str>;

    /// For getting the concrete texts back.
    fn as_any(&self) -> &dyn core::any::Any;
}

/// The key of an operator in reference texts (`mul(geom::Vec2, float)`, `neg(geom::Vec2)`).
#[cfg_attr(not(any(feature = "json", feature = "reference")), allow(dead_code))]
pub(crate) fn operator_doc_key(o: &OperatorEntry) -> String {
    match &o.rhs {
        Some(rhs) => format!("{}({}, {})", o.op, o.lhs.name(), rhs.name()),
        None => format!("{}({})", o.op, o.lhs.name()),
    }
}

/// Which kind of item a description is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(feature = "json", feature = "reference")), allow(dead_code))]
pub(crate) enum DocTable {
    Commands,
    Types,
    Vars,
    #[cfg_attr(not(feature = "json"), allow(dead_code))]
    Operators,
}

/// A number that is new for every value made, copied or touched.
#[derive(Debug)]
struct Revision(u64);

static NEXT_REVISION: crate::base::counter::Counter = crate::base::counter::Counter::new();

impl Default for Revision {
    fn default() -> Self {
        Revision(NEXT_REVISION.next())
    }
}

impl Clone for Revision {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl Registry {
    /// The check of the type arguments of the type `name` (`module.Type`), if its package gave one
    /// ([`crate::PackageReg::check_type_args`]).
    pub fn type_arg_check(&self, name: &str) -> Option<TypeArgCheck> {
        self.type_arg_checks.get(name).copied()
    }

    /// A number that changes whenever something is registered, and differs between registries (and between a registry and
    /// its clones). While it is the same, compiling the same sources gives the same result.
    pub fn revision(&self) -> u64 {
        self.revision.0
    }

    /// The description of an item: from the reference texts when set, otherwise the registered one.
    pub(crate) fn doc_of<'a>(
        &'a self,
        table: DocTable,
        key: &str,
        registered: Option<&'a str>,
    ) -> Option<&'a str> {
        match &self.docs {
            Some(d) => d.localized(table, key, registered),
            None => registered,
        }
    }

    pub(crate) fn touch(&mut self) {
        self.revision = Revision::default();
    }
}

/// Whether `name` is an identifier that is not a reserved word.
pub(crate) fn is_plain_ident(name: &str) -> bool {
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

/// Collects the key types of `map`s in a type (also inside type arguments and function types).
fn collect_map_keys<'a>(ty: &'a Ty, out: &mut Vec<&'a Ty>) {
    if let Ty::Map(k, _) = ty {
        out.push(k);
    }
    ty.inner().for_each(|t| collect_map_keys(t, out));
}
