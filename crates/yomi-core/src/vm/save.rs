//! Saving and loading (position, variables, call stack, labels entered, `once` already chosen, random generator, history,
//! packages' state slices, host-declared variables; `persistent var`s, passed stop points and persistent slices are
//! persistent data in a separate byte string).

use crate::prelude::*;
use crate::value::saved::Code;

mod errors;
pub use errors::*;
mod fibers;
pub use fibers::FiberLoad;
mod load;

pub(crate) mod persistent;
pub(super) mod slices;
pub(super) mod snapshot;

pub(crate) mod adapt;
pub(in crate::vm) mod container;
pub(in crate::vm) mod convert;
pub(super) mod migrate;
pub(in crate::vm) mod prints;
mod rename;
pub(super) mod replay;
mod resolve;
mod schema;

use crate::value::schema as table;
pub(crate) use crate::value::schema::{Schema, Schemas};
#[cfg(test)]
pub(crate) use container::reseal;
pub use container::{DataKind, SaveHeader};
pub(crate) use container::{read as read_container, write as write_container};
pub(super) use migrate::{
    SavedVersions, apply_packages as apply_migrations, check_package_versions, migrated_types,
};
use prints::{LabelPrint, label_stops};
pub(super) use resolve::find_label;
use resolve::*;
pub use schema::SchemaDiff;
pub(super) use schema::{
    check_version as check_schema_version, consistent as schema_consistent, script_var_diffs,
};

#[cfg(test)]
pub(super) use crate::value::saved::SavedNode;
pub(crate) use crate::value::saved::SavedValue;

use alloc::sync::Arc;

use serde::{Deserialize, Serialize};

use super::save::persistent::PersistentReport;
use super::{
    Frame, Inner, LoadPolicy, Rebuilt, State, StopRecord, Vm, VmConfig, VmError, VmErrorKind,
    Yield, default_locals,
};
use crate::base::rng::RngSet;
use crate::host::registry::{Kind, RegRef, Registry};
use crate::program::{LabelCode, ProgRef, Program, StopInfo, StopKind};
use crate::value::Value;
use crate::vm::fiber::End;

mod body;
#[cfg(feature = "dev")]
mod numbers;
#[cfg(feature = "dev")]
pub(crate) use numbers::FiberNumbers;
mod write;
pub(in crate::vm) use body::*;

/// The format of saves. They can be read from version 41.
const FORMAT: convert::Format =
    convert::Format::new(b"YOMS", FORMAT_VERSION, REVISION, 41, convert::SAVE_STEPS);

/// The format version: raised only when the layout or the meaning changes in a way that the rules of the records
/// (`record.rs`) and the enums (new variants at the end) cannot express, together with a step in `convert.rs`.
///
/// `persistent var`s, passed stop points and persistent slices are not included (they are persistent data; `YOMP`).
pub(super) const FORMAT_VERSION: u16 = 41;

/// The revision of the format version: raised by one in the first change after a release that adds a field to a record or
/// a variant to an enum. Bytes of an older revision are read with the values the added fields have when missing, and those
/// of a newer one are refused. 0 again when the format version is raised.
pub(super) const REVISION: u8 = 2;

/// The list of shapes of type declarations (`name`, `signature`) reachable from the types of the saved variables
/// (`roots`). Put into saves and persistent data. Types no saved variable can hold are left out, so the size does not
/// grow with every type the host registers.
pub(super) fn type_signatures<'t>(
    program: &Program,
    roots: impl IntoIterator<Item = &'t crate::value::Ty>,
) -> Vec<(String, String)> {
    let mut pending: Vec<&str> = Vec::new();
    for ty in roots {
        ty.collect_user(&mut pending);
    }
    let mut reached: alloc::collections::BTreeSet<&str> = alloc::collections::BTreeSet::new();
    while let Some(name) = pending.pop() {
        if !reached.insert(name) {
            continue;
        }
        if let Some(t) = crate::value::find_type(&program.types, name) {
            pending.extend(t.used_types());
        }
    }
    program
        .types
        .iter()
        // The built-in types (`Ordering`; without a module) are the same in every program
        .filter(|t| {
            t.name.contains(crate::base::ident::PATH_SEP) && reached.contains(t.name.as_ref())
        })
        .map(|t| (t.name.to_string(), t.signature()))
        .collect()
}

