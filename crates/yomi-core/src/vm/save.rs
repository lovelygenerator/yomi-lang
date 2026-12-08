//! Saving and loading (position, variables, call stack, labels entered, `once` already chosen, random generator, history,
//! packages' state slices, host-declared variables; `persistent var`s, passed stop points and persistent slices are
//! persistent data in a separate byte string).

mod errors;
pub use errors::*;
mod load;

pub(crate) mod persistent;
pub(super) mod slices;
pub(super) mod snapshot;

mod container;
mod migrate;
pub(in crate::vm) mod prints;
mod resolve;
mod schema;
mod value;

#[cfg(test)]
pub(crate) use container::crc32;
pub(super) use container::{unwrap, wrap};
pub(super) use migrate::{apply as apply_migrations, migrated_types};
use prints::{LabelPrint, label_stops};
pub(super) use resolve::find_label;
use resolve::*;
pub use schema::SchemaDiff;
pub(super) use schema::{
    check_version as check_schema_version, consistent as schema_consistent, script_var_diffs,
};

#[cfg(test)]
pub(super) use value::SavedNode;
pub(super) use value::SavedValue;

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::save::persistent::PersistentReport;
use super::{
    Frame, Inner, LoadPolicy, Rebuilt, State, StopRecord, Vm, VmConfig, VmError, VmErrorKind,
    Yield, default_locals,
};
use crate::base::rng::RngSet;
use crate::host::registry::{Kind, RegRef, Registry};
use crate::program::{LabelCode, ProgRef, Program, StopInfo, StopKind};
use crate::value::{Identity, MAX_VALUE_DEPTH, Value, finite_float};

/// The marker of save bytes (the first 4 bytes).
const MAGIC: &[u8; 4] = b"YOMS";

/// The format version. Before release, it is increased without keeping compatibility. Version 2 added the call stack,
/// version 3 labels entered and `once` already chosen, version 4 the random generator and history, version 5 host-declared
/// variables and packages' state slices, version 6 return values of stop points in the history, version 7 changed the
/// value format so it can hold `list`, `Option`, `struct` and `enum` and added `struct` and `enum` declarations (type names
/// and shapes), version 8 added `map` values (nodes in insertion order), version 9 added the label and kind of stop points
/// to the history, version 10 added packages' rule versions (`rules`), and version 11 changed the random generator to
/// xoshiro256++ (the state is 4 `u64`s), and version 12 added the schema (`schema_version`, `var_types`) and changed the
/// position hash to the canonical form, and version 13 added the fingerprints of the stop points of the current label
/// (`prints`; versions 1 to 12 cannot be read), version 14 the hashes of the `call` lines of each frame (`calls`), and
/// version 15 `Result` values (`Ok` and `Err` nodes), version 16 the parts of the call stack running the block of a label
/// call (`blocks`), and version 17 separates the levels of names with `::` (variables, types, labels, the keys of stop
/// points and the input of the position hash), and version 18 adds the named random streams (`rng_seed`, `rng_streams`; only
/// version 18 is read). `persistent var`s, passed stop points and persistent slices are not
/// included (they are persistent data; `YOMP`).
pub(super) const FORMAT_VERSION: u32 = 19;

/// One history entry.
#[derive(Serialize, Deserialize)]
struct SavedRecord {
    /// The label of the stop point (`module.label`; added in version 9).
    label: String,
    /// The kind of stop point (`StopKind`; `0` is an `@` command, `1` a plain line, `2` a quote line, `3` a choice; added in
    /// version 9).
    kind: u8,
    /// The content hash and the ordinal of the stop point (added in version 13; they find the stop point again to render
    /// bodies without a stable ID).
    hash: u64,
    ordinal: u32,
    key: Option<String>,
    command: String,
    args: Vec<SavedValue>,
    values: Vec<Vec<String>>,
    /// The return value passed on resume (added in version 6).
    ret: Option<SavedValue>,
}

