//! VM: runs bytecode and stops at stop points.

#![expect(
    clippy::unnecessary_lazy_evaluations,
    reason = "`VmErrorKind` は解放の処理を持つので、`ok_or` で先に作ると、成功するたびに作って捨てる（整数の演算ごとに解放の関数を呼ぶ）。失敗したときだけ作るよう、`ok_or_else` を使う"
)]

use crate::prelude::*;

mod api;
mod compiled;
#[cfg(any(feature = "dev", feature = "repl"))]
mod debug;
pub(crate) mod fiber;
pub use api::entry::{FnEntry, LabelEntry};
#[cfg(feature = "repl")]
pub(crate) mod repl;
mod run;
pub(crate) mod save;
mod shared;
mod skip;
mod warnings;

pub use shared::{StopHistory, StopHistoryIter};
pub(crate) use skip::{SKIP_CMD, SKIPPED};

use alloc::collections::BTreeSet;
use alloc::sync::Arc;

use crate::diag::DiagArg;
use crate::host::package::{Env, Package, SliceBox};
use crate::host::registry::{CommandId, Kind, RegRef, Registry};
use crate::host::texts::TextTable;
use crate::program::{
    Action, ArithOp, LabelCode, PathStep, PlaceRef, ProgRef, Program, RegOp, StopInfo, StopKind,
};
use crate::tooling::source_map::{SourcePos, StopPosition};
use crate::value::{ListData, MapData, Ty, Value, finite_float};

pub use crate::base::clock::{Clock, Timestamp};
pub use crate::base::host_data::HostData;
pub use crate::base::interrupt::InterruptHandle;
pub use crate::base::step_rate::StepRate;
pub use crate::tooling::source_map::UnitKind;
pub use api::config::*;
pub use api::error::*;
pub use api::inspect::CueRef;
#[cfg(feature = "dev")]
pub use debug::{
    DebugHook, DebugYield, Debugger, EnterEvent, FrameInfo, HookAction, LineEvent, PauseHandle,
    StepMode,
};

pub use compiled::ProgramTooLarge;
pub use fiber::{FiberEnd, FiberEvent, FiberFailure, FiberInfo, FiberState};
pub use save::persistent::PersistentReport;
pub use save::snapshot::{Snapshot, SnapshotLog};
pub use save::{
    DataKind, FiberLoad, LoadError, LoadErrorKind, LoadReport, PackageSchemaVersion, PendingStop,
    ReloadError, ReplayFallback, ReplayResult, ResolvedBy, SaveHeader, pending_stop, pending_stops,
};
#[cfg(feature = "dev")]
pub(crate) use save::{FiberNumbers, KeyParts, StateKey};
pub use warnings::CommandWarning;

pub use crate::base::rng::Rng;
pub use api::types::*;

/// The original (before replacement) arguments of the current stop point, and the evaluated values of `${expr}` for each
/// body ([`Vm::refresh_current`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StopSrc {
    pub args: Arc<[Value]>,
    pub values: Arc<[Vec<String>]>,
}

/// Names the VM puts into history records, made once and shared by the records ([`StopRecord`]'s `label`, `key` and
/// `command`), so recording a stop point makes no strings.
#[derive(Debug, Clone, Default)]
pub(crate) struct RecordNames {
    /// `module::label` of each label (by index), made when first needed.
    labels: Vec<Option<Shared<str>>>,
    /// `module::label#id` of each stop point with a stable ID, by label and ordinal.
    keys: crate::base::hash::HashMap<(usize, u32), Shared<str>>,
    /// The name of each command (by [`CommandId`]).
    commands: Vec<Option<Shared<str>>>,
}

impl RecordNames {
    /// `module::label` of `label`.
    fn label(&mut self, program: &Program, label: usize) -> Shared<str> {
        if self.labels.len() <= label {
            self.labels
                .resize(program.labels.len().max(label + 1), None);
        }
        self.labels[label]
            .get_or_insert_with(|| label_path(program, label).into())
            .clone()
    }

    /// `module::label#id` of the `ordinal`-th stop point of `label`, whose stable ID is `id`.
    fn key(&mut self, program: &Program, label: usize, ordinal: u32, id: &str) -> Shared<str> {
        if let Some(k) = self.keys.get(&(label, ordinal))
            && k.strip_suffix(id).is_some_and(|rest| rest.ends_with('#'))
        {
            return k.clone();
        }
        let path = self.label(program, label);
        let k: Shared<str> = format!("{path}#{id}").into();
        self.keys.insert((label, ordinal), k.clone());
        k
    }

    /// The name of command `id` in `registry`.
    fn command(&mut self, registry: &Registry, id: CommandId) -> Shared<str> {
        let i = id.0 as usize;
        if self.commands.len() <= i {
            self.commands.resize(i + 1, None);
        }
        self.commands[i]
            .get_or_insert_with(|| registry.command(id).name.as_str().into())
            .clone()
    }

    /// Forgets the label names (the program changed).
    #[cfg(feature = "repl")]
    pub(crate) fn program_changed(&mut self) {
        self.labels.clear();
        self.keys.clear();
    }
}

/// The VM's state: `Ready` (can run), `Stopped` (waiting for input at a stop point), `Ended` (finished), `Poisoned` (after
/// a runtime error; cannot continue).
#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Ready,
    /// Waiting for input at a stop point (`ordinal` is the sequential number of the stop point).
    Stopped {
        ordinal: u32,
    },
    /// Paused by the debug hook in the middle of a `run_debug`.
    #[cfg(feature = "dev")]
    Paused,
    Ended,
    Poisoned,
}

/// Why `exec` stopped: at a stop point or the end (`Yield`), or on reaching a given position (`Reached`).
enum Inner {
    Yield(Yield),
    Reached,
    /// One instruction was run in single-step mode (`Vm::dbg_single`).
    Stepped,
    /// The running fiber waits in `join` or ended: another flow runs next.
    Switch(fiber::Switch),
    /// The `fn` called by [`Vm::call_sync`] returned.
    SyncDone,
    /// Only inside `exec`: a loop of a label goes on in its typed form.
    Loop,
}

