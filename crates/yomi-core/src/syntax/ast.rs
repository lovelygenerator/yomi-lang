//! The syntax tree.

use crate::prelude::*;

mod decl;

pub(crate) use crate::base::ops::{BinOp, UnOp};
pub(crate) use decl::*;

/// A position in the source.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Pos {
    pub line: u32,
    pub col: u32,
}

/// Parts of strings and bodies.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StrPart {
    /// A run of text: the value (escapes resolved), the characters as written in the source (the input of the position
    /// hash), and where the characters are.
    Text(String, String, TextLoc),
    /// `${expr}` and where it is (from `$` to right after `}`).
    Interp(Expr, InterpLoc),
}

/// Where the characters of a run of text are in the source (for `Program::bodies`). Not part of the meaning, so `==` ignores
/// it and `Debug` does not show it.
#[derive(Clone, Default)]
pub(crate) struct TextLoc(pub Vec<RawSpan>);

/// A run of characters of a text part (offset and length in characters of the value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawSpan {
    pub offset: u32,
    pub len: u32,
    pub at: Pos,
    /// One escape (one character of the value): the number of source characters it takes. 0 if not an escape.
    pub escape: u32,
}

impl TextLoc {
    /// Adds the character at `offset` of the value, found at `at` in the source.
    /// `escape` is the number of source characters of an escape, or 0.
    pub fn push(&mut self, offset: u32, at: Pos, escape: u32) {
        if escape == 0
            && let Some(last) = self.0.last_mut()
            && last.escape == 0
            && last.at.line == at.line
            && last.at.col + last.len == at.col
            && last.offset + last.len == offset
        {
            last.len += 1;
            return;
        }
        self.0.push(RawSpan {
            offset,
            len: 1,
            at,
            escape,
        });
    }
}

impl PartialEq for TextLoc {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl core::fmt::Debug for TextLoc {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("TextLoc")
    }
}

/// Where `${expr}` is: from `$` to right after `}`. `==` ignores it.
#[derive(Clone, Copy, Default)]
pub(crate) struct InterpLoc(pub Pos, pub Pos);

impl PartialEq for InterpLoc {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl core::fmt::Debug for InterpLoc {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("InterpLoc")
    }
}

