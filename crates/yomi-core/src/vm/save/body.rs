//! The shape of a save: its record, bodies and the walks over their values.

use super::*;
use crate::base::record::record;

record! {
    /// One history entry.
    pub(super) struct SavedRecord {
        /// The label of the stop point (`module.label`; added in version 9).
        pub(super) label: Shared<str>,
        /// The kind of stop point (`StopKind`; `0` is an `@` command, `1` a plain line, `2` a quote line, `3` a choice; added in
        /// version 9).
        kind: u8,
        /// The content hash and the ordinal of the stop point (added in version 13; they find the stop point again to render
        /// bodies without a stable ID).
        hash: u64,
        ordinal: u32,
        pub(super) key: Option<Shared<str>>,
        command: Shared<str>,
        args: Vec<SavedValue>,
        values: Arc<[Vec<String>]>,
        /// The return value passed on resume (added in version 6).
        ret: Option<SavedValue>,
        /// The fiber that stopped (added in version 23).
        fiber: u32,
        /// The `#[history(local)]` label it was passed in: the flow and the depth of its call stack (added in version 40).
        local: Option<LocalScope>,
    }
}

impl SavedRecord {
    /// Makes a record for saving from a record of the stop point history.
    pub(super) fn from_record(r: &StopRecord) -> Self {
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
            fiber: r.fiber.get(),
            local: r.within.map(|(f, depth)| LocalScope {
                fiber: f.get(),
                depth,
            }),
        }
    }

    /// Turns a record for saving back into a history record. `None` if the kind value is invalid.
    pub(super) fn into_record(self) -> Option<StopRecord> {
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
                .collect::<Option<Arc<[_]>>>()?,
            values: self.values,
            ret: match self.ret {
                Some(r) => Some(r.decode()?),
                None => None,
            },
            fiber: crate::FiberId(self.fiber),
            within: (self.local).map(|l| (crate::FiberId(l.fiber), l.depth)),
        })
    }
}

impl SaveBody {
    /// Fits the `struct` and `enum` values to the current declarations (`spec/host/04-save/06-load.md`, "型の形の合わせ方").
    /// Returns the fitted types.
    pub(in crate::vm) fn fit(&mut self, program: &Program) -> Result<Vec<String>, LoadError> {
        let f = adapt::Fitting::new(&self.decls, &program.types, &Default::default(), &|f| {
            fn_name(program, f)
        });
        if f.is_empty() {
            return Ok(Vec::new());
        }
        if !self.each_value(&mut |v| f.fit(v)) {
            return fail(LoadErrorKind::Corrupt);
        }
        retype(program, &f, &mut self.types, &mut self.var_types);
        Ok(f.adapted.clone())
    }
}

record! {
    /// The position of a saved stop point (module, label, stable ID, position hash, ordinal within the label).
    pub(super) struct Position {
        pub(super) module: String,
        pub(super) label: String,
        pub(super) id: Option<String>,
        pub(super) hash: u64,
        pub(super) ordinal: u32,
    }
}

record! {
    /// One frame of the call stack. The position is the call line (the line with the `call`).
    pub(super) struct FrameBody {
        /// The position of the call line (`id` is the stable ID written on the `call`, if any).
        pub(super) position: Position,
        /// The hashes of all the `call` lines of the caller's label, in script order (matched against the current ones when the
        /// call line itself has changed).
        pub(super) calls: Vec<u64>,
        pub(super) locals: Vec<SavedLocal>,
        /// The number of the last fiber when the caller's label was entered.
        pub(super) from: u32,
    }
}

record! {
    /// A saved local variable.
    pub(in crate::vm) struct SavedLocal {
        pub slot: u32,
        pub name: String,
        /// The type when saved (an id of the type table of the save's schema).
        pub ty: u32,
        pub value: SavedValue,
    }
    added {
        /// Whether the variable held a value at the position (0: not known, 1: it did, 2: it did not).
        pub held: u8 = 0,
    }
}

record! {
    /// The `#[history(local)]` label a stop point was passed in: the flow and the depth of its call stack.
    pub(super) struct LocalScope {
        pub(super) fiber: u32,
        pub(super) depth: u32,
    }
}

record! {
    /// A part of the call stack that runs the block of a label call.
    pub(super) struct BlockEntry {
        /// An index of the frames (or their number for the position of the flow).
        pub(super) entry: u32,
        /// The index of the frame of the label that wrote the block (its `locals` are used; the entry has none).
        pub(super) owner: u32,
    }
}

