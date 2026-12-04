//! A compiled program (bytecode).

use std::sync::Arc;

pub use crate::ops::StopKind;
pub(crate) use crate::ops::{
    Action, ArithOp, BodyMap, ChoiceInfo, ChoiceOptInfo, PartMap, PathStep, PlaceRef, StopInfo,
    TextArg, TextPart,
};
use crate::pool::{Idx, Pool};
use crate::value::{Ty, TypeDecl, Value};

/// The reference to the program that a `Vm` holds. Either a `Program` borrowed from the host, or an extended program
/// built (and owned) by the REPL (section 7.8 of `spec/host/07-repl.md`).
#[derive(Debug, Clone)]
pub(crate) enum ProgRef<'a> {
    /// Borrows the `Program` given by the host.
    Borrowed(&'a Program),
    /// An extended program built by the REPL (shared between copies).
    Shared(Arc<Program>),
}

impl std::ops::Deref for ProgRef<'_> {
    type Target = Program;

    fn deref(&self) -> &Program {
        match self {
            ProgRef::Borrowed(p) => p,
            ProgRef::Shared(p) => p,
        }
    }
}

/// A register number (an index into the frame's array, where temporaries follow the local variables).
pub(crate) type Reg = u16;

/// A register-based instruction. Values are passed through registers (`Reg`). Variable-length data is held as indices
/// into the tables of [`RegCode`]. The place for return values and resume values is the `dst` of the instruction that
/// is returned to (`Call`, `CallFn`, `Stop`, `ChoiceStop`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RegOp {
    Int {
        dst: Reg,
        n: i64,
    },
    Const {
        dst: Reg,
        k: Idx<Value>,
    },
    /// Copies to a temporary (the size is not counted).
    Move {
        dst: Reg,
        src: Reg,
    },
    /// Copies to a temporary, leaving the source as it is even if it is a temporary (a value tested again by a pattern).
    Dup {
        dst: Reg,
        src: Reg,
    },
    /// Moves the value of a local variable into a temporary on its last read (the size taken out is not counted any more;
    /// the variable becomes `()`).
    Take {
        dst: Reg,
        src: Reg,
    },
    /// Copies into a local variable (the size is counted).
    Set {
        dst: Reg,
        src: Reg,
    },
    /// Moves the value of a temporary into a local variable (the size is counted; the temporary becomes `()`).
    SetMove {
        dst: Reg,
        src: Reg,
    },
    LoadGlobal {
        dst: Reg,
        g: u32,
    },
    StoreGlobal {
        g: u32,
        src: Reg,
    },
    LoadHost {
        dst: Reg,
        h: u32,
    },
    StoreHost {
        h: u32,
        src: Reg,
    },
    /// Reads the value reached from a variable through `struct` fields (without copying the whole value of the variable).
    LoadField {
        dst: Reg,
        place: PlaceRef,
        path: Idx<Box<[u32]>>,
    },
    GetField {
        dst: Reg,
        src: Reg,
        field: u32,
    },
    IdField {
        dst: Reg,
        src: Reg,
        name: bool,
    },
    AddI {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    SubI {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    MulI {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    DivI {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    RemI {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    AddIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    SubIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    MulIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    DivIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    RemIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    LtI {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    LeI {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    LtIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    LeIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    GtIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    GeIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    EqIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    NeIK {
        dst: Reg,
        a: Reg,
        k: i64,
    },
    /// `float` arithmetic (no `%`).
    ArithF {
        op: ArithOp,
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    /// `float` ordering comparison (`a < b`, `a <= b`; `>` and `>=` swap the operands).
    LtF {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    LeF {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    /// Equality of values (any type).
    Eq {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    Ne {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    /// Negation (`int` and `float`).
    Neg {
        dst: Reg,
        a: Reg,
    },
    Not {
        dst: Reg,
        a: Reg,
    },
    ToInt {
        dst: Reg,
        a: Reg,
    },
    ToFloat {
        dst: Reg,
        a: Reg,
    },
    ToStr {
        dst: Reg,
        a: Reg,
    },
    /// Concatenates the strings in the `n` registers starting at `start`.
    Concat {
        dst: Reg,
        start: Reg,
        n: u16,
    },
    Range {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    Random {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    RandomFloat {
        dst: Reg,
    },
    Jump {
        to: u32,
    },
    JumpIfFalse {
        cond: Reg,
        to: u32,
    },
    JumpIfTrue {
        cond: Reg,
        to: u32,
    },
    /// Integer comparison and conditional jump (jumps to `to` if `a < b` is false). The form used for the conditions of `if`
    /// and `while` that does not put the comparison result in a temporary.
    JumpUnlessLtI {
        a: Reg,
        b: Reg,
        to: u32,
    },
    JumpUnlessLeI {
        a: Reg,
        b: Reg,
        to: u32,
    },
    JumpUnlessLtIK {
        a: Reg,
        k: i64,
        to: u32,
    },
    JumpUnlessLeIK {
        a: Reg,
        k: i64,
        to: u32,
    },
    JumpUnlessGtIK {
        a: Reg,
        k: i64,
        to: u32,
    },
    JumpUnlessGeIK {
        a: Reg,
        k: i64,
        to: u32,
    },
    JumpUnlessEqIK {
        a: Reg,
        k: i64,
        to: u32,
    },
    JumpUnlessNeIK {
        a: Reg,
        k: i64,
        to: u32,
    },
    MakeList {
        dst: Reg,
        start: Reg,
        n: u16,
    },
    MakeSome {
        dst: Reg,
        a: Reg,
    },
    /// `Ok(a)` (`ok`) or `Err(a)`.
    MakeResult {
        dst: Reg,
        a: Reg,
        ok: bool,
    },
    /// Fails with `ValueTooDeep` unless the value is nested at most `limit` deep.
    CheckDepth {
        a: Reg,
        limit: u16,
    },
    MakeStruct {
        dst: Reg,
        start: Reg,
        ty: u32,
        order: Idx<Vec<u32>>,
    },
    MakeEnum {
        dst: Reg,
        start: Reg,
        n: u16,
        ty: u32,
        variant: u32,
    },
    /// Makes a `map` from the `2 * n` registers starting at `start` (key then value).
    MakeMap {
        dst: Reg,
        start: Reg,
        n: u16,
    },
    Index {
        dst: Reg,
        base: Reg,
        index: Reg,
    },
    MapGet {
        dst: Reg,
        map: Reg,
        key: Reg,
    },
    MapHas {
        dst: Reg,
        map: Reg,
        key: Reg,
    },
    MapKeys {
        dst: Reg,
        map: Reg,
    },
    MapValues {
        dst: Reg,
        map: Reg,
    },
    Len {
        dst: Reg,
        a: Reg,
    },
    IsEmpty {
        dst: Reg,
        a: Reg,
    },
    ListContains {
        dst: Reg,
        list: Reg,
        item: Reg,
    },
    /// A stable ascending copy of `list`, ordered by `keys` (the same register as `list` for a plain sort).
    ListSortBy {
        dst: Reg,
        list: Reg,
        keys: Reg,
    },
    ListReverse {
        dst: Reg,
        list: Reg,
    },
    /// The total of `list`. `float` is whether the elements are `float` (the total of an empty list is `0.0` or `0`).
    ListSum {
        dst: Reg,
        list: Reg,
        float: bool,
    },
    /// The first element of `list` with the least (or greatest, if `max`) key in `keys`, as an `Option`.
    ListExtreme {
        dst: Reg,
        list: Reg,
        keys: Reg,
        max: bool,
    },
    /// Whether `key` is strictly less (or greater, if `greater`) than `best`, ordered as `ListSortBy` orders keys.
    KeyBetter {
        dst: Reg,
        key: Reg,
        best: Reg,
        greater: bool,
    },
    /// Moves to `next` if `src` is not equal to the constant.
    MatchLit {
        src: Reg,
        k: Idx<Value>,
        next: u32,
    },
    MatchSome {
        src: Reg,
        next: u32,
    },
    MatchNone {
        src: Reg,
        next: u32,
    },
    /// Moves to `next` unless `src` is `Ok` (`ok`) or `Err`.
    MatchResult {
        src: Reg,
        ok: bool,
        next: u32,
    },
    MatchVariant {
        src: Reg,
        name: Idx<String>,
        next: u32,
    },
    /// Moves to `next` unless the kind of `src` ([`dispatch_key`]) is `name`.
    MatchKind {
        src: Reg,
        name: Idx<String>,
        next: u32,
    },
    /// Discards a temporary (discards the subject of a `match` on entering an arm).
    Clear {
        r: Reg,
    },
    /// The `i`-th content of `src` (a `Some`, `Ok`, `Err` or an `enum`).
    Payload {
        dst: Reg,
        src: Reg,
        i: u32,
    },
    /// The next element of a `for` (`list`, `idx` and `var` are local variables). Moves to `end` when finished.
    ForNext {
        list: Reg,
        idx: Reg,
        var: Reg,
        end: u32,
    },
    /// Same as `ForNext`, and also puts the index in `key` (`for i, x in xs`).
    ForNextAt {
        list: Reg,
        idx: Reg,
        var: Reg,
        key: Reg,
        end: u32,
    },
    /// Compacts the holes left by removals in the copy of the `map` that a `for` iterates.
    MapCompact {
        map: Reg,
    },
    /// Puts the pair at position `idx` of the `map` into `key` and `var`, and advances `idx`. Moves to `end` if there is none.
    ForMapNext {
        map: Reg,
        idx: Reg,
        key: Reg,
        var: Reg,
        end: u32,
    },
    /// `for i in range(a, b)`: if `idx` is less than `limit`, puts it in `var` and advances; otherwise moves to `end`.
    ForRange {
        idx: Reg,
        limit: Reg,
        var: Reg,
        end: u32,
    },
    /// Updates a place in place. Starting at `start`, the indices and keys (in the order of the path's `Index` and `Key`)
    /// come first, followed by the update values.
    Mutate {
        place: PlaceRef,
        plan: Idx<(Vec<PathStep>, Action)>,
        start: Reg,
    },
    ArgsBegin,
    TextBegin,
    /// Records the string in `src` as the value of a `${expr}` of the current body.
    Capture {
        src: Reg,
    },
    /// An effect command. If it has a return value, puts it in `dst`.
    CallEffect {
        dst: Reg,
        start: Reg,
        n: u16,
        native: u32,
    },
    CallQuery {
        dst: Reg,
        start: Reg,
        n: u16,
        native: u32,
    },
    Seen {
        dst: Reg,
        a: Reg,
    },
    Visited {
        dst: Reg,
        a: Reg,
    },
    OnceAvailable {
        dst: Reg,
        key: Idx<String>,
    },
    MarkSeen {
        key: Idx<String>,
        /// The stop point (ordinal in the label) being entered.
        stop: u32,
    },
    /// Records that a stop point without a stable ID was entered (as a fingerprint in `Vm::read`).
    MarkRead {
        stop: u32,
    },
    MarkOnce {
        key: Idx<String>,
    },
    ChoiceBegin,
    ChoiceItem {
        text: Reg,
        id: Reg,
        orig: u32,
    },
    JumpLabel {
        label: u32,
    },
    /// Calls a label. The `n` registers from `start` are the arguments. The return value goes into `dst`.
    Call {
        dst: Reg,
        start: Reg,
        n: u16,
        label: u32,
        site: u32,
    },
    CallFn {
        dst: Reg,
        start: Reg,
        n: u16,
        f: u32,
    },
    /// Calls the `fn` of the trait method `slot` chosen by the kind of the first argument (`Program::trait_dispatch`).
    CallTrait {
        dst: Reg,
        start: Reg,
        n: u16,
        slot: u32,
    },
    /// Calls a function value (`callee`). The `n` registers from `start` are the arguments. The return value goes into `dst`.
    CallValue {
        dst: Reg,
        callee: Reg,
        start: Reg,
        n: u16,
    },
    /// Makes a function value. The `n` registers from `start` are the captured values.
    MakeFn {
        dst: Reg,
        start: Reg,
        n: u16,
        f: u32,
    },
    ReturnFn {
        src: Option<Reg>,
    },
    Return {
        src: Option<Reg>,
    },
    /// Stops at a stop command. The `n` registers from `start` are the arguments. The resume value goes into `dst` (only for
    /// stop points that receive it).
    Stop {
        dst: Reg,
        start: Reg,
        n: u16,
        cmd: u32,
        stop: u32,
    },
    /// Stops at a choice. On resume, the number of the chosen option (in the order written) goes into `dst`.
    ChoiceStop {
        dst: Reg,
        cmd: u32,
        stop: u32,
    },
    /// Moves to the position numbered by `src`.
    JumpTable {
        src: Reg,
        table: Idx<Vec<u32>>,
    },
    /// The end of REPL input. For expression input, keeps its value (`src`).
    ReplDone {
        src: Option<Reg>,
    },
    End,
}

/// The register-based code of one label or `fn`.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct RegCode {
    pub ops: Vec<RegOp>,
    /// The number of registers (local variables and temporaries).
    pub regs: u32,
    /// The number of local variables (registers after these are temporaries).
    pub vars: u32,
    pub consts: Pool<Value>,
    pub paths: Pool<Box<[u32]>>,
    pub orders: Pool<Vec<u32>>,
    pub names: Pool<String>,
    pub plans: Pool<(Vec<PathStep>, Action)>,
    pub tables: Pool<Vec<u32>>,
}

/// One identity declaration (the display name can be translated by a text table; section 5.2a of
/// `spec/host/05-texts.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IdentityInfo {
    /// The declaring module (an index into `Program::modules`).
    pub module: u32,
    /// The declared name (`案内人`).
    pub name: String,
    /// The display name (original text).
    pub display: String,
    /// The display name as parts of the original text of a body (has no `${expr}`).
    pub parts: Vec<TextPart>,
    /// Where the name and the display name are in the source.
    pub name_at: crate::source_pos::SourcePos,
    pub map: std::sync::Arc<BodyMap>,
}

/// A local variable.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LocalInfo {
    pub name: String,
    pub ty: Ty,
}

/// Information about where a `call` was placed (used on load to find the position of the caller).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CallSite {
    /// The position of the `Call` instruction. Execution returns to the one after it.
    pub pc: u32,
    /// The content hash (`call` + how the called label is written + original text of the arguments).
    pub hash: u64,
    /// The called label (a sequential number across the whole program).
    pub target: u32,
    /// Line.
    pub line: u32,
}

/// The code of a label.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LabelCode {
    /// The module it belongs to (an index into `Program::modules`).
    pub module: u32,
    pub name: String,
    pub reg: Box<RegCode>,
    /// The line number of each instruction.
    pub lines: Vec<u32>,
    /// Local variables. The first `params` are the parameters.
    pub locals: Vec<LocalInfo>,
    /// The number of parameters.
    pub params: u32,
    /// The return type.
    pub ret: Option<Ty>,
    pub stops: Vec<StopInfo>,
    pub calls: Vec<CallSite>,
}

impl LabelCode {
    /// Whether the label can only be called with `call` (it has parameters or a return type).
    pub fn callable(&self) -> bool {
        self.params > 0 || self.ret.is_some()
    }
}

/// The code of a `fn`. Unlike a label, it has neither stop points nor `call` positions (it does not go into saves).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FnCode {
    /// The module it belongs to (an index into `Program::modules`).
    pub module: u32,
    pub name: String,
    pub reg: Box<RegCode>,
    pub lines: Vec<u32>,
    /// Local variables. The first `params` are the parameters, followed by `captures` captured values.
    pub locals: Vec<LocalInfo>,
    /// The number of parameters.
    pub params: u32,
    /// The number of captured values (only for lambdas; copied from the function value).
    pub captures: u32,
    /// The return type.
    pub ret: Option<Ty>,
}

/// A module variable.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GlobalInfo {
    /// The module it belongs to (an index into `Program::modules`).
    pub module: u32,
    /// Whether it is a `persistent var` (false means `save var`). It goes into persistent data, not into saves.
    pub persistent: bool,
    pub name: String,
    pub ty: Ty,
    pub init: Value,
}

/// The compiled `migrate` blocks and the frozen schemas they use (`spec/language/07-migrate.md`).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct MigrateCode {
    /// In version order.
    pub blocks: Vec<MigrateBlock>,
    /// The frozen schemas, by version.
    pub schemas: std::collections::BTreeMap<u32, FrozenSchema>,
}

/// One `migrate N { … }` block.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MigrateBlock {
    pub version: u32,
    pub ops: Vec<MigrateOp>,
}

/// One statement of a `migrate` block. Variable names are `module.variable`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MigrateOp {
    Rename {
        old: String,
        new: String,
        persistent: bool,
    },
    Convert {
        old: String,
        new: String,
        persistent: bool,
        /// The types as written, without version prefixes.
        old_ty: String,
        new_ty: String,
        /// The hidden label that evaluates the expression (parameter 0 is the old value; the result is left on the stack).
        label: usize,
        /// Whether the new side is a frozen schema (otherwise the current scripts).
        new_frozen: bool,
    },
    Drop {
        old: String,
        persistent: bool,
    },
}

/// A frozen schema as the program keeps it: the shapes of the declarations (as in `TypeDecl::signature`), for expanding the
/// types of variables, and the names of the types that have a versioned copy (`v2::game.Item`) for running `convert`.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct FrozenSchema {
    pub decls: Vec<(String, String)>,
    pub versioned: Vec<String>,
}

/// A compiled program (one or more modules).
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    /// The names of the modules (in the order given).
    pub(crate) modules: Vec<String>,
    /// The variables of all modules (in module order, then declaration order).
    pub(crate) globals: Vec<GlobalInfo>,
    /// The labels of all modules (in module order, then declaration order).
    pub(crate) labels: Vec<Arc<LabelCode>>,
    /// The `fn`s of all modules (in module order, then declaration order).
    pub(crate) fns: Vec<Arc<FnCode>>,
    /// The names of the stop commands used.
    pub(crate) commands: Vec<String>,
    /// The names of the effect and query commands used.
    pub(crate) natives: Vec<String>,
    /// The names of the host-declared variables used.
    pub(crate) host_vars: Vec<String>,
    /// The `struct`s and `enum`s declared by users (in module order, then declaration order).
    pub(crate) types: Vec<TypeDecl>,
    /// The lines that can have stable IDs (in script order; used by `assign-ids`).
    pub(crate) id_sites: Vec<IdSite>,
    /// The calls of host commands (in module order, then source order).
    pub(crate) command_calls: Vec<crate::source_map::CommandCall>,
    /// Identity declarations (in module order, then declaration order).
    pub(crate) identities: Vec<IdentityInfo>,
    /// The compiled sources (in the same order, from the start of `modules`). Kept so that the REPL can build an extended
    /// program with added declarations. In the REPL's extended program, the `<repl>` module is not included (shorter than
    /// `modules`).
    pub(crate) sources: Arc<[String]>,
    pub(crate) schema_version: u32,
    pub(crate) min_save_version: u32,
    pub(crate) migrate: MigrateCode,
    pub(crate) shared_fns: SharedFns,
    /// For each trait method, the `fn` to call for each kind of value ([`dispatch_key`]).
    pub(crate) trait_dispatch: Vec<std::collections::HashMap<String, u32>>,
    /// (trait, kind of values) → the type parameters of the `impl` with the traits they must implement.
    pub(crate) dyn_impls: DynImpls,
    /// The `eq` of each kind of value that implements `Eq` (used by `==` and `contains`).
    pub(crate) eq_impls: std::collections::HashMap<String, u32>,
    /// The `cmp` of each kind of value that implements `Ord` (used to order sort keys).
    pub(crate) ord_impls: std::collections::HashMap<String, u32>,
}

/// The hidden `fn`s the compiler made once and shares between the places that need them (indices into `Program::fns`).
/// Kept so that code compiled on top of the program (an expression the debugger evaluates) reuses them.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SharedFns {
    pub hofs: std::collections::HashMap<crate::ops::Hof, u32>,
    pub options: std::collections::HashMap<crate::ops::OptMethod, u32>,
    pub results: std::collections::HashMap<crate::ops::ResMethod, u32>,
}

