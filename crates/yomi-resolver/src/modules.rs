//! Collects the modules (`.yomi` files) of a project.
//!
//! The name of a module is its path relative to the search directory, without the extension and with separators replaced
//! by `::` (`story/ch1.yomi` and `story/ch1.script.yomi` are `story::ch1`; section 4.1 of
//! `spec/language/09-modules/`). The file name also gives the file kind (9.2).
//! The core does not read files, so collecting them is done here.

use std::fs;
use std::path::{Path, PathBuf};

use yomi_core::SourceKind;

/// The source of a collected module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// The name of the module (the path from the search directory; `story::ch1`).
    pub module: String,
    /// The path of the file used for display.
    pub path: String,
    /// The source.
    pub source: String,
    /// The file kind (from the file name).
    pub kind: SourceKind,
    /// The dialect's name for a file in a dialect (`name.<dialect>.yomi`).
    pub dialect: Option<String>,
    /// The dependency the file comes from (its name is in front of `module`); `None` for the root package's files.
    pub package: Option<String>,
}

/// The module name of the save migration file in diagnostics, and the name the old file name `migrations.yomi` gets as a
/// collected file.
pub const MIGRATIONS: &str = "migrations";

impl SourceFile {
    /// Whether this is the save migration file (`name.migrations.yomi`, or the old name `migrations.yomi`; an input of
    /// save migration, not a module).
    pub fn is_migrations(&self) -> bool {
        self.kind == SourceKind::Migrations
            || (self.kind == SourceKind::Core && self.module == MIGRATIONS)
    }

    /// Whether this is a frozen schema (`schema/vN.schema.yomi`, or the old name `schema/vN.yomi`; also not a module).
    pub fn is_frozen_schema(&self) -> bool {
        self.kind == SourceKind::Schema
            || (self.kind == SourceKind::Core && self.module.starts_with("schema::"))
    }

    /// The dependency whose save migration file or frozen schema this is, with the module name within it (`ui_kit::save`
    /// is `ui_kit`'s `save`, `ui_kit::schema::v2` its `schema::v2`); `None` for the root package's and for modules.
    fn package_input(&self) -> Option<(&str, &str)> {
        let p = self.package.as_deref()?;
        if !(self.is_migrations() || self.is_frozen_schema()) {
            return None;
        }
        let m = self.module.strip_prefix(p)?.strip_prefix("::")?;
        Some((p, m))
    }

    /// Whether this is the root package's (a module, or the root's save migration file or frozen schema).
    pub fn is_root_input(&self) -> bool {
        self.package_input().is_none()
    }

    /// The module name that the compiler's diagnostics give for this file (`migrations`, `schema/v2`, or the module; a
    /// dependency's are under its name: `ui_kit::migrations`, `ui_kit::schema/v2`).
    pub fn diag_module(&self) -> String {
        let (package, module) = match self.package_input() {
            Some((p, m)) => (Some(p), m),
            None => (None, self.module.as_str()),
        };
        let own = if self.is_migrations() {
            MIGRATIONS.to_string()
        } else if self.is_frozen_schema() {
            module.replace("::", "/")
        } else {
            return self.module.clone();
        };
        match package {
            Some(p) => format!("{p}::{own}"),
            None => own,
        }
    }

    /// The path relative to the search directory, rebuilt from the module name and the kind (`schema/v2.schema.yomi`). A
    /// dependency's save migration file and frozen schemas have its name in front (`ui_kit::schema/v2.schema.yomi`).
    pub fn relative_path(&self) -> String {
        if let Some((p, m)) = self.package_input() {
            let inner = SourceFile {
                module: m.to_string(),
                ..self.clone()
            };
            return format!("{p}::{}", inner.relative_path());
        }
        let base = self.module.replace("::", "/");
        match self.kind.dsl_name().or(self.dialect.as_deref()) {
            Some(dsl) => format!("{base}.{dsl}.yomi"),
            None => format!("{base}.yomi"),
        }
    }
}

impl SourceFile {
    /// The file as an input of the compiler: a module by its name, the save migration file and frozen schemas by their
    /// paths (the old names `migrations.yomi` and `schema/vN.yomi` are kept so that the compiler reports them).
    pub fn source(&self) -> yomi_core::Source<'_> {
        if self.is_migrations() {
            yomi_core::Source::new(SourceKind::Migrations, self.relative_path(), &self.source)
        } else if self.is_frozen_schema() {
            yomi_core::Source::new(SourceKind::Schema, self.relative_path(), &self.source)
        } else {
            match &self.dialect {
                Some(d) => {
                    yomi_core::Source::dialect(self.module.as_str(), d.as_str(), &self.source)
                }
                None => yomi_core::Source::new(self.kind, self.module.as_str(), &self.source),
            }
        }
    }
}

/// Every collected file as an input of the compiler.
pub fn sources(files: &[SourceFile]) -> Vec<yomi_core::Source<'_>> {
    files.iter().map(SourceFile::source).collect()
}

