//! The project file `yomi.toml`: finding it, reading it, and the lint levels it sets.
//!
//! Only the tools read it; the core and the host crates do not. Arguments take priority over the file, and the file over
//! the defaults.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use toml::Spanned;
use toml::de::{DeTable, DeValue};
use yomi_core::{DiagCode, Diagnostic, Severity, StepRate};

use crate::deps::Loaded;

/// The file name of the project file.
pub const FILE_NAME: &str = "yomi.toml";

/// How a warning is treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Not reported.
    Allow,
    /// Reported as a warning (the default).
    Warn,
    /// Reported and counted as an error.
    Deny,
}

/// The levels of warnings set in `[lints]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lints(BTreeMap<&'static str, Level>);

impl Lints {
    /// The codes with a level set, in the order of their names.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, Level)> + '_ {
        self.0.iter().map(|(code, level)| (*code, *level))
    }

    /// The level of a code (`Warn` when not set).
    pub fn level(&self, code: DiagCode) -> Level {
        self.0.get(code.as_str()).copied().unwrap_or(Level::Warn)
    }

    /// Drops allowed warnings and turns denied warnings into errors. Errors are kept as they are.
    /// Warnings of the modules of `deps` are dropped too.
    pub fn apply(&self, diags: Vec<Diagnostic>, deps: Option<&Loaded>) -> Vec<Diagnostic> {
        diags
            .into_iter()
            .filter_map(|mut d| {
                if d.severity == Severity::Error {
                    return Some(d);
                }
                // Warnings of dependencies are not shown (like `--cap-lints` of Cargo)
                if deps.is_some_and(|deps| deps.is_dependency_module(&d.module)) {
                    return None;
                }
                match self.level(d.code) {
                    Level::Allow => None,
                    Level::Warn => Some(d),
                    Level::Deny => {
                        d.severity = Severity::Error;
                        Some(d)
                    }
                }
            })
            .collect()
    }

    /// Applies the levels to the result of `compile`. A denied warning makes a successful compilation fail with all the
    /// remaining diagnostics.
    pub fn apply_result<P>(
        &self,
        result: Result<(P, Vec<Diagnostic>), Vec<Diagnostic>>,
        deps: Option<&Loaded>,
    ) -> Result<(P, Vec<Diagnostic>), Vec<Diagnostic>> {
        match result {
            Ok((p, warnings)) => {
                let warnings = self.apply(warnings, deps);
                if warnings.iter().any(|d| d.severity == Severity::Error) {
                    Err(warnings)
                } else {
                    Ok((p, warnings))
                }
            }
            Err(diags) => Err(self.apply(diags, deps)),
        }
    }
}

/// A read project file. Paths are already joined to the project directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Project {
    /// The path of `yomi.toml` (as found, relative to the current directory when it was searched for).
    pub file: PathBuf,
    /// `project.name`.
    pub name: String,
    /// `project.version`.
    pub version: Option<semver::Version>,
    /// Whether there is `[lib]`: the modules are named under the package name even when this is the root package.
    pub lib: bool,
    /// `[dependencies]`, in the order of their names.
    pub dependencies: Vec<Dependency>,
    /// The directory to search for modules (`modules.root`, or the project directory).
    pub root: PathBuf,
    /// `modules.entry`, joined to `root`.
    pub entry: Option<PathBuf>,
    /// `host.decls`.
    pub decls: Option<PathBuf>,
    /// `[lints]`.
    pub lints: Lints,
    /// `[store]`.
    pub store: StoreSettings,
    /// `runs.store`, joined to the project directory.
    pub runs_store: Option<PathBuf>,
    /// `time.steps-per-second`: waits are counted in fixed steps.
    pub step_rate: Option<StepRate>,
    /// `[dialects]` (dialect name, converter module as written), in the order of their names.
    pub dialects: Vec<(String, String)>,
    /// `[workspace]`, when this is the root of a workspace.
    pub workspace: Option<WorkspaceSettings>,
}

/// `[workspace]` of the root of a workspace (section 6.23.10).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceSettings {
    /// `members`: directories relative to the root, with glob patterns.
    pub members: Vec<String>,
    /// `exclude`: directories relative to the root.
    pub exclude: Vec<String>,
    /// `[workspace.dependencies]`, in the order of their names (paths joined to the root).
    pub dependencies: Vec<Dependency>,
}

