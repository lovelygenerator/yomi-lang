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
}

/// Reads the command and arguments a save is stopped at, without the scripts, the registry or a VM (`spec/host/04-save/`,
/// 4.9). `Ok(None)` if the save has no history (`VmConfig::history_limit` was 0).
///
/// It checks the magic, the format version, the checksum and the body like a load does. It does not check the schema, apply
/// migrations or resolve the position.
pub fn pending_stop(save: &[u8]) -> Result<Option<PendingStop>, LoadError> {
    let (body, _, history) = decode_save(save)?;
    Ok(history.last().map(|r| PendingStop {
        label: r.label.clone(),
        key: r.key.clone(),
        command: r.command.clone(),
        args: r.args.clone(),
        schema_version: body.schema_version,
    }))
}

/// The report of a load.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadReport {
    /// How the position was found. When there is a call stack, the least reliable method among the stop point and the call
    /// lines (`Hash` is less reliable than `Id`, `Ordinal` than `Hash`, `LabelStart` than `Ordinal`).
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
    /// Variables converted by `migrate` (`module.variable`; renamed variables have the new name).
    pub migrated_vars: Vec<String>,
    /// Variables whose `migrate` conversion failed and were reset to their initial values under `LoadPolicy::Lenient`
    /// (if any, it goes back to the start of the label).
    pub migrate_failed_vars: Vec<String>,
    /// The report from reading the persistent data in [`VmConfig::persistent`] (`None` if not given).
    pub persistent: Option<PersistentReport>,
}

/// The kind of load failure.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadErrorKind {
    /// The magic does not match.
    BadMagic,
    /// An unknown format version.
    UnsupportedVersion(u32),
    /// The checksum does not match.
    ChecksumMismatch,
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
    },
    /// The save is older than the oldest schema version the scripts support (`min_save_version`).
    SaveVersionUnsupported {
        /// The schema version of the save.
        saved: u32,
        /// The oldest supported version.
        min: u32,
    },
    /// Under `LoadPolicy::Strict`, variables whose saved type differs from the scripts (all of them).
    SchemaMismatch(Vec<SchemaDiff>),
    /// Under `LoadPolicy::Strict`, variables whose `migrate` conversion failed (all of them).
    MigrateFailed(Vec<String>),
}

impl LoadErrorKind {
    /// The stable English name.
    pub fn code(&self) -> &'static str {
        match self {
            LoadErrorKind::BadMagic => "bad_magic",
            LoadErrorKind::UnsupportedVersion(_) => "unsupported_version",
            LoadErrorKind::ChecksumMismatch => "checksum_mismatch",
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
        }
    }
}

/// A load failure. Has no message text.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError {
    /// Kind.
    pub kind: LoadErrorKind,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.kind.code())
    }
}

impl std::error::Error for LoadError {}
/// Makes a load failure of the given kind.
pub(super) fn fail<T>(kind: LoadErrorKind) -> Result<T, LoadError> {
    Err(LoadError { kind })
}

/// Why [`Vm::reload`] failed.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadError {
    /// The VM is not at a stop point.
    NotStopped,
    /// The state could not be handed over (the reasons of [`LoadError`]).
    Load(LoadError),
    /// The stop point could only be resolved as the start of a label.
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

impl std::fmt::Display for ReloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code())
    }
}

impl std::error::Error for ReloadError {}