impl SavedRecord {
    /// Makes a record for saving from a record of the stop point history.
    fn from_record(r: &StopRecord) -> Self {
        Self {
            label: r.label.clone(),
            kind: match r.kind {
                StopKind::Plain => 1,
                StopKind::Quote => 2,
                StopKind::Choice => 3,
                _ => 0,
            },
            hash: r.hash,
            ordinal: r.ordinal,
            key: r.key.clone(),
            command: r.command.clone(),
            args: r.args.iter().map(SavedValue::from_value).collect(),
            values: r.values.clone(),
            ret: r.ret.as_ref().map(SavedValue::from_value),
        }
    }

    /// Turns a record for saving back into a history record. `None` if the kind value is invalid.
    fn into_record(self) -> Option<StopRecord> {
        Some(StopRecord {
            label: self.label,
            kind: match self.kind {
                0 => StopKind::Command,
                1 => StopKind::Plain,
                2 => StopKind::Quote,
                3 => StopKind::Choice,
                _ => return None,
            },
            hash: self.hash,
            ordinal: self.ordinal,
            key: self.key,
            command: self.command,
            args: self
                .args
                .iter()
                .map(SavedValue::decode)
                .collect::<Option<Vec<_>>>()?,
            values: self.values,
            ret: match self.ret {
                Some(r) => Some(r.decode()?),
                None => None,
            },
        })
    }
}

/// The list of shapes of type declarations (`name`, `signature`). Put into saves and persistent data.
pub(super) fn type_signatures(program: &Program) -> Vec<(String, String)> {
    program
        .types
        .iter()
        // The built-in types (`Ordering`; without a module) are the same in every program
        .filter(|t| t.name.contains(crate::base::ident::PATH_SEP))
        .map(|t| (t.name.clone(), t.signature()))
        .collect()
}

/// A tool that checks whether saved values can be accepted for the types of the current scripts. Types whose saved
/// declaration differs from the current one (and types containing them) are not accepted, even if the values fit
/// structurally.
pub(super) struct Compat<'p> {
    program: &'p Program,
    /// The names of types whose declarations changed (including types that contain changed types).
    pub changed: std::collections::BTreeSet<String>,
}

impl<'p> Compat<'p> {
    /// `saved` are the saved type declarations ([`type_signatures`]).
    pub(super) fn new(program: &'p Program, saved: &[(String, String)]) -> Self {
        let mut changed: std::collections::BTreeSet<String> = program
            .types
            .iter()
            .filter(|t| {
                saved
                    .iter()
                    .any(|(n, sig)| *n == t.name && *sig != t.signature())
            })
            .map(|t| t.name.clone())
            .collect();
        // Types that contain changed types are also treated as changed
        loop {
            let before = changed.len();
            for t in &program.types {
                if !changed.contains(&t.name) && t.used_types().iter().any(|u| changed.contains(*u))
                {
                    changed.insert(t.name.clone());
                }
            }
            if changed.len() == before {
                break;
            }
        }
        Self { program, changed }
    }

    /// Whether the value can be accepted as type `ty`.
    pub(super) fn ok(&self, v: &Value, ty: &crate::value::Ty) -> bool {
        let mut used = Vec::new();
        ty.collect_user(&mut used);
        !used.iter().any(|n| self.changed.contains(*n)) && self.program.fits(v, ty)
    }
}

/// The position of a saved stop point (module, label, stable ID, position hash, ordinal within the label).
#[derive(Serialize, Deserialize)]
struct Position {
    module: String,
    label: String,
    id: Option<String>,
    hash: u64,
    ordinal: u32,
}

/// One frame of the call stack. The position is the call line (the line with the `call`).
#[derive(Serialize, Deserialize)]
struct FrameBody {
    /// The position of the call line. Call lines have no stable ID, so `id` is always `None` (searched by hash and ordinal).
    position: Position,
    /// The hashes of all the `call` lines of the caller's label, in script order (matched against the current ones when the
    /// call line itself has changed).
    calls: Vec<u64>,
    locals: Vec<(u32, String, SavedValue)>,
}

/// One state slice of a package (the core does not interpret its contents).
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct SavedSlice {
    /// The name of the package.
    pub name: String,
    /// The version when saved (`Package::VERSION`, `PERSISTENT_VERSION`).
    pub version: u32,
    /// The bytes serialized with `postcard`.
    pub bytes: Vec<u8>,
}