impl Project {
    /// Whether this is the root of a workspace without `[project]` (it has no package of its own).
    pub fn is_virtual(&self) -> bool {
        self.workspace.is_some() && self.name.is_empty()
    }
}

/// `options` with the packages of `loaded` (each dependency, and the root package when it is a library), so that
/// `pub(crate)` in them means that package. The dependencies come after the packages they depend on (the order their
/// saved variables are migrated in).
pub fn with_packages(
    options: yomi_core::CompileOptions,
    loaded: &Loaded,
) -> yomi_core::CompileOptions {
    let mut order: Vec<&String> = Vec::new();
    fn visit<'a>(name: &'a String, loaded: &'a Loaded, order: &mut Vec<&'a String>) {
        if order.contains(&name) {
            return;
        }
        if let Some((key, p)) = loaded.packages.get_key_value(name) {
            // A cycle is reported when the packages are loaded; the mark stops the walk here
            order.push(key);
            let at = order.len() - 1;
            for d in &p.dependencies {
                if let Some(k) = loaded.packages.keys().find(|k| *k == d) {
                    visit(k, loaded, order);
                }
            }
            let me = order.remove(at);
            order.push(me);
        }
    }
    for name in loaded.packages.keys() {
        visit(name, loaded, &mut order);
    }
    let options = order.into_iter().fold(options, |o, name| o.package(name));
    if loaded.root_lib {
        options.root_package(&loaded.root_name)
    } else {
        options
    }
}

/// Compile options with the dialects `dialects` (dialect name, converter module).
pub fn options_with(dialects: &[(String, String)]) -> yomi_core::CompileOptions {
    dialects
        .iter()
        .fold(yomi_core::CompileOptions::default(), |o, (n, m)| {
            o.dialect(n, m)
        })
}

impl Project {
    /// The dialects of the project and of its dependencies (name, converter module): those of `deps` when the
    /// dependencies are loaded, otherwise [`Project::program_dialects`].
    pub fn dialects_with(&self, deps: Option<&Loaded>) -> Vec<(String, String)> {
        deps.map_or_else(|| self.program_dialects(), |d| d.dialects.clone())
    }

    /// The dialects with the converter modules named as in the program (under the package's name for a library).
    pub fn program_dialects(&self) -> Vec<(String, String)> {
        self.dialects
            .iter()
            .map(|(n, m)| {
                let m = if self.lib {
                    format!("{}::{m}", self.name)
                } else {
                    m.clone()
                };
                (n.clone(), m)
            })
            .collect()
    }
}

/// `[store]`: the store that answers the stop commands of `store`. Paths are joined to the project directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoreSettings {
    /// `store.path`: the SQLite file (none: in memory).
    pub path: Option<PathBuf>,
    /// `store.migrations`: SQL files run in order on the SQLite file.
    pub migrations: Vec<PathBuf>,
    /// `[store.tables]`, in the order of the names.
    pub tables: Vec<StoreTable>,
}

/// One entry of `[store.tables]`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct StoreTable {
    /// The table.
    pub name: String,
    /// The full name of the `struct` its rows are (`main::Hero`).
    pub ty: String,
    /// The byte offset of the type's name in `yomi.toml`.
    pub offset: usize,
}

/// One entry of `[dependencies]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The key: the name of the package.
    pub name: String,
    /// Where the package is.
    pub source: DependencySource,
    /// `version`: the requirement on the package's `project.version`.
    pub version: Option<semver::VersionReq>,
    /// The byte offset of the key in the file.
    pub offset: usize,
}

/// Where a dependency is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencySource {
    /// `path`, joined to the project directory.
    Path(PathBuf),
    /// `git` with `tag` or `rev`.
    Git {
        /// The URL of the repository.
        url: String,
        /// The tag or the commit.
        reference: GitRef,
    },
    /// `workspace = true`: the entry of the same name in `[workspace.dependencies]`, read when the workspace is found.
    Workspace,
}

/// The revision of a git dependency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitRef {
    /// `tag`.
    Tag(String),
    /// `rev`.
    Rev(String),
}