/// Expressions.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Expr {
    Int(i64, Pos, IntText),
    /// A decimal literal: its `f64`, and its `fixed` internal integer (see `Fixed`; rounded to the nearest) when that fits
    /// in `u64`, with whether the decimal is exactly that value. The text is kept when it has an exponent or a suffix.
    Float(f64, Option<(u64, bool)>, Pos, IntText),
    /// A literal with the suffix `fx` (`1.5fx`): the magnitude's `fixed` internal integer and exactness as in `Float`,
    /// and the written text.
    Fixed(Option<(u64, bool)>, Pos, IntText),
    Bool(bool, Pos),
    /// A `char` literal (`'a'`, `'\n'`).
    Char(char, Pos),
    Str(Vec<StrPart>, Pos),
    Name(String, Pos),
    /// A list literal `[a, b]`. The position is `[`.
    List(Vec<Expr>, Pos),
    /// A tuple `(a, b)`. The position is `(`. The parser also makes it for `(a,)` (rejected at compilation).
    Tuple(Vec<Expr>, Pos),
    /// A `map` literal `map { key: value, ... }`. The position is `map`.
    Map(Vec<(Expr, Expr)>, Pos),
    /// `Some(x)`. The position is `Some`.
    Some(Box<Expr>, Pos),
    /// `None`.
    None(Pos),
    /// An index `expr[expr]`. The position is `[`.
    Index(Box<Expr>, Box<Expr>, Pos),
    /// `expr?`: the content of an `Option`, or an early return of `None`. The position is `?`.
    Try(Box<Expr>, Pos),
    /// A field `expr.name`, or a member of a type `module::Type::name` (`Sep::Path`, written after a `::` path). The position
    /// is the name.
    Field(Box<Expr>, String, Pos, Sep),
    /// A method call `expr.name(expr, ...)`, or a call of a member of a type `module::Type::name(expr, ...)` (`Sep::Path`).
    /// The position is the name.
    Method(Box<Expr>, String, Vec<Expr>, Pos, Sep),
    /// A struct literal `TypeName { name: expr, ... }` (the type name can also be `module.TypeName`). The position is the type
    /// name.
    /// A struct literal; the last part is `..base` (the fields not written come from it).
    StructLit(TypeRef, Vec<FieldInit>, Option<Box<Expr>>, Pos),
    /// A variable of another module `module::name`. The position is the position of the module name.
    Qualified(String, String, Pos),
    Unary(UnOp, Box<Expr>, Pos),
    Binary(BinOp, Box<Expr>, Box<Expr>, Pos),
    /// A range `a..b` (`true`: `a..=b`). The position is `..`.
    Range(Box<Expr>, Box<Expr>, bool, Pos),
    /// A range with an end not written (`a..`, `..b`, `..=b`, `..`), read only as the index of a `list`. The position is
    /// `..`.
    OpenRange(Option<Box<Expr>>, Option<Box<Expr>>, bool, Pos),
    /// An infix call `left name right` of an `infix fn` (the same as `name(left, right)`). The position is the name.
    Infix(String, Box<Expr>, Box<Expr>, Pos),
    /// A function call `name(expr, ...)`. The position is the position of the name.
    Call(String, Vec<Expr>, Pos, Box<CallSpans>),
    /// A call of a package's query command `package.name(expr, ...)`. The position is the position of the package name.
    QueryCall(String, String, Vec<Expr>, Pos, Box<CallSpans>),
    /// A label call `call name(expr, ...)`. Appears only where [`is_stop_call`] says (cannot be written in the middle of an
    /// expression). The position is the position of `call`.
    LabelCall(Box<LabelCall>),
    /// A command call `@name(expr, ...)`. Appears only where [`is_stop_call`] says (to receive the return value).
    Command(Box<CommandCall>),
    /// An `@command(...)` written in the middle of an expression. Compilation turns it into `invalid_command_use` (including
    /// `let a = (@f())` enclosed in `( )`).
    MisplacedCommand(Box<CommandCall>),
    /// A named argument `name: expr`. Appears only in the arguments of a call. The position is the name.
    Named(String, Box<Expr>, Pos),
    /// `&mut place`: an argument for a parameter that rewrites the caller's place. The position is `&`.
    MutRef(Box<Expr>, Pos),
    /// `&expr` written as a call argument or after `in` of `for`: the same as the value (Rust's shared reference, kept for
    /// the formatter). The position is `&`.
    Ref(Box<Expr>, Pos),
    /// The default value of an omitted argument (made only while lining up arguments during compilation; the parser does not
    /// make it).
    Default(crate::value::Value, Pos),
    /// The default value of an omitted argument whose type is a type parameter: the number literal written in the
    /// declaration, read where the call is as a literal written at the position (`Pos`) of the call.
    DefaultLiteral(Box<Expr>, Pos),
    /// An expression already compiled (made only for the receiver of the method syntax `x.f()` that is a call `f(x)`; the
    /// parser does not make it).
    Compiled(
        Option<crate::value::Ty>,
        crate::base::ops::PreparedExpr,
        Pos,
    ),
    /// A lambda `|param, ...| expr`.
    Lambda(Box<Lambda>),
    /// A call of the function value of an expression (`fs[0](1)`). The position is `(`.
    CallValue(Box<Expr>, Vec<Expr>, Pos),
    /// An `if` expression.
    If(Box<IfExpr>),
    /// A `match` expression.
    Match(Box<MatchExpr>),
    /// A `loop` expression, whose value is given by `break value`.
    Loop(Box<LoopExpr>),
    /// A block argument `f(…) { … }`. Appears only as the last argument of a call.
    Block(Box<BlockArg>),
    /// A call or path with type arguments written with `::<…>` (`first::<int>(xs)`, `Vec::<int>::new()`).
    Turbofish(Box<Turbofish>),
}

/// The type arguments written with `::<…>` in a call or path (spec/language/04-types/04-generics.md).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Turbofish {
    /// The call or path without the type arguments.
    pub expr: Expr,
    /// The type arguments of the type the path names (`Vec::<int>::new()`, `Pair::<int, str> { … }`), with the index of
    /// the word of the path they follow.
    pub ty_args: Option<(usize, TypeArgs)>,
    /// The type arguments of the `fn`, command or method called (`first::<int>(xs)`, `s.parse::<int>()`).
    pub fn_args: Option<TypeArgs>,
}

/// The types inside `::<` `>`. `None` is `_` (decided as if not written).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeArgs {
    pub args: Vec<Option<TyName>>,
    /// The position of `::`.
    pub pos: Pos,
}

/// A block argument (`spec/language/08-block-args.md` 8.1). The type of the parameter it fills decides whether it collects
/// a `list` or is a function.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BlockArg {
    /// The parameters before `=>` (only for a function block).
    pub params: Vec<(String, Pos)>,
    /// The items: statements, and `Stmt::Collect` for the lines read as expressions.
    pub body: Vec<Stmt>,
    /// The callee as written (for diagnostics).
    pub callee: String,
    /// The position of `{`.
    pub pos: Pos,
    /// Where the block was, when it was written over several lines.
    pub src: Src,
    /// Compile it as a value block (the body of the lambda made from a function block; the parser does not set it).
    pub value: bool,
    /// Written without `( )` (`f { … }`): when the callee names a type, compilation reads it as a struct literal.
    pub bare: bool,
}

/// An `if` expression. `else if` is an `else` block that holds only another `if` expression.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct IfExpr {
    pub cond: IfCond,
    pub then: ValueBlock,
    pub otherwise: ValueBlock,
    /// The position of `if`.
    pub pos: Pos,
}