/// The path of a module's file, used to display diagnostics. If the module is not found, the path of the first file.
pub fn path_of(files: &[SourceFile], module: &str) -> String {
    files
        .iter()
        .find(|f| f.diag_module() == module)
        .or_else(|| files.first())
        .map(|f| f.path.clone())
        .unwrap_or_default()
}

/// The reason they could not be collected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollectError {
    /// A file or directory cannot be read.
    Read {
        /// The path, as shown.
        path: String,
        /// The message of the system.
        reason: String,
    },
    /// The entry file is not under the search directory.
    EntryOutsideRoot {
        /// The entry file, as shown.
        path: String,
        /// The search directory, as shown.
        root: String,
    },
    /// The file name names a DSL that does not exist (`name.dsl.yomi`).
    UnknownDsl {
        /// The path, as shown.
        path: String,
        /// The name of the DSL.
        name: String,
    },
    /// A problem with dependencies at a place in a file (`dependency_shadowed`, `dependency_undeclared`).
    Located {
        /// The path, as shown.
        path: String,
        /// The line (1-based).
        line: u32,
        /// The column (1-based, in characters).
        col: u32,
        /// The code.
        code: &'static str,
        /// The arguments of the code.
        args: Vec<(&'static str, String)>,
    },
}

/// The start label as `module.label`: a name with a `.` is used as it is, a plain label name refers to the module of the entry
/// file, and without one it is the `start` label of that module.
pub fn start_label(files: &[SourceFile], entry: usize, start: Option<String>) -> String {
    let entry_module = &files[entry].module;
    match start {
        Some(s) if s.contains("::") => s,
        Some(s) => format!("{entry_module}::{s}"),
        None => format!("{entry_module}::start"),
    }
}

/// Collects the entry file and the `.yomi` under the search directory (`root`; if absent, the directory of the entry
/// file). Returns the modules (in path order) and the index of the entry file. The modules of
/// the dependencies are added with [`Loaded::extend`](crate::deps::Loaded::extend).
///
/// If the entry file cannot be read, fails without searching for others.
pub fn collect(
    entry: &Path,
    root: Option<&Path>,
) -> Result<(Vec<SourceFile>, usize), Vec<CollectError>> {
    let read = |path: &Path| {
        fs::read_to_string(path).map_err(|e| CollectError::Read {
            path: shown(path),
            reason: e.to_string(),
        })
    };
    let entry_source = read(entry).map_err(|e| vec![e])?;
    let root: PathBuf = match root {
        Some(r) => r.to_path_buf(),
        None => match entry.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        },
    };
    let mut paths = Vec::new();
    let entry_canonical = fs::canonicalize(entry).ok();
    walk(&root, &mut paths, entry_canonical.as_deref()).map_err(|e| vec![e])?;
    paths.sort();

    let mut errors = Vec::new();
    let mut files: Vec<SourceFile> = Vec::new();
    let mut entry_index = None;
    for path in paths {
        let is_entry = entry_canonical.is_some() && fs::canonicalize(&path).ok() == entry_canonical;
        // The entry file is displayed with the path exactly as given
        let shown = if is_entry {
            shown(entry)
        } else {
            shown_under(&root, &path)
        };
        let module = module_name(&path, &root);
        let (kind, dialect) = match file_kind(&path) {
            Ok(k) => k,
            Err(name) => {
                errors.push(CollectError::UnknownDsl { path: shown, name });
                continue;
            }
        };
        let source = if is_entry {
            entry_source.clone()
        } else {
            match read(&path) {
                Ok(s) => s,
                Err(e) => {
                    errors.push(e);
                    continue;
                }
            }
        };
        if is_entry {
            entry_index = Some(files.len());
        }
        files.push(SourceFile {
            module,
            path: shown,
            source,
            kind,
            dialect,
            package: None,
        });
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    match entry_index {
        Some(i) => Ok((files, i)),
        None => Err(vec![CollectError::EntryOutsideRoot {
            path: shown(entry),
            root: shown(&root),
        }]),
    }
}

/// Collects every `.yomi` under the directory `root` (modules, `migrations.yomi` and the frozen schemas).
pub fn collect_dir(root: &Path) -> Result<Vec<SourceFile>, Vec<CollectError>> {
    let paths = scripts_under(root).map_err(|e| vec![e])?;
    let mut files = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        let (kind, dialect) = match file_kind(&path) {
            Ok(k) => k,
            Err(name) => {
                errors.push(CollectError::UnknownDsl {
                    path: shown_under(root, &path),
                    name,
                });
                continue;
            }
        };
        match fs::read_to_string(&path) {
            Ok(source) => files.push(SourceFile {
                module: module_name(&path, root),
                path: shown_under(root, &path),
                source,
                kind,
                dialect,
                package: None,
            }),
            Err(e) => errors.push(CollectError::Read {
                path: shown_under(root, &path),
                reason: e.to_string(),
            }),
        }
    }
    if errors.is_empty() {
        Ok(files)
    } else {
        Err(errors)
    }
}

