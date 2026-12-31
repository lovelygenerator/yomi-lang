//! Operand and stop-point types shared by the IR (`ir.rs`), the program (`program.rs`) and the compiler. They depend on
//! nothing else in the crate but the leaf `source_pos`, so that the IR and the program do not depend on each other.

use crate::prelude::*;

use crate::base::source_pos::{SourceRange, TextSpan};

/// The variable of the place to update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum PlaceRef {
    Local(u32),
    Global(u32),
    Host(u32),
    /// The place a `&mut` parameter of the running `fn` refers to (the `k`-th such parameter).
    Ref(u32),
}

/// One step of the path to a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum PathStep {
    /// The `i`-th field of a `struct`.
    Field(u32),
    /// An index into a `list` (the value is taken from the stack).
    Index,
    /// A key of a `map` (the value is taken from the stack). A `Set` at the last step appends the key if it is missing.
    Key,
    /// The `i`-th content of a `Some`, `Ok`, `Err` or an `enum` (which a pattern has matched).
    Payload(u32),
}

/// The kind of update to a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    /// Removes the last element of a `list` (the removed value, as an `Option`, is kept for `Taken`).
    Pop,
    /// Appends the elements of another `list`.
    Extend,
    /// Keeps the first `n` elements of a `list` (`n >= 0`).
    Truncate,
    /// Swaps two elements of a `list`. The operands are the second index (top) and the first index (below it).
    Swap,
    /// Appends a `str` to the end of a `str`.
    PushStr,
    /// Removes the element at an index of a `list`, putting the last element in its place (the removed value is kept for
    /// `Taken`).
    SwapRemove,
    /// Removes the elements in a range of a `list` (the removed `list` is kept for `Taken`). The operands are the end (top;
    /// `i64::MAX` for the end of the list) and the start (below it).
    Drain,
}

impl Action {
    /// The number of operands, which follow the indices and keys of the path.
    pub(crate) fn operands(self) -> usize {
        match self {
            Action::Clear | Action::Shuffle | Action::Pop => 0,
            Action::Insert | Action::Swap | Action::Drain => 2,
            _ => 1,
        }
    }
}

/// A method that makes or uses an iterator (`Iter<T>`). The receiver comes first, then the arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum IterOp {
    /// `xs.iter()` of a `list`.
    FromList,
    /// `m.iter()` of a `map` (the pairs as tuples).
    FromMap,
    /// `r.iter()` of a `Range`.
    FromRange,
    /// `r.rev()` of a `Range`.
    FromRangeRev,
    Map,
    Filter,
    FilterMap,
    FlatMap,
    Take,
    Skip,
    TakeWhile,
    SkipWhile,
    Enumerate,
    Zip,
    Chain,
    StepBy,
    /// `collect()` into a `list`.
    CollectList,
    /// `collect()` into a `map` (the elements are pairs).
    CollectMap,
    Count,
    Fold,
    Any,
    All,
    Find,
    Position,
    First,
    Last,
    /// `it.nth(n)`.
    Nth,
    /// The methods that advance a receiver that is a place (`it.next()`, `it.nth(n)`, `it.find(f)`, `it.position(f)`,
    /// `it.any(f)`, `it.all(f)`): a pair of the result and the rest of the iterator, which the caller writes back.
    StepNext,
    StepNth,
    StepFind,
    StepPosition,
    StepAny,
    StepAll,
    /// `min_by_key` (and the old one-parameter `min_by`).
    MinBy,
    /// `max_by_key` (and the old one-parameter `max_by`). The last of equal keys wins.
    MaxBy,
    /// `sort_by_key` with a function value (a lambda written in place is lowered to a loop instead): a `list`.
    SortByKey,
    /// `sort_by` with a comparing function (`fn(T, T) -> Ordering`): a stable sorted `list`.
    SortByCmp,
    /// `min_by` with a comparing function. The first of equal elements wins.
    MinByCmp,
    /// `max_by` with a comparing function. The last of equal elements wins.
    MaxByCmp,
    Reduce,
    /// `scan(init, f)`: lazy, the values after each element.
    Scan,
    /// The iterator of a value of a script's type that implements `Iterator` (its `next` makes the elements). The
    /// argument is the slot of `Iterator::next` (`int`).
    FromUser,
}

/// `x.cmp(y)` of the built-in types that meet `Ord`, and the methods of `Ordering`. The receiver comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum OrdOp {
    Cmp,
    Reverse,
    Then,
    IsEq,
    IsNe,
    IsLt,
    IsGt,
    IsLe,
    IsGe,
}