/// One line that can have a stable ID (a plain line, quote line, option text or stop command line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct IdSite {
    /// The module it belongs to (an index into `Program::modules`).
    pub module: u32,
    /// The name of the label it belongs to.
    pub label: String,
    /// The kind (option texts are `Choice`).
    pub kind: StopKind,
    /// The stable ID written.
    pub id: Option<String>,
    /// When there is no ID, the position to append `#id` (line and column; columns are 1-based in characters).
    pub line: u32,
    pub col: u32,
}

impl Program {
    /// The schema version of the scripts (the largest `N` of the `migrate N` blocks; 1 when there are none).
    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    /// The oldest save schema version that can still be loaded (`min_save_version`; 1 when not written).
    pub fn min_save_version(&self) -> u32 {
        self.min_save_version
    }

    /// Declarations of `struct`s and `enum`s declared by users (in module order, then declaration order).
    pub fn types(&self) -> &[TypeDecl] {
        &self.types
    }

    /// The bodies that a text table can replace, in script order: display names of identities (`identity:module.name`, in
    /// declaration order), followed by, in the order of modules, labels, stop points and options as written, plain lines,
    /// quote lines and options, and stop command lines whose translatable arguments (such as input prompts) are written as
    /// string literals. Each has the explicit key (when it has a stable ID) and the derived key.
    pub(crate) fn text_items(&self) -> Vec<TextItem<'_>> {
        let mut out = Vec::new();
        for d in &self.identities {
            out.push(TextItem {
                keys: vec![identity_key(&self.modules[d.module as usize], &d.name)],
                parts: d.parts.as_slice(),
            });
        }
        for l in &self.labels {
            let path = format!("{}.{}", self.modules[l.module as usize], l.name);
            let mut seen: std::collections::HashMap<u64, u32> = std::collections::HashMap::new();
            for st in &l.stops {
                let n = item_count(st);
                for oi in 0..n {
                    let h = item_hash(st, oi).expect("item_count counts only items");
                    let c = seen.entry(h).or_insert(0);
                    *c += 1;
                    let mut keys = Vec::new();
                    let (id, parts) = match &st.choice {
                        Some(ch) => (ch.options[oi].id.as_ref(), ch.options[oi].text.as_slice()),
                        None => (st.id.as_ref(), st.text.as_slice()),
                    };
                    if let Some(id) = id {
                        keys.push(format!("{path}#{id}"));
                    }
                    keys.push(derived_key_text(&path, h, *c));
                    out.push(TextItem { keys, parts });
                }
            }
        }
        out
    }

    /// The derived text key (`module.label@hash`, with `~n` for the second and later with the same hash in the label) of the
    /// `opt`-th body (an option for a choice, `0` otherwise) of the stop point `stop` of the label `label`.
    pub(crate) fn derived_key(&self, label: usize, stop: usize, opt: usize) -> Option<String> {
        let l = self.labels.get(label)?;
        let h = item_hash(l.stops.get(stop)?, opt)?;
        let mut count = 1;
        for (i, st) in l.stops[..=stop].iter().enumerate() {
            let upto = if i == stop { opt } else { item_count(st) };
            count += (0..upto).filter(|&o| item_hash(st, o) == Some(h)).count() as u32;
        }
        let path = format!("{}.{}", self.modules[l.module as usize], l.name);
        Some(derived_key_text(&path, h, count))
    }

    /// The text table key for the `Identity` of a quote line (the declared name and the original display name). `module` is
    /// the name of the module containing the quote line. When multiple modules have declarations with the same name and
    /// display name, the one in `module` comes first.
    pub(crate) fn identity_key_of(&self, module: &str, id: &str, display: &str) -> Option<String> {
        let mut found = self
            .identities
            .iter()
            .filter(|d| d.name == id && d.display == display)
            .map(|d| self.modules[d.module as usize].as_str());
        let first = found.next()?;
        let m = if first == module || found.any(|m| m == module) {
            module
        } else {
            first
        };
        Some(identity_key(m, id))
    }

    /// The bodies that a text table can replace and that are inside labels (plain lines, quote lines, options and
    /// translatable arguments of stop commands), with where they are in the source, in the order of the text table template
    /// (`spec/host/13-source-map.md` 13.2). Display names of identities are not included.
    pub fn bodies(&self) -> Vec<crate::source_map::Body> {
        use crate::source_map::{Body, BodyKind};
        let mut out = Vec::new();
        for l in &self.labels {
            let module = &self.modules[l.module as usize];
            let path = format!("{module}.{}", l.name);
            let mut seen: std::collections::HashMap<u64, u32> = std::collections::HashMap::new();
            for st in &l.stops {
                let n = item_count(st);
                for oi in 0..n {
                    let h = item_hash(st, oi).expect("item_count counts only items");
                    let c = seen.entry(h).or_insert(0);
                    *c += 1;
                    let (kind, id, parts, map, option) = match &st.choice {
                        Some(ch) => {
                            let o = &ch.options[oi];
                            (
                                BodyKind::ChoiceOption,
                                o.id.as_ref(),
                                &o.text,
                                o.map.as_deref(),
                                Some(oi as u32),
                            )
                        }
                        None => {
                            let kind = match st.kind {
                                StopKind::Plain => BodyKind::Plain,
                                StopKind::Quote => BodyKind::Quote,
                                _ => BodyKind::CommandArg,
                            };
                            (kind, st.id.as_ref(), &st.text, st.map.as_deref(), None)
                        }
                    };
                    let Some(map) = map else {
                        continue;
                    };
                    out.push(Body {
                        module: module.clone(),
                        label: l.name.clone(),
                        kind,
                        id: id.cloned(),
                        key: derived_key_text(&path, h, *c),
                        identity: map.identity.clone(),
                        stop: crate::source_map::SourcePos::new(st.line, st.col),
                        option,
                        range: map.range,
                        parts: body_parts(parts, &map.parts),
                    });
                }
            }
        }
        out
    }

    /// The `identity` declarations of the scripts with where their names and display names are, in the order of the text
    /// table template (module order, then declaration order; `spec/host/13-source-map.md` 13.5).
    pub fn identities(&self) -> Vec<crate::source_map::IdentityDecl> {
        use crate::source_map::IdentityDecl;
        self.identities
            .iter()
            .map(|d| {
                let module = self.modules[d.module as usize].clone();
                let spans = d
                    .map
                    .parts
                    .iter()
                    .flat_map(|p| match p {
                        PartMap::Text(s) => s.as_slice(),
                        PartMap::Interp(..) => &[],
                    })
                    .copied()
                    .collect();
                IdentityDecl {
                    key: identity_key(&module, &d.name),
                    module,
                    name: d.name.clone(),
                    display: d.display.clone(),
                    name_at: d.name_at,
                    range: d.map.range,
                    spans,
                }
            })
            .collect()
    }

    /// The calls of host commands written in the scripts, in module order, then source order: `@` calls of effect and stop
    /// commands, and query commands called in expressions (`spec/host/13-source-map.md` 13.4). Calls of `fn`s, built-in
    /// functions and methods, calls made from sugar, and the `migrations` module are not included.
    pub fn command_calls(&self) -> Vec<crate::source_map::CommandCall> {
        self.command_calls.clone()
    }

    /// The name of the first module (for a program with one module, that module).
    pub fn module(&self) -> &str {
        self.modules.first().map_or("", String::as_str)
    }

    /// The list of module names (in the order passed to compilation).
    pub fn module_names(&self) -> impl Iterator<Item = &str> {
        self.modules.iter().map(String::as_str)
    }

    /// The list of label names of the first module (in declaration order).
    pub fn label_names(&self) -> impl Iterator<Item = &str> {
        self.labels
            .iter()
            .filter(|l| l.module == 0)
            .map(|l| l.name.as_str())
    }

    /// The list of label names of the given module (in declaration order). Empty if the module does not exist.
    pub fn labels_of(&self, module: &str) -> Vec<&str> {
        let Some(idx) = self.modules.iter().position(|m| m == module) else {
            return Vec::new();
        };
        self.labels
            .iter()
            .filter(|l| l.module as usize == idx)
            .map(|l| l.name.as_str())
            .collect()
    }
}