/// The file kind of a `.yomi` from its file name (`name.yomi` is the core language, `name.script.yomi` a script), with
/// the dialect's name for a file in a dialect (`name.diagram.yomi`). `Err` with the DSL name if the name is neither a DSL
/// nor a dialect.
pub fn file_kind(path: &Path) -> Result<(SourceKind, Option<String>), String> {
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let stem = file.strip_suffix(".yomi").unwrap_or(&file);
    match stem.split_once('.') {
        None => Ok((SourceKind::Core, None)),
        Some((_, dsl)) => match SourceKind::from_dsl_name(dsl) {
            Some(k) => Ok((k, None)),
            // A DSL name that is an identifier names a dialect (`spec/host/20-dialects.md` 20.3)
            None => match yomi_core::Source::from_path(&format!("{dsl}.{dsl}.yomi"), "") {
                Some(Ok(s)) if s.kind == SourceKind::Dialect => {
                    Ok((SourceKind::Dialect, Some(dsl.to_string())))
                }
                _ => Err(dsl.to_string()),
            },
        },
    }
}

/// Makes a module name from the path of a `.yomi`. Joins with `::` each component of the path relative to `root`,
/// without the part of the file name from its first `.` (only the file name if it is not under `root`).
pub fn module_name(path: &Path, root: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let mut parts: Vec<String> = rel
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if let Some(last) = parts.last_mut()
        && let Some((base, _)) = last.split_once('.')
    {
        *last = base.to_string();
    }
    parts.join("::")
}

/// A path as shown in diagnostics, errors and reports: `/` is the separator on every OS (6.1).
pub fn shown(path: &Path) -> String {
    with_slashes(&path.display().to_string(), std::path::MAIN_SEPARATOR)
}

/// A file found under the directory `root`, as shown: `root` as given and the relative path joined with `/`, with
/// nothing in front when `root` is `.` (6.1).
pub fn shown_under(root: &Path, path: &Path) -> String {
    let Ok(rel) = path.strip_prefix(root) else {
        return shown(path);
    };
    let rel = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    if root.as_os_str().is_empty() || root == Path::new(".") {
        rel
    } else {
        format!("{}/{rel}", shown(root).trim_end_matches('/'))
    }
}

fn with_slashes(text: &str, separator: char) -> String {
    if separator == '/' {
        text.to_string()
    } else {
        text.replace(separator, "/")
    }
}

/// The paths of the `.yomi` under a directory (in path order).
pub fn scripts_under(dir: &Path) -> Result<Vec<PathBuf>, CollectError> {
    let mut out = Vec::new();
    walk(dir, &mut out, None)?;
    out.sort();
    Ok(out)
}

/// Collects the paths of the `.yomi` under a directory recursively (directories that are symbolic links are not
/// followed).
///
/// Directories and files whose names start with `.` (`.git`, editor temporary files and so on) are skipped, and so is
/// `tests/dialects` right under `dir` (the cases of `yomi dialect test`; section 6.26). Contract files (`*.contract.yomi`, read by
/// `yomi verify`) are not sources and are skipped too. A directory under `dir` with a `yomi.toml` is another project and is
/// skipped. However, `keep` (the normalized path of the entry file) is collected even if it is a hidden file or under a
/// skipped directory.
fn walk(dir: &Path, out: &mut Vec<PathBuf>, keep: Option<&Path>) -> Result<(), CollectError> {
    walk_in(dir, out, keep, &dir.join(DIALECT_CASES))
}

/// The directory of the cases of `yomi dialect test`, relative to the project directory (not searched for modules).
pub const DIALECT_CASES: &str = "tests/dialects";

/// Whether `dir` has a `yomi.toml`: under a search directory, such a directory is another project (6.1).
pub fn is_project(dir: &Path) -> bool {
    dir.join(crate::project::FILE_NAME).is_file()
}

/// Whether `path` is `keep` (a normalized path) or a directory above it.
pub fn holds(path: &Path, keep: Option<&Path>) -> bool {
    keep.is_some_and(|k| fs::canonicalize(path).is_ok_and(|p| k.starts_with(p)))
}

fn walk_in(
    dir: &Path,
    out: &mut Vec<PathBuf>,
    keep: Option<&Path>,
    cases: &Path,
) -> Result<(), CollectError> {
    let fail = |path: &Path, e: std::io::Error| CollectError::Read {
        path: shown(path),
        reason: e.to_string(),
    };
    for e in fs::read_dir(dir).map_err(|e| fail(dir, e))? {
        let e = e.map_err(|e| fail(dir, e))?;
        let path = e.path();
        let kind = e.file_type().map_err(|e| fail(&path, e))?;
        let hidden = e.file_name().to_string_lossy().starts_with('.');
        if kind.is_dir() {
            if (hidden || path == cases || is_project(&path)) && !holds(&path, keep) {
                continue;
            }
            walk_in(&path, out, keep, cases)?;
        } else if hidden && !holds(&path, keep) {
            continue;
        } else if path.extension().is_some_and(|x| x == "yomi")
            && !e.file_name().to_string_lossy().ends_with(".contract.yomi")
            && (kind.is_file() || fs::metadata(&path).is_ok_and(|m| m.is_file()))
        {
            out.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
