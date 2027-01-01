//! Types of registry declarations (commands, variables, package entries, sugar).

use crate::prelude::*;

use super::*;
use crate::value::TypeParam;

/// The string type (`str` in scripts).
pub type Str = String;

/// The ID of a command (in registration order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandId(pub u32);

/// The kind of sugar.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sugar {
    /// A plain line.
    Plain,
    /// A quote line.
    Quote,
    /// A choice.
    Choice,
}

impl Sugar {
    /// The name used in diagnostic arguments.
    pub fn name(self) -> &'static str {
        match self {
            Sugar::Plain => "plain",
            Sugar::Quote => "quote",
            Sugar::Choice => "choice",
        }
    }
}

/// A sugar binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Binding {
    /// Bound to a stop command.
    Command(CommandId),
    /// Ignored (only checked).
    Ignored,
}

/// The kind of a command (section 2.3 of `spec/host/02-registry.md`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CommandKind {
    /// Effect. The VM calls the function. Changes its own package's state. Does not stop.
    Effect,
    /// Query. The VM calls the function. Only reads state and returns a value.
    Query,
    /// Stop. The VM stops and the host does the work.
    Stop,
}

impl CommandKind {
    /// The name used in diagnostic arguments.
    pub fn name(self) -> &'static str {
        match self {
            CommandKind::Effect => "effect",
            CommandKind::Query => "query",
            CommandKind::Stop => "stop",
        }
    }
}

/// The declaration of a stop command.
#[derive(Debug, Clone, PartialEq)]
pub struct StopDecl {
    /// The command name (`package.command`).
    pub name: String,
    /// Parameter types.
    pub args: Vec<Ty>,
    /// The return type.
    pub ret: Ty,
    /// The package that provides the command (only when registered with `Registry::package`). Scripts cannot use this command
    /// unless they `use` that package.
    pub package: Option<String>,
    /// Parameter names (only those given at registration; as many as the parameters).
    pub params: Vec<Option<String>>,
    /// Default values of parameters (as many as the parameters; parameters with defaults come last).
    pub defaults: Vec<Option<Value>>,
    /// A description (used for completion in tools).
    pub doc: Option<String>,
    /// The indices of parameters (`str`) that a text table can translate. Only when the script writes them as string literals
    /// and the line has a stable ID, they are replaced with the translation under that line's key (`module.label#id`)
    /// (section 5.2a of `spec/host/05-texts.md`).
    pub text_param: Option<usize>,
    /// The stop point is not kept in the history once resumed (section 2.4 of `spec/host/02-registry.md`). While stopped,
    /// its record is the last entry of the history, like any other stop point.
    pub no_history: bool,
    /// The type parameter `T` of a generic stop command ([`crate::PackageReg::stop_generic`]). Each stop point of a call has
    /// the decided type ([`crate::Yield`]'s `type_arg`).
    pub type_param: Option<crate::value::TypeParam>,
    /// The range of each `int` parameter ([`Registry::param_range`]; `None` for unmarked parameters). Empty when no
    /// parameter is marked.
    pub ranges: Vec<Option<IntRange>>,
    /// The range of the `int` return value ([`Registry::returns_range`]).
    pub returns_range: Option<IntRange>,
}

/// The kind of a variable (section 2.7 of `spec/host/02-registry.md`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A variable in saves (same as `save var` in scripts).
    Save,
    /// A variable in persistent data (same as `persistent var` in scripts).
    Persistent,
}

/// A variable declared by the host.
#[derive(Debug, Clone, PartialEq)]
pub struct VarDecl {
    /// The name (`package.variable`).
    pub name: String,
    /// The type (`int`, `float`, `bool`, `str`).
    pub ty: Ty,
    /// Kind.
    pub kind: Kind,
    /// The initial value.
    pub init: Value,
    /// Whether scripts cannot assign to it.
    pub read_only: bool,
    /// A description (used for completion in tools).
    pub doc: Option<String>,
}

/// The continuation of registering a variable (to add `.read_only()`).
#[derive(Debug)]
pub struct VarHandle<'r> {
    pub(super) var: Option<&'r mut VarDecl>,
}

