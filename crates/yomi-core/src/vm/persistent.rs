//! Persistent data (the values of `persistent var`s and the passed stop points `seen` and `read`). A byte string separate from saves,
//! shared by all saves.

use serde::{Deserialize, Serialize};

use super::save::prints::{SIMILAR_DISTANCE, stop_print};
use super::save::{Compat, SavedSlice, SavedValue, type_signatures, unwrap, wrap};
use super::{LoadError, LoadErrorKind};
use super::{LoadPolicy, State, Vm};
use crate::program::Program;
use crate::registry::Kind;

/// The marker of persistent data bytes (the first 4 bytes).
const MAGIC: &[u8; 4] = b"YOMP";
/// The format version. Version 2 added host-declared variables (`Kind::Persistent`) and packages' persistent slices,
/// version 3 changed the value format to the same as save version 7 and added `struct` and `enum` declarations, and
/// version 4 matched the value format to save version 8 (which added `map` nodes), and version 5 added the schema
/// (`schema_version`, `var_types`) (versions 1 to 4 cannot be read), and version 6 added `read` (the passed stop points
/// without a stable ID, as fingerprints; version 5 is read as having none), and version 7 added `Result` value nodes (the
/// body is the same, so version 6 is read as is).
const FORMAT_VERSION: u32 = 7;

/// The body of persistent data.
#[derive(Serialize, Deserialize)]
pub(super) struct PersistentBody {
    /// The schema version of the scripts when saved.
    schema_version: u32,
    /// The `struct` and `enum` declarations when saved (type names and the shapes of declarations).
    types: Vec<(String, String)>,
    /// The types of `vars` then `host_vars` (same names, same order), as type strings.
    var_types: Vec<(String, String)>,
    /// `persistent var`s. Names are `module.variable`.
    vars: Vec<(String, SavedValue)>,
    /// Host-declared variables (`Kind::Persistent`). Names are `package.variable`.
    host_vars: Vec<(String, SavedValue)>,
    /// Packages' persistent slices (in registration order; those whose `Persistent` is `()` are not included).
    slices: Vec<SavedSlice>,
    /// Passed stop points (`module.label#id`, in ascending order).
    seen: Vec<String>,
    /// Passed stop points without a stable ID.
    read: Vec<LabelRead>,
}

/// The body of version 5 (without `read`).
#[derive(Deserialize)]
struct PersistentBodyV5 {
    schema_version: u32,
    types: Vec<(String, String)>,
    var_types: Vec<(String, String)>,
    vars: Vec<(String, SavedValue)>,
    host_vars: Vec<(String, SavedValue)>,
    slices: Vec<SavedSlice>,
    seen: Vec<String>,
}

impl From<PersistentBodyV5> for PersistentBody {
    fn from(v: PersistentBodyV5) -> Self {
        PersistentBody {
            schema_version: v.schema_version,
            types: v.types,
            var_types: v.var_types,
            vars: v.vars,
            host_vars: v.host_vars,
            slices: v.slices,
            seen: v.seen,
            read: Vec::new(),
        }
    }
}

/// The passed stop points without a stable ID of one label (in script order).
#[derive(Serialize, Deserialize)]
pub(super) struct LabelRead {
    module: String,
    label: String,
    points: Vec<ReadPoint>,
}

/// The fingerprint of a passed stop point.
#[derive(Serialize, Deserialize)]
struct ReadPoint {
    hash: u64,
    /// How many earlier stop points of the label have the same `hash`.
    nth: u32,
    kind: u8,
    sim: Option<u64>,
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
    /// Variables converted by `migrate` (`module.variable`; renamed variables have the new name).
    pub migrated_vars: Vec<String>,
    /// Variables whose `migrate` conversion failed and were reset to their initial values under `LoadPolicy::Lenient`.
    pub migrate_failed_vars: Vec<String>,
    /// Passed stop points without a stable ID that moved to a similar stop point (the old and the new derived key).
    pub remapped_read: Vec<(String, String)>,
    /// Passed stop points without a stable ID that no longer exist, and are unread again (derived keys).
    pub dropped_read: Vec<String>,
}