impl GitRef {
    /// The query form used in the lock file (`tag=v1.0`).
    pub fn query(&self) -> String {
        match self {
            GitRef::Tag(t) => format!("tag={t}"),
            GitRef::Rev(r) => format!("rev={r}"),
        }
    }
}

/// Whether `name` can be the name of a package: ASCII lowercase letters, digits and `_`, starting with a letter, at most
/// 64 characters, and not a name that a module path cannot start with.
pub fn valid_package_name(name: &str) -> bool {
    let mut chars = name.chars();
    let starts = chars.next().is_some_and(|c| c.is_ascii_lowercase());
    let digits_after_v =
        name.len() > 1 && name.starts_with('v') && name[1..].bytes().all(|b| b.is_ascii_digit());
    starts
        && name.len() <= 64
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        && !yomi_core::is_reserved(name)
        && !matches!(name, "std" | "present" | "sketch" | "migrations" | "schema")
        && !digits_after_v
}

/// Why `name` cannot be the name of a dialect (`reserved_name`, `invalid_name`), or `None` when it can.
pub fn dialect_name_issue(name: &str) -> Option<&'static str> {
    if ["script", "migrations", "schema", "contract", "dialect"].contains(&name) {
        Some("reserved_name")
    } else if !is_module_ident(name) {
        Some("invalid_name")
    } else {
        None
    }
}

/// Whether `name` is an identifier that can be a module name (the name of a file `<name>.yomi`).
fn is_module_ident(name: &str) -> bool {
    !name.contains(['/', '.'])
        && matches!(yomi_core::module_from_path(&format!("{name}.yomi")),
            Some(Ok((ref m, _))) if *m == name)
}

/// A problem in a project file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// The byte offset in the file (0 when there is no place).
    pub offset: usize,
    /// Error or warning.
    pub severity: Severity,
    /// The code (`project_file_syntax` and so on).
    pub code: &'static str,
    /// The arguments of the code.
    pub args: Vec<(&'static str, String)>,
}

impl Issue {
    /// An error with `code` at `offset`.
    pub fn error(offset: usize, code: &'static str, args: Vec<(&'static str, String)>) -> Issue {
        Issue {
            offset,
            severity: Severity::Error,
            code,
            args,
        }
    }

    /// The line and column (1-based, in characters) in `text`.
    pub fn line_col(&self, text: &str) -> (u32, u32) {
        let before = &text[..self.offset.min(text.len())];
        let line = before.matches('\n').count() as u32 + 1;
        let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) as u32 + 1;
        (line, col)
    }
}

/// Searches `start` and its parents for `yomi.toml`. The result keeps the form of `start` (a relative start gives a
/// relative path such as `../yomi.toml`).
pub fn find(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        let candidate = dir.join(FILE_NAME);
        if candidate.is_file() {
            return Some(candidate);
        }
        let real = std::fs::canonicalize(if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &dir
        })
        .ok()?;
        real.parent()?;
        dir = match dir.components().next_back() {
            Some(Component::Normal(_)) => {
                let mut p = dir.clone();
                p.pop();
                p
            }
            _ => dir.join(".."),
        };
    }
}

/// Whether `path` is the top of a file system (`/`, or a drive such as `C:\`), also through `..` or a symbolic link. It
/// cannot be given as the directory to search for modules: the search would read the whole drive.
pub fn is_drive_top(path: &Path) -> bool {
    let real = if path.as_os_str().is_empty() {
        std::fs::canonicalize(".")
    } else {
        std::fs::canonicalize(path)
    };
    let real = real.unwrap_or_else(|_| path.to_path_buf());
    real.has_root() && real.parent().is_none()
}

/// The directory to start searching from for a command given `file` (its directory), or the current directory.
pub fn start_of(file: Option<&Path>) -> PathBuf {
    file.and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Reads a project file. The project is `None` when there are errors; the issues include the warnings.
pub fn load(path: &Path) -> (Option<Project>, Vec<Issue>, String) {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let (project, issues) = parse(path, &text, yomi_core::version());
            (project, issues, text)
        }
        Err(e) => (
            None,
            vec![Issue::error(
                0,
                "project_file_read",
                vec![("reason", e.to_string())],
            )],
            String::new(),
        ),
    }
}

