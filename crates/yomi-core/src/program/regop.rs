//! The register-based instruction set and the code of one body.

use super::*;

/// A register number (an index into the frame's array, where temporaries follow the local variables).
pub(crate) type Reg = u16;

/// A step of the path of [`RegOp::IndexConst`] that is not a field.
pub(crate) const NEXT_INDEX: u32 = u32::MAX;

/// A register-based instruction. Values are passed through registers (`Reg`). Variable-length data is held as indices
/// into the tables of [`RegCode`]. The place for return values and resume values is the `dst` of the instruction that
/// is returned to (`Call`, `CallFn`, `Stop`, `ChoiceStop`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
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
        /// False for a parameter that is not counted (`FnCode::fixed`).
        counted: bool,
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
    /// Reads the value of the place the `k`-th `&mut` parameter of the running `fn` refers to.
    LoadRef {
        dst: Reg,
        k: u32,
    },
    /// Assigns to the place the `k`-th `&mut` parameter of the running `fn` refers to.
    StoreRef {
        k: u32,
        src: Reg,
    },
    /// Records a place for the next `fn` or command called, as its next `&mut` argument (`&mut place`). Starting at `start`
    /// are the indices and keys of the path.
    PushRef {
        place: PlaceRef,
        plan: Idx<(Vec<PathStep>, Action)>,
        start: Reg,
    },
    /// Reads the value reached from a variable through `struct` fields (without copying the whole value of the variable).
    LoadField {
        dst: Reg,
        place: PlaceRef,
        path: Idx<Box<[u32]>>,
    },
    /// Integer arithmetic on two values reached from the variable `src` through `struct` fields (`b.x + b.vx`).
    ArithFieldsI {
        op: ArithOp,
        dst: Reg,
        src: Reg,
        a: Idx<Box<[u32]>>,
        b: Idx<Box<[u32]>>,
    },
    /// Integer arithmetic on the fields `a` of the element `i` and `b` of the element `j` of the `list` in `list`
    /// (`a.x - b.x` with `let a = xs[i]` and `let b = xs[j]`; `CheckIndex` has checked both positions).
    ArithIndexFieldsI {
        op: ArithOp,
        dst: Reg,
        list: Reg,
        i: Reg,
        j: Reg,
        a: u16,
        b: u16,
    },
    /// `ArithIndexFieldsI` that first checks `i` and then `j` (`xs[i].x - xs[j].x`).
    CheckedArithIndexFieldsI {
        op: ArithOp,
        dst: Reg,
        list: Reg,
        i: Reg,
        j: Reg,
        a: u16,
        b: u16,
    },
    /// `MakeStruct` with the values in the registers `regs` (written order; taken from temporaries, copied from variables).
    MakeStructAt {
        dst: Reg,
        ty: u32,
        order: Idx<Vec<u32>>,
        regs: Idx<Box<[u32]>>,
    },
    /// `list.map(|x| x.f.g)`: a `list` of the values reached through the fields of `path` from each element of `list`.
    MapField {
        dst: Reg,
        list: Reg,
        path: Idx<Box<[u32]>>,
    },
    /// Checks that `index` is a position of the `list` in `list` (the error of `Index` otherwise), for a variable whose fields
    /// are then read with `LoadIndexField` instead of being bound.
    CheckIndex {
        list: Reg,
        index: Reg,
    },
    /// Reads the value reached from the element `index` of the `list` in `list` through `struct` fields (`LoadField` on an
    /// element).
    LoadIndexField {
        dst: Reg,
        list: Reg,
        index: Reg,
        path: Idx<Box<[u32]>>,
    },
    /// `LoadIndexField` that first checks the position (`xs[i].x`; `index_out_of_range` if outside).
    IndexField {
        dst: Reg,
        list: Reg,
        index: Reg,
        path: Idx<Box<[u32]>>,
    },
    /// Reads an element of the constant `k` (a `list` by position, a `map` by key), and what `path` (may be empty) reaches
    /// from it, without copying the constant: VMs on different threads share it. A step of `path` is a field, or
    /// [`NEXT_INDEX`] for the position or key in the register after the last one used (`index` is the first).
    IndexConst {
        dst: Reg,
        k: Idx<Value>,
        index: Reg,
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
    /// `fixed` arithmetic.
    ArithX {
        op: ArithOp,
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    /// `fixed` ordering comparison (`a < b`; `>` swaps the operands).
    LtX {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    /// `fixed` ordering comparison (`a <= b`; `>=` swaps the operands).
    LeX {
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
    /// A bit operation (`&` `|` `^` on `int` or `bool`, `<<` `>>` on `int`).
    Bits {
        op: crate::base::ops::BinOp,
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    /// `!` on an `int`.
    BitNot {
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
    ToFixed {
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
    /// A tuple of the `n` values from `start`.
    MakeTuple {
        dst: Reg,
        start: Reg,
        n: u16,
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
    /// The `struct` in `base` with the fields of `order` replaced by the registers from `start` (`Type { a: x, ..base }`).
    UpdateStruct {
        dst: Reg,
        base: Reg,
        start: Reg,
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
    /// A method that makes a new value from `a` (and `b` when the method takes an argument).
    ListOp {
        op: crate::base::ops::ListOp,
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    ListDedup {
        dst: Reg,
        list: Reg,
    },
    /// Puts the value removed by the last `Mutate` (`pop`, `remove`) in `dst`.
    Taken {
        dst: Reg,
    },
    ListChoose {
        dst: Reg,
        list: Reg,
    },
    /// The total of `list`. `kind` is the element type: 0 `int`, 1 `float`, 2 `fixed` (the total of an empty list is its
    /// zero).
    ListSum {
        dst: Reg,
        list: Reg,
        kind: u8,
    },
    /// The element of `list` with the least key in `keys` (the first of equal keys; the greatest and the last, if `max`), as
    /// an `Option`.
    ListExtreme {
        dst: Reg,
        list: Reg,
        keys: Reg,
        max: bool,
    },
    /// A method of a number type. `args[0]` is the receiver; only the first `1 + parameters` registers are used.
    /// A method that makes or uses an iterator: the receiver and the arguments are `args` (unused ones are `0`).
    Iter {
        op: crate::base::ops::IterOp,
        dst: Reg,
        args: [Reg; 3],
    },
    /// `x.cmp(y)` or a method of `Ordering`: the receiver is `args[0]`, the argument (if any) `args[1]`.
    Ord {
        op: crate::base::ops::OrdOp,
        dst: Reg,
        args: [Reg; 2],
    },
    Num {
        op: crate::value::numeric::NumMethod,
        dst: Reg,
        args: [Reg; 5],
    },
    /// A method of `str`. `args[0]` is the receiver; only the first `1 + parameters` registers are used.
    Str {
        op: crate::value::strops::StrMethod,
        dst: Reg,
        args: [Reg; 3],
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
    /// The next element of a `for` over an iterator: `it` holds what is left of it, `idx` counts the elements, and `key`
    /// (unless it is `var`) receives the index. Moves to `end` when finished.
    ForIter {
        it: Reg,
        idx: Reg,
        var: Reg,
        key: Reg,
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
    /// The end of the body of `ForRange`: the same step, but moves to `body` when there is a next one and otherwise goes on
    /// (saves the jump back to the `ForRange`).
    ForRangeBack {
        idx: Reg,
        limit: Reg,
        var: Reg,
        body: u32,
    },
    /// The end of the body of `ForNext` (like `ForRangeBack`).
    ForNextBack {
        list: Reg,
        idx: Reg,
        var: Reg,
        body: u32,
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
    /// Runs the block of the call of the current label (`yield`): the `n` registers from `start` are the values. The
    /// block starts right after the instruction that follows the caller's `Call` (a `Jump` over the block).
    Yield {
        start: Reg,
        n: u16,
        site: u32,
    },
    /// The start of the block of a label call: the `n` registers from `first` receive the values of `yield`.
    BlockEnter {
        first: Reg,
        n: u16,
    },
    /// The end of the block of a label call: goes back to the label after its `yield`.
    BlockEnd,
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
    /// Enters the body of a `fn` expanded at the end of the code (`RegCode::inlines[site]`): checks the call depth, moves the
    /// arguments into the parameters and sets the other local variables of the `fn` to their default values.
    InlineCall {
        site: u32,
    },
    /// Leaves the body of an expanded `fn`: puts the value of `src` into the `dst` of the call, clears the registers of the
    /// `fn` and goes back after the `InlineCall`.
    InlineReturn {
        site: u32,
        src: Option<Reg>,
    },
    /// An operator on values whose types were type parameters (`Program::op_dispatch`, then the built-in operators).
    CallOp {
        dst: Reg,
        start: Reg,
        n: u16,
        op: u8,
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
    /// Calls a label value (`callee`), as `Call` calls a label. Its entry in `LabelCode::calls` is found by the position.
    CallLabelValue {
        dst: Reg,
        callee: Reg,
        start: Reg,
        n: u16,
    },
    /// Starts the label of a label value (`callee`) in a new fiber, as `Spawn`.
    SpawnValue {
        dst: Reg,
        callee: Reg,
        start: Reg,
        n: u16,
    },
    /// Starts `label` in a new fiber with the `n` registers from `start` as its arguments, and puts the handle into `dst`.
    Spawn {
        dst: Reg,
        start: Reg,
        n: u16,
        label: u32,
    },
    /// Waits until the fiber whose handle is in `src` ends, then puts its result (`Option`) into `dst`. `site` is its entry
    /// in `LabelCode::calls`.
    Join {
        dst: Reg,
        src: Reg,
        site: u32,
    },
    /// Waits until one of the `n` handles (fibers or receivers) from `start` is ready, or selects `else` (`index = n`) when
    /// `has_else` is true. Writes the chosen index (`int`) into `dst_idx` and the result (`Option`, or `()`) into `dst_val`.
    /// `site` is its entry in `LabelCode::calls`.
    Select {
        dst_idx: Reg,
        dst_val: Reg,
        start: Reg,
        n: u16,
        has_else: bool,
        site: u32,
    },
    /// Pushes a new fiber scope onto the current flow.
    ScopeEnter,
    /// Pops the innermost fiber scope and cancels its unfinished fibers (reverse order).
    ScopeExit,
    /// Makes a new channel and puts the tuple `(Sender<T>, Receiver<T>)` into `dst`.
    ChannelNew {
        dst: Reg,
        cap: Option<Reg>,
        broadcast: bool,
        ty: Box<crate::value::Ty>,
    },
    /// Sends `value` on the channel in `src`, waiting if a bounded channel is full. `site` is its entry in
    /// `LabelCode::calls`.
    ChannelSend {
        dst: Reg,
        src: Reg,
        value: Reg,
        site: u32,
    },
    /// Stops with the runtime error of `todo()` (the message is the `str` in `src`, if any).
    Todo {
        src: Option<Reg>,
    },
    /// Stops with the runtime error of a failed `assert`.
    AssertFail(Box<AssertSite>),
    /// Puts whether contracts are checked (`VmConfig::contracts`) into `dst`.
    ContractsOn {
        dst: Reg,
    },
    /// Keeps the random generators for the call depth of the running code (`back` false), or puts them back (`back`
    /// true): what the conditions of a contract call may use random numbers.
    ContractRng {
        back: bool,
    },
    /// Stops with the runtime error of a broken contract (the values are the elements of the tuple in `src`, if any).
    ContractFail {
        kind: ContractKind,
        info: Box<ContractInfo>,
        src: Option<Reg>,
    },
    /// A method of the channel handle in `src` (`arg` is the value of `try_send`; the same as `src` for the others). The
    /// result goes into `dst` (`()` for `close`).
    ChannelOp {
        dst: Reg,
        src: Reg,
        arg: Reg,
        op: ChanOp,
    },
    /// Cancels the fiber whose handle is in `src`.
    FiberCancel {
        src: Reg,
    },
    /// `Fiber::current()`, or `Fiber::parent()` when `parent`.
    FiberSelf {
        dst: Reg,
        parent: bool,
    },
    /// Makes `Ok(v)` in `r` `Ok(())`.
    DropOk {
        r: Reg,
    },
    /// Whether the fiber whose handle is in `src` has ended or been cancelled.
    FiberDone {
        dst: Reg,
        src: Reg,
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
    /// The end of the pads of one frame of a flow that was cancelled or failed: goes on with the pads of the frame below, or ends the flow.
    DeferEnd,
    /// The end of REPL input. For expression input, keeps its value (`src`).
    ReplDone {
        src: Option<Reg>,
    },
    End,
}

/// The register-based code of one label or `fn`.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct RegCode {
    pub ops: Vec<RegOp>,
    /// The number of registers (local variables and temporaries).
    pub regs: u32,
    /// The number of local variables (registers after these are temporaries).
    pub vars: u32,
    #[serde(with = "super::bytes::const_pool")]
    pub consts: Pool<Value>,
    pub paths: Pool<Box<[u32]>>,
    pub orders: Pool<Vec<u32>>,
    pub names: Pool<String>,
    pub plans: Pool<(Vec<PathStep>, Action)>,
    pub tables: Pool<Vec<u32>>,
    /// The bodies of `fn`s expanded at the end of the code, in the order of their instructions.
    pub inlines: Vec<InlineSite>,
    /// Where each `defer` is in effect, and the code that runs it when its flow is cancelled or fails (in the order
    /// written); then the ranges where a body has begun to run, with the code of the next `defer`.
    pub defers: Vec<DeferRange>,
    /// Of a label with loops: where statements and the bodies of loops start, with the temporaries that are free there.
    pub frees: Vec<FreeAt>,
    /// Of a label: its loops may run in the typed form ([`crate::program::typed::Loops`]).
    #[serde(skip)]
    pub typed_loops: LoopFlag,
}

/// Whether a loop of a label may run in the typed form: set when the program is made, and cleared when the typed form
/// of the label is made and has none. Only a hint that saves looking for that form each time a loop jumps back, so that
/// programs that share the label may differ.
#[derive(Debug, Default)]
pub(crate) struct LoopFlag(core::sync::atomic::AtomicBool);

impl LoopFlag {
    #[inline(always)]
    pub(crate) fn get(&self) -> bool {
        self.0.load(core::sync::atomic::Ordering::Relaxed)
    }

    pub(crate) fn set(&self, on: bool) {
        self.0.store(on, core::sync::atomic::Ordering::Relaxed);
    }
}

impl Clone for LoopFlag {
    fn clone(&self) -> Self {
        let flag = Self::default();
        flag.set(self.get());
        flag
    }
}

impl PartialEq for LoopFlag {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The temporaries from the register `free` on hold nothing that is read from the instruction `pc` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct FreeAt {
    pub pc: u32,
    pub free: Reg,
}

/// A `defer`: in effect for a frame whose position `pc` (the instruction it goes on from) has
/// `start < pc <= end`. Its pad runs its body, then the pad of the `defer` in effect around it, or `DeferEnd`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct DeferRange {
    pub start: u32,
    pub end: u32,
    pub pad: u32,
}

impl RegCode {
    /// The pad to run for a frame at `pc` when its flow is cancelled or fails: that of the innermost `defer` in effect there.
    pub(crate) fn defer_pad(&self, pc: usize) -> Option<usize> {
        self.defers
            .iter()
            .filter(|d| (d.start as usize) < pc && pc <= d.end as usize)
            .max_by_key(|d| d.start)
            .map(|d| d.pad as usize)
    }
}

/// The body of a `fn` expanded into the code of its caller (`RegOp::InlineCall`).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct InlineSite {
    /// The position of the `InlineCall`.
    pub call: u32,
    /// The instructions of the body (`start..end`, after the code of the caller).
    pub start: u32,
    pub end: u32,
    /// The expanded `fn`.
    pub f: u32,
    /// The register of the first local variable of the `fn` (its registers follow those of the caller).
    pub base: u32,
    /// The registers of the call: where the value goes and the first of the `n` arguments.
    pub dst: Reg,
    pub args: Reg,
    pub n: u16,
    /// The number of `&mut` parameters of the caller: the places the expanded body takes follow them.
    pub refs: u32,
    /// Where the place of each `&mut` parameter of the `fn` is in the caller: a variable used in place, or one of the
    /// places taken (`Ref`).
    pub places: Vec<PlaceRef>,
}

impl RegCode {
    /// The expanded body that instruction `pc` belongs to.
    pub(crate) fn inline_at(&self, pc: usize) -> Option<&InlineSite> {
        let first = self.inlines.first()?;
        if pc < first.start as usize {
            return None;
        }
        let i = self.inlines.partition_point(|s| s.start as usize <= pc) - 1;
        let s = &self.inlines[i];
        (pc < s.end as usize).then_some(s)
    }

    /// The instruction whose position an error (or the inspection after it) reports, when `pc` is the position after the
    /// last instruction run: the one before `pc`, or `pc` itself at the start of the code or of an expanded body (which is
    /// reached by a jump, as the start of a `fn` is).
    pub(crate) fn last_run(&self, pc: usize) -> usize {
        match self.inline_at(pc) {
            Some(s) if s.start as usize == pc => pc,
            _ => pc.saturating_sub(1),
        }
    }

    /// The instructions of the code itself (without expanded bodies).
    pub(crate) fn own_len(&self) -> usize {
        self.inlines
            .first()
            .map_or(self.ops.len(), |s| s.start as usize)
    }
}

/// The methods of `Sender<T>` and `Receiver<T>` that do not wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum ChanOp {
    /// `tx.try_send(v)`.
    TrySend,
    /// `tx.subscribe()`.
    Subscribe,
    /// `tx.capacity()` and `rx.capacity()`.
    Capacity,
    /// `tx.is_full()` and `rx.is_full()`.
    IsFull,
    /// `tx.close()`.
    Close,
    /// `tx.is_closed()` and `rx.is_closed()`.
    IsClosed,
    /// `rx.try_recv()`.
    TryRecv,
    /// `rx.len()`.
    Len,
    /// `rx.is_empty()`.
    IsEmpty,
    /// `rx.lagged()`.
    Lagged,
}

/// What [`RegOp::AssertFail`] reports: the check as written, the tuple of the two values of `assert_eq` and `assert_ne`,
/// and the `str` of the message.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct AssertSite {
    pub condition: Box<str>,
    pub values: Option<Reg>,
    pub message: Option<Reg>,
}

/// The kind of a contract attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum ContractKind {
    Requires,
    Ensures,
    Invariant,
}

/// What the runtime error of a broken contract shows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ContractInfo {
    /// The path of the `fn`, method or label (the module for `#![invariant]`).
    pub name: String,
    pub condition: String,
    pub line: u32,
    pub col: u32,
    /// The names of the values shown, in the order of the tuple.
    pub names: Vec<String>,
}
