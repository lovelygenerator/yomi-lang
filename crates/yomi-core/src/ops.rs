//! Operand and stop-point types shared by the IR (`ir.rs`), the program (`program.rs`) and the compiler. They depend on
//! nothing else in the crate but the leaf `source_pos`, so that the IR and the program do not depend on each other.

use crate::source_pos::{SourceRange, TextSpan};

/// The variable of the place to update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceRef {
    Local(u32),
    Global(u32),
    Host(u32),
}

/// One step of the path to a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathStep {
    /// The `i`-th field of a `struct`.
    Field(u32),
    /// An index into a `list` (the value is taken from the stack).
    Index,
    /// A key of a `map` (the value is taken from the stack). A `Set` at the last step appends the key if it is missing.
    Key,
}

/// The kind of update to a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Assignment.
    Set,
    /// `place op= value` (`op` is `ArithOp::Add` and so on).
    Arith(ArithOp),
    /// Appends to the end of a `list`.
    Push,
    /// Inserts at an index of a `list` (`0 <= i <= len`). The operands are the value (top) and the index (below it).
    Insert,
    /// Removes the element at an index of a `list` (for a `map`, removes the pair with the key; does nothing if missing).
    Remove,
    /// Empties a `list` or `map`.
    Clear,
    /// Shuffles the elements of a `list` with the core's random generator (Fisher–Yates).
    Shuffle,
}

/// The operation of a compound assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArithOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

/// The kind of stop point: a sugar (plain line, quote line, choice) or a command written with `@`. Text tables
/// (`spec/host/05-texts.md`) replace only the bodies of sugar.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StopKind {
    /// A stop command called with `@` (its arguments are not replaced).
    #[default]
    Command,
    /// A plain line (argument 0 is the body).
    Plain,
    /// A quote line (argument 1 is the body).
    Quote,
    /// A choice (argument 0 is the `list` of option texts, argument 1 the `list` of stable IDs).
    Choice,
}

impl StopKind {
    /// The stable English name.
    pub fn code(self) -> &'static str {
        match self {
            StopKind::Command => "command",
            StopKind::Plain => "plain",
            StopKind::Quote => "quote",
            StopKind::Choice => "choice",
        }
    }
}

/// A part of the original text of a body (`${expr}` is only a number; the expression itself is not kept).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TextPart {
    /// Characters (after unescaping).
    Lit(String),
    /// One `${expr}`.
    Interp,
}

/// Information about a stop point.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StopInfo {
    /// The kind of sugar (`@` commands are `Command`).
    pub kind: StopKind,
    /// The original text of the body of a plain or quote line (empty otherwise). For a command with `text_arg`, the original
    /// text of that argument.
    pub text: Vec<TextPart>,
    /// A stop point of a command whose arguments can be translated by a text table (when an argument that is a `text_param`
    /// in the registry is written as a string literal). The argument number, and its number in the record of `${expr}` values
    /// (`StopRecord::values`).
    pub text_arg: Option<TextArg>,
    /// The start of the instructions that compute the arguments.
    pub args_pc: u32,
    /// The position of the stopping instruction.
    pub pc: u32,
    /// The stable ID.
    pub id: Option<String>,
    /// The content hash (command name + original text of the arguments).
    pub hash: u64,
    /// How many earlier stop points of the label have the same `hash` (set when the label is built).
    pub nth: u32,
    /// Line.
    pub line: u32,
    /// Column of the first character of the line (`spec/host/13-source-map.md` 13.3).
    pub col: u32,
    /// For a choice stop point, information about its options.
    pub choice: Option<ChoiceInfo>,
    /// For a plain line, a quote line or a command with a translatable argument, where the body is in the source.
    pub map: Option<std::sync::Arc<BodyMap>>,
    /// Whether the stop point receives the return value in a variable (`let name = @command(...)`, `name = @command(...)`).
    /// If true, the resume value (`resume`) is pushed onto the stack, and the instruction after the stop stores it in the
    /// variable.
    pub binds: bool,
}

/// An argument of a command that can be translated by a text table (section 5.2a of `spec/host/05-texts.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextArg {
    /// The argument number.
    pub arg: u32,
    /// The number in the record of `${expr}` values (only string literal arguments are counted).
    pub values: u32,
}

/// Information about the options of a choice stop point (in the order written).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChoiceInfo {
    pub options: Vec<ChoiceOptInfo>,
}

/// Information about one option.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChoiceOptInfo {
    /// The stable ID.
    pub id: Option<String>,
    /// The original text of the option.
    pub text: Vec<TextPart>,
    /// The line of the option.
    pub line: u32,
    /// Where the text is in the source.
    pub map: Option<std::sync::Arc<BodyMap>>,
}

/// Where a body is in the source (`spec/host/13-source-map.md` 13.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BodyMap {
    pub range: SourceRange,
    /// One entry per part of the original text (`StopInfo::text`), in the same order.
    pub parts: Vec<PartMap>,
    /// For a quote line, the declared name of its identity.
    pub identity: Option<String>,
}

/// Where a part of a body is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PartMap {
    Text(Vec<TextSpan>),
    /// From `$` to right after `}`.
    Interp(SourceRange),
}

/// Higher-order methods of `list`. The body is a hidden `fn` made by the compiler (one regardless of the element type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Hof {
    Map,
    Filter,
    Any,
    All,
    Find,
    Count,
    Fold,
    SortBy,
    MinBy,
    MaxBy,
}

/// The methods of `Option`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum OptMethod {
    IsSome,
    IsNone,
    UnwrapOr,
    Or,
    Map,
    AndThen,
    Filter,
    OkOr,
}

/// The methods of `Result`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ResMethod {
    IsOk,
    IsErr,
    UnwrapOr,
    Map,
    MapErr,
    AndThen,
    Ok,
    Err,
}

/// Unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnOp {
    Neg,
    Not,
}

/// Binary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

/// An expression the compiler has already made (an IR node), put in the syntax tree as an argument. The number is an index
/// of the IR's table of expressions; the syntax tree does not know the IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PreparedExpr(pub u32);