/// Reads the text of a project file at `path`. `current` is the version of yomi to compare `yomi-version` with.
pub fn parse(path: &Path, text: &str, current: &str) -> (Option<Project>, Vec<Issue>) {
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut issues = Vec::new();
    let table = match DeTable::parse(text) {
        Ok(t) => t,
        Err(e) => {
            let offset = e.span().map_or(0, |s| s.start);
            issues.push(Issue::error(
                offset,
                "project_file_syntax",
                vec![("message", e.message().trim().to_string())],
            ));
            return (None, issues);
        }
    };
    let mut project = Project {
        file: path.to_path_buf(),
        root: join(dir, "."),
        ..Project::default()
    };
    let mut entry = None;
    let mut name_offset = None;
    let mut has_project = false;
    for (key, value) in table.get_ref() {
        let name = key.get_ref().as_ref();
        let Some(items) = sub_table(name, value, &mut issues) else {
            continue;
        };
        match name {
            "project" => has_project = true,
            "lib" => project.lib = true,
            "dependencies" => {
                for (k, v) in items {
                    if let Some(d) = dependency(dir, k, v, &mut issues) {
                        project.dependencies.push(d);
                    }
                }
                continue;
            }
            "workspace" => {
                let ws = project.workspace.get_or_insert_with(Default::default);
                for (k, v) in items {
                    let k_name = k.get_ref().as_ref();
                    let full = format!("workspace.{k_name}");
                    match k_name {
                        "members" => {
                            ws.members = strings(&full, v, &mut issues).unwrap_or_default()
                        }
                        "exclude" => {
                            ws.exclude = strings(&full, v, &mut issues).unwrap_or_default()
                        }
                        "dependencies" => match v.get_ref() {
                            DeValue::Table(t) => {
                                for (dk, dv) in t {
                                    if let Some(d) = dependency(dir, dk, dv, &mut issues) {
                                        ws.dependencies.push(d);
                                    }
                                }
                                ws.dependencies.sort_by(|a, b| a.name.cmp(&b.name));
                            }
                            _ => issues.push(type_error(&full, "table", v)),
                        },
                        _ => issues.push(unknown(&full, k)),
                    }
                }
                continue;
            }
            "dialects" => {
                for (k, v) in items {
                    let key = k.get_ref().to_string();
                    let Some(module) = string(&format!("dialects.{key}"), v, &mut issues) else {
                        continue;
                    };
                    match dialect_name_issue(&key) {
                        Some(r) => issues.push(Issue::error(
                            k.span().start,
                            "project_file_dialect",
                            vec![("key", key), ("reason", r.to_string())],
                        )),
                        None => project.dialects.push((key, module)),
                    }
                }
                project.dialects.sort();
                continue;
            }
            _ => {}
        }
        for (k, v) in items {
            let k_name = k.get_ref().as_ref();
            let full = format!("{name}.{k_name}");
            match (name, k_name) {
                ("project", "name") => {
                    if let Some(n) = string(&full, v, &mut issues) {
                        if !valid_package_name(&n) {
                            issues.push(package_error(v.span().start, &full, &n));
                        }
                        name_offset = Some(v.span().start);
                        project.name = n;
                    }
                }
                ("project", "version") => {
                    if let Some(text) = string(&full, v, &mut issues) {
                        match semver::Version::parse(&text) {
                            Ok(version) => project.version = Some(version),
                            Err(_) => issues.push(package_error(v.span().start, &full, &text)),
                        }
                    }
                }
                // Reserved for language editions; no edition exists yet, so every value is an error (an older yomi must
                // not quietly read a project written for an edition it does not know)
                ("project", "edition") => {
                    if let Some(value) = string(&full, v, &mut issues) {
                        issues.push(Issue::error(
                            v.span().start,
                            "project_file_edition",
                            vec![("value", value)],
                        ));
                    }
                }
                ("project", "yomi-version") => {
                    if let Some(required) = string(&full, v, &mut issues) {
                        check_version(&required, current, v.span().start, &mut issues);
                    }
                }
                ("modules", "root") => {
                    if let Some(s) = string(&full, v, &mut issues) {
                        project.root = join(dir, &s);
                        // The project directory itself may be there (`/yomi.toml`); then every search is of the drive
                        if is_drive_top(&project.root) && !is_drive_top(&join(dir, ".")) {
                            issues.push(Issue::error(
                                v.span().start,
                                "project_file_root",
                                vec![("value", s)],
                            ));
                        }
                    }
                }
                ("modules", "entry") => entry = string(&full, v, &mut issues),
                ("host", "decls") => {
                    project.decls = string(&full, v, &mut issues).map(|s| join(dir, &s));
                }
                ("store", "path") => {
                    project.store.path = string(&full, v, &mut issues).map(|s| join(dir, &s));
                }
                ("runs", "store") => {
                    project.runs_store = string(&full, v, &mut issues).map(|s| join(dir, &s));
                }
                ("time", "steps-per-second") => {
                    project.step_rate = step_rate(&full, v, &mut issues);
                }
                ("store", "tables") => match v.get_ref() {
                    DeValue::Table(t) => {
                        for (name, ty) in t {
                            let key = format!("store.tables.{}", name.get_ref());
                            let offset = ty.span().start;
                            if let Some(ty) = string(&key, ty, &mut issues) {
                                project.store.tables.push(StoreTable {
                                    name: name.get_ref().to_string(),
                                    ty,
                                    offset,
                                });
                            }
                        }
                        project.store.tables.sort();
                    }
                    _ => issues.push(type_error(&full, "table", v)),
                },
                ("store", "migrations") => {
                    if let Some(list) = strings(&full, v, &mut issues) {
                        project.store.migrations = list.iter().map(|s| join(dir, s)).collect();
                    }
                }
                ("lints", code) => {
                    if let Some((code, level)) = lint(code, k.span().start, v, &mut issues) {
                        project.lints.0.insert(code, level);
                    }
                }
                _ => issues.push(unknown(&full, k)),
            }
        }
    }
    project.entry = entry.map(|e| join(&project.root, &e));
    if project.workspace.is_some() && !has_project {
        // A virtual root of a workspace has `[workspace]` only (section 6.23.10)
        for (k, _) in table.get_ref() {
            if k.get_ref() != "workspace" {
                issues.push(unknown(k.get_ref(), k));
            }
        }
        issues.sort_by_key(|i| i.offset);
        let failed = issues.iter().any(|i| i.severity == Severity::Error);
        let virtual_root = Project {
            file: project.file,
            root: project.root,
            workspace: project.workspace,
            ..Project::default()
        };
        return (if failed { None } else { Some(virtual_root) }, issues);
    }
    let project_offset = table
        .get_ref()
        .iter()
        .find(|(k, _)| k.get_ref() == "project")
        .map_or(0, |(k, _)| k.span().start);
    for (missing, key) in [
        (
            name_offset.is_none() && project.name.is_empty(),
            "project.name",
        ),
        (
            project.version.is_none() && !has_version_issue(&issues),
            "project.version",
        ),
    ] {
        if missing {
            issues.push(Issue::error(
                if has_project { project_offset } else { 0 },
                "project_file_missing_key",
                vec![("key", key.to_string())],
            ));
        }
    }
    issues.sort_by_key(|i| i.offset);
    let failed = issues.iter().any(|i| i.severity == Severity::Error);
    (if failed { None } else { Some(project) }, issues)
}

