//! Mapping bodies, stop points and command calls back to the source (`spec/host/13-source-map.md`).
//!
//! These types only describe positions. They are built by [`Program::bodies`](crate::Program::bodies),
//! [`Program::command_calls`](crate::Program::command_calls) and [`Vm::stop_position`](crate::Vm::stop_position).

use crate::prelude::*;

pub use crate::base::source_pos::{SourcePos, SourceRange, TextSpan};
use crate::host::registry::CommandKind;
use crate::value::Value;

/// Whether a line belongs to a label or to a `fn` (including lambdas and the functions the compiler makes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnitKind {
    /// A label.
    Label,
    /// A `fn`.
    Fn,
}

/// One body that a text table can replace, with its position in the source ([`Program::bodies`](crate::Program::bodies)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// The module.
    pub module: String,
    /// The label.
    pub label: String,
    /// What kind of body it is.
    pub kind: BodyKind,
    /// The stable ID (of the option, for an option).
    pub id: Option<String>,
    /// The derived key of the text table (`module.label@hash`). With a stable ID, the explicit key is `module.label#id`.
    pub key: String,
    /// For a quote line, the declared name of its identity.
    pub identity: Option<String>,
    /// The position of the stop point that shows the body (the same as [`StopPosition::at`]). The options of one `choice`
    /// share it.
    pub stop: SourcePos,
    /// For an option, its number in written order (0-based).
    pub option: Option<u32>,
    /// The range of the body (inside `「」` for quote lines and options, inside `""` for a command argument).
    pub range: SourceRange,
    /// The body split into characters and `${expr}`.
    pub parts: Vec<BodyPart>,
}

/// The kind of a [`Body`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyKind {
    /// A plain line.
    Plain,
    /// A quote line.
    Quote,
    /// The text of an option of `choice`.
    ChoiceOption,
    /// A translatable argument of a stop command, written as a string literal (such as an input prompt).
    CommandArg,
}

/// A part of a [`Body`] or a [`StringLiteral`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BodyPart {
    /// Characters (escapes resolved). Adjacent characters form one part.
    Text {
        /// The characters.
        text: String,
        /// Where the characters are in the source: consecutive runs that cover `text` in order, without gaps.
        spans: Vec<TextSpan>,
    },
    /// One `${expr}`.
    Interp {
        /// Its number in the body (1-based; the same as `${n}` of a text table).
        n: u32,
        /// From `$` to right after `}`.
        range: SourceRange,
    },
}

/// One string literal written in a script, with where its characters are
/// ([`Program::string_literals`](crate::Program::string_literals)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StringLiteral {
    /// The module.
    pub module: String,
    /// The label or `fn` whose body has it (lambdas belong to the label or `fn` that wrote them). `None` outside bodies:
    /// constants, initial values of variables and default values.
    pub unit: Option<String>,
    /// Whether `unit` is a label or a `fn`.
    pub unit_kind: Option<UnitKind>,
    /// Inside the `"`.
    pub range: SourceRange,
    /// The string split into characters and `${expr}`.
    pub parts: Vec<BodyPart>,
}

/// One `identity` declaration of a script and where it is ([`Program::identities`](crate::Program::identities)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityDecl {
    /// The module.
    pub module: String,
    /// The declared name (`guide` of `identity guide = "Rion"`).
    pub name: String,
    /// The display name (escapes resolved).
    pub display: String,
    /// The key of the display name in a text table (`identity:module.name`).
    pub key: String,
    /// The first character of the declared name.
    pub name_at: SourcePos,
    /// Inside the `""` of the display name.
    pub range: SourceRange,
    /// Where the characters of `display` are (the same rules as [`BodyPart::Text`]).
    pub spans: Vec<TextSpan>,
}

/// The position of the line that made the current stop point ([`Vm::stop_position`](crate::Vm::stop_position)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopPosition {
    /// The module.
    pub module: String,
    /// The label containing the stop point.
    pub label: String,
    /// The first character of the line: the identity name (or `「`) of a quote line, the first character of a plain line,
    /// `choice`, or `@` of a command.
    pub at: SourcePos,
}

/// One call of a host command written in a script ([`Program::command_calls`](crate::Program::command_calls)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CommandCall {
    /// The official name with the package name (`audio::play`).
    pub name: String,
    /// The kind of the command.
    pub kind: CommandKind,
    /// The module.
    pub module: String,
    /// The label or `fn` containing the call (for a lambda, the one it is written in).
    pub unit: String,
    /// Whether `unit` is a label or a `fn`.
    pub unit_kind: UnitKind,
    /// From `@` (or the first character of the name) to right after `)`.
    pub range: SourceRange,
    /// The arguments written, in written order (omitted arguments with default values are not included).
    pub args: Vec<CallArg>,
}