/// The condition of an `if` expression.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum IfCond {
    Expr(Expr),
    /// `let pattern = expr`.
    Let(Pattern, Expr),
    /// Terms joined with `&&`, at least one of them a `let`.
    Chain(Vec<CondTerm>),
}

/// A term of a condition joined with `&&` (`IfCond::Chain`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CondTerm {
    Bool(Expr),
    Let(Pattern, Expr),
}

/// A `loop` expression (written over several lines).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LoopExpr {
    pub body: Vec<Stmt>,
    pub label: Option<Box<LoopLabel>>,
    /// A labeled block (`'a: { … }`): runs once, and its value is the last line or the value of `break 'a value`.
    pub block: bool,
    /// The position of `loop` (of the label when written).
    pub pos: Pos,
    pub src: Src,
}

/// A `match` expression.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MatchExpr {
    pub scrutinee: Expr,
    pub arms: Vec<ExprArm>,
    /// The position of `match`.
    pub pos: Pos,
    /// Where the arms were, when they were written over several lines.
    pub src: Src,
}

/// The lines of a block written over several lines (indices into the lines of the source, from 0). Used only by the
/// formatter: it is not part of the meaning, so `==` ignores it and `Debug` does not show it.
#[derive(Clone, Copy, Default)]
#[cfg_attr(not(feature = "fmt"), allow(dead_code))]
pub(crate) struct Src(pub Option<SrcLines>);

#[derive(Debug, Clone, Copy)]
#[cfg_attr(
    not(feature = "fmt"),
    allow(dead_code, reason = "used only by the formatter")
)]
pub(crate) struct SrcLines {
    /// The first line after the line that ends with `{`.
    pub start: usize,
    /// The line where the value starts (of a value block; the statements are the lines from `start`).
    pub last: usize,
    /// The line of the closing `}`.
    pub close: usize,
    /// How many of the block's statements are on the lines before `last`.
    pub lets: usize,
}

impl PartialEq for Src {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl core::fmt::Debug for Src {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("_")
    }
}

/// One arm of a `match` expression. An arm written `=> expr` has a value block without statements.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExprArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: ValueBlock,
    pub pos: Pos,
}

/// A value block `{ stmt ... expr }`: the statements, then the expression that is its value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueBlock {
    pub stmts: Vec<Stmt>,
    /// `None` for a branch that leaves: the last of `stmts` is then a statement that never goes on (`return 0`).
    pub value: Option<Expr>,
    /// The position of `{` (of the expression when written without braces).
    pub pos: Pos,
    /// Where the block was, when it was written over several lines.
    pub src: Src,
}

/// A lambda.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lambda {
    pub params: Vec<LambdaParam>,
    /// The return type written after `->` (the body is then a block).
    pub ret: Option<Box<TyName>>,
    pub body: Expr,
    /// The position of the first `|`.
    pub pos: Pos,
}

/// A parameter of a lambda (the type can be omitted).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LambdaParam {
    pub name: String,
    pub pos: Pos,
    /// Where `mut` is (`|mut acc| …`).
    pub mutable: Option<Pos>,
    pub ty: Option<TyName>,
    /// A tuple pattern written for the parameter (`|(a, b)| …`). The parameter is then a hidden name, and the body was
    /// wrapped in a `match` on it (see [`Lambda::written_body`]).
    pub pat: Option<Pattern>,
}

impl Lambda {
    /// The body as written: without the `match` added for each parameter written as a tuple pattern.
    pub(crate) fn written_body(&self) -> &Expr {
        let mut body = &self.body;
        for _ in self.params.iter().filter(|p| p.pat.is_some()) {
            match body {
                Expr::Match(m) if m.arms.len() == 1 => match &m.arms[0].body.value {
                    Some(v) => body = v,
                    None => break,
                },
                _ => break,
            }
        }
        body
    }
}

/// A name that refers to a type (`TypeName` or `module.TypeName`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TypeRef {
    /// The module name and its position.
    pub module: Option<(String, Pos)>,
    /// The type name and its position.
    pub name: String,
    pub pos: Pos,
}

impl TypeRef {
    /// The form as written (used for diagnostic arguments).
    pub fn written(&self) -> String {
        match &self.module {
            Some((m, _)) => format!("{m}::{}", self.name),
            None => self.name.clone(),
        }
    }
}

/// One field of a struct literal `name: expr`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FieldInit {
    pub name: String,
    pub pos: Pos,
    pub value: Expr,
    /// Written as the short form `name` (kept by the formatter).
    pub short: bool,
}

/// A name that refers to a label (`label` or `module::label`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LabelRef {
    /// The module name and its position.
    pub module: Option<(String, Pos)>,
    /// The name of the label.
    pub name: String,
}