/// Puts the current names and shapes of the fitted types into the saved declarations `types` and the variable types
/// `var_types`, so that they compare equal to the scripts'.
pub(super) fn retype(
    program: &Program,
    f: &adapt::Fitting,
    types: &mut [(String, String)],
    var_types: &mut [(String, String)],
) {
    for (name, sig) in types.iter_mut() {
        if let Some((_, to)) = f.renamed.iter().find(|(from, _)| from == name) {
            *name = to.clone();
        }
        if f.adapted.contains(name)
            && let Some(t) = crate::value::find_type(&program.types, name)
        {
            *sig = t.signature();
        }
    }
    for (_, ty) in var_types.iter_mut() {
        *ty = f.rename_in(ty);
    }
}

/// A tool that checks whether saved values can be accepted for the types of the current scripts. Types whose saved
/// declaration differs from the current one (and types containing them) are not accepted, even if the values fit
/// structurally.
pub(super) struct Compat<'p> {
    /// The names of types whose declarations changed (including types that contain changed types).
    pub changed: alloc::collections::BTreeSet<String>,
    handles: Handles<'p>,
}

/// What the handles of a save can be: the types their flows return and their channels carry, as far as the save and the
/// current scripts tell.
#[derive(Clone, Copy)]
pub(super) struct Handles<'p> {
    program: &'p Program,
    fibers: Option<&'p FibersBody>,
}

impl<'p> Handles<'p> {
    /// How deep the results of ended flows are followed (a result can hold the handle of another ended flow).
    const DEPTH: u32 = 8;

    fn new(program: &'p Program, fibers: Option<&'p FibersBody>) -> Self {
        Self { program, fibers }
    }

    /// Whether `v` can be of type `ty`, with the handles in it.
    pub(super) fn fits(&self, v: &Value, ty: &crate::value::Ty) -> bool {
        self.fits_at(v, ty, 0)
    }

    fn fits_at(&self, v: &Value, ty: &crate::value::Ty, depth: u32) -> bool {
        self.program.fits_with(v, ty, &|h, t| {
            depth > Self::DEPTH || self.handle_ok(h, t, depth)
        })
    }

    fn handle_ok(&self, handle: &Value, ty: &crate::value::Ty, depth: u32) -> bool {
        let Some(b) = self.fibers else {
            return true;
        };
        match handle {
            Value::Sender(c) | Value::Receiver(c) => {
                let Some(ch) = b.channels.iter().find(|ch| ch.id == c.get()) else {
                    return true;
                };
                // A channel with a function value whose `fn` is gone cannot be restored. The values tell the type when the
                // save does not
                let known = ch.elem.as_ref();
                known.is_none_or(|t| t == ty)
                    && ch.queue.iter().all(|v| {
                        named_value(self.program, v)
                            .is_some_and(|v| known.is_some() || self.fits_at(&v, ty, depth + 1))
                    })
            }
            // `Fiber::parent()` and `Fiber::current()` give `Fiber<()>` whatever the flow returns
            Value::Fiber(_) if *ty == crate::value::Ty::Unit => true,
            Value::Fiber(id) => {
                let id = id.get();
                if let Some(ended) = b.ends.iter().find(|e| e.fiber == id) {
                    return match &ended.end {
                        // (without its value, it counts as cancelled)
                        SavedEnd::Returned(v) => named_value(self.program, v)
                            .is_none_or(|v| self.fits_at(&v, ty, depth + 1)),
                        SavedEnd::Cancelled | SavedEnd::Failed(_) => true,
                    };
                }
                let root = if id == b.cur {
                    b.cur_root.as_ref()
                } else {
                    b.flows
                        .iter()
                        .find(|f| f.id == id)
                        .and_then(|f| f.root.as_ref())
                };
                root.and_then(|r| find_label(self.program, &r.module, &r.label))
                    .is_none_or(|l| {
                        let ret = self.program.labels[l].ret.as_ref();
                        ret.unwrap_or(&crate::value::Ty::Unit) == ty
                    })
            }
            _ => true,
        }
    }
}

impl<'p> Compat<'p> {
    /// `saved` are the saved type declarations ([`type_signatures`]).
    pub(super) fn new(
        program: &'p Program,
        saved: &[(String, String)],
        handles: Handles<'p>,
    ) -> Self {
        let mut changed: alloc::collections::BTreeSet<String> = program
            .types
            .iter()
            .filter(|t| {
                saved
                    .iter()
                    .any(|(n, sig)| t.is_or_was(n) && *sig != t.signature())
            })
            .map(|t| t.name.to_string())
            .collect();
        // Types that contain changed types are also treated as changed
        loop {
            let before = changed.len();
            for t in &program.types {
                if !changed.contains(&*t.name)
                    && t.used_types().iter().any(|u| changed.contains(*u))
                {
                    changed.insert(t.name.to_string());
                }
            }
            if changed.len() == before {
                break;
            }
        }
        Self { changed, handles }
    }

