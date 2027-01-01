//! Persistent data (the values of `persistent var`s and the passed stop points `seen` and `read`). A byte string separate from saves,
//! shared by all saves.

use crate::prelude::*;

use crate::base::record::record;
use crate::host::registry::Kind;
use crate::program::Program;
use crate::vm::save::convert::{Format, PERSISTENT_STEPS};
use crate::vm::save::prints::{SIMILAR_DISTANCE, stop_print};
use crate::vm::save::{
    Compat, NamedValues, SavedSlice, SavedValue, Schema, read_container, read_schema,
    write_container,
};
use crate::vm::{LoadError, LoadErrorKind};
use crate::vm::{LoadPolicy, State, Vm};

/// The format of persistent data. It can be read from version 16.
const FORMAT: Format = Format::new(b"YOMP", FORMAT_VERSION, REVISION, 16, PERSISTENT_STEPS);
/// The format version (see `save::FORMAT_VERSION`).
pub(in crate::vm) const FORMAT_VERSION: u16 = 16;
/// The revision (see `save::REVISION`).
pub(in crate::vm) const REVISION: u8 = 0;

record! {
    /// The body of persistent data.
    pub(in crate::vm) struct PersistentBody {
        /// `persistent var`s. Names are `module.variable`. In bytes, only the values, in the order of the table's variables
        /// (`host_vars` are appended before writing).
        pub(super) vars: NamedValues,
        /// Packages' persistent slices (in registration order; those whose `Persistent` is `()` are not included).
        slices: Vec<SavedSlice>,
        /// Passed stop points (`module.label#id`, in ascending order).
        pub(super) seen: Vec<String>,
        /// Passed stop points without a stable ID.
        pub(super) read: Vec<LabelRead>,
    }
    held {
        /// The schema version of the scripts when saved (in the header).
        schema_version: u32,
        /// The schema version of each package other than the root when saved (from the schema table).
        package_versions: Vec<(String, u32)>,
        /// The `struct` and `enum` declarations when saved (type names and the shapes of declarations; from the schema
        /// table).
        types: Vec<(String, String)>,
        /// The types of `vars` then `host_vars` (same names, same order), as type strings (from the schema table).
        var_types: Vec<(String, String)>,
        /// All the declarations of the schema table, to fit saved values to the current declarations.
        decls: Vec<crate::value::TypeDecl>,
        /// Host-declared variables (`Kind::Persistent`). Names are `package.variable`.
        pub(super) host_vars: Vec<(String, SavedValue)>,
    }
}

impl PersistentBody {
    fn write_ids(&mut self, schema: &Schema) {
        let host = core::mem::take(&mut self.host_vars);
        self.vars.extend(host);
        for (_, v) in self.vars.iter_mut() {
            if !schema.shapes.to_ids(v) {
                *v = SavedValue::from_value(&crate::value::Value::Unit);
            }
        }
    }

    fn read_ids(&mut self, schema_version: u32, schema: &Schema) -> bool {
        let vars = schema.table.vars();
        if vars.len() != self.vars.len() {
            return false;
        }
        self.schema_version = schema_version;
        self.package_versions = schema.table.packages().to_vec();
        let mut used = alloc::collections::BTreeSet::new();
        for (_, v) in self.vars.iter() {
            crate::value::schema::used_ids(v, &mut used);
        }
        self.types = schema.table.signatures(&used);
        self.decls = schema.table.decls();
        let values = core::mem::take(&mut self.vars).0;
        let mut host_types = Vec::new();
        for ((name, ty, host), (_, mut v)) in vars.into_iter().zip(values) {
            if !schema.shapes.to_names(&mut v) {
                return false;
            }
            let entry = (name.clone(), ty.name());
            if host {
                self.host_vars.push((name, v));
                host_types.push(entry);
            } else {
                self.vars.push((name, v));
                self.var_types.push(entry);
            }
        }
        self.var_types.extend(host_types);
        true
    }
}

impl PersistentBody {
    /// Fits the `struct` and `enum` values to the current declarations. Returns the fitted types.
    fn fit(&mut self, program: &Program) -> Result<Vec<String>, LoadError> {
        let f = crate::vm::save::adapt::Fitting::new(
            &self.decls,
            &program.types,
            &Default::default(),
            &|f| crate::vm::save::resolve::fn_name(program, f),
        );
        if f.is_empty() {
            return Ok(Vec::new());
        }
        if !self
            .vars
            .iter_mut()
            .chain(self.host_vars.iter_mut())
            .all(|(_, v)| f.fit(v))
        {
            return Err(LoadError::new(LoadErrorKind::Corrupt));
        }
        crate::vm::save::retype(program, &f, &mut self.types, &mut self.var_types);
        Ok(f.adapted.clone())
    }
}