impl LabelRef {
    /// The form as written (used for diagnostic arguments).
    pub fn written(&self) -> String {
        match &self.module {
            Some((m, _)) => format!("{m}::{}", self.name),
            None => self.name.clone(),
        }
    }
}

/// A label call.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LabelCall {
    /// The name of a declared label, or of a place that holds a label value. With `place`, how the place is written.
    pub target: LabelRef,
    /// The place that holds the label value, when it is more than a name (`call npc.talk()`).
    pub place: Option<Box<Expr>>,
    pub args: Vec<Expr>,
    pub pos: Pos,
    /// The block of a call of a label that takes one (`call f() {` … `}`).
    pub block: Option<Box<LabelBlock>>,
    pub spans: Box<CallSpans>,
    /// Written with `spawn` (starts the label in a new fiber) instead of `call`.
    pub spawn: bool,
    /// The stable ID after `)` or `?` (`call shop(30) #buy`; a `spawn` has none).
    pub id: Option<StableId>,
    /// Where a stable ID is appended when there is none (right after `)` or `?`).
    pub id_at: Pos,
}

impl LabelCall {
    /// Whether this is an inline `spawn { ... }` block rather than a named label call.
    pub fn is_inline_spawn(&self) -> bool {
        self.spawn && self.target.module.is_none() && self.target.name.is_empty()
    }

    /// Everything a caller evaluates before the call: the place of the label value, then the arguments.
    pub fn exprs(&self) -> impl Iterator<Item = &Expr> {
        self.place.as_deref().into_iter().chain(&self.args)
    }

    /// [`LabelCall::exprs`], to rewrite.
    pub fn exprs_mut(&mut self) -> impl Iterator<Item = &mut Expr> {
        self.place.as_deref_mut().into_iter().chain(&mut self.args)
    }
}

/// The block of `call f() {` … `}`: caller code that the called label runs with `yield`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LabelBlock {
    /// The names before `=>` (the values `yield` passes).
    pub params: Vec<(String, Pos)>,
    pub body: Vec<Stmt>,
    /// The position of `{`.
    pub pos: Pos,
    /// Where the block was (the lines after `{` up to the closing `}`).
    pub src: Src,
}

/// A command call `@name(expr, ...)` (also `package.name`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CommandCall {
    pub name: String,
    pub args: Vec<Expr>,
    /// The stable ID at the end of the line (only for stop lines).
    pub id: Option<StableId>,
    /// Whether `?` follows right after `)` (`let id = @store::insert(t, v)?`; it is at `spans.end`).
    pub question: bool,
    /// The position of `@`.
    pub pos: Pos,
    /// Where the arguments are. `spans.end` (right after `)`) is also where a stable ID is appended (used by `assign-ids`).
    pub spans: Box<CallSpans>,
}

/// Where the arguments of a call are in the source (for `Program::command_calls`). Not part of the meaning, so `==` ignores
/// it and `Debug` does not show it.
#[derive(Clone, Default)]
pub(crate) struct CallSpans {
    /// For each argument as written: the start and the end (exclusive) of its value expression (after `name:` for a named
    /// argument).
    pub args: Vec<(Pos, Pos)>,
    /// The position right after `)`.
    pub end: Pos,
    /// Whether the call was written with `@` (a call statement in a core language file can be written without it).
    pub at: bool,
}

impl PartialEq for CallSpans {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl core::fmt::Debug for CallSpans {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("CallSpans")
    }
}

/// The separator written before a member: `.` (a field or method of a value) or `::` (a name inside a module, package or
/// type).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sep {
    Dot,
    Path,
    /// No separator: the method is written before its receiver (`join h`, `recv rx`). Only on [`Expr::Method`].
    Prefix,
}

impl Sep {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Sep::Dot | Sep::Prefix => ".",
            Sep::Path => "::",
        }
    }
}

impl Expr {
    pub fn pos(&self) -> Pos {
        match self {
            Expr::Int(_, p, _)
            | Expr::Float(_, _, p, _)
            | Expr::Fixed(_, p, _)
            | Expr::Call(_, _, p, ..)
            | Expr::QueryCall(_, _, _, p, _)
            | Expr::Bool(_, p)
            | Expr::Char(_, p)
            | Expr::Str(_, p)
            | Expr::Name(_, p)
            | Expr::List(_, p)
            | Expr::Tuple(_, p)
            | Expr::Map(_, p)
            | Expr::Some(_, p)
            | Expr::None(p)
            | Expr::Index(_, _, p)
            | Expr::Try(_, p)
            | Expr::Field(_, _, p, _)
            | Expr::Method(_, _, _, p, _)
            | Expr::StructLit(_, _, _, p)
            | Expr::Qualified(_, _, p)
            | Expr::Unary(_, _, p)
            | Expr::Binary(_, _, _, p)
            | Expr::Range(_, _, _, p)
            | Expr::OpenRange(_, _, _, p)
            | Expr::Infix(_, _, _, p)
            | Expr::Named(_, _, p)
            | Expr::MutRef(_, p)
            | Expr::Ref(_, p)
            | Expr::Default(_, p)
            | Expr::DefaultLiteral(_, p)
            | Expr::Compiled(_, _, p)
            | Expr::CallValue(_, _, p) => *p,
            Expr::LabelCall(c) => c.pos,
            Expr::Command(c) | Expr::MisplacedCommand(c) => c.pos,
            Expr::Lambda(l) => l.pos,
            Expr::If(i) => i.pos,
            Expr::Match(m) => m.pos,
            Expr::Loop(l) => l.pos,
            Expr::Block(b) => b.pos,
            Expr::Turbofish(t) => t.expr.pos(),
        }
    }
}

