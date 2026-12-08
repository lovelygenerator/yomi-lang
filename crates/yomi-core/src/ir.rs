//! Intermediate representation (IR). The front end (parsing, type checking, name resolution) makes it, and a backend
//! turns it into instructions.
//!
//! Types and names are resolved and checked (diagnostics are emitted by the front end). The control structure is kept,
//! without jump target numbers (the backend decides jump targets). Each node has the line number to attach to the
//! instructions it emits.
//!
//! The order of evaluation is determined by the order here (arguments, elements and operands in the order written).
//! Backends do not reorder side-effecting expressions.

use crate::base::ops::{Action, ArithOp, BinOp, PathStep, PlaceRef, StopInfo, UnOp};
use crate::base::pool::{Idx, Pool};
use crate::value::Value;

pub(crate) type ExprId = Idx<Expr>;
pub(crate) type StmtId = Idx<Stmt>;

/// The IR tables of one label or `fn`.
#[derive(Debug, Default)]
pub(crate) struct Ir {
    pub exprs: Pool<Expr>,
    pub stmts: Pool<Stmt>,
    /// Reads of local variables whose type is not a number, boolean or `()`. Only these can be moved out on their last use
    /// (for the others, a copy costs nothing).
    pub movable: std::collections::HashSet<ExprId>,
}

impl Ir {
    pub(crate) fn expr(&mut self, kind: ExprKind, line: u32) -> ExprId {
        self.exprs.push(Expr { kind, line })
    }

    pub(crate) fn stmt(&mut self, kind: StmtKind, line: u32) -> StmtId {
        self.stmts.push(Stmt { kind, line })
    }
}

/// The body of one label or `fn`.
#[derive(Debug)]
pub(crate) struct Body {
    pub ir: Ir,
    pub stmts: Vec<StmtId>,
    pub tail: Tail,
    /// Whether this is the body of a `fn` (`return` behaves differently).
    pub in_fn: bool,
    /// The number of local variables (parameters, `let`, bindings, and hidden variables of `for`).
    pub locals: u32,
    /// The kind of type of each local variable.
    pub kinds: Vec<LocalKind>,
    /// The line of the final instruction.
    pub line: u32,
}

/// What the backend needs to know about the type of a local variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalKind {
    /// A number or `bool` (its size never changes).
    Scalar,
    List,
    Struct,
    Other,
}

/// `Body::kinds` for the local variables.
pub(crate) fn local_kinds(locals: &[crate::program::LocalInfo]) -> Vec<LocalKind> {
    use crate::value::Ty;
    locals
        .iter()
        .map(|l| match l.ty {
            Ty::Int | Ty::Float | Ty::Fixed | Ty::Bool => LocalKind::Scalar,
            Ty::List(_) => LocalKind::List,
            Ty::Struct(..) => LocalKind::Struct,
            _ => LocalKind::Other,
        })
        .collect()
}

/// The end of a body (when execution proceeds past the last statement).
#[derive(Debug)]
pub(crate) enum Tail {
    /// Returns to the caller (for a label with no caller, same as `end`).
    Return,
    /// Ends the script (a label with a return type does not reach its end).
    End,
    /// The end of REPL input. For expression input, keeps its value.
    Repl(Option<ExprId>),
}

/// One expression.
#[derive(Debug)]
pub(crate) struct Expr {
    pub kind: ExprKind,
    pub line: u32,
}