    /// Whether the value can be accepted as type `ty`.
    pub(super) fn ok(&self, v: &Value, ty: &crate::value::Ty) -> bool {
        !self.is_changed(ty) && self.handles.fits(v, ty)
    }

    /// [`Compat::ok`] for a local variable, which has no value of its type before its declaration runs when the type has no
    /// default value (`dyn`, and handles of fibers and channels, saved as `()`).
    pub(super) fn local_ok(&self, v: &Value, ty: &crate::value::Ty) -> bool {
        self.ok(v, ty)
            || (*v == Value::Unit && ty.holds_handle(&self.handles.program.types))
            || (!self.is_changed(ty) && *v == self.handles.program.default_value(ty))
    }

    fn is_changed(&self, ty: &crate::value::Ty) -> bool {
        let mut used = Vec::new();
        ty.collect_user(&mut used);
        used.iter().any(|n| self.changed.contains(*n))
    }
}

/// Variables (name and value), written as their values only: the names and types are in the schema table, in the same order.
#[derive(Default)]
pub(super) struct NamedValues(pub Vec<(String, SavedValue)>);

impl core::ops::Deref for NamedValues {
    type Target = Vec<(String, SavedValue)>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for NamedValues {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Serialize for NamedValues {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(self.0.iter().map(|(_, v)| v))
    }
}

impl<'de> Deserialize<'de> for NamedValues {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let values: Vec<SavedValue> = Deserialize::deserialize(d)?;
        Ok(Self(
            values.into_iter().map(|v| (String::new(), v)).collect(),
        ))
    }
}

/// The schema of the saves (or, with `persistent`, the persistent data) of `program` with the host-declared variables of
/// `registry`.
pub(crate) fn make_schema(program: &Program, registry: &Registry, persistent: bool) -> Schema {
    let kind = if persistent {
        Kind::Persistent
    } else {
        Kind::Save
    };
    let globals: Vec<_> = program
        .globals
        .iter()
        .filter(|g| g.persistent == persistent)
        .collect();
    let names: Vec<String> = globals
        .iter()
        .map(|g| global_name(program, g.module, &g.name))
        .collect();
    let mut vars: Vec<table::VarEntry<'_>> = globals
        .iter()
        .zip(&names)
        .map(|(g, name)| table::VarEntry {
            name,
            ty: &g.ty,
            host: false,
        })
        .collect();
    vars.extend(
        registry
            .vars()
            .iter()
            .filter(|d| d.kind == kind)
            .map(|d| table::VarEntry {
                name: &d.name,
                ty: &d.ty,
                host: true,
            }),
    );
    let locals: Vec<&crate::value::Ty> = if persistent {
        Vec::new()
    } else {
        program
            .labels
            .iter()
            .flat_map(|l| l.locals.iter().map(|x| &x.ty))
            .collect()
    };
    Schema::new(
        &program.types,
        registry.types().len(),
        &vars,
        &locals,
        &program.package_schema_versions(),
    )
}

/// The schemas of the saves and persistent data of `program` with the host-declared variables of `registry`.
pub(crate) fn make_schemas(program: &Program, registry: &Registry) -> Schemas {
    Schemas {
        save: Some(make_schema(program, registry, false)),
        persistent: Some(make_schema(program, registry, true)),
    }
}

/// The schema of a byte string: the current program's when the table is the same, otherwise the table read.
fn read_schema<'s>(
    current: Option<&'s Schema>,
    body: &convert::Stored<'_>,
) -> Result<alloc::borrow::Cow<'s, Schema>, LoadError> {
    if let Some(s) = current.filter(|s| s.hash == body.schema_hash && s.bytes == *body.schema) {
        return Ok(alloc::borrow::Cow::Borrowed(s));
    }
    match table::SchemaTable::read(&body.schema) {
        Some(mut t) => {
            if let Some(s) = current {
                t.follow_traits(&s.table);
            }
            Ok(alloc::borrow::Cow::Owned(Schema::read(t, body.schema_hash)))
        }
        None => fail(LoadErrorKind::Corrupt),
    }
}

/// A saved [`Origin`](crate::vm::fiber::Origin).
fn origin(o: Option<crate::vm::fiber::Origin>) -> Option<SavedOrigin> {
    o.map(|o| SavedOrigin {
        parent: o.parent.get(),
        via: o.via.get(),
        spawner: o.spawner.get(),
    })
}