/// The schema inside a save or persistent data.
pub(crate) struct Embedded {
    pub version: u32,
    pub types: Vec<(String, String)>,
    /// The script variables (`module.variable`, type).
    pub var_types: Vec<(String, String)>,
}

/// The schema inside persistent data (see `save::embedded_schema`).
pub(crate) fn embedded_schema(bytes: &[u8]) -> Result<Embedded, LoadError> {
    let body = parse(bytes)?;
    let mut var_types = body.var_types;
    var_types.truncate(body.vars.len());
    Ok(Embedded {
        version: body.schema_version,
        types: body.types,
        var_types,
    })
}

/// Reads persistent data bytes (checks the magic, version and checksum, and deserializes the body).
pub(super) fn parse(bytes: &[u8]) -> Result<PersistentBody, LoadError> {
    let corrupt = || LoadError {
        kind: LoadErrorKind::Corrupt,
    };
    let body: PersistentBody = match unwrap(bytes, MAGIC, FORMAT_VERSION) {
        Ok(body_bytes) => postcard::from_bytes(body_bytes).map_err(|_| corrupt())?,
        Err(e) if matches!(e.kind, LoadErrorKind::UnsupportedVersion(6)) => {
            postcard::from_bytes(unwrap(bytes, MAGIC, 6)?).map_err(|_| corrupt())?
        }
        Err(e) if matches!(e.kind, LoadErrorKind::UnsupportedVersion(5)) => {
            let old: PersistentBodyV5 =
                postcard::from_bytes(unwrap(bytes, MAGIC, 5)?).map_err(|_| corrupt())?;
            old.into()
        }
        Err(e) => return Err(e),
    };
    if !super::save::schema_consistent(&body.var_types, &body.vars, &body.host_vars) {
        return Err(LoadError {
            kind: LoadErrorKind::Corrupt,
        });
    }
    // Check that the values are not broken (`NaN`, `±∞` and nesting that is too deep are broken)
    if body
        .vars
        .iter()
        .chain(body.host_vars.iter())
        .any(|(_, v)| v.decode().is_none())
    {
        return Err(LoadError {
            kind: LoadErrorKind::Corrupt,
        });
    }
    Ok(body)
}

/// A backup of the VM's state so that `load_persistent` can roll back on failure.
struct Backup {
    globals: Vec<crate::value::Value>,
    host_vars: Vec<crate::value::Value>,
    persist: Vec<crate::package::SliceBox>,
    seen: std::collections::BTreeSet<String>,
    read: ReadSet,
    rng: crate::rng::Rng,
    pc: usize,
    stack: Vec<crate::value::Value>,
    current: Option<super::Yield>,
    cur_src: Option<super::StopSrc>,
    cap: Vec<Vec<String>>,
    choice: super::ChoiceBuild,
}

impl<'a> Vm<'a> {
    /// Makes the bytes of persistent data (values of `persistent var`s, host-declared `Kind::Persistent` variables, packages'
    /// persistent slices, passed stop points).
    ///
    /// Can be called even when not stopped. Managing where it is stored (atomic writes and so on) is the host's job.
    /// Persistent slices that cannot be serialized (a bug in the implementation of `Persistent`) are skipped.
    pub fn save_persistent(&self) -> Vec<u8> {
        self.persistent_bytes(true, true)
    }