impl OrdOp {
    /// The methods of `Ordering` (`cmp` is a method of the compared types).
    pub(crate) const ORDERING_METHODS: &[(&str, OrdOp)] = &[
        ("reverse", OrdOp::Reverse),
        ("then", OrdOp::Then),
        ("is_eq", OrdOp::IsEq),
        ("is_ne", OrdOp::IsNe),
        ("is_lt", OrdOp::IsLt),
        ("is_gt", OrdOp::IsGt),
        ("is_le", OrdOp::IsLe),
        ("is_ge", OrdOp::IsGe),
    ];

    /// Whether the method takes an argument (`cmp` and `then`).
    pub(crate) fn has_arg(self) -> bool {
        matches!(self, OrdOp::Cmp | OrdOp::Then)
    }
}

/// A built-in `list` (or `map`) method that makes a new value from one or two values (the receiver, and the argument for
/// those that take one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum ListOp {
    First,
    Last,
    /// `xs.get(i)`.
    Get,
    Enumerate,
    /// `xs.zip(ys)`.
    Zip,
    Unzip,
    /// `xs.take(n)`.
    Take,
    /// `xs.skip(n)`.
    Skip,
    /// `xs.chunks(n)`.
    Chunks,
    /// `xs.windows(n)`.
    Windows,
    /// Joins a `list` of `list`s, or keeps the contents of the `Some`s of a `list` of `Option`s.
    Flatten,
    /// `xs.product()` of a list of the number type.
    Product(NumKind),
    /// Drops the values seen before (the elements are keys).
    Unique,
    /// The elements whose flag in the argument (a `list` of `bool`) is true, and the others, as a tuple.
    Partition,
    /// The elements grouped by the keys in the argument (a `list` of the same length), as a `map`.
    GroupBy,
    /// The pairs of a `map`.
    Entries,
    /// `xs[a..b]`: the elements of a `list` in a `Range` (the argument).
    Slice,
    /// `xs[a..]`: the elements of a `list` from the argument to the end.
    SliceFrom,
    /// `r.len()` of a `Range` (the receiver).
    RangeLen,
    /// `r.is_empty()` of a `Range`.
    RangeIsEmpty,
    /// `r.contains(x)` of a `Range`.
    RangeContains,
    /// `xs.join(sep)` of a `list<str>`.
    Join,
    /// `xs.rotate_left(n)`.
    RotateLeft,
    /// `xs.rotate_right(n)`.
    RotateRight,
    /// `xs.split_at(i)`: the elements before `i` and the rest, as a tuple.
    SplitAt,
    /// `xs.binary_search(x)` of a sorted `list` (run by the VM, which can call `cmp` of `Ord` implementations).
    BinarySearch,
    /// `xs.get(a..b)` / `s.get(a..b)`: the part, or `None` (instead of an error).
    GetSlice,
    /// `xs.get(a..)` / `s.get(a..)`.
    GetSliceFrom,
}

/// The number type of a `sum` or `product`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum NumKind {
    Int,
    Float,
    Fixed,
}

impl ListOp {
    /// Whether it takes an argument besides the receiver.
    pub(crate) fn has_arg(self) -> bool {
        matches!(
            self,
            ListOp::Get
                | ListOp::Zip
                | ListOp::Take
                | ListOp::Skip
                | ListOp::Chunks
                | ListOp::Windows
                | ListOp::Partition
                | ListOp::GroupBy
                | ListOp::Slice
                | ListOp::SliceFrom
                | ListOp::GetSlice
                | ListOp::GetSliceFrom
                | ListOp::RangeContains
                | ListOp::Join
                | ListOp::RotateLeft
                | ListOp::RotateRight
                | ListOp::SplitAt
                | ListOp::BinarySearch
        )
    }
}

/// The operation of a compound assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum ArithOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

impl ArithOp {
    /// Integer arithmetic. `None` on overflow or division by zero (the VM reports which).
    #[inline(always)]
    pub(crate) fn int(self, a: i64, b: i64) -> Option<i64> {
        match self {
            ArithOp::Add => a.checked_add(b),
            ArithOp::Sub => a.checked_sub(b),
            ArithOp::Mul => a.checked_mul(b),
            ArithOp::Div => a.checked_div(b),
            ArithOp::Rem => a.checked_rem(b),
        }
    }
}

/// The kind of stop point: a sugar (plain line, quote line, choice) or a command written with `@`. Text tables
/// (`spec/host/05-texts.md`) replace only the bodies of sugar.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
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

/// The kind of line that can have a stable ID: a stop point, or a `call` (the position of a caller in a save).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum IdLine {
    /// A line of a stop command called with `@`.
    Command,
    /// A plain line.
    Plain,
    /// A quote line.
    Quote,
    /// The text of an option of a choice.
    Choice,
    /// A `call` of a label.
    Call,
}