/// The call site whose `Call` returns to `ret_pc`.
fn call_site(lc: &LabelCode, ret_pc: usize) -> Option<usize> {
    lc.calls.iter().position(|c| c.pc as usize + 1 == ret_pc)
}

/// The position of the call (or `join`) just before `ret_pc`.
fn call_position(program: &Program, lc: &LabelCode, ret_pc: usize) -> Position {
    let site = call_site(lc, ret_pc).unwrap_or(0);
    Position {
        module: program.modules[lc.module as usize].clone(),
        label: lc.name.clone(),
        id: lc.calls.get(site).and_then(|c| c.id.clone()),
        hash: lc.calls.get(site).map_or(0, |c| c.hash),
        ordinal: site as u32,
    }
}

/// The value of a saved variable, with the function values it holds (`()` if one of them names no `fn` of the scripts).
pub(super) fn global_value(program: &Program, v: &SavedValue, ty: &crate::value::Ty) -> Value {
    typed_value(program, v, ty).unwrap_or(Value::Unit)
}

/// [`named_value`] of a value whose type in the program is `ty`.
pub(super) fn typed_value(
    program: &Program,
    v: &SavedValue,
    ty: &crate::value::Ty,
) -> Option<Value> {
    Some(program.with_tables(named_value(program, v)?, ty))
}

/// The value of a saved variable, with the function values it holds. `None` if one of them names no `fn` of the scripts.
pub(super) fn named_value(program: &Program, v: &SavedValue) -> Option<Value> {
    let find = |key: Code<&str>, captures: &[Value]| resolve::find_fn(program, key, captures);
    match resolve::with_super_methods(program, v) {
        Some(v) => v.decode_named(&find),
        None => v.decode_named(&find),
    }
}