/// One argument of a [`CommandCall`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CallArg {
    /// The name, when passed by name.
    pub name: Option<String>,
    /// The number of the command's parameter it is passed to (0-based).
    pub param: u32,
    /// The range of the expression (for a named argument, only the expression after `name:`).
    pub range: SourceRange,
    /// The value, when the expression is a constant expression (literals, `const`s, operators and `${expr}` on constants),
    /// computed at compile time. A `let` of the body with a scalar type, an initial value of this kind and no assignment
    /// counts as a constant (not inside lambdas or method chains). Otherwise `None`.
    pub value: Option<Value>,
    /// Where `value` came from: the `let`s and `const`s used to compute it (also those used through a `let`), each once, in
    /// the order first met. Empty when `value` is `None` or comes from literals only.
    pub origins: Vec<ValueOrigin>,
    /// When the expression is a parameter of the label or `fn` containing the call (`unit`), used as it is: the number of
    /// that parameter (0-based, in declared order; an index into [`UnitDecl::params`]). A `let` whose initial value is
    /// only that parameter counts as the parameter. `None` when the parameter or the `let` is assigned anywhere in the
    /// body, for other expressions, and inside lambdas and method chains. When `Some`, `value` is `None`.
    pub unit_param: Option<u32>,
}

/// One call of a label or `fn` written in a script ([`Program::unit_calls`](crate::Program::unit_calls)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnitCall {
    /// The module (or package) declaring the label or `fn` called.
    pub callee_module: String,
    /// The name of the label or `fn` called (without the module name).
    pub callee: String,
    /// Whether the callee is a label or a `fn`.
    pub callee_kind: UnitKind,
    /// The module.
    pub module: String,
    /// The label or `fn` containing the call (for a lambda, the one it is written in).
    pub unit: String,
    /// Whether `unit` is a label or a `fn`.
    pub unit_kind: UnitKind,
    /// From `call`, `@` or the first character of the name to right after `)`.
    pub range: SourceRange,
    /// The arguments written, in written order (omitted arguments with default values and block arguments are not
    /// included). [`CallArg::param`] is the number of the callee's parameter.
    pub args: Vec<CallArg>,
}

/// One label or `fn` declared in a script ([`Program::units`](crate::Program::units)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnitDecl {
    /// The module.
    pub module: String,
    /// The name.
    pub name: String,
    /// Whether it is a label or a `fn`.
    pub kind: UnitKind,
    /// The first character of the name.
    pub name_at: SourcePos,
    /// The parameters, in declared order.
    pub params: Vec<UnitParam>,
}

/// One parameter of a [`UnitDecl`].
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UnitParam {
    /// The name.
    pub name: String,
    /// The type, formatted (`str`, `list<int>`, `T`), without `&mut`.
    pub ty: String,
    /// The default value (`= constant`), if any.
    pub default: Option<Value>,
    /// Whether it rewrites the caller's place (`&mut T`).
    pub mut_ref: bool,
}

/// A `let` or `const` an argument value was computed from ([`CallArg::origins`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ValueOrigin {
    /// Whether it is a `let` or a `const`.
    pub kind: OriginKind,
    /// The module it is declared in.
    pub module: String,
    /// The name.
    pub name: String,
    /// The first character of the name in its declaration (`let name = …`, `const NAME = …`).
    pub at: SourcePos,
}

/// The kind of a [`ValueOrigin`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum OriginKind {
    /// A `let` of the label or `fn`.
    Let,
    /// A `const`.
    Const,
}

/// One transition, call or spawn of a label written in a script
/// ([`Program::label_transitions`](crate::Program::label_transitions)). A call of a label value has one for every label
/// used as a value of that type.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LabelTransition {
    /// The module of the source label.
    pub module: String,
    /// The name of the source label.
    pub label: String,
    /// The module (or package) declaring the target label.
    pub to_module: String,
    /// The name of the target label (without the module name).
    pub to_label: String,
    /// How the target label is entered (`jump`, `call` or `spawn`).
    pub kind: TransitionKind,
    /// The first character of `jump`, `call` or `spawn`.
    pub at: SourcePos,
}

/// How a [`LabelTransition`] enters its target label.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TransitionKind {
    /// `jump` (Script DSL).
    Jump,
    /// `call`.
    Call,
    /// `spawn`.
    Spawn,
}

/// One write of a module variable (`save var` or `persistent var`) in the code of a label
/// ([`Program::variable_writes`](crate::Program::variable_writes)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VariableWrite {
    /// The module of the label.
    pub module: String,
    /// The name of the label.
    pub label: String,
    /// The module declaring the variable.
    pub var_module: String,
    /// The name of the variable (without the module name).
    pub var: String,
    /// Whether the variable is a `persistent var`.
    pub persistent: bool,
    /// The line of the write (from 1).
    pub line: u32,
}

/// One stop point of a label of the scripts ([`Program::stop_points`](crate::Program::stop_points)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StopPoint {
    /// The module of the label.
    pub module: String,
    /// The label.
    pub label: String,
    /// The name the reports use: `module::label#id`, or `module::label:line` without a stable ID.
    pub name: String,
    /// The stable ID.
    pub id: Option<String>,
    /// What made the stop point: `command` (an `@` call), `plain`, `quote` or `choice`.
    pub kind: String,
    /// For a stop command, its official name with the package name (`event::wait`). For a line made from sugar, the
    /// command it calls is not given.
    pub command: Option<String>,
    /// The line (from 1).
    pub line: u32,
}

/// One module variable of the scripts ([`Program::module_variables`](crate::Program::module_variables)).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModuleVariable {
    /// The module declaring it.
    pub module: String,
    /// The name (without the module name).
    pub name: String,
    /// Whether it is a `persistent var` (otherwise a `save var`).
    pub persistent: bool,
    /// The type, formatted (`int`, `list<str>`).
    pub ty: String,
}