record! {
    /// One state slice of a package (the core does not interpret its contents).
    #[derive(Clone)]
    pub(in crate::vm) struct SavedSlice {
        /// The name of the package.
        pub name: String,
        /// The version when saved (`Package::VERSION`, `PERSISTENT_VERSION`).
        pub version: u32,
        /// The bytes serialized with `postcard`.
        pub bytes: Vec<u8>,
    }
}

record! {
    /// What a stop point showed when saved: a load gives it again instead of computing it
    /// (`spec/host/04-save/06-load.md`, "停止点の引数を戻す").
    pub(super) struct Shown {
        /// The arguments before a text table replaces them.
        pub(super) args: Vec<SavedValue>,
        /// The values of `${expr}` for each body.
        pub(super) values: Vec<Vec<String>>,
        /// For a choice, the numbers of the listed options in the order written (empty otherwise).
        pub(super) options: Vec<u32>,
    }
    held {
        /// Only for arguments that cannot be computed again (a reload shows what the new scripts compute).
        pub(super) compute_first: bool,
    }
}

record! {
    /// The body of a save (position, type declarations, module variables, local variables, call stack, random generator,
    /// history, packages' state, and so on).
    pub(super) struct SaveBody {
        pub(super) position: Position,
        /// Module variables. Names are `module.variable`. In bytes, only the values, in the order of the table's variables
        /// (`host_vars` are appended before writing).
        pub(super) vars: NamedValues,
        /// Packages' state slices (in registration order; those whose `State` is `()` are not included).
        pub(super) slices: Vec<SavedSlice>,
        pub(super) locals: Vec<SavedLocal>,
        /// The call stack (the bottom is the first caller).
        pub(super) frames: Vec<FrameBody>,
        /// Labels entered (`module`, `label`).
        pub(super) visited: Vec<(String, String)>,
        /// `once` options already chosen (`module`, `label`, stable ID).
        pub(super) once_done: Vec<(String, String, String)>,
        /// The state of the random generator, as of when computing the arguments of the current stop point began (rebuilding the
        /// arguments on load brings it back to the current state).
        pub(super) rng: [u64; 4],
        /// The history of stop points (oldest first; up to the newest `history_limit` entries).
        pub(super) history: Vec<SavedRecord>,
        /// The fingerprints of the stop points of the label of the saved position (empty in `state_key`). They find the stop
        /// point again when its stable ID is missing from the script.
        pub(super) prints: Vec<LabelPrint>,
        /// The rule versions of the registered packages (`Package::RULES_VERSION`; in registration order; all of them, with or
        /// without state).
        pub(super) rules: Vec<(String, u32)>,
        /// The parts of the call stack running the block of a label call (format version 16): `(entry, owner)`, where `entry`
        /// is an index of `frames` (or `frames.len()` for the current position) and `owner` the index of the frame of the
        /// label that wrote the block (its `locals` are used; the entry has none).
        pub(super) blocks: Vec<BlockEntry>,
        /// Saved while idle (format version 16): no position, no locals and no call stack.
        pub(super) idle: bool,
        /// The stop point is inside a label the host started with `start_label` (format version 16).
        pub(super) host_entry: bool,
        /// The seed that named random streams are made from when first used (format version 18).
        pub(super) rng_seed: u64,
        /// The named random streams, in name order, as of the same moment as `rng` (format version 18).
        pub(super) rng_streams: Vec<(String, [u64; 4])>,
        /// When local variables hold iterators at the stop point: the checkpoint and the inputs since then (format
        /// version 21).
        pub(super) replay: Option<Box<replay::ReplayBody>>,
        /// The fibers (format version 23).
        pub(super) fibers: FibersBody,
    }
    added {
        /// What the stop point of `position` shows (`None` while idle, in `state_key`, and in saves of revision 1 or older).
        pub(super) shown: Option<Shown> = None,
    }
    held {
        /// The schema version of the scripts when saved (in the header).
        pub(super) schema_version: u32,
        /// The schema version of each package other than the root when saved (from the schema table).
        pub(super) package_versions: Vec<(String, u32)>,
        /// The `struct` and `enum` declarations when saved (type names and the shapes of declarations; read from the schema
        /// table). Compared with the scripts' declarations on load.
        pub(super) types: Vec<(String, String)>,
        /// The types of `vars` then `host_vars` (same names, same order), as type strings (read from the schema table).
        pub(super) var_types: Vec<(String, String)>,
        /// All the declarations of the schema table, to fit saved values to the current declarations.
        pub(super) decls: Vec<crate::value::TypeDecl>,
        /// The types of the local variables (read from the schema table).
        pub(super) local_tys: LocalTys,
        /// Host-declared variables (`Kind::Save`). Names are `package.variable`.
        pub(super) host_vars: Vec<(String, SavedValue)>,
    }
}