/// `base` joined with `path`, without a leading `./` (paths are shown as they are; section 6.1).
fn join(base: &Path, path: &str) -> PathBuf {
    if base.as_os_str().is_empty() || base == Path::new(".") {
        PathBuf::from(path)
    } else if path == "." {
        base.to_path_buf()
    } else {
        base.join(path)
    }
}

/// The items of a top-level table, or `None` (with an issue) when the name is unknown or the value is not a table.
fn sub_table<'a, 'i>(
    name: &str,
    value: &'a Spanned<DeValue<'i>>,
    issues: &mut Vec<Issue>,
) -> Option<&'a DeTable<'i>> {
    if !matches!(
        name,
        "project"
            | "modules"
            | "host"
            | "lints"
            | "lib"
            | "dependencies"
            | "store"
            | "runs"
            | "time"
            | "dialects"
            | "workspace"
    ) {
        issues.push(Issue {
            offset: value.span().start,
            severity: Severity::Warning,
            code: "project_file_unknown_key",
            args: vec![("key", name.to_string())],
        });
        return None;
    }
    match value.get_ref() {
        DeValue::Table(t) => Some(t),
        _ => {
            issues.push(type_error(name, "table", value));
            None
        }
    }
}

fn has_version_issue(issues: &[Issue]) -> bool {
    issues.iter().any(|i| {
        i.args
            .iter()
            .any(|(n, v)| *n == "key" && v == "project.version")
    })
}