/// A frame of the call stack (the return point of the side that did `call`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Frame {
    /// The caller's label (a sequential number across the whole program).
    pub label: usize,
    /// The return point (the instruction after `Call`).
    pub ret_pc: usize,
    /// The caller's local variables. Empty while the caller is running the block of a label call made from this frame
    /// (the block uses them).
    pub locals: Vec<Value>,
    /// Whether the caller was running the block of a label call (its locals belong to the frame two below).
    pub in_block: bool,
    /// The number of the last fiber when the caller's label was entered (`Fibers::cur_from`).
    pub from: u32,
}

/// A frame of a `fn` call (the caller's return point and state). `fn`s do not stop, so these are not in saves or
/// snapshots (they are pushed and popped within one `run`).
#[derive(Debug, Clone, PartialEq)]
struct FnFrame {
    /// If the caller is a `fn`, its index (`None` for a label).
    caller: Option<usize>,
    /// The return point (the instruction after `CallFn`).
    ret_pc: usize,
    /// The caller's local variables.
    locals: Vec<Value>,
    /// The places the caller's `&mut` parameters refer to.
    refs: Vec<run::refs::RefTarget>,
}

/// The list of a choice (built from `ChoiceBegin` to `ChoiceStop`).
#[derive(Debug, Clone, Default)]
pub(crate) struct ChoiceBuild {
    /// The texts of the options included in the list.
    texts: Vec<Value>,
    /// The stable IDs in the same order (`Option<str>`).
    ids: Vec<Value>,
    /// The numbers in the order written, in the same order.
    orig: Vec<u32>,
}

/// The VM that runs scripts.
#[derive(Debug)]
pub struct Vm<'a> {
    program: ProgRef<'a>,
    registry: RegRef<'a>,
    pub(crate) cfg: VmConfig,
    /// Whether the code running was started by the host (`start_label`): its end gives `Yield::Returned`.
    host_entry: bool,
    /// Whether `run` and `start_label` have not been called yet (the VM is idle before the first `run`).
    fresh: bool,
    /// The token that `run` watches. The same as `cfg.interrupt` if given; forks share it.
    interrupt: InterruptHandle,
    cmd_ids: Vec<CommandId>,
    /// The index in the registry of each name in the program's `natives`.
    native_ids: Vec<usize>,
    /// The index in the registry of each name in the program's `host_vars`.
    host_var_ids: Vec<usize>,
    globals: Vec<Value>,
    /// Host-declared variables (in registry order).
    host_vars: Vec<Value>,
    /// The state slices of packages (in the registry's package order). Included in saves and undone by rollback.
    states: Vec<SliceBox>,
    /// The cues of packages (in the registry's package order). Never saved or kept in snapshots.
    cues: Vec<crate::host::package::CueBox>,
    /// A table of cues in the order they were added (`(package number, position of the cue in that package)`). Emptied by
    /// `clear_cues`.
    cue_order: Vec<(u32, usize)>,
    /// The persistent slices of packages (in the registry's package order). Go into persistent data; not undone by rollback.
    persist: Vec<SliceBox>,
    /// The label being run (a sequential number across the whole program).
    label: usize,
    pc: usize,
    locals: Vec<Value>,
    /// Whether what runs now is the block of a label call (`yield`): `label` is the caller's, `locals` are the caller's
    /// (taken from the frame of the call, which is below the frame of the label that ran `yield`).
    in_block: bool,
    /// The values of the last `yield`, until the block takes them. Not part of the state at stop points.
    yielded: Vec<Value>,
    /// The call stack (the bottom is the first caller).
    frames: Vec<Frame>,
    /// The stack of `fn` calls (only inside `run`; empty at stop points). The running `fn` is `cur_fn`.
    fn_frames: Vec<FnFrame>,
    /// Empty arrays of local variables from returned `fn`s (reused by the next call to save allocating and freeing). Not
    /// part of the state.
    spare_locals: Vec<Vec<Value>>,
    /// The registers and frames of the typed form of `fn`s (empty except while it runs). Not part of the state.
    typed_stack: run::regexec::typedexec::TypedStack,
    /// Where a loop of the running label jumped back and has no typed form (a hint, to not look again).
    loop_miss: [usize; 4],
    /// The loops of a label are run in their typed form by a caller of the running `exec_from`.
    in_loops: bool,
    /// The cost so far where a loop of a label goes on in its typed form. Not in `fibers.spent`, from which a `fn` run
    /// inside an instruction counts.
    loop_cost: u64,
    /// The cost of the `fn` last called by the host or the compiler, at its end.
    pub(crate) sync_cost: u64,
    /// A working array to line up the indices and keys of `Mutate` (to avoid allocating per instruction). Not part of the
    /// state.
    scratch_idxs: Vec<Value>,
    /// The value removed by the last `pop` or `remove` (read by the `Taken` instruction right after it).
    taken: Value,
    /// The error of a `fn` run to its end inside an instruction of typed code, on its way out.
    nested_error: Option<Box<VmError>>,
    /// The places the `&mut` parameters of the running `fn` refer to (empty outside `fn`s).
    refs: Vec<run::refs::RefTarget>,
    /// The places recorded by `PushRef` for the next call (the call takes them).
    pending_refs: Vec<run::refs::RefTarget>,
    /// Places of returned calls, kept to reuse their arrays. Not part of the state.
    spare_refs: Vec<run::refs::RefTarget>,
    /// Working arrays for the whole path of an update through a `&mut` parameter. Not part of the state.
    ref_path: Vec<crate::base::ops::PathStep>,
    ref_idxs: Vec<Value>,
    /// If what is running is a `fn`, its index. Then `label` and `frames` stay those of the caller (a label).
    cur_fn: Option<usize>,
    /// Makes `exec` run one instruction and return (the debug run).
    dbg_single: bool,
    /// The depths of `fn_frames` of the `fn`s called from inside instructions (`call_sync`), innermost last.
    sync_marks: Vec<usize>,
    /// How deep the steps of iterators are nested in the call being run on the host's stack (see [`MAX_HOST_DEPTH`]).
    iter_depth: usize,
    /// The value returned by the innermost of those.
    sync_value: Option<Value>,
    /// The depths of `fn_frames` of the frames kept for many calls of one `fn` (the comparison of a sort), innermost
    /// last: their `return` leaves the frame in place for the next call.
    kept_frames: Vec<usize>,
    /// The random generators as they were before the conditions of contracts being checked, with the call depth of each,
    /// innermost last ([`Vm::contract_rng`]). Empty at a stop point, so not part of the state.
    contract_rngs: Vec<(usize, crate::base::rng::RngSet)>,
    /// The code and line of the instruction run last in a debug run. Not part of the state.
    #[cfg(feature = "dev")]
    dbg_last: Option<debug::DbgKey>,
    /// The label entered and not yet told to the hook of a debug run (`DebugHook::on_enter`). Not part of the state.
    #[cfg(feature = "dev")]
    dbg_entered: Option<usize>,
    /// The total size of values held in variables ([`VmConfig::max_total_bytes`]). Correct only when `total_valid` is true.
    total: usize,
    /// Whether `total` matches the current state of the variables (set to false after reading, restoring or writing from
    /// outside, and recounted at the start of `run`).
    total_valid: bool,
    stack: Vec<Value>,
    state: State,
    current: Option<Yield>,
    /// Labels entered (`visited`). Included in saves and undone by rollback.
    visited: shared::LabelSet,
    /// `once` options chosen (label, stable ID). Included in saves and undone by rollback.
    once_done: shared::OnceSet,
    /// Passed stop points (`module.label#id`; `seen`). Not included in saves.
    seen: BTreeSet<String>,
    /// Goes up whenever persistent data may have changed (`Vm::persistent_revision`).
    persistent_rev: u64,
    /// Passed stop points without a stable ID, as `(label, hash, nth)` (see `read_key`). Not included in saves.
    read: save::persistent::ReadSet,
    /// The stop point entered last (label, ordinal) and whether it had been passed before this entry (`Vm::is_read`).
    entry: Option<(usize, u32, bool)>,
    choice: ChoiceBuild,
    /// The random generators (main and named streams). Included in saves and undone by rollback.
    rng: crate::base::rng::RngSet,
    /// The state of the random generator when computing the arguments of the current stop point began (`ArgsBegin`). This is
    /// what goes into saves (rebuilding the arguments on load brings it back to the current state).
    args_rng: crate::base::rng::RngSet,
    /// The values of `${expr}` for each body of the stop point being computed (`TextBegin`, `Capture`).
    cap: Vec<Vec<String>>,
    /// The text table that replaces bodies ([`Vm::set_texts`]). Not included in saves.
    texts: Option<TextTable>,
    /// The original arguments and `${expr}` values of the current stop point. Held only while stopped.
    cur_src: Option<Arc<StopSrc>>,
    /// Names for history records, made once.
    names: RecordNames,
    /// The history of stop points (accumulates up to twice the limit and then drops in bulk; the newest `history_limit`
    /// entries are shown). A chain of records shared with snapshots (taking a snapshot copies no records).
    history: shared::History,
    /// The `#[history(local)]` labels left, for the snapshots taken inside them. Not included in saves.
    leaves: save::snapshot::Leaves,
    #[cfg(feature = "repl")]
    /// A number that identifies this VM (REPL's `attach` checks whether it is the same VM).
    uid: u64,
    /// How many times stop points were advanced or rewound (`resume`, `restore`). REPL's `apply` checks whether it is still
    /// at the stop point from `attach`.
    generation: u64,
    /// Held only by REPL copies: the indices of (the REPL module, the current module). Names in `seen` and `visited` written
    /// without a module are looked up in the current module when called from REPL module code.
    repl_cur: Option<(u32, u32)>,
    /// The checkpoint and the inputs since then, for saves taken while local variables hold iterators. Undone by
    /// rollback.
    replay: save::replay::ReplayLog,
    /// Whether the program has stop points or `call`s with live iterators, or lambdas capturing them (otherwise nothing is
    /// recorded).
    replay_on: bool,
    /// Set while a load replays the recorded inputs (commands registered with `skip_on_replay` are not called).
    replaying: bool,
    /// Whether the program has lambdas capturing iterators (then each stop point checks that its function values can be
    /// saved by name).
    unnamed_fns: bool,
    /// The fibers other than the flow in the fields above, and which flow those fields hold.
    fibers: fiber::Fibers,
    warnings: warnings::Warnings,
}