/// Assignment operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

/// A type name (as written). For `list<int>`, the name `list` and arguments `[int]`. `module.TypeName` has `.` in the
/// name. A function type `fn(int, str) -> bool` has the name `fn` and arguments `[int, str, bool]` (the last is the
/// return type).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TyName {
    pub name: String,
    /// The types inside `<` `>`.
    pub args: Vec<TyName>,
    pub pos: Pos,
}

impl TyName {
    /// Whether this is `()`, the type of calls without a value.
    pub(crate) fn is_unit(&self) -> bool {
        self.name.is_empty() && self.args.is_empty()
    }
}

/// The part after the name of the target of an assignment or update.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum PathElem {
    /// `.name`. The position is the name.
    Field(String, Pos),
    /// `[expr]`. The position is `[`.
    Index(Expr, Pos),
}

/// Methods that can be called in a statement that updates a variable (`xs.push(x)`, `xs.insert(i, x)`, and so on), or
/// acts on a fiber (`f.join()`, `f.cancel()`).
pub(crate) const STATEMENT_METHODS: &[&str] = &[
    "push",
    "insert",
    "remove",
    "clear",
    "shuffle",
    "extend",
    "retain",
    "truncate",
    "swap",
    "pop",
    "sort",
    "sort_unstable",
    "sort_by",
    "sort_by_key",
    "reverse",
    "dedup",
    "swap_remove",
    "drain",
    "split_off",
    "push_str",
    "join",
    "join_next",
    "cancel",
    "send",
    "try_send",
    "close",
    "recv",
];

/// Whether `e` is `await x` or `x.await` of another language.
pub(crate) fn is_await(e: &Expr) -> bool {
    matches!(e, Expr::Field(_, name, ..) if name == "await")
}

/// The methods that wait in the VM and take no arguments.
pub(crate) fn is_wait_name(name: &str) -> bool {
    matches!(name, "join" | "recv" | "join_next")
}

/// Whether the expression is `x.join()`, `xs.join_next()` or `x.recv()` (also written `join x` and `recv x`), which waits in the VM.
pub(crate) fn is_wait(e: &Expr) -> bool {
    matches!(e, Expr::Method(_, name, args, ..) if is_wait_name(name) && args.is_empty())
}

/// Whether the expression is a call that can stop (`@f()`, `call f()`, `x.join()`, `x.recv()`), without `?`. They are read
/// only where they can be written: a whole statement, right-hand side, `return` value, or subject of a `match`, `if let`
/// or `while let` statement.
pub(crate) fn is_stop_call(e: &Expr) -> bool {
    matches!(e, Expr::Command(_) | Expr::LabelCall(_)) || is_wait(e)
}

/// A pattern of `match`, `if let` and `let … else`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pattern {
    /// `_`.
    Wild(Pos),
    Int(i64, Pos, IntText),
    /// The text is kept for a raw string (`r"…"`).
    Str(String, Pos, IntText),
    Bool(bool, Pos),
    /// A `char` literal (`'a'`).
    Char(char, Pos),
    /// `None`.
    None(Pos),
    /// `Some(pattern)`.
    Some(Box<Pattern>, Pos),
    /// A name alone: a variant of the enum at that position if it has one, otherwise a binding.
    Name(String, Pos),
    /// Always a binding (the shorthand fields of a struct pattern, and `field as name`).
    Bind(String, Pos),
    /// An enum variant with arguments `name(pattern, ...)`, or `Type::name(pattern, ...)` with the type (`head`, which
    /// can be `module::Type`, and its position). `pos` is the variant name's.
    Variant {
        head: Option<(String, Pos)>,
        name: String,
        args: Vec<Pattern>,
        pos: Pos,
    },
    /// A variant without arguments written with its type: `Type::name` (`head` can be `module::Type`). `pos` is the variant
    /// name's.
    Path {
        head: (String, Pos),
        name: String,
        pos: Pos,
    },
    /// A struct pattern `{ field, field: pattern, field as name }` (with or without the type name).
    Struct {
        ty: Option<TypeRef>,
        fields: Vec<FieldPat>,
        pos: Pos,
    },
    /// Alternatives `a | b`. The position is the first alternative.
    Or(Vec<Pattern>, Pos),
    /// A tuple pattern `(pattern, ...)`. The position is `(`.
    Tuple(Vec<Pattern>, Pos),
    /// A range of integers `1..=5` / `0..10` / `5..` / `..0` / `..=0` or of `char`s `'a'..='z'` (the ends written are
    /// [`Pattern::Int`] or [`Pattern::Char`]; `true`: the end is included). The position is the first end (`..` when there is none).
    IntRange(Option<Box<Pattern>>, Option<Box<Pattern>>, bool, Pos),
    /// A list pattern `[a, .., z]`. The position is `[`.
    List(Vec<Pattern>, Pos),
    /// `..` inside a list pattern (the elements not written).
    Rest(Pos),
    /// `name @ pattern`: binds the whole value when the pattern matches. The position is the name.
    At(String, Box<Pattern>, Pos),
    /// `mut name` or `mut name @ pattern` (the inner pattern is [`Pattern::Bind`] or [`Pattern::At`]): the binding can be
    /// rewritten. The position is `mut`.
    Mut(Box<Pattern>, Pos),
    /// A type pattern `name: Type` (`_: Type` has no name), for a `dyn` value.
    Type {
        name: Option<String>,
        ty: TyName,
        pos: Pos,
    },
    /// An arm whose pattern or body could not be read (only after a syntax error, so that the arms around it are not
    /// checked for coverage).
    Error(Pos),
}