/// The kind of expression.
#[derive(Debug)]
pub(crate) enum ExprKind {
    /// An expression that produced a diagnostic. No program is made, so it is not turned into code.
    Error,
    Const(Value),
    /// The value of a variable.
    Var(PlaceRef),
    /// The `field`-th field of a `struct` value.
    Field {
        base: ExprId,
        field: u32,
    },
    /// `list.map(|x| x.f.g)`: the value reached through the fields of `path` from each element.
    MapField {
        list: ExprId,
        path: Box<[u32]>,
    },
    /// The `id` (false) or `name` (true) of an `Identity`.
    IdField {
        base: ExprId,
        name: bool,
    },
    Unary {
        op: UnOp,
        operand: ExprId,
    },
    /// A binary operation. `&&` and `||` short-circuit. `ty` is the type of the operands.
    Binary {
        op: BinOp,
        ty: Operand,
        lhs: ExprId,
        rhs: ExprId,
    },
    List(Vec<ExprId>),
    /// A tuple of the values (2 to 12).
    Tuple(Vec<ExprId>),
    /// Pairs of key and value (in the order written).
    Map(Vec<(ExprId, ExprId)>),
    Some(ExprId),
    /// Checks that the value of `expr` is nested at most `limit` deep (it makes or puts in place a value whose type may nest
    /// deeply), then gives it.
    CheckDepth {
        expr: ExprId,
        limit: u32,
    },
    /// `e?`: the content of the `Option` `e`, or returns `None` from the `fn` (it is only made inside a `fn` that returns an
    /// `Option`).
    Try(ExprId),
    /// `e?` for a `Result`: the content of `Ok`, or returns the `Err` from the `fn`.
    TryResult(ExprId),
    /// `Ok(value)` (`ok`) or `Err(value)`.
    Result {
        ok: bool,
        value: ExprId,
    },
    /// A `struct` value. `fields` are the values in the order written, and `order` is which field in the declaration each
    /// value is.
    Struct {
        ty: u32,
        order: Vec<u32>,
        fields: Vec<ExprId>,
        /// `..base`: the fields not written come from this value (evaluated after `fields`).
        base: Option<ExprId>,
    },
    /// An `enum` value with arguments (those without arguments are `Const`).
    Enum {
        ty: u32,
        variant: u32,
        args: Vec<ExprId>,
    },
    /// An index (`int` for `list`, the key for `map`).
    Index {
        base: ExprId,
        index: ExprId,
    },
    Method {
        method: Method,
        base: ExprId,
        args: Vec<ExprId>,
    },
    Builtin {
        builtin: Builtin,
        args: Vec<ExprId>,
    },
    /// A string joining string parts. If `record` is true, the values of `${expr}` are added to the current record of the
    /// body (the body of a stop point).
    Text {
        parts: Vec<TextPiece>,
        record: bool,
    },
    /// A call of a `fn`.
    CallFn {
        f: u32,
        args: Vec<ExprId>,
    },
    /// A call of a trait method, chosen at run time by the kind of the first argument (an index into
    /// `Program::trait_dispatch`).
    CallTrait {
        slot: u32,
        args: Vec<ExprId>,
    },
    /// A call of a function value. The function value is evaluated first, then the arguments.
    CallValue {
        callee: ExprId,
        args: Vec<ExprId>,
    },
    /// Makes a function value (`f` is an index into `Program::fns`, `captures` are the captured values, evaluated in the order
    /// written).
    MakeFn {
        f: u32,
        captures: Vec<ExprId>,
    },
    /// A call of a label (`call`). `hash` is the content hash of the call position (used to find the position on load).
    CallLabel {
        label: u32,
        args: Vec<ExprId>,
        hash: u64,
        /// The block of the call, for a label that takes one.
        block: Option<Box<LabelBlockIr>>,
    },
    /// A query command. `native` is an index into `Program::natives`.
    CallQuery {
        native: u32,
        args: Vec<ExprId>,
    },
    /// An effect command.
    CallEffect {
        native: u32,
        args: Vec<ExprId>,
    },
    /// A stop point (a stop command, plain line or quote line). Has a value only when the return value is received
    /// (`info.binds`).
    Stop(Box<Stop>),
    /// The value removed by the `Mutate` statement just run (`pop`, `remove`).
    Taken,
    /// `&mut place`, as an argument of a call whose parameter rewrites the caller's place: the place, not its value. Only an
    /// argument of `CallFn`, `CallTrait`, `CallQuery` or `CallEffect`. The indices are evaluated where the argument is.
    RefArg {
        place: PlaceRef,
        path: Vec<PathStep>,
        indices: Vec<ExprId>,
    },
    /// A value block: runs the statements, then gives the value of `value`.
    Block {
        stmts: Vec<StmtId>,
        value: ExprId,
    },
    /// An `if` expression.
    If {
        cond: ExprId,
        then: ExprId,
        otherwise: ExprId,
    },
    /// An `if` expression whose condition is terms joined with `&&`, some of them `let`.
    IfChain {
        terms: Vec<CondTerm>,
        then: ExprId,
        otherwise: ExprId,
    },
    /// A `match` expression. Arms are tested from top to bottom.
    Match {
        scrutinee: ExprId,
        arms: Vec<ValueArm>,
    },
}

/// One arm of a `match` expression.
#[derive(Debug)]
pub(crate) struct ValueArm {
    pub pat: Pat,
    pub guard: Option<ExprId>,
    pub value: ExprId,
    pub line: u32,
}

/// A stop point.
#[derive(Debug)]
pub(crate) struct Stop {
    /// An index into `Program::commands`.
    pub cmd: u32,
    /// A stable ID to mark as passed (recorded before computing the arguments).
    pub mark_seen: Option<String>,
    pub args: Vec<StopArg>,
    /// Information about a stop point. The instruction positions (`args_pc`, `pc`) are decided by the backend.
    pub info: StopInfo,
}

/// The arguments of a stop point.
#[derive(Debug)]
pub(crate) struct StopArg {
    pub expr: ExprId,
    /// Whether it is a body (a string whose `${expr}` values are recorded).
    pub text: bool,
}