impl VarHandle<'_> {
    /// Makes the variable one that scripts cannot assign to (a compile error; the host can still write it with `set_var`).
    pub fn read_only(mut self) -> Self {
        if let Some(v) = self.var.as_deref_mut() {
            v.read_only = true;
        }
        self
    }

    /// Adds a description to the variable (written to declaration files).
    pub fn doc(mut self, text: &str) -> Self {
        if let Some(v) = self.var.as_deref_mut() {
            v.doc = Some(text.to_string());
        }
        self
    }
}

/// The kind of effect / query (internal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NativeKind {
    Effect,
    Query,
}

/// A registered function (type-erased).
pub(crate) type NativeFn =
    Arc<dyn Fn(Env<'_>, &[Value]) -> Result<Value, CommandError> + Send + Sync>;

/// The function of a constant query, which takes only the arguments ([`crate::PackageReg::query_const`]).
pub(crate) type PureFn = Arc<dyn Fn(&[Value]) -> Result<Value, CommandError> + Send + Sync>;

/// An effect or query command.
#[derive(Clone)]
pub(crate) struct NativeDecl {
    pub name: String,
    pub kind: NativeKind,
    pub args: Vec<Ty>,
    pub ret: Ty,
    /// An index into `Registry::packages`.
    pub package: usize,
    pub func: NativeFn,
    pub params: Vec<Option<String>>,
    pub defaults: Vec<Option<Value>>,
    pub doc: Option<String>,
    /// Adds the cost of the sizes of the arguments and the result ([`Registry::charge_by_size`]).
    pub sized: bool,
    /// Scripts can call it as `left name right` ([`Registry::infix`]).
    pub infix: bool,
    /// Only the source of its package can call it (`Registry::internal`).
    pub internal: bool,
    /// The replay of a load does not call it ([`Registry::skip_on_replay`]).
    pub skip_on_replay: bool,
    /// A random query ([`crate::PackageReg::query_random`]): it may advance the random generators.
    pub random: bool,
    /// Which parameters rewrite the caller's place (taken as `Mut<T>`; empty when none does).
    pub muts: Vec<bool>,
    /// The type parameter `T` of a generic query ([`crate::PackageReg::query_generic`]). The call passes one more argument
    /// than `args`: the decided type, made by [`crate::host::package::TypeArg::encode`].
    pub type_param: Option<TypeParam>,
    /// Set for a constant query: constant expressions call it while compiling.
    pub pure: Option<PureFn>,
    /// Whether `pure` only gives the initial value of the return type (a constant query read from a declaration file).
    pub no_value: bool,
    /// The ranges of `int` parameters (empty when none is marked; checked before the function is called).
    pub ranges: Vec<Option<IntRange>>,
    /// The range of the `int` return value (checked after the function returns).
    pub returns_range: Option<IntRange>,
}

impl core::fmt::Debug for NativeDecl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("NativeDecl")
            .field("name", &self.name)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// Validation of the arguments of a stop command (called before the VM returns the stop notification).
#[derive(Clone)]
pub(crate) struct StopCheck(Arc<StopCheckFn>);

/// A function that validates the arguments of a stop command.
type StopCheckFn = dyn Fn(&[Value]) -> Result<(), CommandError> + Send + Sync;

impl StopCheck {
    /// Makes one from a checking function.
    pub(crate) fn new(
        f: impl Fn(&[Value]) -> Result<(), CommandError> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(f))
    }

    /// Checks the arguments.
    pub(crate) fn run(&self, args: &[Value]) -> Result<(), CommandError> {
        (self.0)(args)
    }
}

impl core::fmt::Debug for StopCheck {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "StopCheck(..)")
    }
}

/// Validation of the return value of a stop command (called by `resume` before passing the value received from the host to
/// the script).
#[derive(Clone)]
pub(crate) struct RetCheck(Arc<RetCheckFn>);

/// A function that validates the return value of a stop command (the arguments at the stop, and the value returned).
type RetCheckFn = dyn Fn(&[Value], &Value) -> Result<(), CommandError> + Send + Sync;