/// A value saved with its function values named by their `fn`s (unit when one cannot be named).
pub(super) fn saved_named(program: &Program, v: &Value) -> SavedValue {
    let name = |f: Code<u32>| fn_name(program, f);
    if crate::value::saved::nameable(v, &name) {
        SavedValue::from_value_named(v, &name)
    } else {
        SavedValue::from_value(&Value::Unit)
    }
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

#[cfg(feature = "dev")]
/// The bytes that identify a state ([`Vm::state_key`]).
pub(crate) struct StateKey {
    /// The save without the history (and without the labels entered, when the script does not read them).
    pub save: Vec<u8>,
    /// The persistent data (all of it: it is also what is put back when the search returns to the state).
    pub persistent: Vec<u8>,
    /// The persistent data to compare, when it differs from `persistent` (without the passed stop points, when the script
    /// does not read them).
    pub persistent_cmp: Option<Vec<u8>>,
    /// The numbers of the fibers, which `save` does not tell.
    pub fibers: FiberNumbers,
}

#[cfg(feature = "dev")]
/// What of the state the script can read (the rest does not tell states apart).
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeyParts {
    /// The labels entered (`visited`).
    pub visited: bool,
    /// The passed stop points (`seen`).
    pub seen: bool,
    /// The order in which the flows stopped.
    pub order: bool,
}

impl<'a> Vm<'a> {
    /// Makes the bytes of a save at a stop point.
    ///
    /// Includes the position, `save var`s, local variables, the call stack, labels entered, `once` already chosen, the random
    /// generator and the history. `persistent var`s and passed stop points are not included ([`Vm::save_persistent`]).
    ///
    /// # Errors
    ///
    /// `NotStopped` when neither stopped nor idle, `SliceSerialize` when a state slice cannot be serialized, and
    /// `SaveTooLarge` when the schema table or the payload is 4 GiB or more.
    pub fn save(&self) -> Result<Vec<u8>, VmError> {
        let mut body = self.save_body(true)?;
        let schema = self.schema(false);
        body.write_ids(&schema);
        let payload = postcard::to_allocvec(&body).expect("メモリへの直列化は失敗しない");
        write_container(
            &FORMAT,
            body.schema_version,
            schema.hash,
            &schema.bytes,
            &payload,
        )
        .ok_or_else(|| self.misuse(VmErrorKind::SaveTooLarge))
    }

    /// The schema of this VM's saves (or persistent data): the program's, unless the registry has other host-declared
    /// variables than the one the program was compiled with.
    pub(in crate::vm) fn schema(&self, persistent: bool) -> alloc::borrow::Cow<'_, Schema> {
        let kind = if persistent {
            Kind::Persistent
        } else {
            Kind::Save
        };
        let own = if persistent {
            self.program.schemas.persistent.as_ref()
        } else {
            self.program.schemas.save.as_ref()
        };
        if let Some(s) = own {
            let mut host = self.registry.vars().iter().filter(|d| d.kind == kind);
            let same = s
                .host_vars
                .iter()
                .all(|(n, t)| host.next().is_some_and(|d| d.name == *n && d.ty == *t))
                && host.next().is_none();
            if same {
                return alloc::borrow::Cow::Borrowed(s);
            }
        }
        alloc::borrow::Cow::Owned(make_schema(&self.program, &self.registry, persistent))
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
        self.reload_inner(ProgRef::shared(program))
    }

    /// When [`Vm::reload`] to `program` returns [`ReloadError::PositionLost`], the local variables that are used after the stop
    /// point and have no value to go on with (`module::label::variable`; the `locals` of [`LoadError`]). Empty when the
    /// position is kept or lost for another reason.
    ///
    /// Loads the state again, so call it only after a failure.
    pub fn reload_lost_locals(&self, program: &Program) -> Vec<String> {
        let mut cfg = self.cfg.clone();
        cfg.load_policy = LoadPolicy::Strict;
        let (Ok(bytes), Ok(persistent)) = (self.save(), self.save_persistent()) else {
            return Vec::new();
        };
        cfg.persistent = Some(persistent);
        let program = ProgRef::Borrowed(program);
        match Vm::load_inner(program, self.registry.clone(), cfg, &bytes, true) {
            Ok(_) => Vec::new(),
            Err(e) => e.locals,
        }
    }

    fn reload_inner(&self, program: ProgRef<'a>) -> Result<(Vm<'a>, LoadReport), ReloadError> {
        let bytes = self.save().map_err(|_| ReloadError::NotStopped)?;
        let mut cfg = self.cfg.clone();
        cfg.persistent = Some(
            self.save_persistent()
                .map_err(|_| ReloadError::NotStopped)?,
        );
        let (mut vm, report) = Vm::load_inner(program, self.registry.clone(), cfg, &bytes, true)
            .map_err(|e| match e.kind {
                LoadErrorKind::PositionLost(_) => ReloadError::PositionLost(ResolvedBy::LabelStart),
                _ => ReloadError::Load(e),
            })?;
        let fell_back = matches!(report.replay, Some(ReplayResult::Checkpoint { .. }));
        let flow_lost = report
            .fibers
            .iter()
            .any(|(_, load)| !matches!(load, FiberLoad::Resolved(_)));
        if report.resolved_by == ResolvedBy::LabelStart
            || fell_back
            || flow_lost
            || !(vm.is_stopped() || vm.is_idle())
        {
            return Err(ReloadError::PositionLost(report.resolved_by));
        }
        // The snapshots of the host stay usable when the program keeps its shape
        vm.leaves = self.leaves.clone();
        vm.keep_read(self);
        Ok((vm, report))
    }

    /// Answers [`Vm::is_read`] of each flow as `before`, the VM this one was reloaded from, does: the persistent data
    /// has the stop points where the flows wait, as they were entered.
    fn keep_read(&mut self, before: &Vm<'_>) {
        for fiber in self.fibers() {
            if let (Ok(read), Ok((label, stop))) =
                (before.is_read_of(fiber), self.fiber_stop_at(fiber))
            {
                let entry = Some((label, stop, read));
                if fiber == self.fibers.cur {
                    self.entry = entry;
                } else if let Some(f) = self.fibers.parked.iter_mut().find(|f| f.id == fiber) {
                    f.entry = entry;
                }
            }
        }
    }

    #[cfg(feature = "dev")]
    /// What identifies the state at a stop point: a save without the history, and the persistent data (`persistent var`s,
    /// host persistent variables, persistent slices, passed stop points). Two stop points with the same bytes behave the
    /// same from here on. Used by the exploration (`spec/host/08-test.md`).
    pub(crate) fn state_key(&self, parts: KeyParts) -> Result<StateKey, VmError> {
        let mut body = self.save_body(false)?;
        if !parts.visited {
            body.visited.clear();
        }
        // Only the order in which the flows stopped tells states apart, not when
        let f = &mut body.fibers;
        let mut seqs: Vec<u64> = f.flows.iter().map(|x| x.seq).chain([f.cur_seq]).collect();
        seqs.sort_unstable();
        if !parts.order {
            seqs.clear();
        }
        let rank = |s: u64| seqs.partition_point(|&x| x < s) as u64;
        f.waited.retain(|w| !w.time.is_zero());
        f.waited.sort_unstable_by_key(|w| w.fiber);
        for w in &mut f.waited {
            w.seq = rank(w.seq);
        }
        f.cur_seq = rank(f.cur_seq);
        for x in &mut f.flows {
            x.seq = rank(x.seq);
        }
        f.seq = 0;
        let fibers = body.compact_numbers();
        body.prepare_vars();
        Ok(StateKey {
            save: postcard::to_allocvec(&body).expect("メモリへの直列化は失敗しない"),
            persistent: self.persistent_bytes(false, true)?,
            persistent_cmp: match parts.seen {
                true => None,
                false => Some(self.persistent_bytes(false, false)?),
            },
            fibers,
        })
    }
}

