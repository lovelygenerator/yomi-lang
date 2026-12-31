//! The results and errors of loading and reloading, and reading the last stop point without a VM.

use super::*;

/// How the position was found.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedBy {
    /// Label + stable ID.
    Id,
    /// Label + hash.
    Hash,
    /// Matched by comparing the fingerprints of the stop points: the body is similar to the saved one.
    Similar,
    /// Matched by comparing the fingerprints of the stop points: the same rank inside a gap of the same size.
    Gap,
    /// The start of the label (the stop point could not be determined). In this case the VM is not stopped and starts with
    /// `run`.
    LabelStart,
}

/// The stop point a save is stopped at, read without restoring the VM ([`pending_stop`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct PendingStop {
    /// The label the stop point is in (`module.label`).
    pub label: String,
    /// `module.label#id` (`None` for stop points without a stable ID and for choices).
    pub key: Option<String>,
    /// The name of the command it is stopped at (the name in the registry when the save was made).
    pub command: String,
    /// The arguments of the stop notification, as saved (the evaluated original).
    pub args: Vec<Value>,
    /// The version of the schema of the save (`spec/host/04-save/`, 4.3).
    pub schema_version: u32,
    /// The fiber that stopped there.
    pub fiber: crate::FiberId,
    /// How long the stop point had waited, as the host recorded it ([`Vm::set_waited`](crate::Vm::set_waited)); zero
    /// when not recorded.
    pub waited: core::time::Duration,
}

/// Reads the command and arguments a save is stopped at, without the scripts, the registry or a VM (`spec/host/04-save/`,
/// 4.9). `Ok(None)` if the save has no history (`VmConfig::history_limit` was 0).
///
/// It checks the magic, the format version, the checksum and the body like a load does. It does not check the schema, apply
/// migrations or resolve the position.
pub fn pending_stop(save: &[u8]) -> Result<Option<PendingStop>, LoadError> {
    let (body, _, history) = decode_save(save, None)?;
    Ok(history.last().map(|r| PendingStop {
        label: r.label.to_string(),
        key: r.key.as_deref().map(str::to_string),
        command: r.command.to_string(),
        args: r.args.to_vec(),
        schema_version: body.schema_version,
        fiber: r.fiber,
        waited: body.waited_of(r.fiber.get()),
    }))
}

/// Reads the stop points of every fiber waiting at a host stop point, without the scripts, the registry or a VM, in the
/// order they stopped (same as [`Vm::waiting`](crate::Vm::waiting)).
///
/// Fibers whose latest unresumed stop record is absent from `history` (for example when `history_limit` is 0 or the
/// entry was evicted) are omitted.
pub fn pending_stops(save: &[u8]) -> Result<Vec<PendingStop>, LoadError> {
    let (body, _, history) = decode_save(save, None)?;
    let mut waiting: Vec<(u32, u64)> = Vec::new();
    if !body.idle {
        waiting.push((body.fibers.cur, body.fibers.cur_seq));
    }
    for f in &body.fibers.flows {
        if f.joining.is_none()
            && f.receiving.is_none()
            && f.sending.is_none()
            && f.selecting.is_empty()
        {
            waiting.push((f.id, f.seq));
        }
    }
    waiting.sort_by_key(|&(_, seq)| seq);
    let mut out = Vec::with_capacity(waiting.len());
    for (id, _) in waiting {
        let Some(r) = history
            .iter()
            .rev()
            .find(|r| r.fiber.get() == id && r.ret.is_none())
        else {
            continue;
        };
        out.push(PendingStop {
            label: r.label.to_string(),
            key: r.key.as_deref().map(str::to_string),
            command: r.command.to_string(),
            args: r.args.to_vec(),
            schema_version: body.schema_version,
            fiber: r.fiber,
            waited: body.waited_of(r.fiber.get()),
        });
    }
    Ok(out)
}

/// The schema versions of a package other than the root in a load ([`LoadReport::package_schema_versions`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSchemaVersion {
    /// The package.
    pub package: String,
    /// Its schema version in the save (`None` when the save does not have the package).
    pub from: Option<u32>,
    /// Its schema version in the program.
    pub to: u32,
}

/// The schema versions of the packages other than the root: in the save and in the program.
pub(in crate::vm) fn package_schema_versions(
    program: &crate::program::Program,
    saved: &[(String, u32)],
) -> Vec<PackageSchemaVersion> {
    program
        .package_migrate
        .iter()
        .map(|p| PackageSchemaVersion {
            package: p.name.clone(),
            from: saved.iter().find(|(n, _)| *n == p.name).map(|(_, v)| *v),
            to: p.schema_version,
        })
        .collect()
}