impl RetCheck {
    /// Makes one from a checking function.
    pub(crate) fn new(
        f: impl Fn(&[Value], &Value) -> Result<(), CommandError> + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(f))
    }

    /// Checks the arguments and the return value given by the host.
    pub(crate) fn run(&self, args: &[Value], ret: &Value) -> Result<(), CommandError> {
        (self.0)(args, ret)
    }
}

impl core::fmt::Debug for RetCheck {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "RetCheck(..)")
    }
}

/// The result of looking up a command by name (internal).
#[derive(Debug, Clone)]
pub(crate) struct CommandInfo {
    /// The official name (when looked up by an alias, the name the alias points to).
    pub name: String,
    /// Whether it was found by an alias (use of an old name; subject to a warning).
    pub via_alias: bool,
    /// What to write instead, when the command is deprecated ([`Registry::deprecate`]).
    pub deprecated: Option<String>,
    pub kind: CommandKind,
    pub args: Vec<Ty>,
    pub ret: Ty,
    /// The namespace that scripts must `use` (only for package commands; when looked up by an alias, the alias's
    /// namespace).
    pub package: Option<String>,
    /// Parameter names (`None` if not given).
    pub params: Vec<Option<String>>,
    /// Default values of parameters.
    pub defaults: Vec<Option<Value>>,
    /// Which parameters rewrite the caller's place (`&mut`; empty when none does).
    pub muts: Vec<bool>,
    /// The type parameter of a generic query.
    pub type_param: Option<TypeParam>,
    /// Whether it is a constant query (`Registry::pure_fn`).
    pub constant: bool,
    pub ranges: Vec<Option<IntRange>>,
}

/// The declaration of a command (of any kind; for tools and declaration files; [`Registry::commands`]).
#[derive(Debug, Clone, PartialEq)]
pub struct CommandDecl {
    /// The name (`package.command`).
    pub name: String,
    /// Kind.
    pub kind: CommandKind,
    /// Parameter types.
    pub args: Vec<Ty>,
    /// The return type (`()` if none).
    pub ret: Ty,
    /// Parameter names (only those given at registration).
    pub params: Vec<Option<String>>,
    /// Old names (aliases), in name order.
    pub aliases: Vec<String>,
    /// A description.
    pub doc: Option<String>,
    /// The package that provides the command.
    pub package: Option<String>,
    /// Default values of parameters (as many as the parameters).
    pub defaults: Vec<Option<Value>>,
    /// Whether scripts can call it as `left name right` ([`Registry::infix`]).
    pub infix: bool,
    /// Which parameters rewrite the caller's place (taken as [`crate::Mut`]; scripts pass them with `&mut`). Empty when none
    /// does.
    pub muts: Vec<bool>,
    /// Whether only the source of its package can call it ([`PackageReg::internal`](crate::PackageReg::internal)).
    pub internal: bool,
    /// Whether constant expressions can call it while compiling
    /// ([`PackageReg::query_const`](crate::PackageReg::query_const)).
    pub constant: bool,
    /// The type parameters of a generic query ([`PackageReg::query_generic`](crate::PackageReg::query_generic); at most
    /// one, named `T`). Empty for other commands.
    pub type_params: Vec<TypeParam>,
    /// The values allowed for each parameter marked with [`Registry::allowed_values`], with their descriptions (`None` for
    /// unmarked parameters). Empty when no parameter is marked.
    pub allowed: Vec<Option<AllowedValues>>,
    /// The keys allowed for each `map` parameter marked with [`Registry::allowed_keys`] (`None` for unmarked parameters).
    /// Empty when no parameter is marked.
    pub allowed_keys: Vec<Option<AllowedKeys>>,
    /// What to write instead, when the command is deprecated ([`Registry::deprecate`]).
    pub deprecated: Option<String>,
    /// The range of each `int` parameter marked with [`Registry::param_range`] (`None` for unmarked parameters). Empty
    /// when no parameter is marked.
    pub ranges: Vec<Option<IntRange>>,
    /// The range of the `int` return value ([`Registry::returns_range`]).
    pub returns_range: Option<IntRange>,
}