record! {
    /// The passed stop points without a stable ID of one label (in script order).
    pub(in crate::vm) struct LabelRead {
        pub(super) module: String,
        pub(super) label: String,
        points: Vec<ReadPoint>,
    }
}

record! {
    /// The fingerprint of a passed stop point.
    struct ReadPoint {
        hash: u64,
        /// How many earlier stop points of the label have the same `hash`.
        nth: u32,
        kind: u8,
        sim: Option<u64>,
    }
}

/// A report from reading persistent data. Compatibility of variables follows the same rules as save variables (only
/// `persistent var`s apply).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PersistentReport {
    /// Variables that were not in the persistent data and got default values (the declared initial values)
    /// (`module.variable`).
    pub added_vars: Vec<String>,
    /// Variables that were removed from the scripts and discarded (`module.variable`).
    pub removed_vars: Vec<String>,
    /// Variables whose type changed and got default values (the declared initial values) (`module.variable`).
    pub type_changed_vars: Vec<String>,
    /// `struct`s and `enum`s whose declarations changed (`module.TypeName`; including types that contain changed types).
    pub changed_types: Vec<String>,
    /// `struct`s and `enum`s whose saved values were fitted to the current declarations (as in `LoadReport`).
    pub adapted_types: Vec<String>,
    /// Persistent slices of packages that are not registered, which were ignored (package names).
    pub ignored_slices: Vec<String>,
    /// Persistent slices that were not in the persistent data and got default values (package names).
    pub defaulted_slices: Vec<String>,
    /// Persistent slices whose versions differed and were migrated with `migrate_persistent` (package names).
    pub migrated_slices: Vec<String>,
    /// The schema version of the persistent data.
    pub from_schema_version: u32,
    /// The schema version of the scripts.
    pub to_schema_version: u32,
    /// The schema versions of the packages other than the root (in the order they are migrated).
    pub package_schema_versions: Vec<crate::vm::save::PackageSchemaVersion>,
    /// Variables converted by `migrate` (`module.variable`; renamed variables have the new name).
    pub migrated_vars: Vec<String>,
    /// Variables whose `migrate` conversion failed and were reset to their initial values under `LoadPolicy::Lenient`.
    pub migrate_failed_vars: Vec<String>,
    /// Passed stop points without a stable ID that moved to a similar stop point (the old and the new derived key).
    pub remapped_read: Vec<(String, String)>,
    /// Passed stop points without a stable ID that no longer exist, and are unread again (derived keys).
    pub dropped_read: Vec<String>,
}

#[cfg(feature = "dev")]
/// The schema inside a save or persistent data.
pub(crate) struct Embedded {
    pub version: u32,
    pub types: Vec<(String, String)>,
    /// The script variables (`module.variable`, type).
    pub var_types: Vec<(String, String)>,
}

#[cfg(feature = "dev")]
impl Embedded {
    /// The schema of a table: the declarations and the script variables.
    pub(crate) fn of(version: u32, schema: &Schema) -> Embedded {
        Embedded {
            version,
            types: schema.table.signatures(&Default::default()),
            var_types: schema
                .table
                .vars()
                .into_iter()
                .filter(|(_, _, host)| !host)
                .map(|(n, t, _)| (n, t.name()))
                .collect(),
        }
    }
}

#[cfg(feature = "dev")]
/// The schema inside persistent data (see `save::embedded_schema`).
pub(crate) fn embedded_schema(bytes: &[u8]) -> Result<Embedded, LoadError> {
    let parts = read_container(bytes, &FORMAT)?;
    let schema = read_schema(None, &parts.body)?;
    Ok(Embedded::of(parts.schema_version, &schema))
}