    /// The persistent data bytes. `with_read` is false for what identifies a state (the passed stop points without a stable
    /// ID cannot be seen by scripts, so they must not tell states apart); `with_seen` is false for a state of a script that
    /// does not read the passed stop points.
    pub(super) fn persistent_bytes(&self, with_read: bool, with_seen: bool) -> Vec<u8> {
        let program = &self.program;
        let var_types = program
            .globals
            .iter()
            .filter(|g| g.persistent)
            .map(|g| {
                (
                    format!("{}.{}", program.modules[g.module as usize], g.name),
                    g.ty.name(),
                )
            })
            .chain(
                self.registry
                    .vars()
                    .iter()
                    .filter(|d| d.kind == Kind::Persistent)
                    .map(|d| (d.name.clone(), d.ty.name())),
            )
            .collect();
        let body = PersistentBody {
            schema_version: program.schema_version(),
            types: type_signatures(program),
            var_types,
            vars: program
                .globals
                .iter()
                .zip(&self.globals)
                .filter(|(g, _)| g.persistent)
                .map(|(g, v)| {
                    (
                        format!("{}.{}", program.modules[g.module as usize], g.name),
                        SavedValue::from_value(v),
                    )
                })
                .collect(),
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
        let body = postcard::to_stdvec(&body).expect("メモリへの直列化は失敗しない");
        wrap(MAGIC, FORMAT_VERSION, &body)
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
        let body = parse(bytes)?;
        let State::Stopped { ordinal } = self.state else {
            return self.apply_persistent(body);
        };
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
                Err(LoadError {
                    kind: LoadErrorKind::StopArgsFailed,
                })
            }
        }
    }

    /// Puts the body of persistent data into the VM. `Err` if the persistent slices cannot be restored (the VM is unchanged).
    pub(super) fn apply_persistent(
        &mut self,
        mut body: PersistentBody,
    ) -> Result<PersistentReport, LoadError> {
        let program_ref = self.program.clone();
        let program: &Program = &program_ref;
        let registry_ref = self.registry.clone();
        let registry: &crate::registry::Registry = &registry_ref;
        self.total_valid = false;
        // Do the parts that can fail (version and schema checks, restoring slices) first
        super::save::check_schema_version(program, body.schema_version)?;
        let migration = super::save::apply_migrations(
            program,
            registry,
            &self.cfg,
            body.schema_version,
            true,
            &body.types,
            &mut body.vars,
            &mut body.var_types,
        )?;
        let var_decls: &[(String, String)] =
            if super::save::migrated_types(program, body.schema_version) {
                &[]
            } else {
                &body.types
            };
        let diffs =
            super::save::script_var_diffs(program, var_decls, &body.var_types, &body.vars, true)?;
        if self.cfg.load_policy == LoadPolicy::Strict && !diffs.is_empty() {
            return Err(LoadError {
                kind: LoadErrorKind::SchemaMismatch(diffs),
            });
        }
        let mismatched: std::collections::BTreeSet<String> =
            diffs.into_iter().map(|d| d.name).collect();
        let resolved = self.resolve_slices(&body.slices, true)?;
        let compat = Compat::new(program, &body.types);
        let mut report = PersistentReport {
            from_schema_version: body.schema_version,
            to_schema_version: program.schema_version(),
            changed_types: compat.changed.iter().cloned().collect(),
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
            let name = format!("{}.{}", program.modules[g.module as usize], g.name);
            match body.vars.iter().find(|(n, _)| *n == name) {
                Some((_, v)) if !mismatched.contains(&name) => {
                    self.globals[i] = v.clone().into_value();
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
                Some((_, v)) if compat.ok(&v.clone().into_value(), &d.ty) => {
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
                        && format!("{}.{}", program.modules[g.module as usize], g.name) == *n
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
        n => format!("{path}@{hash:016x}~{}", n + 1),
    }
}

/// The passed stop points without a stable ID, keyed by (label index, `hash`, `nth`).
pub(super) type ReadSet = std::collections::BTreeMap<(u32, u64, u32), ReadMeta>;

/// What `read_labels` needs of a passed stop point, kept from the moment it is passed so that saving does not recompute it.
#[derive(Debug, Clone)]
pub(super) struct ReadMeta {
    stop: u32,
    kind: u8,
    sim: Option<u64>,
}

impl ReadMeta {
    pub(super) fn new(stop: usize, print: &super::save::prints::StopPrint) -> ReadMeta {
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
        let path = format!("{}.{}", lr.module, lr.label);
        let found = program
            .labels
            .iter()
            .position(|l| l.name == lr.label && program.modules[l.module as usize] == lr.module);
        let Some(li) = found else {
            dropped.extend(lr.points.iter().map(|p| key_text(&path, p.hash, p.nth)));
            continue;
        };
        let stops = &program.labels[li].stops;
        let candidates: Vec<(usize, super::save::prints::StopPrint, u32)> = stops
            .iter()
            .enumerate()
            .filter(|(_, st)| st.id.is_none())
            .map(|(si, st)| (si, stop_print(st), super::read_key(program, li, si).2))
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