/// The keys a `map<str, T>` parameter allows, by the value of another parameter ([`Registry::allowed_keys`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllowedKeys {
    /// The index of the parameter whose value decides the keys (a parameter with allowed values).
    pub by: usize,
    /// The keys allowed for each value, with their descriptions (values with no keys are left out).
    pub keys: alloc::collections::BTreeMap<String, AllowedValues>,
}

/// The range of integers an `int` field, parameter or return value allows ([`Registry::field_range`],
/// [`Registry::param_range`], [`Registry::returns_range`]). Both ends are included; a missing end is open.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct IntRange {
    /// The smallest allowed value.
    pub min: Option<i64>,
    /// The largest allowed value.
    pub max: Option<i64>,
}

impl IntRange {
    /// A range from `min` to `max` (both included).
    pub fn new(min: Option<i64>, max: Option<i64>) -> Self {
        Self { min, max }
    }

    /// Whether `value` is in the range.
    pub fn contains(&self, value: i64) -> bool {
        self.min.is_none_or(|m| m <= value) && self.max.is_none_or(|m| value <= m)
    }

    /// The value of the range nearest to `value`.
    pub fn clamp(&self, value: i64) -> i64 {
        let v = self.min.map_or(value, |m| value.max(m));
        self.max.map_or(v, |m| v.min(m))
    }

    /// Whether the ends are in order (an empty range is not allowed).
    pub(crate) fn is_valid(&self) -> bool {
        match (self.min, self.max) {
            (Some(a), Some(b)) => a <= b,
            _ => true,
        }
    }
}

impl<R: core::ops::RangeBounds<i64>> From<R> for IntRange {
    fn from(r: R) -> Self {
        use core::ops::Bound;
        let min = match r.start_bound() {
            Bound::Included(v) => Some(*v),
            Bound::Excluded(v) => Some(v.saturating_add(1)),
            Bound::Unbounded => None,
        };
        let max = match r.end_bound() {
            Bound::Included(v) => Some(*v),
            Bound::Excluded(v) => Some(v.saturating_sub(1)),
            Bound::Unbounded => None,
        };
        Self { min, max }
    }
}

impl core::fmt::Display for IntRange {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match (self.min, self.max) {
            (Some(a), Some(b)) => write!(f, "{a}..={b}"),
            (Some(a), None) => write!(f, "{a}.."),
            (None, Some(b)) => write!(f, "..={b}"),
            (None, None) => f.write_str(".."),
        }
    }
}

/// An `int` out of its range ([`Registry::range_break`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RangeBreak {
    /// The command name (a return value or parameter) or `Type.field`.
    pub place: String,
    pub value: i64,
    pub range: IntRange,
}

/// Allowed values (or keys) in ascending order, with their descriptions (Markdown; [`Registry::value_doc`] and
/// [`Registry::key_doc`]).
pub type AllowedValues = alloc::collections::BTreeMap<String, Option<String>>;

/// Information about a registered package (for declaration files and tools).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageDecl {
    /// The name.
    pub name: String,
    /// The version of the state slice.
    pub version: u32,
    /// The version of the persistent slice.
    pub persistent_version: u32,
    /// The packages whose state this reads.
    pub depends: Vec<String>,
    /// The namespace written in `use` (`std` for standard packages; `None` is `use name`).
    pub namespace: Option<String>,
    /// The script source of the package (labels and `fn`s; [`PackageReg::source`](crate::PackageReg::source)).
    pub source: Option<String>,
    /// The sources of the modules under the package ([`PackageReg::module`](crate::PackageReg::module)): the path from
    /// the package's module (`widgets::list`) and the source, in registration order.
    pub modules: Vec<(String, String)>,
}

/// A type-erased package entry passed to bulk registration ([`Registry::package_set`]). Made with
/// [`packages!`](crate::packages).
#[derive(Clone, Copy)]
pub struct PackageItem {
    pub(super) name: &'static str,
    pub(super) depends: &'static [&'static str],
    /// `Err` when `STD` and a different `NAMESPACE` are both given.
    pub(super) namespace: Result<Option<&'static str>, ()>,
    pub(super) stage: fn(&mut Registry) -> Result<(), RegistryError>,
}