/// The text table key for the display name of an identity (`identity:module.name`; line keys contain `#`, so they do not
/// collide).
pub(crate) fn identity_key(module: &str, name: &str) -> String {
    format!("identity:{module}.{name}")
}

/// One body that a text table can replace ([`Program::text_items`]).
pub(crate) struct TextItem<'a> {
    /// The keys it is found by, in order of preference: the explicit key (when it has a stable ID), then the derived key.
    /// Identities have only one.
    pub keys: Vec<String>,
    /// The original text.
    pub parts: &'a [TextPart],
}

/// The number of bodies of a stop point that a text table can replace.
fn item_count(st: &StopInfo) -> usize {
    match (&st.choice, st.kind) {
        (Some(c), _) => c.options.len(),
        (None, StopKind::Command) => usize::from(st.text_arg.is_some()),
        (None, _) => 1,
    }
}

/// The hash a derived key is made from: the `hash` of the stop point, or for an option, the hash of its body.
fn item_hash(st: &StopInfo, opt: usize) -> Option<u64> {
    match &st.choice {
        Some(c) => Some(source_hash(&source_text(&c.options.get(opt)?.text))),
        None => (opt == 0 && item_count(st) == 1).then_some(st.hash),
    }
}

fn derived_key_text(path: &str, hash: u64, nth: u32) -> String {
    if nth <= 1 {
        format!("{path}@{hash:016x}")
    } else {
        format!("{path}@{hash:016x}~{nth}")
    }
}