record! {
    /// How a fiber was started: its label and arguments.
    pub(super) struct RootBody {
        pub(super) module: String,
        pub(super) label: String,
        pub(super) args: Vec<SavedValue>,
    }
}

/// One item a fiber waits on in `select`, as stored in a save.
#[derive(Serialize, Deserialize)]
pub(in crate::vm) enum SavedSelectWait {
    Join(u32),
    Recv(u32),
    Send(u32, SavedValue),
    Disabled,
    Command(u32),
    JoinNext(Vec<u32>),
}

record! {
    /// A fiber other than the one of the save's position.
    pub(super) struct FlowBody {
        pub(super) id: u32,
        pub(super) root: Option<RootBody>,
        /// The fiber it waits for in `join` (`None`: stopped at the stop point of `position`, receiving, or selecting).
        pub(super) joining: Option<u32>,
        /// The channel it waits for in `recv`.
        pub(super) receiving: Option<u32>,
        /// The channel and value it waits to send in `send`.
        pub(super) sending: Option<(u32, SavedValue)>,
        /// The items it waits for in `select` (empty when not selecting).
        pub(super) selecting: Vec<SavedSelectWait>,
        /// Active `scope` blocks of this flow (child fiber IDs).
        pub(super) scopes: Vec<Vec<u32>>,
        pub(super) position: Position,
        pub(super) locals: Vec<SavedLocal>,
        pub(super) frames: Vec<FrameBody>,
        pub(super) blocks: Vec<BlockEntry>,
        /// The fingerprints of the stop points of its label (when stopped), or the hashes of its `calls` (when joining).
        pub(super) prints: Vec<LabelPrint>,
        pub(super) calls: Vec<u64>,
        /// Its random generator as of when computing the arguments of its stop point began.
        pub(super) rng: [u64; 4],
        pub(super) rng_streams: Vec<(String, [u64; 4])>,
        /// When it stopped (the order of the waiting stop points).
        pub(super) seq: u64,
        /// The fields of `Origin`.
        pub(super) origin: Option<SavedOrigin>,
        /// The number of the last fiber when its label was entered.
        pub(super) from: u32,
    }
    added {
        /// What its stop point shows (as `SaveBody::shown`; `None` when it does not wait at a stop point).
        pub(super) shown: Option<Shown> = None,
    }
}

record! {
    /// A saved [`Origin`](crate::vm::fiber::Origin).
    #[derive(Clone, Copy)]
    pub(super) struct SavedOrigin {
        pub(super) parent: u32,
        pub(super) via: u32,
        pub(super) spawner: u32,
    }
}

record! {
    /// An ended fiber.
    pub(super) struct EndedFiber {
        pub(super) fiber: u32,
        pub(super) end: SavedEnd,
    }
}

record! {
    /// What the host said a stop point has waited (`Vm::set_waited`).
    pub(super) struct Waited {
        pub(super) fiber: u32,
        /// The `seq` of the stop.
        pub(super) seq: u64,
        pub(super) time: core::time::Duration,
    }
}

/// The state of a random generator: the main stream and the named streams.
pub(super) type RngState = ([u64; 4], Vec<(String, [u64; 4])>);

/// A function called on a value with its type when the save holds it (local variables and the values in channels);
/// returning `false` stops.
pub(in crate::vm) type TypedEach<'a> =
    dyn FnMut(&mut SavedValue, Option<&crate::value::Ty>) -> bool + 'a;

/// The types of the saved local variables, by their ids in the save's type table.
pub(super) type LocalTys = alloc::collections::BTreeMap<u32, crate::value::Ty>;

pub(super) fn each_local(ls: &mut [SavedLocal], tys: &LocalTys, f: &mut TypedEach<'_>) -> bool {
    // Id 0 (`()`) is also written for types the table cannot hold; such values are treated as of an unknown type
    ls.iter_mut()
        .all(|l| f(&mut l.value, if l.ty == 0 { None } else { tys.get(&l.ty) }))
}