#[cfg(feature = "repl")]
/// The number to assign to VMs.
pub(crate) static NEXT_UID: crate::base::counter::Counter = crate::base::counter::Counter::new();

/// Follows one step of the path. `Index` and `Key` take one index or key from `idxs` (shared `list`s and `map`s are copied
/// on the spot).
fn step_into<'a>(
    cur: &'a mut Value,
    step: &PathStep,
    idxs: &mut core::slice::Iter<'_, Value>,
) -> Result<&'a mut Value, VmErrorKind> {
    Ok(match (step, cur) {
        (PathStep::Field(i), Value::Struct(st) | Value::Tuple(st)) => {
            if *i as usize >= st.values().len() {
                return Err(VmErrorKind::CorruptProgram);
            }
            Shared::make_mut(st).value_mut(*i as usize)
        }
        (PathStep::Payload(i), Value::Enum(e)) => {
            Shared::make_mut(e).arg_mut(*i as usize).ok_or(Corrupt)?
        }
        (PathStep::Payload(_), Value::Option(crate::value::OptionValue(Some(v)))) => {
            Shared::make_mut(v)
        }
        (PathStep::Payload(_), Value::Result(r)) => match Shared::make_mut(&mut r.0) {
            Ok(v) | Err(v) => v,
        },
        (PathStep::Index, Value::List(items)) => {
            let Some(Value::Int(k)) = idxs.next() else {
                return Err(VmErrorKind::CorruptProgram);
            };
            let len = items.len();
            match usize::try_from(*k).ok().and_then(|k| items.item_mut(k)) {
                Some(item) => item,
                None => {
                    return Err(VmErrorKind::IndexOutOfRange {
                        index: *k,
                        len: len as i64,
                    });
                }
            }
        }
        (PathStep::Key, Value::Map(entries)) => {
            let key = idxs.next().ok_or(Corrupt)?;
            match entries.slot(key) {
                Some(i) => entries.value_mut(i),
                None => return Err(VmErrorKind::KeyNotFound { key: key.to_text() }),
            }
        }
        _ => return Err(VmErrorKind::CorruptProgram),
    })
}

/// Makes a command's return value follow the rules of script values (`float` is finite, `-0.0` becomes `0.0`; the size
/// limit of strings).
fn normalize_result(v: Value, budget: &mut usize) -> Result<Value, VmErrorKind> {
    v.normalized_within(budget).map_err(|e| match e {
        crate::value::Unfit::NonFinite => VmErrorKind::NonFiniteFloat,
        crate::value::Unfit::TooLarge => VmErrorKind::ValueTooLarge,
    })
}