/// The report of a load.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadReport {
    /// How the position was found. When there is a call stack, the least reliable method among the stop point and the call
    /// lines (from the most reliable: `Id`, `Hash`, `Similar`, `Gap`, `LabelStart`).
    pub resolved_by: ResolvedBy,
    /// Variables filled with default values (`module.variable`; only `save var`s; `persistent var`s are in the persistent data
    /// report).
    pub added_vars: Vec<String>,
    /// Variables that were removed from the scripts and discarded (`module.variable`).
    pub removed_vars: Vec<String>,
    /// Variables whose type changed (`module.variable`; if any, it goes back to the start of the label).
    pub type_changed_vars: Vec<String>,
    /// `struct`s and `enum`s whose declarations changed (`module.TypeName`; including types that contain changed types).
    /// Variables holding values of those types go into `type_changed_vars`.
    pub changed_types: Vec<String>,
    /// `struct`s and `enum`s whose declarations changed in ways the load fitted the saved values to (`module::TypeName`;
    /// fields with default values or variants added, declaration order changed, old names). Variables holding them keep
    /// their values.
    pub adapted_types: Vec<String>,
    /// Local variables whose type changed (`module.label.variable`; the current label and the label of each call stack frame;
    /// if any, it goes back to the start of the label). When only names or counts changed, they do not appear here
    /// (`resolved_by` becomes `LabelStart`).
    pub type_changed_locals: Vec<String>,
    /// Slices of packages that are not registered, which were ignored (package names).
    pub ignored_slices: Vec<String>,
    /// Packages' state slices that were not in the save and got default values (`State::default()`) (package names).
    pub defaulted_slices: Vec<String>,
    /// Packages' state slices whose versions differed and were migrated with `migrate` (package names).
    pub migrated_slices: Vec<String>,
    /// Packages whose rule version (`Package::RULES_VERSION`) differs from when saved (package names, in registration order).
    /// Execution continues with the current rules, so the same command with the same arguments may give a different result
    /// than before the save. Packages that were not in the save are not included.
    pub changed_rules: Vec<String>,
    /// The schema version of the save.
    pub from_schema_version: u32,
    /// The schema version of the scripts.
    pub to_schema_version: u32,
    /// The schema versions of the packages other than the root (in the order they are migrated).
    pub package_schema_versions: Vec<PackageSchemaVersion>,
    /// Variables converted by `migrate` (`module.variable`; renamed variables have the new name).
    pub migrated_vars: Vec<String>,
    /// Variables whose `migrate` conversion failed and were reset to their initial values under `LoadPolicy::Lenient`
    /// (if any, it goes back to the start of the label).
    pub migrate_failed_vars: Vec<String>,
    /// The report from reading the persistent data in [`VmConfig::persistent`] (`None` if not given).
    pub persistent: Option<PersistentReport>,
    /// For a save taken while local variables held iterators: how the replay of the recorded inputs went (`None`
    /// for other saves). The other fields report the load of the checkpoint the replay started from.
    pub replay: Option<ReplayResult>,
    /// How each fiber other than the one of the stop point was loaded (by number; empty when the save has no other
    /// fibers). When the stop point is a fiber's, the main flow is among them.
    pub fibers: Vec<(crate::FiberId, FiberLoad)>,
}

/// How a load replayed the inputs recorded after the checkpoint (`spec/host/04-save/`, 4.6).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayResult {
    /// The replay reached the saved stop point with the same state. `inputs` is the number of inputs replayed.
    Replayed {
        /// The number of inputs replayed.
        inputs: u32,
    },
    /// The replay did not reach the saved state; the VM is at the checkpoint (stopped at its stop point, or before the start
    /// of the label the host started).
    Checkpoint {
        /// Why.
        reason: ReplayFallback,
    },
}

/// Why a load went back to the checkpoint instead of replaying ([`ReplayResult::Checkpoint`]).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayFallback {
    /// More inputs than [`VmConfig::replay_limit`] were made after the checkpoint, so they were not kept.
    Truncated,
    /// The checkpoint's stop point was not found in the scripts (the position went back to the start of the label).
    CheckpointLost,
    /// The `at`-th input (from 0) did not match: a different stop point was reached, or the value was not accepted.
    Diverged {
        /// The number of the input.
        at: u32,
    },
    /// A runtime error (or a limit) during the replay.
    Error,
    /// The replay reached the saved stop point, but the state differs from the save (the scripts or the host data changed).
    StateDiffers,
}