pub(super) fn each_frame(fs: &mut [FrameBody], tys: &LocalTys, f: &mut TypedEach<'_>) -> bool {
    fs.iter_mut().all(|fr| each_local(&mut fr.locals, tys, f))
}

pub(super) fn each_root(r: &mut Option<RootBody>, f: &mut TypedEach<'_>) -> bool {
    r.as_mut()
        .is_none_or(|r| r.args.iter_mut().all(|v| f(v, None)))
}

pub(super) fn each_shown(s: &mut Option<Shown>, f: &mut TypedEach<'_>) -> bool {
    s.as_mut()
        .is_none_or(|s| s.args.iter_mut().all(|v| f(v, None)))
}

impl SaveBody {
    /// Makes the load compute the arguments of the stop points, where they can be.
    pub(in crate::vm) fn compute_shown(&mut self) {
        let flows = self.fibers.flows.iter_mut().map(|f| &mut f.shown);
        for s in flows.chain([&mut self.shown]).flatten() {
            s.compute_first = true;
        }
    }

    /// Calls `f` on every value of the body, the checkpoint's included, until it returns `false`.
    pub(super) fn each_value(&mut self, f: &mut dyn FnMut(&mut SavedValue) -> bool) -> bool {
        self.vars
            .iter_mut()
            .chain(self.host_vars.iter_mut())
            .all(|(_, v)| f(v))
            && self.each_state_value(&mut |v, _| f(v))
    }

    /// Calls `f` on every value of the body outside the variables, with its type when the save holds it, until it
    /// returns `false`.
    pub(in crate::vm) fn each_state_value(&mut self, f: &mut TypedEach<'_>) -> bool {
        let tys = core::mem::take(&mut self.local_tys);
        let ok = each_local(&mut self.locals, &tys, f)
            && each_frame(&mut self.frames, &tys, f)
            && self.history.iter_mut().all(|r| {
                r.args.iter_mut().all(|v| f(v, None)) && r.ret.as_mut().is_none_or(|v| f(v, None))
            })
            && each_shown(&mut self.shown, f)
            && self.fibers.each_value(&tys, f)
            && self
                .replay
                .as_mut()
                .is_none_or(|r| r.each_value(&mut |v| f(v, None)));
        self.local_tys = tys;
        ok
    }

    /// Calls `f` on the type id of every saved local variable and channel (the checkpoint's not included).
    fn each_local_type(&self, f: &mut dyn FnMut(u32)) {
        let frames = |fs: &[FrameBody], f: &mut dyn FnMut(u32)| {
            for fr in fs {
                fr.locals.iter().for_each(|l| f(l.ty));
            }
        };
        self.locals.iter().for_each(|l| f(l.ty));
        frames(&self.frames, f);
        for x in &self.fibers.flows {
            x.locals.iter().for_each(|l| f(l.ty));
            frames(&x.frames, f);
        }
        self.fibers.channels.iter().for_each(|c| f(c.elem_ty));
    }

    /// Turns the body into its form in bytes: the host-declared variables after the module variables, and the nodes of
    /// `struct` and `enum` values into ids of `schema`. A value of a type the table does not have (only the history can
    /// have one, from before a load that changed the type) is written as `()`.
    pub(super) fn write_ids(&mut self, schema: &Schema) {
        self.prepare_vars();
        self.each_value(&mut |v| {
            if !schema.shapes.to_ids(v) {
                *v = SavedValue::from_value(&Value::Unit);
            }
            true
        });
    }

    pub(super) fn prepare_vars(&mut self) {
        let host = core::mem::take(&mut self.host_vars);
        self.vars.extend(host);
        if let Some(r) = &mut self.replay {
            r.prepare_vars();
        }
    }

    /// Turns a body read from bytes back into the form the core holds, with the schema read from the table. `false` if
    /// it does not fit the table.
    pub(super) fn read_ids(&mut self, schema_version: u32, schema: &Schema) -> bool {
        if !self.fill_schema(schema_version, schema) {
            return false;
        }
        self.each_value(&mut |v| schema.shapes.to_names(v))
    }