/// Makes the local variables of a label with the default values of their types, followed by temporaries (`()`).
fn default_locals(program: &Program, code: &LabelCode) -> Vec<Value> {
    let mut locals = Vec::with_capacity(frame_len(code));
    locals.extend(code.locals.iter().map(|l| program.default_value(&l.ty)));
    locals.resize(frame_len(code), Value::Unit);
    locals
}

/// The length of a label's frame (local variables and temporaries).
fn frame_len(code: &LabelCode) -> usize {
    code.reg.regs as usize
}

/// The notification of a stop, rebuilt from the stopping instruction.
enum Rebuilt {
    Yield(Yield),
    /// The list of a choice is empty (the script changed and no options can be chosen).
    NoChoice,
    /// Not a stopping instruction (the data is broken).
    NotStop,
}

/// Integer arithmetic.
#[inline(always)]
fn int_arith(op: ArithOp, a: i64, b: i64) -> Result<i64, VmErrorKind> {
    let r = match op {
        ArithOp::Add => a.checked_add(b),
        ArithOp::Sub => a.checked_sub(b),
        ArithOp::Mul => a.checked_mul(b),
        ArithOp::Div | ArithOp::Rem => {
            if b == 0 {
                return Err(VmErrorKind::DivisionByZero);
            }
            if op == ArithOp::Div {
                a.checked_div(b)
            } else {
                a.checked_rem(b)
            }
        }
    };
    r.ok_or_else(|| VmErrorKind::IntegerOverflow)
}

/// `a % b` of `float`s (`b != 0.0`): the remainder with the sign of `a`, as Rust's `%` (`-0.0` is `0.0`).
pub(crate) fn float_rem(a: f64, b: f64) -> f64 {
    let r = libm::fmod(a, b);
    if r == 0.0 { 0.0 } else { r }
}

/// Binary arithmetic (`int` with `int`, `float` with `float`).
fn arith(op: ArithOp, a: Value, b: Value) -> Result<Value, VmErrorKind> {
    match (a, b) {
        (Value::Int(a), Value::Int(b)) => int_arith(op, a, b).map(Value::Int),
        (Value::Float(a), Value::Float(b)) => {
            if matches!(op, ArithOp::Div | ArithOp::Rem) && b == 0.0 {
                return Err(VmErrorKind::DivisionByZero);
            }
            let r = match op {
                ArithOp::Add => a + b,
                ArithOp::Sub => a - b,
                ArithOp::Mul => a * b,
                ArithOp::Div => a / b,
                ArithOp::Rem => float_rem(a, b),
            };
            finite_float(r)
                .map(Value::Float)
                .ok_or_else(|| VmErrorKind::NonFiniteFloat)
        }
        (Value::Fixed(a), Value::Fixed(b)) => {
            let r = match op {
                ArithOp::Add => a.checked_add(b),
                ArithOp::Sub => a.checked_sub(b),
                ArithOp::Mul => a.checked_mul(b),
                ArithOp::Div | ArithOp::Rem if b == crate::value::Fixed::ZERO => {
                    return Err(VmErrorKind::DivisionByZero);
                }
                ArithOp::Div => a.checked_div(b),
                ArithOp::Rem => a.checked_rem(b),
            };
            r.map(Value::Fixed).ok_or(VmErrorKind::FixedOverflow)
        }
        _ => Err(VmErrorKind::CorruptProgram),
    }
}

/// Finds a label by `module::label` (if there is one module, just the label name also works).
pub(crate) fn find_label(program: &Program, start: &str) -> Option<usize> {
    // Names passed by the host are also normalized to NFC before looking up
    let start = &*crate::base::ident::nfc(start);
    match crate::base::ident::split_last(start) {
        Some((module, label)) => {
            let m = program.modules.iter().position(|x| x == module)?;
            program
                .labels
                .iter()
                .position(|l| l.module as usize == m && l.name == label)
        }
        None if program.script_module_count() == 1 => program
            .labels
            .iter()
            .position(|l| l.name == start && !program.is_package_module(l.module)),
        None => None,
    }
}

/// The `module::label` of a label.
fn label_path(program: &Program, label: usize) -> String {
    let code = &program.labels[label];
    crate::base::ident::join(&program.modules[code.module as usize], &code.name)
}

/// The key of a position written only with a label name, in the module of the running code (a label or `fn`).
fn seen_key_in(program: &Program, module: u32, label: &str, id: &str) -> String {
    let module = &program.modules[module as usize];
    format!("{module}::{label}#{id}")
}

/// The key of a passed stop point without a stable ID: the index of the label, the `hash` of the stop point, and how many
/// earlier stop points of the label have the same `hash`.
fn read_key(program: &Program, label: usize, stop: usize) -> (u32, u64, u32) {
    let info = &program.labels[label].stops[stop];
    (label as u32, info.hash, info.nth)
}

/// The key of a passed stop point (`module.label#id`).
fn seen_key(program: &Program, label: usize, id: &str) -> String {
    let path = label_path(program, label);
    format!("{}#{id}", crate::program::written_label(&path))
}

/// The result of `resolve_ids` (lists of command, host variable and another set of indices).
type ResolvedIds = (Vec<CommandId>, Vec<usize>, Vec<usize>);

/// Turns the commands and variables used by the program into registry indices (`CommandMissing` if not in the registry).
fn resolve_ids(program: &Program, registry: &Registry) -> Result<ResolvedIds, VmError> {
    let missing = |name: &String| VmError {
        kind: VmErrorKind::CommandMissing(name.clone()),
        module: None,
        label: None,
        line: None,
    };
    let mut cmd_ids = Vec::new();
    for name in &program.commands {
        cmd_ids.push(registry.command_id(name).ok_or_else(|| missing(name))?);
    }
    let mut native_ids = Vec::new();
    for name in &program.natives {
        native_ids.push(registry.native_index(name).ok_or_else(|| missing(name))?);
    }
    let mut host_var_ids = Vec::new();
    for name in &program.host_vars {
        host_var_ids.push(registry.var_index(name).ok_or_else(|| missing(name))?);
    }
    Ok((cmd_ids, native_ids, host_var_ids))
}