impl IdLine {
    /// The stable English name.
    pub fn code(self) -> &'static str {
        match self {
            IdLine::Command => "command",
            IdLine::Plain => "plain",
            IdLine::Quote => "quote",
            IdLine::Choice => "choice",
            IdLine::Call => "call",
        }
    }
}

impl From<StopKind> for IdLine {
    fn from(kind: StopKind) -> Self {
        match kind {
            StopKind::Command => IdLine::Command,
            StopKind::Plain => IdLine::Plain,
            StopKind::Quote => IdLine::Quote,
            StopKind::Choice => IdLine::Choice,
        }
    }
}

/// A part of the original text of a body (`${expr}` is only a number; the expression itself is not kept).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum TextPart {
    /// Characters (after unescaping).
    Lit(String),
    /// One `${expr}`.
    Interp,
}

/// Information about a stop point.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
    pub map: Option<alloc::sync::Arc<BodyMap>>,
    /// Whether the stop point receives the return value in a variable (`let name = @command(...)`, `name = @command(...)`).
    /// If true, the resume value (`resume`) is pushed onto the stack, and the instruction after the stop stores it in the
    /// variable.
    pub binds: bool,
    /// For a generic stop command, the type decided for `T` at this call (`TypeArg::to_bytes`; `value` is above this module).
    pub type_arg: Option<Box<[u8]>>,
    /// Whether the arguments cannot be computed again: they read local variables holding iterators (which saves do not
    /// keep), or computing them changes something (`xs.pop()`, `rx.try_recv()`). A load takes them from the history record.
    pub fn_args: bool,
    /// Whether local variables holding iterators (including those of the frames below, see [`CallSite::fn_live`])
    /// may be read from the arguments of this stop point on. A save here cannot rebuild the state from its variables alone,
    /// so it also keeps the inputs since the last stop point without them, and a load replays those.
    ///
    /// [`CallSite::fn_live`]: crate::program::CallSite
    pub fn_live: bool,
    /// The number given by the liveness check while compiling (only used to fill in `fn_live`).
    #[serde(skip)]
    pub fn_seq: u32,
    /// The local variables from the arguments of this stop point on.
    pub locals: SiteLocals,
}

/// The local variables that hold a value where a flow can wait (a stop point or a call site), by slot, and which of them may
/// be read before they are written again when the flow goes on from there.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct SiteLocals(
    /// `slot * 2 + needed`, sorted.
    Vec<u32>,
);

impl SiteLocals {
    /// A needed variable always holds a value, whether or not it is in `held`.
    pub fn new(held: &[u32], needed: &[u32]) -> Self {
        let mut v: Vec<u32> = held
            .iter()
            .filter(|x| !needed.contains(x))
            .map(|x| x * 2)
            .chain(needed.iter().map(|x| x * 2 + 1))
            .collect();
        v.sort_unstable();
        v.dedup();
        SiteLocals(v)
    }

    /// The slots that hold a value, with whether each is needed.
    pub fn iter(&self) -> impl Iterator<Item = (u32, bool)> + '_ {
        self.0.iter().map(|x| (x / 2, x % 2 == 1))
    }

    pub fn holds(&self, slot: u32) -> bool {
        self.0.binary_search_by_key(&slot, |x| x / 2).is_ok()
    }

    pub fn needs(&self, slot: u32) -> bool {
        self.0.binary_search(&(slot * 2 + 1)).is_ok()
    }

    /// The variables held or needed at either (the entries of a call stack that share their variables).
    pub fn union(&mut self, other: &SiteLocals) {
        let all = |f: fn(&(u32, bool)) -> bool| -> Vec<u32> {
            let both = self.iter().chain(other.iter());
            both.filter(f).map(|(x, _)| x).collect()
        };
        *self = SiteLocals::new(&all(|_| true), &all(|x| x.1));
    }
}

/// An argument of a command that can be translated by a text table (section 5.2a of `spec/host/05-texts.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct TextArg {
    /// The argument number.
    pub arg: u32,
    /// The number in the record of `${expr}` values (only string literal arguments are counted).
    pub values: u32,
}

/// Information about the options of a choice stop point (in the order written).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ChoiceInfo {
    pub options: Vec<ChoiceOptInfo>,
}

/// Information about one option.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ChoiceOptInfo {
    /// The stable ID.
    pub id: Option<String>,
    /// The original text of the option.
    pub text: Vec<TextPart>,
    /// The line of the option.
    pub line: u32,
    /// Where the text is in the source.
    pub map: Option<alloc::sync::Arc<BodyMap>>,
    /// Whether a text table can replace the text (false for a text written as an expression).
    pub translatable: bool,
}