fn package_error(offset: usize, key: &str, value: &str) -> Issue {
    Issue::error(
        offset,
        "project_file_package",
        vec![("key", key.to_string()), ("value", value.to_string())],
    )
}

/// Reads one entry of `[dependencies]`.
fn dependency(
    dir: &Path,
    key: &Spanned<std::borrow::Cow<'_, str>>,
    value: &Spanned<DeValue<'_>>,
    issues: &mut Vec<Issue>,
) -> Option<Dependency> {
    let name = key.get_ref().to_string();
    let offset = key.span().start;
    let source_error = |issues: &mut Vec<Issue>| {
        issues.push(Issue::error(
            offset,
            "dependency_source",
            vec![("name", name.clone())],
        ));
    };
    if !valid_package_name(&name) {
        issues.push(package_error(
            offset,
            &format!("dependencies.{name}"),
            &name,
        ));
        return None;
    }
    let items = match value.get_ref() {
        DeValue::Table(t) => t,
        DeValue::String(_) => {
            issues.push(Issue::error(
                offset,
                "dependency_registry_unsupported",
                vec![("name", name)],
            ));
            return None;
        }
        _ => {
            issues.push(type_error(&format!("dependencies.{name}"), "table", value));
            return None;
        }
    };
    let (mut path, mut git, mut tag, mut rev, mut version) = (None, None, None, None, None);
    let mut failed = false;
    let mut inherited = None;
    for (k, v) in items {
        let k_name = k.get_ref().as_ref();
        let full = format!("dependencies.{name}.{k_name}");
        let slot = match k_name {
            "workspace" => {
                match v.get_ref() {
                    DeValue::Boolean(b) => inherited = Some(*b),
                    _ => {
                        issues.push(type_error(&full, "boolean", v));
                        failed = true;
                    }
                }
                continue;
            }
            "path" => &mut path,
            "git" => &mut git,
            "tag" => &mut tag,
            "rev" => &mut rev,
            "version" => &mut version,
            _ => {
                issues.push(unknown(&full, k));
                continue;
            }
        };
        match string(&full, v, issues) {
            Some(s) => *slot = Some((s, v.span().start)),
            None => failed = true,
        }
    }
    if failed {
        return None;
    }
    if let Some(inherit) = inherited {
        if !inherit || items.len() != 1 {
            source_error(issues);
            return None;
        }
        return Some(Dependency {
            name,
            source: DependencySource::Workspace,
            version: None,
            offset,
        });
    }
    let version = match version {
        Some((text, at)) => match semver::VersionReq::parse(&text) {
            Ok(r) => Some(r),
            Err(_) => {
                issues.push(package_error(
                    at,
                    &format!("dependencies.{name}.version"),
                    &text,
                ));
                return None;
            }
        },
        None => None,
    };
    let source = match (path, git, tag, rev) {
        (Some((p, _)), None, None, None) => DependencySource::Path(join(dir, &p)),
        (None, Some((url, _)), Some((t, _)), None) => DependencySource::Git {
            url,
            reference: GitRef::Tag(t),
        },
        (None, Some((url, _)), None, Some((r, at))) => {
            if r.len() < 7 || !r.bytes().all(|b| b.is_ascii_hexdigit()) {
                issues.push(package_error(at, &format!("dependencies.{name}.rev"), &r));
                return None;
            }
            DependencySource::Git {
                url,
                reference: GitRef::Rev(r.to_ascii_lowercase()),
            }
        }
        (None, None, None, None) if version.is_some() => {
            issues.push(Issue::error(
                offset,
                "dependency_registry_unsupported",
                vec![("name", name)],
            ));
            return None;
        }
        _ => {
            source_error(issues);
            return None;
        }
    };
    Some(Dependency {
        name,
        source,
        version,
        offset,
    })
}