impl Vm<'static> {
    /// [`Vm::new`] with the program and the registry shared through `Arc`s. The VM holds them, so it does not borrow
    /// anything (`Vm<'static>`) and can be kept where a borrow cannot (an ECS component, a long-lived task). A program
    /// replaced by [`Vm::reload_shared`] is freed when the last VM that holds it is dropped.
    ///
    /// VMs on different threads can share a program. Values that hold a part of it (strings, `enum` values, function
    /// values, a whole constant) are counted in one place, so scripts that make many of them run slower on several threads
    /// at once than with a program for each thread ([`Program::unshared`] makes one).
    pub fn new_shared(
        program: Arc<Program>,
        registry: Arc<Registry>,
        cfg: VmConfig,
    ) -> Result<Self, VmError> {
        Self::new_inner(
            ProgRef::shared(program),
            RegRef::Shared(registry),
            cfg,
            true,
        )
    }

    /// [`Vm::load`] with the program and the registry shared through `Arc`s (see [`Vm::new_shared`]).
    pub fn load_shared(
        program: Arc<Program>,
        registry: Arc<Registry>,
        cfg: VmConfig,
        bytes: &[u8],
    ) -> Result<(Self, LoadReport), LoadError> {
        Self::load_exact(
            ProgRef::shared(program),
            RegRef::Shared(registry),
            cfg,
            bytes,
        )
    }
}

impl<'a> Vm<'a> {
    #[cfg(feature = "dev")]
    /// How many random numbers were drawn on the way to this state (`random`, the named streams and package commands).
    pub(crate) fn rng_draws(&self) -> u64 {
        self.rng.draws()
    }

    /// Creates a VM. It starts from the start label. If `cfg` has persistent data ([`VmConfig::persistent`]), the
    /// `persistent var`s and passed stop points are replaced with it (`PersistentData` if it cannot be read).
    pub fn new(
        program: &'a Program,
        registry: &'a Registry,
        cfg: VmConfig,
    ) -> Result<Self, VmError> {
        Self::new_inner(
            ProgRef::Borrowed(program),
            RegRef::Borrowed(registry),
            cfg,
            true,
        )
    }

    /// The body of `new`. If `require_start` is false, the start label may be missing (the REPL; section 7.1 of
    /// `spec/host/07-repl/`).
    pub(crate) fn new_inner(
        program: ProgRef<'a>,
        registry: RegRef<'a>,
        cfg: VmConfig,
        require_start: bool,
    ) -> Result<Self, VmError> {
        let persistent = match &cfg.persistent {
            Some(bytes) => Some(
                save::persistent::parse(bytes, program.schemas.persistent.as_ref()).map_err(
                    |e| VmError {
                        kind: VmErrorKind::PersistentData(e.kind),
                        module: None,
                        label: None,
                        line: None,
                    },
                )?,
            ),
            None => None,
        };
        let mut vm = Self::blank(program, registry, cfg)?;
        if let Some(body) = persistent {
            vm.apply_persistent(body).map_err(|e| VmError {
                kind: VmErrorKind::PersistentData(e.kind),
                module: None,
                label: None,
                line: None,
            })?;
        }
        let start = vm.cfg.start.clone();
        let program = vm.program.clone();
        // Without a start label, the VM starts idle (the host starts labels with `start_label`)
        if start.is_empty() {
            vm.state = State::Ended;
            return Ok(vm);
        }
        let Some(idx) = find_label(&program, &start) else {
            if require_start {
                return Err(VmError {
                    kind: VmErrorKind::StartLabelNotFound(start),
                    module: None,
                    label: None,
                    line: None,
                });
            }
            return Ok(vm);
        };
        vm.label = idx;
        vm.locals = default_locals(&program, &program.labels[idx]);
        // The start label gets its parameters as `start_label` with no arguments would: the defaults, or an error
        let sig = program.label_entries.get(idx).cloned().unwrap_or_default();
        match vm.entry_args(&start, &sig, Vec::new()) {
            Ok(args) => {
                for (slot, v) in vm.locals.iter_mut().zip(args) {
                    *slot = v;
                }
            }
            Err(e) if require_start => return Err(e),
            Err(_) => {}
        }
        vm.visited.insert(idx as u32);
        #[cfg(feature = "dev")]
        {
            vm.dbg_entered = Some(idx);
        }
        Ok(vm)
    }

    /// Creates a VM whose state is only initialized (the caller decides where to start). With a registry made only from a
    /// declaration file, the error `DeclOnlyRegistry`.
    pub(crate) fn blank(
        program: ProgRef<'a>,
        registry: RegRef<'a>,
        cfg: VmConfig,
    ) -> Result<Self, VmError> {
        if registry.is_decl_only() {
            return Err(VmError {
                kind: VmErrorKind::DeclOnlyRegistry,
                module: None,
                label: None,
                line: None,
            });
        }
        Self::blank_with_any(program, registry, cfg)
    }