/// Differences between the saved variables and the variables of the current scripts and registry.
struct VarChanges {
    added: Vec<String>,
    removed: Vec<String>,
    type_changed: Vec<String>,
}

#[cfg(feature = "dev")]
/// The schema inside a save: its version, the type declarations, and the types of the script variables (without the
/// host-declared ones).
pub(crate) fn embedded_schema(
    bytes: &[u8],
) -> Result<super::save::persistent::Embedded, LoadError> {
    let parts = read_container(bytes, &FORMAT)?;
    let schema = read_schema(None, &parts.body)?;
    Ok(super::save::persistent::Embedded::of(
        parts.schema_version,
        &schema,
    ))
}

/// Reads the bytes of a save: the container, the schema table, the schema version (against `program`, when given) and
/// the payload.
/// `Corrupt` if the table or the payload is broken, or values (`NaN`, `±∞`, nesting that is too deep, sequences with the
/// wrong number of nodes are broken), the random generator or the history are.
fn decode_save(
    bytes: &[u8],
    program: Option<&Program>,
) -> Result<(SaveBody, RngSet, Vec<Arc<StopRecord>>), LoadError> {
    let parts = read_container(bytes, &FORMAT)?;
    let current = program.and_then(|p| p.schemas.save.as_ref());
    let schema = read_schema(current, &parts.body)?;
    if let Some(program) = program {
        schema::check_version(program, parts.schema_version)?;
    }
    let mut body: SaveBody = match postcard::from_bytes(&parts.body.payload) {
        Ok(b) => b,
        Err(_) => return fail(LoadErrorKind::Corrupt),
    };
    if !body.read_ids(parts.schema_version, &schema) {
        return fail(LoadErrorKind::Corrupt);
    }
    if let Some(program) = program {
        let versions = SavedVersions {
            root: body.schema_version,
            packages: &body.package_versions,
        };
        if let Some(renames) = rename::Renames::new(program, &versions) {
            renames.save(&mut body);
        }
    }
    let (rng, history) = finish_body(&mut body)?;
    Ok((body, rng, history))
}

/// Checks the values of a body read from bytes (`-0.0` is normalized to `0.0`), and takes out its random generator and
/// history.
fn finish_body(body: &mut SaveBody) -> Result<(RngSet, Vec<Arc<StopRecord>>), LoadError> {
    if !schema::consistent(&body.var_types, &body.vars, &body.host_vars)
        || !body.fibers.consistent()
    {
        return fail(LoadErrorKind::Corrupt);
    }
    let all_values = body
        .vars
        .iter()
        .chain(body.host_vars.iter())
        .map(|(_, v)| v)
        .chain(body.locals.iter().map(|l| &l.value))
        .chain(
            body.frames
                .iter()
                .flat_map(|f| f.locals.iter().map(|l| &l.value)),
        )
        .chain(body.fibers.flows.iter().flat_map(|f| {
            f.locals
                .iter()
                .chain(f.frames.iter().flat_map(|fr| fr.locals.iter()))
                .map(|l| &l.value)
        }));
    for v in all_values {
        if v.decode().is_none() {
            return fail(LoadErrorKind::Corrupt);
        }
    }
    let Some(rng) = RngSet::from_parts(body.rng, body.rng_seed, &body.rng_streams) else {
        return fail(LoadErrorKind::Corrupt);
    };
    let mut history = Vec::with_capacity(body.history.len());
    for r in core::mem::take(&mut body.history) {
        match r.into_record() {
            Some(r) => history.push(Arc::new(r)),
            None => return fail(LoadErrorKind::Corrupt),
        }
    }
    Ok((rng, history))
}