/// One field of a struct pattern. `pattern` is `Bind` for the shorthand and `as`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FieldPat {
    pub field: String,
    pub field_pos: Pos,
    pub pattern: Pattern,
}

impl Pattern {
    pub fn pos(&self) -> Pos {
        match self {
            Pattern::Wild(p)
            | Pattern::Error(p)
            | Pattern::Int(_, p, _)
            | Pattern::Str(_, p, _)
            | Pattern::Bool(_, p)
            | Pattern::Char(_, p)
            | Pattern::None(p)
            | Pattern::Some(_, p)
            | Pattern::Name(_, p)
            | Pattern::Bind(_, p)
            | Pattern::Or(_, p)
            | Pattern::IntRange(_, _, _, p)
            | Pattern::Tuple(_, p)
            | Pattern::List(_, p)
            | Pattern::Rest(p)
            | Pattern::Mut(_, p)
            | Pattern::At(_, _, p) => *p,
            Pattern::Variant {
                head: Some((_, p)), ..
            }
            | Pattern::Path { head: (_, p), .. } => *p,
            Pattern::Variant { pos, .. }
            | Pattern::Struct { pos, .. }
            | Pattern::Type { pos, .. } => *pos,
        }
    }
}

/// An arm of `match`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MatchArm {
    pub pattern: Pattern,
    /// The condition after `if` (`pattern if cond =>`).
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
    pub pos: Pos,
}

/// The kind of wait in a `select` arm.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SelectArmKind {
    Recv,
    Join,
    /// `xs.join_next()`: `target` is `xs`.
    JoinNext,
    Send(Expr),
    /// A stop command: `target` is the [`Expr::Command`].
    Command,
}

/// A waiting arm of `select`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SelectArm {
    /// Pattern after `let`, when written.
    pub pattern: Option<Pattern>,
    /// Receiver expression before `.recv()`, `.join()`, or `.send(v)`.
    pub target: Expr,
    pub kind: SelectArmKind,
    /// Optional guard expression after `if`.
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
    pub pos: Pos,
}

/// The stable ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StableId {
    pub id: String,
    pub pos: Pos,
}

/// The hidden loop variable that holds the element when a `for` destructures it with a tuple pattern.
pub(crate) const TUPLE_LOOP_VAR: &str = "$tuple";

/// How a number literal is written in the standard form (the radix and the digit separators as written; only the formatter
/// uses it, so `==` ignores it and `Debug` does not show it).
#[derive(Clone, Default)]
pub(crate) struct IntText(pub Option<Box<str>>);