    /// [`Vm::blank`] with any registry. With one made only from a declaration file, a call of a command fails; the `const fn`s
    /// that a compilation runs call none but constant queries.
    pub(crate) fn blank_with_any(
        program: ProgRef<'a>,
        registry: RegRef<'a>,
        cfg: VmConfig,
    ) -> Result<Self, VmError> {
        let (cmd_ids, native_ids, host_var_ids) = resolve_ids(&program, &registry)?;
        let seen = cfg.seen_points.iter().cloned().collect();
        let cfg_seed = cfg.seed;
        let interrupt = cfg.interrupt.clone().unwrap_or_default();
        let globals = program.globals.iter().map(|g| g.init.clone()).collect();
        let host_vars = registry.vars().iter().map(|v| v.init.clone()).collect();
        let entries = registry.package_entries();
        let states = entries.iter().map(|e| (e.new_state)()).collect();
        let cues = entries.iter().map(|e| (e.new_cues)()).collect();
        let persist = entries.iter().map(|e| (e.new_persistent)()).collect();
        let replay_on = save::replay::needs_replay(&program);
        let unnamed_fns = save::replay::unnamed_lambdas(&program);
        Ok(Self {
            program,
            registry,
            cfg,
            host_entry: false,
            fresh: true,
            interrupt,
            cmd_ids,
            native_ids,
            host_var_ids,
            host_vars,
            cue_order: Vec::new(),
            warnings: warnings::Warnings::default(),
            states,
            cues,
            persist,
            globals,
            label: 0,
            pc: 0,
            locals: Vec::new(),
            in_block: false,
            yielded: Vec::new(),
            frames: Vec::new(),
            fn_frames: Vec::new(),
            spare_locals: Vec::new(),
            typed_stack: Default::default(),
            loop_miss: [usize::MAX; 4],
            in_loops: false,
            loop_cost: 0,
            sync_cost: 0,
            scratch_idxs: Vec::new(),
            taken: Value::Unit,
            nested_error: None,
            refs: Vec::new(),
            pending_refs: Vec::new(),
            spare_refs: Vec::new(),
            ref_path: Vec::new(),
            ref_idxs: Vec::new(),
            cur_fn: None,
            dbg_single: false,
            sync_marks: Vec::new(),
            iter_depth: 0,
            sync_value: None,
            kept_frames: Vec::new(),
            contract_rngs: Vec::new(),
            #[cfg(feature = "dev")]
            dbg_last: None,
            #[cfg(feature = "dev")]
            dbg_entered: None,
            total: 0,
            total_valid: false,
            stack: Vec::new(),
            state: State::Ready,
            current: None,
            visited: Default::default(),
            once_done: Default::default(),
            seen,
            persistent_rev: 0,
            read: save::persistent::ReadSet::new(),
            entry: None,
            choice: ChoiceBuild::default(),
            rng: crate::base::rng::RngSet::from_seed(cfg_seed),
            args_rng: crate::base::rng::RngSet::from_seed(cfg_seed),
            cap: Vec::new(),
            texts: None,
            cur_src: None,
            names: RecordNames::default(),
            history: Default::default(),
            leaves: Default::default(),
            #[cfg(feature = "repl")]
            uid: NEXT_UID.next(),
            generation: 0,
            repl_cur: None,
            replay: save::replay::ReplayLog::default(),
            replay_on,
            replaying: false,
            unnamed_fns,
            fibers: fiber::Fibers::default(),
        })
    }

    /// The module index, name (the `fn` name for a `fn`) and line table of the code being run.
    fn cur_code(&self) -> (u32, &str, &[u32]) {
        match self.cur_fn {
            Some(f) => {
                let c = &self.program.fns[f];
                (c.module, c.name.as_str(), c.lines.as_slice())
            }
            None => {
                let c = &self.program.labels[self.label];
                (c.module, c.name.as_str(), c.lines.as_slice())
            }
        }
    }

    /// The nearest call from outside the package sources and the hidden functions of `T::name`, going out through the
    /// `fn` and label frames: its module, name and line.
    fn outside_caller(&self) -> Option<(u32, &str, Option<u32>)> {
        outside_caller(&self.program, &self.fn_frames, &self.frames, self.label)
    }

    /// Returns a runtime error with the current position (module, label, line).
    #[cold]
    fn err(&mut self, kind: VmErrorKind) -> VmError {
        let (module, label, line) = {
            let (mut module, mut name, lines) = self.cur_code();
            // After a jump back to the first instruction, `pc` is 0: the line of that instruction is the closest
            let code = match self.cur_fn {
                Some(f) => &self.program.fns[f].reg,
                None => &self.program.labels[self.label].reg,
            };
            let at = code.last_run(self.pc);
            let line = lines.get(at).copied();
            let mut line = line;
            // In the body of an expanded `fn`, the position is in that `fn` (as for a call)
            if let Some(site) = code.inline_at(at) {
                let f = &self.program.fns[site.f as usize];
                (module, name) = (f.module, f.name.as_str());
            }
            // In a package's source or a hidden function of `T::name`, the position is the nearest call from outside it (as
            // `ctx.caller()`)
            let f = match code.inline_at(at) {
                Some(site) => Some(site.f as usize),
                None => self.cur_fn,
            };
            if self.program.is_hidden_code(f, module) {
                let (own_module, own_name, _) = self.cur_code();
                match code.inline_at(at) {
                    // An expanded body has no frame: the call is in the code it was expanded into
                    Some(site) if !self.program.is_hidden_code(self.cur_fn, own_module) => {
                        (module, name) = (own_module, own_name);
                        line = lines.get(site.call as usize).copied();
                    }
                    _ => {
                        if let Some((m, n, l)) = self.outside_caller() {
                            (module, name, line) = (m, n, l);
                        }
                    }
                }
            }
            (
                self.program.modules[module as usize].clone(),
                crate::program::written_label(name).to_string(),
                line,
            )
        };
        self.state = State::Poisoned;
        VmError {
            kind,
            module: Some(module),
            label: Some(label),
            line,
        }
    }

    /// Returns a runtime error for misuse, without a position.
    fn misuse(&self, kind: VmErrorKind) -> VmError {
        VmError {
            kind,
            module: None,
            label: None,
            line: None,
        }
    }

    /// Records the stop point just stopped at in the history. `label` and `key` are its names, `src` its original arguments
    /// and `${expr}` values (shared with the record).
    fn record_current(
        &mut self,
        command: CommandId,
        ordinal: u32,
        label: Shared<str>,
        key: Option<Shared<str>>,
        src: &StopSrc,
    ) {
        let stop = &self.program.labels[self.label].stops[ordinal as usize];
        let (kind, hash) = (stop.kind, stop.hash);
        let command = self.names.command(&self.registry, command);
        let record = StopRecord {
            label,
            kind,
            key,
            hash,
            ordinal,
            command,
            args: src.args.clone(),
            values: src.values.clone(),
            ret: None,
            fiber: self.fibers.cur,
            within: self.history_scope(),
        };
        self.record_stop(record);
    }

    /// The innermost `#[history(local)]` label the running flow is in, as the flow and the depth of its call stack. The
    /// stop point of a `select` arm is one of the flow that waits in the `select`.
    pub(crate) fn history_scope(&self) -> Option<(crate::FiberId, u32)> {
        let innermost = |label: usize, frames: &[Frame]| {
            let local = |l: usize| self.program.labels[l].local_history;
            if local(label) {
                return Some(frames.len() as u32);
            }
            let depth = frames.iter().rposition(|f| local(f.label))?;
            Some(depth as u32)
        };
        if let Some(flow) = self.select_of_arm() {
            return Some((flow.id, innermost(flow.label, &flow.frames)?));
        }
        Some((self.fibers.cur, innermost(self.label, &self.frames)?))
    }