    pub(super) fn fill_schema(&mut self, schema_version: u32, schema: &Schema) -> bool {
        let vars = schema.table.vars();
        if vars.len() != self.vars.len() {
            return false;
        }
        self.schema_version = schema_version;
        self.package_versions = schema.table.packages().to_vec();
        let mut used = alloc::collections::BTreeSet::new();
        self.each_value(&mut |v| {
            table::used_ids(v, &mut used);
            true
        });
        self.types = schema.table.signatures(&used);
        self.decls = schema.table.decls();
        let mut ids = alloc::collections::BTreeSet::new();
        self.each_local_type(&mut |t| {
            ids.insert(t);
        });
        for id in ids {
            match schema.table.local_ty(id) {
                Some(t) => {
                    self.local_tys.insert(id, t);
                }
                None => return false,
            }
        }
        for c in self.fibers.channels.iter_mut().filter(|c| c.elem_ty != 0) {
            c.elem = self.local_tys.get(&c.elem_ty).cloned();
        }
        let values = core::mem::take(&mut self.vars).0;
        let mut script_types = Vec::new();
        let mut host_types = Vec::new();
        for ((name, ty, host), (_, v)) in vars.into_iter().zip(values) {
            let entry = (name.clone(), ty.name());
            if host {
                self.host_vars.push((name, v));
                host_types.push(entry);
            } else {
                self.vars.push((name, v));
                script_types.push(entry);
            }
        }
        script_types.extend(host_types);
        self.var_types = script_types;
        match &mut self.replay {
            Some(r) => r.fill_schema(schema_version, schema),
            None => true,
        }
    }
}

impl FibersBody {
    fn each_value(&mut self, tys: &LocalTys, f: &mut TypedEach<'_>) -> bool {
        each_root(&mut self.cur_root, f)
            && self.flows.iter_mut().all(|x| {
                each_root(&mut x.root, f)
                    && each_shown(&mut x.shown, f)
                    && each_local(&mut x.locals, tys, f)
                    && each_frame(&mut x.frames, tys, f)
                    && x.sending.as_mut().is_none_or(|(_, v)| f(v, None))
                    && x.selecting.iter_mut().all(|w| match w {
                        SavedSelectWait::Send(_, v) => f(v, None),
                        _ => true,
                    })
            })
            && self.ends.iter_mut().all(|e| match &mut e.end {
                SavedEnd::Returned(v) => f(v, None),
                SavedEnd::Cancelled | SavedEnd::Failed(_) => true,
            })
            && self.channels.iter_mut().all(|c| {
                let ChannelBody { queue, elem, .. } = c;
                queue.iter_mut().all(|v| f(v, elem.as_ref()))
            })
    }
}

impl SaveBody {
    /// What the host recorded as the wait of fiber `fiber`'s stop point (zero when not recorded).
    pub(in crate::vm) fn waited_of(&self, fiber: u32) -> core::time::Duration {
        self.fibers
            .waited
            .iter()
            .find(|w| w.fiber == fiber)
            .map_or(core::time::Duration::ZERO, |w| w.time)
    }
}

/// How an ended fiber ended.
#[derive(Serialize, Deserialize)]
pub(super) enum SavedEnd {
    Returned(SavedValue),
    Cancelled,
    /// The code of the runtime error.
    Failed(Shared<str>),
}

record! {
    /// The fibers of a save.
    #[derive(Default)]
    pub(super) struct FibersBody {
        /// The fiber of the save's position.
        pub(super) cur: u32,
        pub(super) cur_root: Option<RootBody>,
        pub(super) cur_seq: u64,
        /// The other live fibers, by number.
        pub(super) flows: Vec<FlowBody>,
        /// Ended fibers whose handles are held, with how they ended.
        pub(super) ends: Vec<EndedFiber>,
        pub(super) last: u32,
        pub(super) seq: u64,
        /// The random generator as of now, when it is not as it was before computing the arguments of the save's stop point.
        pub(super) rng_now: Option<RngState>,
        pub(super) waited: Vec<Waited>,
        /// The channels whose handles are held (format version 24).
        pub(super) channels: Vec<ChannelBody>,
        pub(super) last_channel: u32,
        /// Active `scope` blocks of the `cur` flow (child fiber IDs).
        pub(super) cur_scopes: Vec<Vec<u32>>,
        /// `FlowBody::origin` and `FlowBody::from` of the `cur` flow.
        pub(super) cur_origin: Option<SavedOrigin>,
        pub(super) cur_from: u32,
    }
}