/// One statement.
#[derive(Debug)]
pub(crate) struct Stmt {
    pub kind: StmtKind,
    pub line: u32,
}

/// The kind of statement.
#[derive(Debug)]
pub(crate) enum StmtKind {
    /// Evaluates an expression (the value is discarded).
    Eval(ExprId),
    /// Stores into a variable.
    Store {
        place: PlaceRef,
        value: ExprId,
    },
    /// `variable op= value` (the value is evaluated first). `ty` is the type of the variable and the value.
    Compound {
        place: PlaceRef,
        op: ArithOp,
        ty: Operand,
        value: ExprId,
    },
    /// Updates in place the place reached from a variable through fields and indices. Evaluation order: indices (`indices`),
    /// then the update values (`operands`).
    Mutate {
        place: PlaceRef,
        path: Vec<PathStep>,
        indices: Vec<ExprId>,
        operands: Vec<ExprId>,
        action: Action,
    },
    /// `if`, `else if`, `else`.
    If {
        arms: Vec<IfArm>,
        else_body: Vec<StmtId>,
    },
    While {
        cond: ExprId,
        body: Vec<StmtId>,
    },
    /// An `if` whose condition is terms joined with `&&`, some of them `let`.
    IfChain {
        terms: Vec<CondTerm>,
        body: Vec<StmtId>,
        else_body: Vec<StmtId>,
    },
    /// A `while` whose condition has a `let`.
    WhileChain {
        terms: Vec<CondTerm>,
        body: Vec<StmtId>,
    },
    /// `for`. `list` and `idx` are hidden local variables, `var` is the variable that receives the element (the value for a
    /// `map`), and `key` is the second variable (the index for a `list`, the key for a `map`). What `list` and `idx` hold
    /// depends on `kind`.
    For {
        iter: ExprId,
        list: u32,
        idx: u32,
        var: u32,
        key: Option<u32>,
        kind: ForKind,
        body: Vec<StmtId>,
    },
    /// `match`. Arms are tested from top to bottom.
    Match {
        scrutinee: ExprId,
        arms: Vec<MatchArm>,
    },
    Choice(Box<Choice>),
    Break,
    Continue,
    /// Moves to the start of another label.
    JumpLabel(u32),
    End,
    /// Returns to the caller.
    Return(Option<ExprId>),
    /// Runs the block of the call of this label with the values (`yield`). `hash` is the content hash of the line (used to
    /// find the position on load, like a label call).
    Yield {
        args: Vec<ExprId>,
        hash: u64,
    },
}

/// The block of a label call (`call f() {` … `}`): code of the caller that the called label runs with `yield`.
#[derive(Debug)]
pub(crate) struct LabelBlockIr {
    /// The local variables that receive the values of `yield`.
    pub params: Vec<u32>,
    pub body: Vec<StmtId>,
}

/// A term of a condition joined with `&&`: tested in order, the first that fails makes the whole condition false.
#[derive(Debug)]
pub(crate) enum CondTerm {
    Bool(ExprId),
    /// Matches the value against the pattern, binding its names.
    Let {
        scrutinee: ExprId,
        pat: Pat,
    },
}

/// One arm of an `if`. `line` is the line of the branch instruction of the condition.
#[derive(Debug)]
pub(crate) struct IfArm {
    pub cond: ExprId,
    pub body: Vec<StmtId>,
    pub line: u32,
}

/// One arm of a `match`.
#[derive(Debug)]
pub(crate) struct MatchArm {
    pub pat: Pat,
    /// The condition after the pattern (with its bindings in place).
    pub guard: Option<ExprId>,
    pub body: Vec<StmtId>,
    pub line: u32,
}

/// A pattern: what to test and which parts to put in local variables. The numbers after the contents are lines.
#[derive(Debug)]
pub(crate) enum Pat {
    Wild,
    /// Puts the value in the local variable.
    Bind(u32, u32),
    Lit(Value, u32),
    None(u32),
    Some(Box<Pat>, u32),
    /// `Ok(…)` (true) or `Err(…)` (false) of a `Result`.
    Result(bool, Box<Pat>, u32),
    /// A variant of an `enum` (by name) and the patterns of its arguments.
    Variant(String, Vec<Pat>, u32),
    /// Patterns of struct fields (by index).
    Struct(Vec<(u32, Pat)>, u32),
    /// Alternatives. They bind the same local variables.
    Or(Vec<Pat>, u32),
    /// A value of the kind (`crate::program::dispatch_key`), and the pattern for the whole value.
    Kind(String, Box<Pat>, u32),
}