fn unknown(full: &str, key: &Spanned<std::borrow::Cow<'_, str>>) -> Issue {
    Issue {
        offset: key.span().start,
        severity: Severity::Warning,
        code: "project_file_unknown_key",
        args: vec![("key", full.to_string())],
    }
}

fn type_error(key: &str, expected: &str, value: &Spanned<DeValue<'_>>) -> Issue {
    Issue::error(
        value.span().start,
        "project_file_type",
        vec![("key", key.to_string()), ("expected", expected.to_string())],
    )
}

fn string(key: &str, value: &Spanned<DeValue<'_>>, issues: &mut Vec<Issue>) -> Option<String> {
    match value.get_ref() {
        DeValue::String(s) => Some(s.to_string()),
        _ => {
            issues.push(type_error(key, "string", value));
            None
        }
    }
}

fn step_rate(key: &str, value: &Spanned<DeValue<'_>>, issues: &mut Vec<Issue>) -> Option<StepRate> {
    let rate = match value.get_ref() {
        DeValue::Integer(n) => u32::from_str_radix(n.as_str(), n.radix())
            .ok()
            .and_then(StepRate::new),
        _ => None,
    };
    if rate.is_none() {
        issues.push(type_error(key, "positive integer", value));
    }
    rate
}

fn strings(
    key: &str,
    value: &Spanned<DeValue<'_>>,
    issues: &mut Vec<Issue>,
) -> Option<Vec<String>> {
    let items: Option<Vec<String>> = match value.get_ref() {
        DeValue::Array(a) => a
            .iter()
            .map(|v| match v.get_ref() {
                DeValue::String(s) => Some(s.to_string()),
                _ => None,
            })
            .collect(),
        _ => None,
    };
    if items.is_none() {
        issues.push(type_error(key, "list of strings", value));
    }
    items
}

fn lint(
    code: &str,
    offset: usize,
    value: &Spanned<DeValue<'_>>,
    issues: &mut Vec<Issue>,
) -> Option<(&'static str, Level)> {
    let level = match value.get_ref() {
        DeValue::String(s) if s == "allow" => Level::Allow,
        DeValue::String(s) if s == "warn" => Level::Warn,
        DeValue::String(s) if s == "deny" => Level::Deny,
        _ => {
            issues.push(type_error(&format!("lints.{code}"), "lint level", value));
            return None;
        }
    };
    match DiagCode::ALL
        .iter()
        .find(|c| c.as_str() == code && c.severity() == Severity::Warning)
    {
        Some(c) => Some((c.as_str(), level)),
        None => {
            issues.push(Issue::error(
                offset,
                "project_file_lint_code",
                vec![("code", code.to_string())],
            ));
            None
        }
    }
}

/// `major.minor[.patch]` as numbers.
fn version_parts(s: &str) -> Option<[u64; 3]> {
    let parts: Vec<&str> = s.split('.').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut out = [0; 3];
    for (slot, p) in out.iter_mut().zip(&parts) {
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = p.parse().ok()?;
    }
    Some(out)
}

fn check_version(required: &str, current: &str, offset: usize, issues: &mut Vec<Issue>) {
    // The current version may carry a pre-release suffix (`0.9.0-dev`); only the numbers are compared
    let current_numbers = current.split(['-', '+']).next().unwrap_or(current);
    let newer = match (version_parts(required), version_parts(current_numbers)) {
        (Some(r), Some(c)) => r > c,
        (None, _) => {
            issues.push(Issue::error(
                offset,
                "project_file_version",
                vec![
                    ("required", required.to_string()),
                    ("current", String::new()),
                ],
            ));
            return;
        }
        (Some(_), None) => false,
    };
    if newer {
        issues.push(Issue::error(
            offset,
            "project_file_version",
            vec![
                ("required", required.to_string()),
                ("current", current.to_string()),
            ],
        ));
    }
}

#[cfg(test)]
mod tests;