impl FibersBody {
    /// Whether the numbers can come from a run: the counters numbered every fiber and channel once, and a fiber has a
    /// larger number than those it comes from (so that no fiber comes from itself).
    pub(super) fn consistent(&self) -> bool {
        fn once(ids: impl Iterator<Item = u32>, last: u32) -> bool {
            let mut met = alloc::collections::BTreeSet::new();
            ids.into_iter().all(|id| id <= last && met.insert(id))
        }
        let started = |id: u32, origin: Option<SavedOrigin>, scopes: &[Vec<u32>]| {
            origin.is_none_or(|o| {
                o.parent < o.via && o.via <= id && o.parent <= o.spawner && o.spawner < id
            }) && scopes.iter().flatten().all(|child| *child > id)
        };
        let flows = || self.flows.iter().map(|f| (f.id, f.seq));
        self.last < crate::FiberId::UNSET.get()
            && self.cur_seq <= self.seq
            && flows().all(|(_, seq)| seq <= self.seq)
            && once(flows().map(|(id, _)| id).chain([self.cur]), self.last)
            // A fiber that cancelled itself is among the ended ones while its `defer`s run
            && once(self.ends.iter().map(|e| e.fiber), self.last)
            && once(self.channels.iter().map(|c| c.id), self.last_channel)
            && started(self.cur, self.cur_origin, &self.cur_scopes)
            && (self.flows.iter()).all(|f| started(f.id, f.origin, &f.scopes))
    }
}

record! {
    /// A channel: the values not received yet, oldest first.
    pub(super) struct ChannelBody {
        pub(super) id: u32,
        pub(super) queue: Vec<SavedValue>,
        pub(super) closed: bool,
        pub(super) capacity: Option<u32>,
        pub(super) broadcast: bool,
        pub(super) subscribers: Vec<u32>,
        /// The type of the values (an id of the type table; 0 when the table does not have it).
        pub(super) elem_ty: u32,
        pub(super) lagged: u64,
    }
    held {
        /// `elem_ty`, read from the table.
        pub(super) elem: Option<crate::value::Ty>,
    }
}

/// The parts of a flow's position in a save.
pub(super) struct FlowParts {
    pub(super) position: Position,
    pub(super) locals: Vec<SavedLocal>,
    pub(super) frames: Vec<FrameBody>,
    pub(super) blocks: Vec<BlockEntry>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flow 2, started by the main flow, at the save's position. It made channel 1 and started 3, and 1 ended.
    fn body() -> FibersBody {
        FibersBody {
            cur: 2,
            cur_seq: 5,
            cur_origin: origin(0, 2, 0),
            cur_scopes: vec![vec![3]],
            ends: vec![ended(1)],
            channels: vec![channel(1)],
            last: 3,
            last_channel: 1,
            seq: 5,
            ..FibersBody::default()
        }
    }

    fn origin(parent: u32, via: u32, spawner: u32) -> Option<SavedOrigin> {
        Some(SavedOrigin {
            parent,
            via,
            spawner,
        })
    }

    fn ended(fiber: u32) -> EndedFiber {
        EndedFiber {
            fiber,
            end: SavedEnd::Cancelled,
        }
    }

    fn channel(id: u32) -> ChannelBody {
        ChannelBody {
            id,
            queue: Vec::new(),
            closed: false,
            capacity: None,
            broadcast: false,
            subscribers: Vec::new(),
            elem_ty: 0,
            lagged: 0,
            elem: None,
        }
    }

    #[test]
    fn numbers_that_no_run_gives_are_not_consistent() {
        assert!(FibersBody::default().consistent());
        assert!(body().consistent());
        let mut cancelled_itself = body();
        cancelled_itself.ends.push(ended(2));
        assert!(cancelled_itself.consistent());
        let broken: [fn(&mut FibersBody); 11] = [
            |b| b.last = 1,
            |b| b.last = u32::MAX,
            |b| b.last_channel = 0,
            |b| b.seq = 4,
            |b| b.ends.push(ended(1)),
            |b| b.ends.push(ended(4)),
            |b| b.channels.push(channel(1)),
            |b| b.cur_origin = origin(2, 2, 0),
            |b| b.cur_origin = origin(0, 3, 0),
            |b| b.cur_origin = origin(0, 2, 2),
            |b| b.cur_scopes = vec![vec![2]],
        ];
        for (i, change) in broken.into_iter().enumerate() {
            let mut b = body();
            change(&mut b);
            assert!(!b.consistent(), "{i}");
        }
    }
}