impl PartialEq for IntText {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl core::fmt::Debug for IntText {
    fn fmt(&self, _: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        Ok(())
    }
}

/// A loop label (`'outer`): the name without `'`, and the position of `'`.
pub(crate) type LoopLabel = (String, Pos);

/// Statements.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stmt {
    Let {
        name: String,
        /// The position of the name (used for duplicate diagnostics).
        name_pos: Pos,
        /// Where `mut` is (`let mut x = …`).
        mutable: Option<Pos>,
        ty: Option<TyName>,
        init: Expr,
        pos: Pos,
    },
    Assign {
        /// The module of the assignment target (`module.variable = ...`), with the position of the module. When the variable is a
        /// struct, `variable.field = ...` also goes here (compilation decides which).
        module: Option<(String, Pos)>,
        name: String,
        /// Fields and indices after the name (`c.pos.x`, `xs[i]`).
        path: Vec<PathElem>,
        op: AssignOp,
        value: Expr,
        pos: Pos,
    },
    /// `if` followed by a chain of `else if` (the first of `arms` is the `if`). Without `else`, `else_body` is empty.
    If {
        arms: Vec<(Expr, Vec<Stmt>)>,
        else_body: Vec<Stmt>,
        pos: Pos,
    },
    /// `while cond { ... }`, and `loop { ... }` (read as `while true` with `is_loop`).
    While {
        cond: Expr,
        body: Vec<Stmt>,
        /// The loop label written before it (`'outer: while …`).
        label: Option<Box<LoopLabel>>,
        /// Written as `loop` (the formatter and tools keep the word).
        is_loop: bool,
        pos: Pos,
    },
    /// An `if` (or `else if`, folded into `else_body`) whose condition has a `let` joined with `&&` to other terms.
    IfChain {
        terms: Vec<CondTerm>,
        body: Vec<Stmt>,
        else_body: Vec<Stmt>,
        pos: Pos,
    },
    /// A `while` whose condition has a `let` (`while let`, or terms joined with `&&`).
    WhileLet {
        terms: Vec<CondTerm>,
        body: Vec<Stmt>,
        label: Option<Box<LoopLabel>>,
        pos: Pos,
    },
    /// `for name in expr { ... }`, `for name1, name2 in expr { ... }`. The expression is a `list` (with two names, index and
    /// element), or with two names also a `map` (key and value). `key` is the first name when there are two. The position is
    /// `for`.
    For {
        key: Option<(String, Pos)>,
        var: String,
        var_pos: Pos,
        /// Where `mut` is before the first and the second name (`for mut x in …`, `for i, mut x in …`). Boxed, as most loops
        /// have none and `Stmt` is held on the stack while parsing.
        muts: Option<Box<[Option<Pos>; 2]>>,
        /// A tuple pattern written for the element (`for (a, b) in ps`); `var` is then [`TUPLE_LOOP_VAR`]. Boxed for the
        /// size of `Stmt`.
        pat: Option<Box<Pattern>>,
        iter: Expr,
        body: Vec<Stmt>,
        label: Option<Box<LoopLabel>>,
        pos: Pos,
    },
    /// A statement with a method that updates a variable: `target.push(x)`, `target.remove(i)`, `target.clear()`. The target
    /// is a place that can be on the left of an assignment (`module` and `path` are the same as `Assign`).
    ListMethod {
        module: Option<(String, Pos)>,
        name: String,
        path: Vec<PathElem>,
        method: String,
        method_pos: Pos,
        args: Vec<Expr>,
        pos: Pos,
    },
    /// `let { field, field as name } = expr` (optionally `let Type { ... } = expr`): binds fields of a struct value to local
    /// variables.
    LetStruct {
        ty: Option<TyName>,
        binds: Vec<FieldBind>,
        init: Expr,
        pos: Pos,
    },
    /// `let pattern = expr else { ... }`: binds the names of the pattern in the enclosing scope when it matches; otherwise runs
    /// the `else` block, which must not complete.
    LetElse {
        pattern: Pattern,
        init: Expr,
        else_body: Vec<Stmt>,
        pos: Pos,
    },
    /// `let (a, b) = expr` (optionally with `: type`): binds the elements of a tuple value; the pattern holds only names,
    /// `_` and nested tuples, so it always matches.
    LetTuple {
        pattern: Pattern,
        ty: Option<TyName>,
        init: Expr,
        pos: Pos,
    },
    /// `match expr { pattern => body, ... }`.
    Match {
        scrutinee: Expr,
        arms: Vec<MatchArm>,
        pos: Pos,
    },
    /// `select { [let pat =] expr.recv() => body, ..., [else => body] }`.
    Select {
        arms: Vec<SelectArm>,
        else_body: Option<Vec<Stmt>>,
        pos: Pos,
    },
    /// `scope { ... }`: cancels all unfinished fibers spawned directly inside when leaving.
    Scope {
        body: Vec<Stmt>,
        pos: Pos,
    },
    /// `break` / `break 'label`, with the value of a `loop` expression if written (`break 'label value`).
    Break(Pos, Option<Box<LoopLabel>>, Option<Box<Expr>>),
    /// `continue` / `continue 'label`.
    Continue(Pos, Option<Box<LoopLabel>>),
    /// `yield` / `yield(expr, …)`: runs the block of the call of the label.
    Yield {
        args: Vec<Expr>,
        pos: Pos,
    },
    /// `jump` (moves to a label).
    Jump {
        target: LabelRef,
        pos: Pos,
    },
    /// A label call whose return value is discarded.
    Call(LabelCall),
    /// `return`. A value is written only when the label has a return type.
    Return {
        value: Option<Expr>,
        pos: Pos,
    },
    End(Pos),
    /// A statement `@command(args)` (the return value is discarded).
    Command(CommandCall),
    /// `@receiver.method(args)`: a method-form call written as a statement (the value is discarded). The position is `@`.
    MethodCall(Expr, Pos),
    /// A line read by a DSL: a call of the stop command bound to its sugar. The type checker resolves the binding.
    Sugar(Box<SugarLine>),
    /// A line of a block argument read as an expression (collected, or the value of a function block). With `true`, the
    /// line is `..expr`: all elements of the `list` are collected.
    Collect(Expr, bool),
    /// The last line of a block in a `fn` body that also reads as an expression (`a + b`, `f(x)`, `xs.pop()`). In the tail
    /// of a `fn` that returns a value it is the returned value; elsewhere it is the statement (or, for an expression that is
    /// no statement, a value not used).
    Tail(Box<TailLine>),
    /// `choice { ... }`.
    Choice {
        options: Vec<ChoiceOpt>,
        pos: Pos,
    },
    /// `use …` in a body: its names are seen in the block that holds it.
    Use {
        /// Modules, packages and variants (`use story::ch1`, `use Color::Red`).
        imports: Vec<Import>,
        /// `use path::*`.
        globs: Vec<Import>,
        pos: Pos,
    },
    /// `fn name(…) { … }` in a body: a `fn` seen only in the block that holds it (its declaration is among the module's
    /// `fns` under `flat`, a name that cannot be written).
    LocalFn {
        name: String,
        flat: String,
        pos: Pos,
    },
    /// `defer stmt` / `defer { ... }`: runs the body when leaving the enclosing block. `block` tells whether it was written
    /// with braces.
    Defer {
        body: Vec<Stmt>,
        block: bool,
        pos: Pos,
    },
}