/// The body of a save (position, type declarations, module variables, local variables, call stack, random generator,
/// history, packages' state, and so on).
#[derive(Serialize, Deserialize)]
struct SaveBody {
    position: Position,
    /// The schema version of the scripts when saved.
    schema_version: u32,
    /// The `struct` and `enum` declarations when saved (type names and the shapes of declarations). Compared with the
    /// scripts' declarations on load.
    types: Vec<(String, String)>,
    /// The types of `vars` then `host_vars` (same names, same order), as type strings.
    var_types: Vec<(String, String)>,
    /// Module variables. Names are `module.variable`.
    vars: Vec<(String, SavedValue)>,
    /// Host-declared variables (`Kind::Save`). Names are `package.variable`.
    host_vars: Vec<(String, SavedValue)>,
    /// Packages' state slices (in registration order; those whose `State` is `()` are not included).
    slices: Vec<SavedSlice>,
    locals: Vec<(u32, String, SavedValue)>,
    /// The call stack (the bottom is the first caller).
    frames: Vec<FrameBody>,
    /// Labels entered (`module`, `label`).
    visited: Vec<(String, String)>,
    /// `once` options already chosen (`module`, `label`, stable ID).
    once_done: Vec<(String, String, String)>,
    /// The state of the random generator, as of when computing the arguments of the current stop point began (rebuilding the
    /// arguments on load brings it back to the current state).
    rng: [u64; 4],
    /// The history of stop points (oldest first; up to the newest `history_limit` entries).
    history: Vec<SavedRecord>,
    /// The fingerprints of the stop points of the label of the saved position (empty in `state_key`). They find the stop
    /// point again when its stable ID is missing from the script.
    prints: Vec<LabelPrint>,
    /// The rule versions of the registered packages (`Package::RULES_VERSION`; in registration order; all of them, with or
    /// without state).
    rules: Vec<(String, u32)>,
    /// The parts of the call stack running the block of a label call (format version 16): `(entry, owner)`, where `entry`
    /// is an index of `frames` (or `frames.len()` for the current position) and `owner` the index of the frame of the
    /// label that wrote the block (its `locals` are used; the entry has none).
    blocks: Vec<(u32, u32)>,
    /// Saved while idle (format version 16): no position, no locals and no call stack.
    idle: bool,
    /// The stop point is inside a label the host started with `start_label` (format version 16).
    host_entry: bool,
    /// The seed that named random streams are made from when first used (format version 18).
    rng_seed: u64,
    /// The named random streams, in name order, as of the same moment as `rng` (format version 18).
    rng_streams: Vec<(String, [u64; 4])>,
}

/// The body of a save of the current format version.
fn body_bytes(bytes: &[u8]) -> Result<&[u8], LoadError> {
    unwrap(bytes, MAGIC, FORMAT_VERSION)
}

/// The frame whose locals the entry `i` of the call stack (`frames.len()` for the current position) uses: an entry
/// running a block uses the locals of the frame two below it (the call with the block, under the label that ran
/// `yield`), followed down while that one runs a block too.
pub(super) fn block_owner(in_block: impl Fn(usize) -> bool, mut i: usize) -> usize {
    while in_block(i) && i >= 2 {
        i -= 2;
    }
    i
}

/// The bytes that identify a state ([`Vm::state_key`]).
pub(crate) struct StateKey {
    /// The save without the history (and without the labels entered, when the script does not read them).
    pub save: Vec<u8>,
    /// The persistent data (all of it: it is also what is put back when the search returns to the state).
    pub persistent: Vec<u8>,
    /// The persistent data to compare, when it differs from `persistent` (without the passed stop points, when the script
    /// does not read them).
    pub persistent_cmp: Option<Vec<u8>>,
}

/// What of the state the script can read (the rest does not tell states apart).
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeyParts {
    /// The labels entered (`visited`).
    pub visited: bool,
    /// The passed stop points (`seen`).
    pub seen: bool,
}