/// Reads persistent data bytes: the container, the schema table (the program's `current` when it is the same) and the
/// body.
pub(in crate::vm) fn parse(
    bytes: &[u8],
    current: Option<&Schema>,
) -> Result<PersistentBody, LoadError> {
    let corrupt = || LoadError::new(LoadErrorKind::Corrupt);
    let parts = read_container(bytes, &FORMAT)?;
    let schema = read_schema(current, &parts.body)?;
    let mut body: PersistentBody =
        postcard::from_bytes(&parts.body.payload).map_err(|_| corrupt())?;
    if !body.read_ids(parts.schema_version, &schema) {
        return Err(corrupt());
    }
    if !crate::vm::save::schema_consistent(&body.var_types, &body.vars, &body.host_vars) {
        return Err(LoadError::new(LoadErrorKind::Corrupt));
    }
    // Check that the values are not broken (`NaN`, `±∞` and nesting that is too deep are broken)
    if body
        .vars
        .iter()
        .chain(body.host_vars.iter())
        .any(|(_, v)| v.decode().is_none())
    {
        return Err(LoadError::new(LoadErrorKind::Corrupt));
    }
    Ok(body)
}

/// A backup of the VM's state so that `load_persistent` can roll back on failure.
struct Backup {
    globals: Vec<crate::value::Value>,
    host_vars: Vec<crate::value::Value>,
    persist: Vec<crate::host::package::SliceBox>,
    seen: alloc::collections::BTreeSet<String>,
    read: ReadSet,
    rng: crate::base::rng::RngSet,
    pc: usize,
    stack: Vec<crate::value::Value>,
    current: Option<crate::vm::Yield>,
    cur_src: Option<alloc::sync::Arc<crate::vm::StopSrc>>,
    cap: Vec<Vec<String>>,
    choice: crate::vm::ChoiceBuild,
}

impl<'a> Vm<'a> {
    /// Makes the bytes of persistent data (values of `persistent var`s, host-declared `Kind::Persistent` variables, packages'
    /// persistent slices, passed stop points).
    ///
    /// Can be called even when not stopped. Managing where it is stored (atomic writes and so on) is the host's job.
    /// Persistent slices that cannot be serialized (a bug in the implementation of `Persistent`) are skipped.
    ///
    /// # Errors
    ///
    /// `SaveTooLarge` when the schema table or the payload is 4 GiB or more.
    pub fn save_persistent(&self) -> Result<Vec<u8>, crate::vm::VmError> {
        self.persistent_bytes(true, true)
    }

    /// The persistent data bytes. `with_read` is false for what identifies a state (the passed stop points without a stable
    /// ID cannot be seen by scripts, so they must not tell states apart); `with_seen` is false for a state of a script that
    /// does not read the passed stop points.
    pub(in crate::vm) fn persistent_bytes(
        &self,
        with_read: bool,
        with_seen: bool,
    ) -> Result<Vec<u8>, crate::vm::VmError> {
        let program = &self.program;
        let mut body = PersistentBody {
            schema_version: program.schema_version(),
            package_versions: program.package_schema_versions(),
            types: Vec::new(),
            var_types: Vec::new(),
            decls: Vec::new(),
            vars: NamedValues(
                program
                    .globals
                    .iter()
                    .zip(&self.globals)
                    .filter(|(g, _)| g.persistent)
                    .map(|(g, v)| {
                        (
                            crate::base::ident::join(&program.modules[g.module as usize], &g.name),
                            crate::vm::save::saved_named(program, v),
                        )
                    })
                    .collect(),
            ),
            host_vars: self
                .registry
                .vars()
                .iter()
                .zip(&self.host_vars)
                .filter(|(d, _)| d.kind == Kind::Persistent)
                .map(|(d, v)| (d.name.clone(), SavedValue::from_value(v)))
                .collect(),
            slices: self.save_slices(true).unwrap_or_default(),
            seen: if with_seen {
                self.seen.iter().cloned().collect()
            } else {
                Vec::new()
            },
            read: if with_read {
                self.read_labels()
            } else {
                Vec::new()
            },
        };
        let schema = self.schema(true);
        body.write_ids(&schema);
        let payload = postcard::to_allocvec(&body).expect("メモリへの直列化は失敗しない");
        write_container(
            &FORMAT,
            body.schema_version,
            schema.hash,
            &schema.bytes,
            &payload,
        )
        .ok_or_else(|| self.misuse(crate::vm::VmErrorKind::SaveTooLarge))
    }