/// The kind of load failure.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadErrorKind {
    /// The magic does not match.
    BadMagic,
    /// An unknown format version.
    UnsupportedVersion(u32),
    /// The checksum of the schema table and payload (the footer) does not match.
    ChecksumMismatch,
    /// The checksum of the header does not match.
    HeaderChecksumMismatch,
    /// The header has flags this version does not know. The value is the flags read.
    UnsupportedFlags(u8),
    /// Written by a newer version of yomi, with fields this version does not know. The value is the revision read.
    UnsupportedRevision(u8),
    /// The length of the bytes differs from the lengths in the header (cut off, or with extra bytes after it).
    LengthMismatch,
    /// The body is broken.
    Corrupt,
    /// The saved label is not in the scripts.
    LabelNotFound(String),
    /// The names of the saved modules differ from the scripts' modules.
    ModuleMismatch(String),
    /// A command used by the program is not in the registry.
    CommandMissing(String),
    /// The arguments of the stop point could not be rebuilt.
    StopArgsFailed,
    /// A package's slice could not be restored (broken, or `migrate` returned `Err`). The value is the package name.
    PackageSlice(String),
    /// Cannot load with a registry made from a declaration file (it has no functions to run commands).
    DeclOnlyRegistry,
    /// The save is from a newer schema version than the scripts.
    SaveFromNewerVersion {
        /// The schema version of the save.
        saved: u32,
        /// The schema version of the scripts.
        current: u32,
        /// The package whose version it is (`None` for the root package).
        package: Option<String>,
    },
    /// The save is older than the oldest schema version the scripts support (`min_save_version`).
    SaveVersionUnsupported {
        /// The schema version of the save.
        saved: u32,
        /// The oldest supported version.
        min: u32,
        /// The package whose version it is (`None` for the root package).
        package: Option<String>,
    },
    /// Under `LoadPolicy::Strict`, variables whose saved type differs from the scripts (all of them).
    SchemaMismatch(Vec<SchemaDiff>),
    /// Under `LoadPolicy::Strict`, variables whose `migrate` conversion failed (all of them).
    MigrateFailed(Vec<String>),
    /// A compiled program written by another version of yomi (`Program::from_bytes`). The value is that version.
    VersionMismatch(String),
    /// A compiled program made with a registry whose declarations differ from the given registry (`Program::from_bytes`).
    RegistryMismatch,
    /// A flow could not be put back where it was saved: under `LoadPolicy::Strict` always, under `LoadPolicy::Lenient`
    /// when no label on its call stack can start again without made-up arguments. The value is the label
    /// (`module::label`) of the first such flow.
    PositionLost(String),
}

impl LoadErrorKind {
    /// The stable English name.
    pub fn code(&self) -> &'static str {
        match self {
            LoadErrorKind::BadMagic => "bad_magic",
            LoadErrorKind::UnsupportedVersion(_) => "unsupported_version",
            LoadErrorKind::ChecksumMismatch => "checksum_mismatch",
            LoadErrorKind::HeaderChecksumMismatch => "header_checksum_mismatch",
            LoadErrorKind::UnsupportedFlags(_) => "unsupported_flags",
            LoadErrorKind::UnsupportedRevision(_) => "unsupported_revision",
            LoadErrorKind::LengthMismatch => "length_mismatch",
            LoadErrorKind::Corrupt => "corrupt",
            LoadErrorKind::LabelNotFound(_) => "label_not_found",
            LoadErrorKind::ModuleMismatch(_) => "module_mismatch",
            LoadErrorKind::CommandMissing(_) => "command_missing",
            LoadErrorKind::StopArgsFailed => "stop_args_failed",
            LoadErrorKind::PackageSlice(_) => "package_slice",
            LoadErrorKind::DeclOnlyRegistry => "decl_only_registry",
            LoadErrorKind::SaveFromNewerVersion { .. } => "save_from_newer_version",
            LoadErrorKind::SaveVersionUnsupported { .. } => "save_version_unsupported",
            LoadErrorKind::SchemaMismatch(_) => "schema_mismatch",
            LoadErrorKind::MigrateFailed(_) => "migrate_failed",
            LoadErrorKind::VersionMismatch(_) => "version_mismatch",
            LoadErrorKind::RegistryMismatch => "registry_mismatch",
            LoadErrorKind::PositionLost(_) => "position_lost",
        }
    }
}

/// A load failure. Has no message text.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError {
    /// Kind.
    pub kind: LoadErrorKind,
    /// For [`LoadErrorKind::PositionLost`], the local variables that are used after the position and could not be put back
    /// (`module::label::variable`). Empty when the position was lost for another reason.
    pub locals: Vec<String>,
}

impl LoadError {
    pub(crate) fn new(kind: LoadErrorKind) -> Self {
        LoadError {
            kind,
            locals: Vec::new(),
        }
    }
}

impl core::fmt::Display for LoadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.kind.code())
    }
}

impl core::error::Error for LoadError {}
/// Makes a load failure of the given kind.
pub(super) fn fail<T>(kind: LoadErrorKind) -> Result<T, LoadError> {
    Err(LoadError::new(kind))
}

/// Why [`Vm::reload`] failed.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadError {
    /// The VM is not at a stop point.
    NotStopped,
    /// The state could not be handed over (the reasons of [`LoadError`]).
    Load(LoadError),
    /// The stop point of a flow could only be resolved as the start of a label (also when only a flow other than the
    /// one in front lost its position).
    PositionLost(ResolvedBy),
}

impl ReloadError {
    /// The stable name of the failure.
    pub fn code(&self) -> &'static str {
        match self {
            ReloadError::NotStopped => "not_stopped",
            ReloadError::Load(e) => e.kind.code(),
            ReloadError::PositionLost(_) => "position_lost",
        }
    }
}

impl core::fmt::Display for ReloadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.code())
    }
}

impl core::error::Error for ReloadError {}