impl<'a> Vm<'a> {
    /// Makes the bytes of a save at a stop point.
    ///
    /// Includes the position, `save var`s, local variables, the call stack, labels entered, `once` already chosen, the random
    /// generator and the history. `persistent var`s and passed stop points are not included ([`Vm::save_persistent`]).
    pub fn save(&self) -> Result<Vec<u8>, VmError> {
        let body = self.save_body(true)?;
        let body = postcard::to_stdvec(&body).expect("メモリへの直列化は失敗しない");
        Ok(wrap(MAGIC, FORMAT_VERSION, &body))
    }

    /// Hands the state at the current stop point over to a new program (`spec/host/04-save/`, 4.10).
    ///
    /// Works like saving and loading, but the persistent data is carried over from this VM, and a position that can only be
    /// resolved as the start of a label is an error. This VM is not changed.
    pub fn reload(&self, program: &'a Program) -> Result<(Vm<'a>, LoadReport), ReloadError> {
        self.reload_inner(ProgRef::Borrowed(program))
    }

    /// [`Vm::reload`] to a program shared through an `Arc` (the new VM holds it; see [`Vm::new_shared`]).
    pub fn reload_shared(
        &self,
        program: Arc<Program>,
    ) -> Result<(Vm<'a>, LoadReport), ReloadError> {
        self.reload_inner(ProgRef::Shared(program))
    }

    fn reload_inner(&self, program: ProgRef<'a>) -> Result<(Vm<'a>, LoadReport), ReloadError> {
        let bytes = self.save().map_err(|_| ReloadError::NotStopped)?;
        let mut cfg = self.cfg.clone();
        cfg.persistent = Some(self.save_persistent());
        let (vm, report) = Vm::load_inner(program, self.registry.clone(), cfg, &bytes)
            .map_err(ReloadError::Load)?;
        if report.resolved_by == ResolvedBy::LabelStart || !(vm.is_stopped() || vm.is_idle()) {
            return Err(ReloadError::PositionLost(report.resolved_by));
        }
        Ok((vm, report))
    }

    /// What identifies the state at a stop point: a save without the history, and the persistent data (`persistent var`s,
    /// host persistent variables, persistent slices, passed stop points). Two stop points with the same bytes behave the
    /// same from here on. Used by the exploration (`spec/host/08-test.md`).
    pub(crate) fn state_key(&self, parts: KeyParts) -> Result<StateKey, VmError> {
        let mut body = self.save_body(false)?;
        if !parts.visited {
            body.visited.clear();
        }
        Ok(StateKey {
            save: postcard::to_stdvec(&body).expect("メモリへの直列化は失敗しない"),
            persistent: self.persistent_bytes(false, true),
            persistent_cmp: (!parts.seen).then(|| self.persistent_bytes(false, false)),
        })
    }