    /// Reads persistent data. The values of `persistent var`s, host-declared variables, packages' persistent slices and passed
    /// stop points are **replaced** (`persistent var`s that were not in the persistent data get their declared initial values;
    /// missing persistent slices get default values). The save (`save var`s, position, history, random generator, state
    /// slices) does not change.
    ///
    /// If stopped, the arguments of the stop point are rebuilt with the new `persistent var`s and `seen` (for scripts whose
    /// `${expr}` or `if` read them). So loading a save and then persistent data gives the same state as putting the
    /// persistent data first (`VmConfig::persistent_data`) and then loading the save. If they cannot be rebuilt (a runtime
    /// error), returns a `LoadError` (`StopArgsFailed`) and the VM is unchanged.
    ///
    /// For broken bytes or an unknown version, `LoadError`, and the VM is unchanged.
    pub fn load_persistent(&mut self, bytes: &[u8]) -> Result<PersistentReport, LoadError> {
        self.persistent_rev += 1;
        let body = parse(bytes, self.program.schemas.persistent.as_ref())?;
        let State::Stopped { ordinal } = self.state else {
            let report = self.apply_persistent(body)?;
            self.forget_entries();
            return Ok(report);
        };
        // Arguments that cannot be computed again stay (a load takes them from the history record)
        if self.program.labels[self.label].stops[ordinal as usize].fn_args {
            let report = self.apply_persistent(body)?;
            self.entry = None;
            self.forget_entries();
            return Ok(report);
        }
        let program = self.program.clone();
        let code = &program.labels[self.label];
        let stop = &code.stops[ordinal as usize];
        // Arguments that do not depend on persistent data stay as shown
        if !self.args_read_persistent(code, stop) {
            let report = self.apply_persistent(body)?;
            self.enter_stop(code, stop);
            self.forget_entries();
            return Ok(report);
        }
        let backup = Backup {
            globals: self.globals.clone(),
            host_vars: self.host_vars.clone(),
            persist: self.persist.clone(),
            seen: self.seen.clone(),
            read: self.read.clone(),
            rng: self.rng.clone(),
            pc: self.pc,
            stack: self.stack.clone(),
            current: self.current.clone(),
            cur_src: self.cur_src.clone(),
            cap: self.cap.clone(),
            choice: self.choice.clone(),
        };
        let report = self.apply_persistent(body)?;
        match self.rebuild_yield(ordinal)? {
            Some(y) => {
                self.install_current(y, ordinal);
                self.sync_current_record();
                self.forget_entries();
                Ok(report)
            }
            None => {
                self.globals = backup.globals;
                self.host_vars = backup.host_vars;
                self.persist = backup.persist;
                self.seen = backup.seen;
                self.read = backup.read;
                self.rng = backup.rng;
                self.pc = backup.pc;
                self.stack = backup.stack;
                self.current = backup.current;
                self.cur_src = backup.cur_src;
                self.cap = backup.cap;
                self.choice = backup.choice;
                Err(LoadError::new(LoadErrorKind::StopArgsFailed))
            }
        }
    }

    /// Whether the waiting flows' stop points had been passed was known from the persistent data replaced now; the new data
    /// decides it (`Vm::is_read_of`).
    fn forget_entries(&mut self) {
        for f in &mut self.fibers.parked {
            f.entry = None;
        }
    }