impl Stmt {
    /// Whether it is a statement that leaves (`return`, `break`, `continue`, `jump`, `end`).
    pub fn leaves(&self) -> bool {
        matches!(
            self,
            Stmt::Return { .. }
                | Stmt::Break(..)
                | Stmt::Continue(..)
                | Stmt::Jump { .. }
                | Stmt::End(_)
        )
    }
}

/// See [`Stmt::Tail`].
#[derive(Clone, PartialEq)]
pub(crate) struct TailLine {
    /// The line read as a statement, when it is one (a call, or a method that rewrites its receiver).
    pub stmt: Option<Stmt>,
    pub expr: Expr,
    /// Written with `;` at the end: never the value (the formatter keeps the `;`).
    pub semi: bool,
}

/// `stmt` is another reading of the same text, so `Debug` (what the formatter compares) does not show it: `Menu { items, }`
/// has none and `Menu { items }` has one, and both are the same value.
impl core::fmt::Debug for TailLine {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("TailLine")
            .field("expr", &self.expr)
            .field("semi", &self.semi)
            .finish_non_exhaustive()
    }
}

/// A line read by a DSL into the core syntax tree (`spec/dsl/`): the sugar it calls, its body, and what text tables, saves
/// and tools need (the stable ID and where it is).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SugarLine {
    /// The DSL that read the line (`script`).
    pub dsl: &'static str,
    pub kind: SugarLineKind,
    /// The body (for a quote line, including `「` `」`).
    pub parts: Vec<StrPart>,
    pub id: Option<StableId>,
    /// Where a stable ID is appended (the end of the body, or right after `」`).
    pub id_at: Pos,
    pub pos: Pos,
}

/// The sugar a DSL line calls.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SugarLineKind {
    /// A plain line. `raw` is the body as written (the input of the position hash). `typo` is the name when the line starts
    /// with `name「` and that name is not an identity (used for the typo warning).
    Plain {
        raw: String,
        typo: Option<(String, Pos)>,
    },
    /// A quote line.
    Quote { identity: Option<IdentRef> },
}

/// How the identity of a quote line is written (`name` or `module::name`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IdentRef {
    pub module: Option<(String, Pos)>,
    pub name: String,
    pub pos: Pos,
}

/// One option.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChoiceOpt {
    /// The text including `「` `」`. For an option written as an expression, one `Interp` with the expression.
    pub parts: Vec<StrPart>,
    /// Whether the text is written as a `str` expression instead of `「…」`.
    pub expr_text: bool,
    /// The position of `once` (if present).
    pub once: Option<Pos>,
    pub cond: Option<Expr>,
    pub id: Option<StableId>,
    /// The position of `=>` (where a stable ID is appended).
    pub id_at: Pos,
    /// The statement to run when chosen.
    pub body: Vec<Stmt>,
    pub pos: Pos,
}

impl ChoiceOpt {
    /// An option with empty contents (filled in while reading, so large values are not moved repeatedly along the recursive
    /// path).
    pub fn empty(pos: Pos) -> Self {
        Self {
            parts: Vec::new(),
            expr_text: false,
            once: None,
            cond: None,
            id: None,
            id_at: pos,
            body: Vec::new(),
            pos,
        }
    }
}