/// The body of an item as the fingerprint of a translation sees it: its characters, each `${expr}` as U+0001.
pub(crate) fn source_text(parts: &[TextPart]) -> String {
    let mut out = String::new();
    for p in parts {
        match p {
            TextPart::Lit(t) => out.push_str(t),
            TextPart::Interp => out.push('\u{1}'),
        }
    }
    out
}

/// The fingerprint of the body of an item (`TextTable::source_hash`).
pub(crate) fn source_hash(text: &str) -> u64 {
    fnv1a(&[text.as_bytes()])
}

/// FNV-1a (64 bits). Gives the same value on every platform.
pub(crate) fn fnv1a(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in *p {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// (trait, kind of values) → the type parameters of the `impl`, each with the traits it must implement.
pub(crate) type DynImpls = std::collections::HashMap<(String, String), Vec<(String, Vec<String>)>>;

/// The kind of a value that trait implementations are chosen by: the name of a `struct` or `enum`, or the name of a scalar
/// type. `None` for values that cannot have implementations.
pub(crate) fn dispatch_key(v: &Value) -> Option<&str> {
    Some(match v {
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Bool(_) => "bool",
        Value::Str(_) => "str",
        Value::Identity(_) => "Identity",
        Value::Struct(s) => &s.ty,
        Value::Enum(e) => &e.ty,
        _ => return None,
    })
}

impl Program {
    /// Whether the value fits type `ty`: [`Value::matches_in`], and every `dyn` value in it is of a kind that implements
    /// its trait in this program.
    pub(crate) fn fits(&self, v: &Value, ty: &crate::value::Ty) -> bool {
        v.matches_in(ty, &self.types) && self.dyn_fits(v, ty, &[])
    }

    fn dyn_fits(&self, v: &Value, ty: &crate::value::Ty, params: &[(String, Vec<String>)]) -> bool {
        use crate::value::{Ty, TypeKind, find_type};
        match (v, ty) {
            (_, Ty::Dyn(t)) => self.implements_value(v, t),
            (_, Ty::Param(p)) => params
                .iter()
                .find(|(n, _)| n == p)
                .is_none_or(|(_, ts)| ts.iter().all(|t| self.implements_value(v, t))),
            (Value::List(xs), Ty::List(t)) => xs.iter().all(|x| self.dyn_fits(x, t, params)),
            (Value::Map(m), Ty::Map(_, vt)) => m.iter().all(|(_, x)| self.dyn_fits(x, vt, params)),
            (Value::Option(Some(x)), Ty::Option(t)) => self.dyn_fits(x, t, params),
            (Value::Result(r), Ty::Result(a, b)) => match &**r {
                Ok(x) => self.dyn_fits(x, a, params),
                Err(x) => self.dyn_fits(x, b, params),
            },
            (Value::Struct(sv), Ty::Struct(n, args)) => {
                match find_type(&self.types, n)
                    .map(|d| d.kind_with(args))
                    .as_deref()
                {
                    Some(TypeKind::Struct { fields }) => fields
                        .iter()
                        .zip(sv.fields.iter())
                        .all(|((_, t), (_, x))| self.dyn_fits(x, t, params)),
                    _ => true,
                }
            }
            (Value::Enum(ev), Ty::Enum(n, args)) => {
                match find_type(&self.types, n)
                    .map(|d| d.kind_with(args))
                    .as_deref()
                {
                    Some(TypeKind::Enum { variants }) => variants
                        .iter()
                        .find(|var| *var.name == *ev.variant)
                        .is_none_or(|var| {
                            var.args
                                .iter()
                                .zip(ev.args.iter())
                                .all(|(t, x)| self.dyn_fits(x, t, params))
                        }),
                    _ => true,
                }
            }
            _ => true,
        }
    }

    /// Whether the value's kind implements the trait `t` (with the constraints of the `impl` met by the values inside).
    fn implements_value(&self, v: &Value, t: &str) -> bool {
        let Some(key) = dispatch_key(v) else {
            return false;
        };
        let Some(params) = self.dyn_impls.get(&(t.to_string(), key.to_string())) else {
            return false;
        };
        if params.iter().all(|(_, ts)| ts.is_empty()) {
            return true;
        }
        match crate::value::find_type(&self.types, key) {
            Some(d) => self.dyn_fits(v, &d.own_ty(), params),
            None => true,
        }
    }
}

/// The parts of a body with their positions (`Program::bodies`).
fn body_parts(parts: &[TextPart], maps: &[PartMap]) -> Vec<crate::source_map::BodyPart> {
    use crate::source_map::BodyPart;
    let mut n = 0;
    parts
        .iter()
        .zip(maps)
        .map(|(p, m)| match (p, m) {
            (TextPart::Lit(text), PartMap::Text(spans)) => BodyPart::Text {
                text: text.clone(),
                spans: spans.clone(),
            },
            (_, PartMap::Interp(range)) => {
                n += 1;
                BodyPart::Interp { n, range: *range }
            }
            (TextPart::Interp, PartMap::Text(_)) => {
                unreachable!("parts and maps are made together")
            }
        })
        .collect()
}