    /// The running flow leaves its label: what a `#[history(local)]` label recorded leaves the history.
    #[inline(never)]
    pub(crate) fn leave_history(&mut self) {
        if self.program.labels[self.label].local_history && !self.in_block {
            self.leave_local_history();
        }
    }

    // Apart, so that leaving any other label stays as cheap as the check
    #[cold]
    #[inline(never)]
    fn leave_local_history(&mut self) {
        let (fiber, depth) = (self.fibers.cur, self.frames.len() as u32);
        self.history.leave(|f, d| f == fiber && d >= depth);
        let fibers = &self.fibers;
        self.leaves.leave(fiber, depth, |id| fibers.is_live(id));
    }

    /// Every flow leaves its labels (the script ends, or the host starts a label).
    pub(crate) fn leave_all_history(&mut self) {
        self.history.leave(|_, _| true);
        self.leaves.leave_all();
    }

    /// Records a stop point in the history.
    fn record_stop(&mut self, record: StopRecord) {
        let limit = self.cfg.history_limit;
        if limit == 0 {
            return;
        }
        self.history.push(Arc::new(record), limit);
    }

    /// The token this VM watches for interrupts (`spec/host/01-execution/`, 1.9a). Another thread can call
    /// [`InterruptHandle::interrupt`] on it to stop a running `run`. It is the token in [`VmConfig::interrupt`] if one was
    /// given, otherwise one the VM made.
    pub fn interrupt_handle(&self) -> InterruptHandle {
        self.interrupt.clone()
    }

    /// Runs until the next stop point (or the end).
    pub fn run(&mut self) -> Result<Yield, VmError> {
        match self.state {
            State::Stopped { .. } if !self.fibers.has_runnable() => {
                return Err(self.misuse(VmErrorKind::AlreadyStopped));
            }
            State::Stopped { .. } => {
                self.replay_host_wake();
            }
            State::Ended => return Err(self.misuse(VmErrorKind::Ended)),
            State::Poisoned => return Err(self.misuse(VmErrorKind::Poisoned)),
            State::Ready => {}
            #[cfg(feature = "dev")]
            State::Paused => {}
        }
        #[cfg(feature = "dev")]
        {
            self.dbg_last = None;
            self.dbg_entered = None;
        }
        if self.fresh {
            self.replay_entry(self.label, &[], self.host_entry);
        }
        self.fresh = false;
        if self.total_valid {
            debug_assert_eq!(
                self.total,
                self.recount_total(),
                "変数の大きさの合計の記録がずれた（VM の不具合）"
            );
        } else {
            self.total = self.recount_total();
            self.total_valid = true;
        }
        self.clear_cues();
        self.fibers.spent = 0;
        self.fibers.owed = 0;
        self.replay.ran = true;
        let r = self.run_flows();
        self.fibers.spent = 0;
        self.fibers.owed = 0;
        r
    }

    /// Resumes a stop point with a return value.
    pub fn resume(&mut self, input: Input) -> Result<(), VmError> {
        let State::Stopped { .. } = self.state else {
            return Err(self.misuse(VmErrorKind::NotStopped));
        };
        let Input::Return(v) = input;
        if !v.depth_within(crate::value::MAX_VALUE_DEPTH) {
            return Err(self.misuse(VmErrorKind::too_deep()));
        }
        let Some(Yield::Stop {
            command,
            args,
            type_arg,
            ..
        }) = &self.current
        else {
            return Err(self.misuse(VmErrorKind::NotStopped));
        };
        if *command == SKIPPED {
            return Err(self.misuse(VmErrorKind::NotStopped));
        }
        let decl = self.registry.command(*command);
        let expected = match (type_arg, &decl.type_param) {
            (Some(t), Some(p)) => decl.ret.put_params(&[(p.name.as_ref(), t.ty())]),
            _ => decl.ret.clone(),
        };
        let no_history = self.registry.command(*command).no_history;
        let v = match v {
            // `NaN` and `±∞`, which never appear as values, are not accepted. `-0.0` becomes `0.0`.
            Value::Float(x) => match finite_float(x) {
                Some(x) => Value::Float(x),
                None => return Err(self.misuse(VmErrorKind::NonFiniteFloat)),
            },
            other => other,
        };
        let types = type_arg.as_ref().map_or(&[][..], |t| t.types());
        if !v.matches_in(&expected, types) {
            return Err(self.misuse(VmErrorKind::BadInput {
                found: Box::new(v.ty()),
                expected: Box::new(expected),
            }));
        }
        if let Some(b) = self
            .registry
            .range_break(decl.returns_range.map(|r| (decl.name.as_str(), r)), &v)
        {
            return Err(self.misuse(VmErrorKind::AnswerOutOfRange {
                place: b.place,
                value: b.value,
                range: b.range.to_string(),
            }));
        }
        // Stop commands whose return values are validated (such as `input.*`): values that break the constraints are runtime
        // errors
        if let Some(check) = self.registry.stop_ret_check(*command)
            && let Err(e) = check.run(args, &v)
        {
            return Err(self.err(VmErrorKind::from(e)));
        }
        let checkpoint = self.replay_before_resume();
        let stop_hash = match self.state {
            State::Stopped { ordinal } => {
                self.program.labels[self.label].stops[ordinal as usize].hash
            }
            _ => 0,
        };
        let ret = v.clone();
        // Choice: convert the number in the given list into the number in the order written and push it (used by `JumpTable`)
        if let State::Stopped { ordinal } = self.state
            && let Some(info) = &self.program.labels[self.label].stops[ordinal as usize].choice
        {
            let Value::Int(k) = v else {
                return Err(self.misuse(VmErrorKind::BadInput {
                    expected: Box::new(Ty::Int),
                    found: Box::new(v.ty()),
                }));
            };
            let count = self.choice.orig.len();
            let Some(orig) = usize::try_from(k)
                .ok()
                .and_then(|k| self.choice.orig.get(k).copied())
            else {
                return Err(self.misuse(VmErrorKind::ChoiceOutOfRange {
                    index: k,
                    count: count as i64,
                }));
            };
            if let Some(id) = info
                .options
                .get(orig as usize)
                .and_then(|o| o.id.as_deref())
                && self.seen.insert(seen_key(&self.program, self.label, id))
            {
                self.persistent_rev += 1;
            }
            self.deliver(Value::Int(i64::from(orig)));
        }
        // A stop point that receives the return value in a variable (`let name = @command(...)`): pass the value. The next
        // instruction stores it in the variable.
        if let State::Stopped { ordinal } = self.state
            && self.program.labels[self.label].stops[ordinal as usize].binds
        {
            self.deliver(v.clone());
        }
        // Keep the return value in the history of the current stop point (the last entry of its flow)
        let fiber = self.fibers.cur;
        if v != Value::Unit
            && let Some(last) = self.history.rfind_mut(|r| r.fiber == fiber)
        {
            // If shared with a snapshot, copy only this one entry before modifying it
            Arc::make_mut(last).ret = Some(v);
        }
        // A stop command not kept in the history: its record was there only while stopped
        if no_history && self.cfg.history_limit > 0 {
            self.history.remove_newest(|r| r.fiber == fiber);
        }
        self.replay_after_resume(checkpoint, stop_hash, ret);
        self.clear_cues();
        self.state = State::Ready;
        self.current = None;
        self.cur_src = None;
        self.generation += 1;
        Ok(())
    }