impl PackageItem {
    /// The entry for package `P`.
    pub fn of<P: Package>() -> Self {
        Self {
            name: P::NAME,
            depends: P::DEPENDS,
            namespace: match (P::STD, P::NAMESPACE) {
                (true, Some(ns)) if ns != "std" => Err(()),
                _ => Ok(crate::host::package::package_namespace::<P>()),
            },
            stage: |reg| {
                reg.packages.push(PackageEntry::of::<P>());
                let index = reg.packages.len() - 1;
                let mut pr = PackageReg::<P>::new(reg, index);
                P::register(&mut pr);
                pr.finish()
            },
        }
    }

    /// The name of the package.
    pub fn name(&self) -> &'static str {
        self.name
    }
}

impl core::fmt::Debug for PackageItem {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "PackageItem({})", self.name)
    }
}

/// Turns multiple packages into a list passed to [`Registry::package_set`].
///
/// ```
/// # use yomi_core::{packages, Registry, Package, PackageReg};
/// # struct A; struct B;
/// # impl Package for A { const NAME: &'static str = "a"; const DEPENDS: &'static [&'static str] = &["b"];
/// #   type State = (); type Persistent = (); type Cues = (); fn register(_: &mut PackageReg<'_, Self>) {} }
/// # impl Package for B { const NAME: &'static str = "b";
/// #   type State = (); type Persistent = (); type Cues = (); fn register(_: &mut PackageReg<'_, Self>) {} }
/// let mut reg = Registry::new();
/// reg.package_set(&packages![A, B]).unwrap(); // A depends on B, but they are reordered
/// ```
#[macro_export]
macro_rules! packages {
    ($($p:ty),* $(,)?) => {
        [$($crate::PackageItem::of::<$p>()),*]
    };
}

/// A binary operator that a host type can implement (section 2.4 of `spec/host/02-registry.md`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Rem,
    /// `&`
    BitAnd,
    /// `|`
    BitOr,
    /// `^`
    BitXor,
    /// `<<`
    Shl,
    /// `>>`
    Shr,
}

/// A unary operator that a host type can implement (section 2.4 of `spec/host/02-registry.md`).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    /// `-`
    Neg,
    /// `+`
    Pos,
    /// `!`
    Not,
}

impl BinaryOp {
    /// The name in declaration files (`add`, `sub`, `mul`, `div`, `rem`, `bitand`, `bitor`, `bitxor`, `shl`, `shr`).
    pub fn name(self) -> &'static str {
        match self {
            BinaryOp::Add => "add",
            BinaryOp::Sub => "sub",
            BinaryOp::Mul => "mul",
            BinaryOp::Div => "div",
            BinaryOp::Rem => "rem",
            BinaryOp::BitAnd => "bitand",
            BinaryOp::BitOr => "bitor",
            BinaryOp::BitXor => "bitxor",
            BinaryOp::Shl => "shl",
            BinaryOp::Shr => "shr",
        }
    }
}

impl UnaryOp {
    /// The name in declaration files (`neg`, `not`).
    pub fn name(self) -> &'static str {
        match self {
            UnaryOp::Neg => "neg",
            UnaryOp::Pos => "pos",
            UnaryOp::Not => "not",
        }
    }
}

/// An operator registered by the host: the name of the operation (`add`, …, `neg`), the operand types (`rhs` is `None`
/// for a unary operator) and the hidden name of the query that computes it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OperatorEntry {
    pub op: &'static str,
    pub lhs: Ty,
    pub rhs: Option<Ty>,
    pub ret: Ty,
    /// The name of the query in `Registry::natives` (not an identifier, so scripts cannot call it by name).
    pub native: String,
    pub package: usize,
}

/// Whether a query name is the hidden name of an operator (see [`OperatorEntry::native`]).
pub(crate) fn is_operator_native(name: &str) -> bool {
    name.contains('#')
}