    /// Puts the body of persistent data into the VM. `Err` if the persistent slices cannot be restored (the VM is unchanged).
    pub(in crate::vm) fn apply_persistent(
        &mut self,
        mut body: PersistentBody,
    ) -> Result<PersistentReport, LoadError> {
        let program_ref = self.program.clone();
        let program: &Program = &program_ref;
        let registry_ref = self.registry.clone();
        let registry: &crate::host::registry::Registry = &registry_ref;
        self.total_valid = false;
        // Do the parts that can fail (version and schema checks, restoring slices) first
        crate::vm::save::check_schema_version(program, body.schema_version)?;
        crate::vm::save::check_package_versions(program, &body.package_versions)?;
        let package_versions = core::mem::take(&mut body.package_versions);
        let package_schema_versions =
            crate::vm::save::package_schema_versions(program, &package_versions);
        let saved_versions = crate::vm::save::SavedVersions {
            root: body.schema_version,
            packages: &package_versions,
        };
        if let Some(renames) = crate::vm::save::rename::Renames::new(program, &saved_versions) {
            renames.persistent(&mut body);
        }
        let migrated = crate::vm::save::migrated_types(program, &saved_versions);
        let migration = crate::vm::save::apply_migrations(
            program,
            registry,
            &self.cfg,
            &saved_versions,
            true,
            crate::vm::save::migrate::Saved {
                types: &body.types,
                decls: &body.decls,
                vars: &mut body.vars,
                host_vars: &mut body.host_vars,
                var_types: &mut body.var_types,
            },
        )?;
        let mut adapted = body.fit(program)?;
        adapted.extend(migration.adapted.iter().cloned());
        adapted.sort();
        adapted.dedup();
        let var_decls: &[(String, String)] = if migrated { &[] } else { &body.types };
        let diffs = crate::vm::save::script_var_diffs(
            program,
            registry,
            var_decls,
            &body.var_types,
            (&body.vars, &body.host_vars),
            true,
            &crate::vm::save::Handles::new(program, None),
        )?;
        if self.cfg.load_policy == LoadPolicy::Strict && !diffs.is_empty() {
            return Err(LoadError::new(LoadErrorKind::SchemaMismatch(diffs)));
        }
        let mismatched: alloc::collections::BTreeSet<String> =
            diffs.into_iter().map(|d| d.name).collect();
        let resolved = self.resolve_slices(&body.slices, true)?;
        let compat = Compat::new(
            program,
            &body.types,
            crate::vm::save::Handles::new(program, None),
        );
        let mut report = PersistentReport {
            from_schema_version: body.schema_version,
            to_schema_version: program.schema_version(),
            package_schema_versions,
            changed_types: compat.changed.iter().cloned().collect(),
            adapted_types: adapted,
            migrated_vars: migration.migrated.clone(),
            migrate_failed_vars: migration.failed.clone(),
            ignored_slices: resolved.report.ignored,
            defaulted_slices: resolved.report.defaulted,
            migrated_slices: resolved.report.migrated,
            ..PersistentReport::default()
        };
        self.install_slices(resolved.slices, true);
        for (i, g) in program
            .globals
            .iter()
            .enumerate()
            .filter(|(_, g)| g.persistent)
        {
            let name = crate::base::ident::join(&program.modules[g.module as usize], &g.name);
            match body.vars.iter().find(|(n, _)| *n == name) {
                Some((_, v)) if !mismatched.contains(&name) => {
                    self.globals[i] = crate::vm::save::global_value(program, v, &g.ty);
                }
                Some(_) => {
                    self.globals[i] = g.init.clone();
                    report.type_changed_vars.push(name);
                }
                None => {
                    self.globals[i] = g.init.clone();
                    if !migration.failed.contains(&name) {
                        report.added_vars.push(name);
                    }
                }
            }
        }
        // Host-declared variables (`Kind::Persistent`)
        for (i, d) in registry
            .vars()
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind == Kind::Persistent)
        {
            match body.host_vars.iter().find(|(n, _)| *n == d.name) {
                Some((_, v)) if !mismatched.contains(&d.name) => {
                    self.host_vars[i] = v.clone().into_value();
                }
                Some(_) => {
                    self.host_vars[i] = d.init.clone();
                    report.type_changed_vars.push(d.name.clone());
                }
                None => {
                    self.host_vars[i] = d.init.clone();
                    report.added_vars.push(d.name.clone());
                }
            }
        }
        report.removed_vars = body
            .vars
            .iter()
            .filter(|(n, _)| {
                !program.globals.iter().any(|g| {
                    g.persistent
                        && crate::base::ident::join(&program.modules[g.module as usize], &g.name)
                            == *n
                })
            })
            .map(|(n, _)| n.clone())
            .collect();
        report.removed_vars.extend(
            body.host_vars
                .iter()
                .filter(|(n, _)| {
                    !registry
                        .vars()
                        .iter()
                        .any(|d| d.kind == Kind::Persistent && d.name == *n)
                })
                .map(|(n, _)| n.clone()),
        );
        self.seen = body.seen.into_iter().collect();
        let (read, remapped, dropped) = remap_read(program, &body.read);
        self.read = read;
        report.remapped_read = remapped;
        report.dropped_read = dropped;
        Ok(report)
    }

    /// The passed stop points without a stable ID, grouped by label in script order.
    fn read_labels(&self) -> Vec<LabelRead> {
        let program = &self.program;
        let mut entries: Vec<(&(u32, u64, u32), &ReadMeta)> = self.read.iter().collect();
        entries.sort_by_key(|(k, m)| (k.0, m.stop));
        let mut out: Vec<LabelRead> = Vec::new();
        let mut current = None;
        for ((label, hash, nth), meta) in entries {
            if current != Some(*label) {
                let code = &program.labels[*label as usize];
                out.push(LabelRead {
                    module: program.modules[code.module as usize].clone(),
                    label: code.name.clone(),
                    points: Vec::new(),
                });
                current = Some(*label);
            }
            if let Some(last) = out.last_mut() {
                last.points.push(ReadPoint {
                    hash: *hash,
                    nth: *nth,
                    kind: meta.kind,
                    sim: meta.sim,
                });
            }
        }
        out
    }
}

