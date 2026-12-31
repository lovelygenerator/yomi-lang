//! Registry errors.

use super::*;

/// A registry error.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    /// A command (or variable) with the same name was registered twice.
    DuplicateCommand(String),
    /// Tried to bind a command that is not registered.
    UnknownCommand(String),
    /// The types of the command to bind do not match the parameter shape of the sugar.
    SugarMismatch(String),
    /// The same kind of sugar was bound twice.
    AlreadyBound(Sugar),
    /// The name is invalid (not an identifier, or the first half of the package name differs from `Package::NAME`).
    InvalidName(String),
    /// A package with the same name was registered twice.
    DuplicatePackage(String),
    /// A package declared in `DEPENDS` is neither registered nor in the same bulk registration.
    MissingDependency {
        /// The package being registered.
        package: String,
        /// The unregistered dependency.
        dependency: String,
    },
    /// Package dependencies form a cycle (including a dependency on itself).
    DependencyCycle(String),
    /// The return type of a query is `()` (a query that returns no value cannot be made).
    QueryWithoutValue(String),
    /// The initial value of a variable is `NaN` or `±∞` (which never appear as script values), or does not match the type of
    /// the variable.
    InvalidVarValue(String),
    /// A type with the same name was registered twice.
    DuplicateType(String),
    /// A type used by a type, command or variable is not registered yet (types are registered before they are used).
    UnknownType {
        /// The name of the unregistered type.
        name: String,
        /// The name of the type, command or variable that uses that type.
        used_by: String,
    },
    /// A type declared by a package's source is used with a different number of type arguments.
    TypeArgCount {
        /// The name of the type.
        name: String,
        /// The name of the type, command or variable that uses that type.
        used_by: String,
    },
    /// A type needs itself for its default value (it contains itself outside `list`, `map` and `Option`, or in the first
    /// variant of an `enum`).
    RecursiveType(String),
    /// Uses a type that cannot be a `map` key (`float`, `list`, `map`, `Option`, and so on). The argument is the name of the
    /// user.
    InvalidMapKey(String),
    /// The nesting of types is too deep (`MAX_TYPE_DEPTH`). The argument is the name of the user.
    TypeTooDeep(String),
    /// The default value of a type holds too many values. The argument is the name of the type.
    TypeTooLarge(String),
    /// A type declaration is invalid (names of fields, variants or type parameters are not identifiers or collide, there are
    /// no variants, or a field is `()`), or a field to give allowed values to is not a `str` field of the `struct`.
    InvalidTypeDecl(String),
    /// There is no command to attach an alias, description or parameter names to (no command was registered just before).
    NoCommand,
    /// The number of parameter names differs from the number of parameters of the command. Or a default has no name, has the
    /// wrong type, or parameters with defaults are not at the end. Or a range is not valid (not an `int`, already set, a default
    /// out of it, or its lower end above its upper end). Or the command cannot take the attribute (such as `infix` on a
    /// command that is not a query of two parameters, or `skip_on_replay` on one that is not an effect without a value).
    InvalidParams(String),
    /// An operator is not one of a type of the package (neither side is a type registered in the package's namespace), has
    /// the wrong number of operands, or returns `()`. The argument describes the operator.
    InvalidOperator(String),
    /// The same operator (with the same types of operands) was registered twice.
    DuplicateOperator(String),
    /// A package was given a second source (`PackageReg::source`).
    DuplicateSource(String),
}

impl core::fmt::Display for RegistryError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            RegistryError::DuplicateCommand(n) => write!(f, "duplicate command: {n}"),
            RegistryError::UnknownCommand(n) => write!(f, "unknown command: {n}"),
            RegistryError::SugarMismatch(n) => write!(f, "type mismatch for sugar binding: {n}"),
            RegistryError::AlreadyBound(s) => write!(f, "sugar already bound: {}", s.name()),
            RegistryError::InvalidName(n) => write!(f, "invalid name: {n}"),
            RegistryError::DuplicatePackage(n) => write!(f, "duplicate package: {n}"),
            RegistryError::MissingDependency {
                package,
                dependency,
            } => write!(
                f,
                "package {package} depends on {dependency}, which is not registered"
            ),
            RegistryError::DependencyCycle(n) => write!(f, "package {n} depends on itself"),
            RegistryError::QueryWithoutValue(n) => write!(f, "query returns no value: {n}"),
            RegistryError::InvalidVarValue(n) => write!(f, "invalid initial value: {n}"),
            RegistryError::DuplicateType(n) => write!(f, "duplicate type: {n}"),
            RegistryError::UnknownType { name, used_by } => {
                write!(f, "type {name} (used by {used_by}) is not registered")
            }
            RegistryError::TypeArgCount { name, used_by } => {
                write!(
                    f,
                    "type {name} (used by {used_by}) has the wrong number of type arguments"
                )
            }
            RegistryError::RecursiveType(n) => {
                write!(f, "type {n} needs itself for its default value")
            }
            RegistryError::InvalidMapKey(n) => write!(f, "invalid map key type in {n}"),
            RegistryError::TypeTooLarge(n) => write!(f, "type {n} is too large"),
            RegistryError::TypeTooDeep(n) => write!(f, "type nesting too deep in {n}"),
            RegistryError::InvalidTypeDecl(n) => write!(f, "invalid type declaration: {n}"),
            RegistryError::NoCommand => write!(f, "no command to attach the item to"),
            RegistryError::InvalidOperator(n) => write!(f, "invalid operator: {n}"),
            RegistryError::DuplicateOperator(n) => write!(f, "duplicate operator: {n}"),
            RegistryError::DuplicateSource(n) => write!(f, "package {n} already has a source"),
            RegistryError::InvalidParams(n) => {
                write!(f, "invalid parameter names, defaults or ranges: {n}")
            }
        }
    }
}

impl core::error::Error for RegistryError {}