    fn save_body(&self, with_history: bool) -> Result<SaveBody, VmError> {
        let idle = self.is_idle();
        let ordinal = match self.state {
            State::Stopped { ordinal } => ordinal,
            _ if idle => return self.idle_body(with_history),
            _ => return Err(self.misuse(VmErrorKind::NotStopped)),
        };
        let program = &self.program;
        let code = &program.labels[self.label];
        let stop = &code.stops[ordinal as usize];
        // The locals of a block's entries are kept by the topmost entry of the group; they are saved with the owner
        let n = self.frames.len();
        let in_block = |i: usize| {
            if i == n {
                self.in_block
            } else {
                self.frames[i].in_block
            }
        };
        let owner_of: Vec<usize> = (0..=n).map(|i| block_owner(in_block, i)).collect();
        let held = |owner: usize| -> &[Value] {
            let top = (0..=n)
                .rev()
                .find(|&i| owner_of[i] == owner)
                .unwrap_or(owner);
            if top == n {
                &self.locals
            } else {
                &self.frames[top].locals
            }
        };
        let blocks: Vec<(u32, u32)> = (0..=n)
            .filter(|&i| owner_of[i] != i)
            .map(|i| (i as u32, owner_of[i] as u32))
            .collect();
        let frames = self
            .frames
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let lc = &program.labels[f.label];
                // The instruction just before the return point is the `Call` instruction
                let site = lc
                    .calls
                    .iter()
                    .position(|c| c.pc as usize + 1 == f.ret_pc)
                    .unwrap_or(0);
                FrameBody {
                    position: Position {
                        module: program.modules[lc.module as usize].clone(),
                        label: lc.name.clone(),
                        id: None,
                        hash: lc.calls.get(site).map_or(0, |c| c.hash),
                        ordinal: site as u32,
                    },
                    calls: lc.calls.iter().map(|c| c.hash).collect(),
                    locals: if owner_of[i] == i {
                        save_locals(lc, held(i))
                    } else {
                        Vec::new()
                    },
                }
            })
            .collect();
        let mut body = SaveBody {
            schema_version: program.schema_version(),
            types: type_signatures(program),
            var_types: Vec::new(),
            position: Position {
                module: program.modules[code.module as usize].clone(),
                label: code.name.clone(),
                id: stop.id.clone(),
                hash: stop.hash,
                ordinal,
            },
            vars: Vec::new(),
            host_vars: Vec::new(),
            slices: match self.save_slices(false) {
                Ok(s) => s,
                Err(name) => return Err(self.misuse(VmErrorKind::SliceSerialize(name))),
            },
            locals: if self.in_block {
                Vec::new()
            } else {
                save_locals(code, held(n))
            },
            frames,
            visited: Vec::new(),
            once_done: Vec::new(),
            rng: self.args_rng.main.state(),
            history: if with_history {
                self.history()
                    .iter()
                    .map(|r| SavedRecord::from_record(r))
                    .collect()
            } else {
                Vec::new()
            },
            prints: if with_history {
                vec![LabelPrint {
                    module: program.modules[code.module as usize].clone(),
                    label: code.name.clone(),
                    stops: label_stops(code),
                }]
            } else {
                Vec::new()
            },
            rules: Vec::new(),
            blocks,
            idle: false,
            host_entry: self.host_entry,
            rng_seed: self.args_rng.seed(),
            rng_streams: self.args_rng.stream_states(),
        };
        self.fill_common(&mut body);
        Ok(body)
    }

    /// Fills in the parts of a save body that do not depend on the position: variables and their types, labels entered,
    /// `once` already chosen, and the rule versions of packages.
    fn fill_common(&self, body: &mut SaveBody) {
        let program = &self.program;
        let vars: Vec<(String, SavedValue)> = program
            .globals
            .iter()
            .zip(&self.globals)
            .filter(|(g, _)| !g.persistent)
            .map(|(g, v)| {
                (
                    global_name(program, g.module, &g.name),
                    SavedValue::from_value(v),
                )
            })
            .collect();
        let host_vars: Vec<(String, SavedValue)> = self
            .registry
            .vars()
            .iter()
            .zip(&self.host_vars)
            .filter(|(d, _)| d.kind == Kind::Save)
            .map(|(d, v)| (d.name.clone(), SavedValue::from_value(v)))
            .collect();
        let var_types = program
            .globals
            .iter()
            .filter(|g| !g.persistent)
            .map(|g| (global_name(program, g.module, &g.name), g.ty.name()))
            .chain(
                self.registry
                    .vars()
                    .iter()
                    .filter(|d| d.kind == Kind::Save)
                    .map(|d| (d.name.clone(), d.ty.name())),
            )
            .collect();
        body.vars = vars;
        body.host_vars = host_vars;
        body.var_types = var_types;
        body.visited = self
            .visited
            .iter()
            .map(|&l| {
                let lc = &program.labels[l as usize];
                (program.modules[lc.module as usize].clone(), lc.name.clone())
            })
            .collect();
        body.once_done = self
            .once_done
            .iter()
            .map(|(l, id)| {
                let lc = &program.labels[*l as usize];
                (
                    program.modules[lc.module as usize].clone(),
                    lc.name.clone(),
                    id.clone(),
                )
            })
            .collect();
        body.rules = self
            .registry
            .package_entries()
            .iter()
            .map(|e| (e.name.clone(), e.rules_version))
            .collect();
    }

    /// The body of a save taken while idle: the variables, package state, labels entered and random generator, without a
    /// position.
    fn idle_body(&self, with_history: bool) -> Result<SaveBody, VmError> {
        let program = &self.program;
        let mut body = SaveBody {
            schema_version: program.schema_version(),
            types: type_signatures(program),
            var_types: Vec::new(),
            position: Position {
                module: String::new(),
                label: String::new(),
                id: None,
                hash: 0,
                ordinal: 0,
            },
            vars: Vec::new(),
            host_vars: Vec::new(),
            slices: match self.save_slices(false) {
                Ok(s) => s,
                Err(name) => return Err(self.misuse(VmErrorKind::SliceSerialize(name))),
            },
            locals: Vec::new(),
            frames: Vec::new(),
            visited: Vec::new(),
            once_done: Vec::new(),
            rng: self.rng.main.state(),
            history: if with_history {
                self.history()
                    .iter()
                    .map(|r| SavedRecord::from_record(r))
                    .collect()
            } else {
                Vec::new()
            },
            prints: Vec::new(),
            rules: Vec::new(),
            blocks: Vec::new(),
            idle: true,
            host_entry: false,
            rng_seed: self.rng.seed(),
            rng_streams: self.rng.stream_states(),
        };
        self.fill_common(&mut body);
        Ok(body)
    }
}