/// The text of a derived key (`module.label@hash`, with `~n` for the second and later of the same hash).
fn key_text(path: &str, hash: u64, nth: u32) -> String {
    match nth {
        0 => format!("{path}@{hash:016x}"),
        n => format!("{path}@{hash:016x}~{}", u64::from(n) + 1),
    }
}

/// The passed stop points without a stable ID, keyed by (label index, `hash`, `nth`).
pub(in crate::vm) type ReadSet = alloc::collections::BTreeMap<(u32, u64, u32), ReadMeta>;

/// What `read_labels` needs of a passed stop point, kept from the moment it is passed so that saving does not recompute it.
#[derive(Debug, Clone)]
pub(in crate::vm) struct ReadMeta {
    stop: u32,
    kind: u8,
    sim: Option<u64>,
}

impl ReadMeta {
    pub(in crate::vm) fn new(stop: usize, print: &crate::vm::save::prints::StopPrint) -> ReadMeta {
        ReadMeta {
            stop: stop as u32,
            kind: print.kind,
            sim: print.sim,
        }
    }
}

type Remapped = (ReadSet, Vec<(String, String)>, Vec<String>);

/// Fits saved fingerprints of passed stop points to the current script: those with the same `hash` and `nth` stay, and the
/// rest go to a similar stop point of the same kind (the nearest body). The others are dropped (read again).
fn remap_read(program: &Program, saved: &[LabelRead]) -> Remapped {
    let mut set = ReadSet::new();
    let mut remapped = Vec::new();
    let mut dropped = Vec::new();
    for lr in saved {
        let path = crate::base::ident::join(&lr.module, &lr.label);
        let found = program
            .labels
            .iter()
            .position(|l| l.name == lr.label && program.modules[l.module as usize] == lr.module);
        let Some(li) = found else {
            dropped.extend(lr.points.iter().map(|p| key_text(&path, p.hash, p.nth)));
            continue;
        };
        let stops = &program.labels[li].stops;
        let candidates: Vec<(usize, crate::vm::save::prints::StopPrint, u32)> = stops
            .iter()
            .enumerate()
            .filter(|(_, st)| st.id.is_none())
            .map(|(si, st)| (si, stop_print(st), crate::vm::read_key(program, li, si).2))
            .collect();
        let mut taken = vec![false; candidates.len()];
        let mut found_at: Vec<Option<usize>> = vec![None; lr.points.len()];
        for (pi, p) in lr.points.iter().enumerate() {
            let same = candidates
                .iter()
                .enumerate()
                .position(|(ci, (_, sp, nth))| !taken[ci] && sp.hash == p.hash && *nth == p.nth);
            if let Some(ci) = same {
                taken[ci] = true;
                found_at[pi] = Some(ci);
                let (si, sp, _) = &candidates[ci];
                set.insert((li as u32, p.hash, p.nth), ReadMeta::new(*si, sp));
            }
        }
        for (pi, p) in lr.points.iter().enumerate() {
            if found_at[pi].is_some() {
                continue;
            }
            let Some(sim) = p.sim else { continue };
            let nearest = candidates
                .iter()
                .enumerate()
                .filter(|(ci, (_, sp, _))| !taken[*ci] && sp.kind == p.kind)
                .filter_map(|(ci, (_, sp, _))| {
                    let d = (sp.sim? ^ sim).count_ones();
                    (d <= SIMILAR_DISTANCE).then_some((d, ci))
                })
                .min();
            if let Some((_, ci)) = nearest {
                taken[ci] = true;
                found_at[pi] = Some(ci);
                let (si, sp, nth) = &candidates[ci];
                set.insert((li as u32, sp.hash, *nth), ReadMeta::new(*si, sp));
                remapped.push((
                    key_text(&path, p.hash, p.nth),
                    key_text(&path, sp.hash, *nth),
                ));
            }
        }
        for (pi, p) in lr.points.iter().enumerate() {
            if found_at[pi].is_none() {
                dropped.push(key_text(&path, p.hash, p.nth));
            }
        }
    }
    (set, remapped, dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_of_a_passed_stop_point_counts_from_one_whatever_the_data_says() {
        assert_eq!(key_text("m::l", 1, 0), "m::l@0000000000000001");
        assert_eq!(key_text("m::l", 1, 1), "m::l@0000000000000001~2");
        assert_eq!(
            key_text("m::l", 1, u32::MAX),
            "m::l@0000000000000001~4294967296"
        );
    }
}