/// Where a body is in the source (`spec/host/13-source-map.md` 13.2).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct BodyMap {
    pub range: SourceRange,
    /// One entry per part of the original text (`StopInfo::text`), in the same order.
    pub parts: Vec<PartMap>,
    /// For a quote line, the declared name of its identity.
    pub identity: Option<String>,
}

/// Where a part of a body is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum PartMap {
    Text(Vec<TextSpan>),
    /// From `$` to right after `}`.
    Interp(SourceRange),
}

/// Higher-order methods of `list`. The body is a hidden `fn` made by the compiler (one regardless of the element type).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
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
    Position,
    Partition,
    GroupBy,
    FlatMap,
    FilterMap,
    TakeWhile,
    SkipWhile,
}

/// The methods of `Option`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) enum OptMethod {
    IsSome,
    IsNone,
    UnwrapOr,
    Or,
    Map,
    AndThen,
    Filter,
    OkOr,
    UnwrapOrElse,
    OrElse,
    MapOr,
    IsSomeAnd,
    Zip,
    Xor,
}

/// The methods of `Result`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub(crate) enum ResMethod {
    IsOk,
    IsErr,
    UnwrapOr,
    Map,
    MapErr,
    AndThen,
    Ok,
    Err,
    UnwrapOrElse,
    IsOkAnd,
}

/// Unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum UnOp {
    Neg,
    Not,
    /// Unary `+` (the value itself for numbers; `Pos` for other types).
    Pos,
    /// `!` on an `int` (every bit flipped). The parser writes `Not`; the compiler chooses this by the operand's type.
    BitNot,
}

/// Binary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
    /// `&` (on `int`, or on `bool` without short-circuit).
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    /// `>>` (arithmetic: keeps the sign).
    Shr,
}

impl BinOp {
    pub(crate) fn is_bit(self) -> bool {
        matches!(
            self,
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr
        )
    }
}

/// An expression the compiler has already made (an IR node), put in the syntax tree as an argument. The number is an index
/// of the IR's table of expressions; the syntax tree does not know the IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct PreparedExpr(pub u32);

/// The kind of a source file (`spec/language/09-modules/` 9.2). The kind is chosen by the file name: `name.yomi`
/// is the core language, and `name.dsl.yomi` is the DSL named `dsl`.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[non_exhaustive]
pub enum SourceKind {
    /// The core language (`name.yomi`). Script syntax (plain lines, quote lines, stable IDs, `「text」` options) is the
    /// error `script_syntax_in_core`.
    #[default]
    Core,
    /// A script (`name.script.yomi`): the core language and the script syntax.
    Script,
    /// Save migration (`name.migrations.yomi`). Not a module: an input of save migration, named by its path.
    Migrations,
    /// A frozen schema (`schema/vN.schema.yomi`). Not a module: an input of save migration, named by its path.
    Schema,
    /// A file in a dialect (`name.<dialect>.yomi`; `spec/host/20-dialects.md`): a module whose text a converter written
    /// in Yomi lowers to the core language. The dialect's name is kept by the source (`Source::dialect_name`). Without
    /// the feature `unstable-dialect`, it is the diagnostic `unknown_dsl`.
    Dialect,
}

impl SourceKind {
    /// The DSL name (`Some("script")` for [`SourceKind::Script`], `Some("migrations")` and `Some("schema")` for the inputs
    /// of save migration, `None` for [`SourceKind::Core`] and [`SourceKind::Dialect`], whose name is kept by the source).
    pub fn dsl_name(self) -> Option<&'static str> {
        match self {
            SourceKind::Core | SourceKind::Dialect => None,
            SourceKind::Script => Some("script"),
            SourceKind::Migrations => Some("migrations"),
            SourceKind::Schema => Some("schema"),
        }
    }

    /// Whether files of this kind are modules (not inputs of save migration).
    pub fn is_module(self) -> bool {
        matches!(
            self,
            SourceKind::Core | SourceKind::Script | SourceKind::Dialect
        )
    }

    /// The kind of a DSL name. `None` for a name that is not a DSL.
    pub fn from_dsl_name(name: &str) -> Option<SourceKind> {
        match name {
            "script" => Some(SourceKind::Script),
            "migrations" => Some(SourceKind::Migrations),
            "schema" => Some(SourceKind::Schema),
            _ => None,
        }
    }
}

/// A shift amount in 0..=63 (`None` outside).
pub(crate) fn shift_amount(n: i64) -> Option<u32> {
    u32::try_from(n).ok().filter(|&n| n < 64)
}