/// Differences between the saved variables and the variables of the current scripts and registry.
struct VarChanges {
    added: Vec<String>,
    removed: Vec<String>,
    type_changed: Vec<String>,
}

/// Reads the bytes of a save. `Corrupt` if values (`NaN`, `±∞`, nesting that is too deep, sequences with the wrong number
/// of nodes are broken), the random generator or the history are broken.
/// The schema inside a save: its version, the type declarations, and the types of the script variables (without the
/// host-declared ones).
pub(crate) fn embedded_schema(
    bytes: &[u8],
) -> Result<super::save::persistent::Embedded, LoadError> {
    let body_bytes = body_bytes(bytes)?;
    let body: SaveBody = match postcard::from_bytes(body_bytes) {
        Ok(b) => b,
        Err(_) => return fail(LoadErrorKind::Corrupt),
    };
    if !schema::consistent(&body.var_types, &body.vars, &body.host_vars) {
        return fail(LoadErrorKind::Corrupt);
    }
    let mut var_types = body.var_types;
    var_types.truncate(body.vars.len());
    Ok(super::save::persistent::Embedded {
        version: body.schema_version,
        types: body.types,
        var_types,
    })
}

fn decode_save(bytes: &[u8]) -> Result<(SaveBody, RngSet, Vec<Arc<StopRecord>>), LoadError> {
    let body_bytes = body_bytes(bytes)?;
    let mut body: SaveBody = match postcard::from_bytes(body_bytes) {
        Ok(b) => b,
        Err(_) => return fail(LoadErrorKind::Corrupt),
    };
    if !schema::consistent(&body.var_types, &body.vars, &body.host_vars) {
        return fail(LoadErrorKind::Corrupt);
    }
    // Check that the values are not broken (`NaN`, `±∞`, nesting that is too deep, and sequences with the wrong number of
    // nodes are broken). `-0.0` is normalized to `0.0`.
    let all_values = body
        .vars
        .iter()
        .chain(body.host_vars.iter())
        .map(|(_, v)| v)
        .chain(body.locals.iter().map(|(_, _, v)| v))
        .chain(
            body.frames
                .iter()
                .flat_map(|f| f.locals.iter().map(|(_, _, v)| v)),
        );
    for v in all_values {
        if v.decode().is_none() {
            return fail(LoadErrorKind::Corrupt);
        }
    }
    let Some(rng) = RngSet::from_parts(body.rng, body.rng_seed, &body.rng_streams) else {
        return fail(LoadErrorKind::Corrupt);
    };
    let mut history = Vec::with_capacity(body.history.len());
    for r in std::mem::take(&mut body.history) {
        match r.into_record() {
            Some(r) => history.push(Arc::new(r)),
            None => return fail(LoadErrorKind::Corrupt),
        }
    }
    Ok((body, rng, history))
}