impl Pat {
    /// The local variables the pattern binds.
    pub(crate) fn binds(&self, out: &mut Vec<u32>) {
        match self {
            Pat::Bind(slot, _) => out.push(*slot),
            Pat::Some(p, _) | Pat::Result(_, p, _) | Pat::Kind(_, p, _) => p.binds(out),
            Pat::Variant(_, ps, _) | Pat::Or(ps, _) => ps.iter().for_each(|p| p.binds(out)),
            Pat::Struct(fs, _) => fs.iter().for_each(|(_, p)| p.binds(out)),
            Pat::Wild | Pat::Lit(..) | Pat::None(_) => {}
        }
    }
}

/// `choice`.
#[derive(Debug)]
pub(crate) struct Choice {
    /// An index into `Program::commands`.
    pub cmd: u32,
    pub options: Vec<ChoiceOpt>,
    /// Information about a stop point. Instruction positions are decided by the backend.
    pub info: StopInfo,
}

/// One option.
#[derive(Debug)]
pub(crate) struct ChoiceOpt {
    /// The stable ID of a `once` option.
    pub once: Option<String>,
    pub cond: Option<ExprId>,
    /// The text of the option (a body).
    pub text: ExprId,
    /// The value of the stable ID (`Option<str>`).
    pub id: Value,
    pub body: Vec<StmtId>,
    pub line: u32,
}

/// The type of an operand of an operation (to choose typed instructions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Operand {
    Int,
    Float,
    Fixed,
    /// Other than `int`, `float` and `fixed` (comparison with `==` and `!=`).
    Other,
}

impl Operand {
    pub(crate) fn of(ty: Option<&crate::value::Ty>) -> Self {
        match ty {
            Some(crate::value::Ty::Int) => Operand::Int,
            Some(crate::value::Ty::Float) => Operand::Float,
            Some(crate::value::Ty::Fixed) => Operand::Fixed,
            _ => Operand::Other,
        }
    }
}

/// A part of a string.
#[derive(Debug)]
pub(crate) enum TextPiece {
    Lit(String),
    /// `${expr}`. `to_str` tells whether to turn a non-`str` value into a string.
    Interp {
        expr: ExprId,
        to_str: bool,
    },
}

/// A method of `list` or `map` called inside an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    Len,
    IsEmpty,
    ListContains,
    /// `xs.sort()`: a stable ascending copy of the list (the elements are the keys).
    ListSort,
    /// `xs.reverse()`: a reversed copy.
    ListReverse,
    /// `xs.choose()`: one element picked with the main random stream (`None` for an empty list).
    ListChoose,
    /// `xs.sum()` of an `int` list.
    ListSum,
    /// `xs.sum()` of a `float` list.
    ListSumFloat,
    /// `xs.sum()` of a `fixed` list.
    ListSumFixed,
    /// Stable ascending copy of `base`, ordered by the `keys` list (the first argument).
    ListSortBy,
    /// The element of `base` with the least key in the `keys` list (the first argument), as an `Option`.
    ListMinBy,
    /// The element of `base` with the greatest key in the `keys` list (the first argument), as an `Option`.
    ListMaxBy,
    /// Whether the key `base` is strictly less than the key in the first argument (ordered as `ListSortBy` orders keys).
    KeyLess,
    /// Whether the key `base` is strictly greater than the key in the first argument.
    KeyGreater,
    MapHas,
    MapGet,
    MapKeys,
    MapValues,
    /// A method that makes a new value from the receiver (and one argument for those that take one).
    List(crate::base::ops::ListOp),
    /// `xs.min()` / `xs.max()`: the least or greatest element (ordered as `sort` orders), as an `Option`.
    ListMin,
    ListMax,
    /// `xs.dedup()`: runs of equal elements made into one (compared as `==` compares).
    ListDedup,
    /// A method of a number type (`x.abs()`, `x.sqrt()`, …). The receiver is the first value.
    Num(crate::value::numeric::NumMethod),
}

/// How a `for` iterates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ForKind {
    /// Iterates a `list`. `list` is the copied `list`, `idx` is the next position.
    List,
    /// Iterates a `map` (in insertion order). `list` is the copied `map` (with holes compacted), `idx` is the next position.
    Map,
    /// Iterates `range(a, b)` without building a list. `iter` is `a` and `end` is `b`. `list` holds the value of `b`, `idx`
    /// the next value.
    Range { end: ExprId },
}

/// Built-in functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Builtin {
    ToInt,
    /// `to_float(x)` (converts an `int` or a `fixed` to a `float`).
    ToFloat,
    /// `to_fixed(x)` (converts an `int` or a `float` to a `fixed`).
    ToFixed,
    Seen,
    Visited,
    Random,
    /// `random_float()` (a random number in [0, 1)).
    RandomFloat,
    Range,
}