    /// Puts the resume value of a stop point into the `dst` of the stopping instruction.
    fn deliver(&mut self, v: Value) {
        let dst = match &self.program.labels[self.label].reg.ops[self.pc - 1] {
            RegOp::Stop { dst, .. } | RegOp::ChoiceStop { dst, .. } => *dst,
            other => unreachable!("停止の命令のはず: {other:?}"),
        };
        self.locals[dst as usize] = v;
    }

    /// Rebuilds the notification of a stop from the stopping instruction (at `stop.pc`, after running up to just before it).
    /// The stop notification of the stop point `stop` with the arguments `args`. `cmd` indexes `cmd_ids`.
    pub(crate) fn stop_yield(&self, cmd: u32, stop: &StopInfo, args: Vec<Value>) -> Yield {
        Yield::Stop {
            command: match cmd {
                SKIP_CMD => SKIPPED,
                _ => self.cmd_ids[cmd as usize],
            },
            args,
            id: stop.id.clone(),
            type_arg: stop
                .type_arg
                .as_deref()
                .and_then(crate::value::TypeArg::from_bytes),
            fiber: self.fibers.cur,
        }
    }

    fn rebuilt_yield(&mut self, code: &LabelCode, stop: &StopInfo) -> Rebuilt {
        match &code.reg.ops[stop.pc as usize] {
            RegOp::Stop { start, n, cmd, .. } => {
                let at = *start as usize;
                let args = self.locals[at..at + *n as usize].to_vec();
                Rebuilt::Yield(self.stop_yield(*cmd, stop, args))
            }
            RegOp::ChoiceStop { cmd, .. } if !self.choice.orig.is_empty() => {
                Rebuilt::Yield(self.choice_yield(*cmd))
            }
            RegOp::ChoiceStop { .. } => Rebuilt::NoChoice,
            _ => Rebuilt::NotStop,
        }
    }

    /// Empties the cues of all packages. Called at the start of `run` and `resume`, and right after loading or restoring.
    pub(crate) fn clear_cues(&mut self) {
        self.cue_order.clear();
        self.warnings.clear();
        self.fibers.cancelled.clear();
        self.fibers.failed.clear();
        self.fibers.events.clear();
        for (e, cues) in self.registry.package_entries().iter().zip(&mut self.cues) {
            if cues.len() > 0 {
                *cues = (e.new_cues)();
            }
        }
    }

    /// Makes the notification of a stop from the current list of a choice.
    fn choice_yield(&self, cmd: u32) -> Yield {
        Yield::Stop {
            command: self.cmd_ids[cmd as usize],
            args: vec![
                Value::List(self.choice.texts.clone().into()),
                Value::List(self.choice.ids.clone().into()),
            ],
            id: None,
            type_arg: None,
            fiber: self.fibers.cur,
        }
    }

    /// The module in which names written without a module (the strings of `seen` and `visited`) are looked up for the code
    /// being run. For REPL module code, the current module.
    fn name_module(&self) -> u32 {
        let m = self.cur_code().0;
        match self.repl_cur {
            Some((repl, cur)) if m == repl => cur,
            _ => m,
        }
    }

    /// `seen("label#id")` / `seen("module::label#id")`.
    fn has_seen(&self, text: &str) -> bool {
        let Some((target, id)) = text.split_once('#') else {
            return false;
        };
        if target.contains(crate::base::ident::PATH_SEP) {
            self.seen.contains(text)
        } else {
            self.seen
                .contains(&seen_key_in(&self.program, self.name_module(), target, id))
        }
    }

    /// `visited("label")` / `visited("module::label")`.
    fn has_visited(&self, text: &str) -> bool {
        let (module, label) = match crate::base::ident::split_last(text) {
            Some((m, l)) => (m, l),
            None => (
                self.program.modules[self.name_module() as usize].as_str(),
                text,
            ),
        };
        save::find_label(&self.program, module, label)
            .is_some_and(|i| self.visited.contains(&(i as u32)))
    }
}

#[cfg(test)]
mod tests;

/// The nearest call from outside the package sources and the hidden functions of `T::name`, going out through the `fn`
/// frames and then the label frames: its module, name and line.
pub(in crate::vm) fn outside_caller<'p>(
    program: &'p Program,
    fn_frames: &[FnFrame],
    frames: &[Frame],
    label: usize,
) -> Option<(u32, &'p str, Option<u32>)> {
    let at = |lines: &[u32], ret_pc: usize| lines.get(ret_pc.saturating_sub(1)).copied();
    for fr in fn_frames.iter().rev() {
        let (module, name, lines) = match fr.caller {
            Some(f) => {
                let c = &program.fns[f];
                (c.module, c.name.as_str(), c.lines.as_slice())
            }
            None => {
                let c = &program.labels[label];
                (c.module, c.name.as_str(), c.lines.as_slice())
            }
        };
        if !program.is_hidden_code(fr.caller, module) {
            return Some((module, name, at(lines, fr.ret_pc)));
        }
        if fr.caller.is_none() {
            break;
        }
    }
    for f in frames.iter().rev() {
        let c = &program.labels[f.label];
        if !program.is_package_module(c.module) {
            return Some((c.module, c.name.as_str(), at(&c.lines, f.ret_pc)));
        }
    }
    None
}
