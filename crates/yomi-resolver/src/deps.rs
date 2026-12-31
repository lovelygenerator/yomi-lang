//! Dependencies on packages written in yomi (`[dependencies]` of `yomi.toml`) and the lock file `yomi.lock`.
//!
//! Resolving walks the dependencies from the root package, takes git dependencies with the `git` command into
//! `$YOMI_HOME/git/`, and writes `yomi.lock`. The modules of a package `name` are named `name::…` in the one program.

mod git;
mod lock;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use yomi_core::Severity;

use crate::modules::{CollectError, SourceFile};
use crate::project::{Dependency, DependencySource, GitRef, Issue, Project};

/// How to resolve.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Fails instead of changing `yomi.lock` (`--locked`).
    pub locked: bool,
    /// Does not use the network (`--offline`).
    pub offline: bool,
    /// Does not write `yomi.lock` (the editor servers).
    pub read_only: bool,
    /// Resolves again without the lock: every package (`Some(empty)`) or the named ones.
    pub update: Option<Vec<String>>,
}

impl Options {
    /// For the editor and AI servers: no network and no writing of `yomi.lock` (section 6.23.7).
    pub fn for_tools() -> Options {
        Options {
            offline: true,
            read_only: true,
            ..Options::default()
        }
    }
}

/// A resolved package other than the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// `project.name`.
    pub name: String,
    /// `project.version`.
    pub version: semver::Version,
    /// The directory of the package (with its `yomi.toml`).
    pub dir: PathBuf,
    /// The directory its modules are collected from (`modules.root`).
    pub root: PathBuf,
    /// The names of its dependencies.
    pub dependencies: BTreeSet<String>,
    /// For a git dependency: the URL, the revision as written and the commit.
    pub git: Option<(String, GitRef, String)>,
    /// Its `[dialects]`, with the converter modules named under the package.
    pub dialects: Vec<(String, String)>,
}

/// The resolved dependencies of a project, with the modules of every package.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    /// The name of the root package.
    pub root_name: String,
    /// Whether the root package has `[lib]` (its own modules are named under its name).
    pub root_lib: bool,
    /// The names the root package depends on.
    pub root_dependencies: BTreeSet<String>,
    /// The other packages, by name.
    pub packages: BTreeMap<String, Package>,
    /// The modules of the other packages, already named under their package.
    pub files: Vec<SourceFile>,
    /// The dialects of every package (dialect name, converter module as named in the program).
    pub dialects: Vec<(String, String)>,
}

/// A problem found while resolving: an issue in a file (a `yomi.toml` or `yomi.lock`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The file.
    pub file: PathBuf,
    /// The text of the file.
    pub text: String,
    /// The issue.
    pub issue: Issue,
}

impl Problem {
    fn new(
        file: &Path,
        text: &str,
        offset: usize,
        code: &'static str,
        args: Vec<(&'static str, String)>,
    ) -> Problem {
        Problem {
            file: file.to_path_buf(),
            text: text.to_string(),
            issue: Issue {
                offset,
                severity: Severity::Error,
                code,
                args,
            },
        }
    }
}

/// The directory that holds taken git dependencies (`$YOMI_HOME`, or `.yomi` in the home directory).
pub fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("YOMI_HOME").filter(|h| !h.is_empty()) {
        return PathBuf::from(h);
    }
    let user = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .unwrap_or_default();
    PathBuf::from(user).join(".yomi")
}

/// A package being resolved: where it came from, to tell conflicts apart.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Origin {
    Path(PathBuf),
    Git { url: String, commit: String },
}

/// Resolves the dependencies of `project`, writes `yomi.lock` when needed, and reads the modules of every package.
///
/// In a workspace (section 6.23.10), the dependencies of every member are resolved together into the root's
/// `yomi.lock`, and the result has the packages that `project` reaches (all of them for a virtual root).
pub fn resolve(project: &Project, options: &Options) -> Result<Loaded, Vec<Problem>> {
    let workspace = crate::workspace::find_for(project)?;
    let (roots, project_dir) = match &workspace {
        Some(ws) => (ws.members.clone(), ws.dir()),
        None => {
            let mut p = project.clone();
            let mut problems = Vec::new();
            crate::workspace::inherit(&mut p, &[], &mut problems);
            if !problems.is_empty() {
                return Err(problems);
            }
            let dir = project.file.parent().unwrap_or(Path::new("")).to_path_buf();
            (vec![p], dir)
        }
    };
    let selected = roots
        .iter()
        .find(|r| r.name == project.name && !project.name.is_empty())
        .cloned();
    let project = match &selected {
        Some(p) => p,
        None => project,
    };
    let lock_path = project_dir.join(lock::FILE_NAME);
    let (lock_text, locked) = match std::fs::read_to_string(&lock_path) {
        Ok(text) => match lock::parse(&text) {
            Ok(l) => (Some(text), l),
            Err((offset, message)) => {
                return Err(vec![Problem::new(
                    &lock_path,
                    &text,
                    offset,
                    "lock_file_syntax",
                    vec![("message", message)],
                )]);
            }
        },
        Err(_) => (None, BTreeMap::new()),
    };
    let home = home();
    let manifest_text = std::fs::read_to_string(&project.file).unwrap_or_default();

    let mut problems = Vec::new();
    let mut packages: BTreeMap<String, (Origin, Package)> = BTreeMap::new();
    // (the declaring manifest, its text, the dependency)
    let mut queue: Vec<(PathBuf, String, Dependency)> = Vec::new();
    for r in &roots {
        let text = std::fs::read_to_string(&r.file).unwrap_or_default();
        queue.extend(
            r.dependencies
                .iter()
                .map(|d| (r.file.clone(), text.clone(), d.clone())),
        );
    }
    queue.reverse();
    while let Some((file, text, dep)) = queue.pop() {
        let fail = |code, args| Problem::new(&file, &text, dep.offset, code, args);
        if workspace.is_none() && dep.name == project.name {
            problems.push(fail("dependency_cycle", vec![("names", dep.name.clone())]));
            continue;
        }
        let Some((origin, dir, git)) =
            source_of(&dep, options, &locked, &home, &fail, &mut problems)
        else {
            continue;
        };
        if let Some((seen, _)) = packages.get(&dep.name) {
            if *seen != origin {
                problems.push(fail(
                    "dependency_conflict",
                    vec![("name", dep.name.clone())],
                ));
            }
            continue;
        }
        let dir = if git.is_some() {
            let Some(dir) = package_in_repo(dir, &dep, &fail, &mut problems) else {
                continue;
            };
            dir
        } else {
            dir
        };
        let Some((manifest, loaded, dep_text, version)) =
            load_dependency(&dep, &dir, &fail, &mut problems)
        else {
            continue;
        };
        for d in loaded.dependencies.iter().rev() {
            queue.push((manifest.clone(), dep_text.clone(), d.clone()));
        }
        packages.insert(
            dep.name.clone(),
            (
                origin,
                Package {
                    name: dep.name.clone(),
                    version,
                    dir,
                    root: loaded.root.clone(),
                    dependencies: loaded.dependencies.iter().map(|d| d.name.clone()).collect(),
                    git,
                    dialects: loaded
                        .dialects
                        .iter()
                        .map(|(n, m)| (n.clone(), format!("{}::{m}", dep.name)))
                        .collect(),
                },
            ),
        );
    }
    if problems.is_empty()
        && let Some(cycle) = roots.iter().find_map(|r| find_cycle(r, &packages))
    {
        problems.push(Problem::new(
            &project.file,
            &manifest_text,
            0,
            "dependency_cycle",
            vec![("names", cycle.join(", "))],
        ));
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let packages: BTreeMap<String, Package> =
        packages.into_iter().map(|(n, (_, p))| (n, p)).collect();

    write_lock(options, &roots, &packages, &lock_path, lock_text.as_deref())?;

    let packages = reached_packages(selected.as_ref(), packages);
    let files = package_files(&packages, project, &manifest_text)?;
    let dialects = program_dialects(project, &packages, &manifest_text)?;
    Ok(Loaded {
        dialects,
        root_name: project.name.clone(),
        root_lib: project.lib,
        root_dependencies: project
            .dependencies
            .iter()
            .map(|d| d.name.clone())
            .collect(),
        packages,
        files,
    })
}

/// Where a dependency comes from: (origin, its directory, the git source with its commit).
type Taken = (Origin, PathBuf, Option<(String, GitRef, String)>);

/// Where the dependency `dep` comes from: (origin, its directory, the git source with its commit). `None` when it cannot be
/// taken (the problem is in `problems`).
fn source_of(
    dep: &Dependency,
    options: &Options,
    locked: &BTreeMap<String, lock::Locked>,
    home: &Path,
    fail: &dyn Fn(&'static str, Vec<(&'static str, String)>) -> Problem,
    problems: &mut Vec<Problem>,
) -> Option<Taken> {
    Some(match &dep.source {
        DependencySource::Path(p) => {
            let origin = Origin::Path(std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()));
            (origin, p.clone(), None)
        }
        DependencySource::Workspace => {
            problems.push(fail(
                "workspace_dependency_missing",
                vec![("name", dep.name.clone())],
            ));
            return None;
        }
        DependencySource::Git { url, reference } => {
            let refresh = options
                .update
                .as_ref()
                .is_some_and(|names| names.is_empty() || names.contains(&dep.name));
            let pinned = locked
                .get(&dep.name)
                .and_then(|l| l.git.as_ref())
                .filter(|(u, r, _)| !refresh && u == url && r == reference)
                .map(|(_, _, c)| c.clone());
            match git::checkout(
                home,
                &dep.name,
                url,
                reference,
                pinned.as_deref(),
                options.offline,
            ) {
                Ok((commit, dir)) => (
                    Origin::Git {
                        url: url.clone(),
                        commit: commit.clone(),
                    },
                    dir,
                    Some((url.clone(), reference.clone(), commit)),
                ),
                Err(git::Error::Offline) => {
                    problems.push(fail("dependency_offline", vec![("name", dep.name.clone())]));
                    return None;
                }
                Err(git::Error::Failed(reason)) => {
                    problems.push(fail(
                        "dependency_fetch",
                        vec![("name", dep.name.clone()), ("reason", reason)],
                    ));
                    return None;
                }
            }
        }
    })
}

/// The directory of the package `dep` in the git repository checked out at `dir`: a git dependency is looked for by its
/// name anywhere in the repository (section 6.23.7). `None` when it is ambiguous (the problem is in `problems`).
fn package_in_repo(
    dir: PathBuf,
    dep: &Dependency,
    fail: &dyn Fn(&'static str, Vec<(&'static str, String)>) -> Problem,
    problems: &mut Vec<Problem>,
) -> Option<PathBuf> {
    let found = find_package(&dir, &dep.name);
    match found.as_slice() {
        [one] => Some(one.clone()),
        [] => Some(dir),
        many => {
            let paths = many
                .iter()
                .map(|p| {
                    let rel = p.strip_prefix(&dir).unwrap_or(p);
                    match rel.as_os_str().is_empty() {
                        true => ".".to_string(),
                        false => crate::modules::shown(rel),
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            problems.push(fail(
                "dependency_ambiguous",
                vec![("name", dep.name.clone()), ("paths", paths)],
            ));
            None
        }
    }
}

/// Reads and checks the manifest of the dependency `dep` found in `dir`: (its file, the project, its text, its version).
/// `None` when it cannot be used (the problems are in `problems`).
fn load_dependency(
    dep: &Dependency,
    dir: &Path,
    fail: &dyn Fn(&'static str, Vec<(&'static str, String)>) -> Problem,
    problems: &mut Vec<Problem>,
) -> Option<(PathBuf, Project, String, semver::Version)> {
    let manifest = dir.join(crate::project::FILE_NAME);
    if !manifest.is_file() {
        problems.push(fail(
            "dependency_not_found",
            vec![
                ("name", dep.name.clone()),
                ("path", crate::modules::shown(dir)),
            ],
        ));
        return None;
    }
    let (mut loaded, issues, dep_text) = crate::project::load(&manifest);
    // A dependency that is a member of a workspace takes its `workspace = true` entries from it
    if let Some(l) = loaded.as_mut().filter(|l| {
        l.dependencies
            .iter()
            .any(|d| d.source == DependencySource::Workspace)
    }) {
        match crate::workspace::find_for(l) {
            Ok(Some(ws)) => {
                let from = ws.root.workspace.clone().unwrap_or_default().dependencies;
                crate::workspace::inherit(l, &from, problems);
            }
            Ok(None) => crate::workspace::inherit(l, &[], problems),
            Err(mut p) => problems.append(&mut p),
        }
    }
    let errors: Vec<Problem> = issues
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|issue| Problem {
            file: manifest.clone(),
            text: dep_text.clone(),
            issue,
        })
        .collect();
    let Some(loaded) = loaded else {
        problems.extend(errors);
        return None;
    };
    if loaded.name != dep.name {
        problems.push(fail(
            "dependency_name_mismatch",
            vec![("name", dep.name.clone()), ("actual", loaded.name.clone())],
        ));
        return None;
    }
    if !loaded.lib {
        problems.push(fail(
            "dependency_not_library",
            vec![("name", dep.name.clone())],
        ));
        return None;
    }
    let version = loaded
        .version
        .clone()
        .unwrap_or(semver::Version::new(0, 0, 0));
    if let Some(req) = &dep.version
        && !req.matches(&version)
    {
        problems.push(fail(
            "dependency_version_mismatch",
            vec![
                ("name", dep.name.clone()),
                ("required", req.to_string()),
                ("actual", version.to_string()),
            ],
        ));
        return None;
    }
    Some((manifest, loaded, dep_text, version))
}

/// Writes `yomi.lock` at `lock_path` when it changed and is wanted (`lock_text` is its content before).
fn write_lock(
    options: &Options,
    roots: &[Project],
    packages: &BTreeMap<String, Package>,
    lock_path: &Path,
    lock_text: Option<&str>,
) -> Result<(), Vec<Problem>> {
    let new_lock = lock::render(roots, packages);
    let changed = lock_text != Some(new_lock.as_str());
    let wanted = lock_text.is_some() || roots.iter().any(|r| !r.dependencies.is_empty());
    if changed && wanted && !options.read_only {
        if options.locked {
            return Err(vec![Problem::new(
                lock_path,
                lock_text.unwrap_or(""),
                0,
                "lock_file_outdated",
                vec![],
            )]);
        }
        if let Err(e) = crate::files::replace(lock_path, new_lock.as_bytes()) {
            return Err(vec![Problem::new(
                lock_path,
                "",
                0,
                "project_file_read",
                vec![("reason", e.to_string())],
            )]);
        }
    }
    Ok(())
}

/// The packages that `selected` reaches (all for a virtual root, `None`); not the selected package itself.
fn reached_packages(
    selected: Option<&Project>,
    packages: BTreeMap<String, Package>,
) -> BTreeMap<String, Package> {
    match selected {
        Some(sel) => {
            let mut reached = BTreeSet::new();
            let mut stack: Vec<String> = sel.dependencies.iter().map(|d| d.name.clone()).collect();
            while let Some(n) = stack.pop() {
                if n != sel.name
                    && reached.insert(n.clone())
                    && let Some(p) = packages.get(&n)
                {
                    stack.extend(p.dependencies.iter().cloned());
                }
            }
            packages
                .into_iter()
                .filter(|(n, _)| reached.contains(n))
                .collect()
        }
        None => packages,
    }
}

/// The source files of `packages`, with their modules under the package names. `project` and `manifest_text` are where
/// the problems are reported.
fn package_files(
    packages: &BTreeMap<String, Package>,
    project: &Project,
    manifest_text: &str,
) -> Result<Vec<SourceFile>, Vec<Problem>> {
    let mut files = Vec::new();
    let mut collect_problems = Vec::new();
    for p in packages.values() {
        match crate::modules::collect_dir(&p.root) {
            Ok(found) => {
                for mut f in found {
                    // A dependency's save migration file and frozen schemas are its own (named under it, as modules)
                    if (f.is_migrations() || f.is_frozen_schema())
                        && f.kind == yomi_core::SourceKind::Core
                    {
                        continue;
                    }
                    f.module = format!("{}::{}", p.name, f.module);
                    f.package = Some(p.name.clone());
                    files.push(f);
                }
            }
            Err(errors) => {
                for e in errors {
                    collect_problems.push(e);
                }
            }
        }
    }
    if !collect_problems.is_empty() {
        let file = &project.file;
        return Err(collect_problems
            .into_iter()
            .map(|e| {
                let reason = match e {
                    CollectError::Read { path, reason } => format!("{path}: {reason}"),
                    CollectError::UnknownDsl { path, name } => format!("{path}: .{name}.yomi"),
                    CollectError::EntryOutsideRoot { path, .. } => path,
                    CollectError::Located { path, code, .. } => format!("{path}: {code}"),
                };
                Problem::new(
                    file,
                    manifest_text,
                    0,
                    "project_file_read",
                    vec![("reason", reason)],
                )
            })
            .collect());
    }
    Ok(files)
}

/// The dialects of the program: those of `project`, then those of `packages`. A name declared twice is a problem.
fn program_dialects(
    project: &Project,
    packages: &BTreeMap<String, Package>,
    manifest_text: &str,
) -> Result<Vec<(String, String)>, Vec<Problem>> {
    let mut dialects = project.program_dialects();
    let mut duplicates = Vec::new();
    for p in packages.values() {
        for (n, m) in &p.dialects {
            if dialects.iter().any(|(d, _)| d == n) {
                duplicates.push(n.clone());
            } else {
                dialects.push((n.clone(), m.clone()));
            }
        }
    }
    if !duplicates.is_empty() {
        return Err(duplicates
            .into_iter()
            .map(|key| {
                Problem::new(
                    &project.file,
                    manifest_text,
                    0,
                    "project_file_dialect",
                    vec![("key", key), ("reason", "duplicate".to_string())],
                )
            })
            .collect());
    }
    Ok(dialects)
}

/// The directories under `repo` (itself included) whose `yomi.toml` names the package `name` in `[project]`, sorted.
/// `.git`, `target` and hidden directories are not looked into.
fn find_package(repo: &Path, name: &str) -> Vec<PathBuf> {
    fn names(manifest: &Path) -> Option<String> {
        let text = std::fs::read_to_string(manifest).ok()?;
        let table: toml::Table = text.parse().ok()?;
        let project = table.get("project")?.as_table()?;
        Some(project.get("name")?.as_str()?.to_string())
    }
    fn walk(dir: &Path, name: &str, found: &mut Vec<PathBuf>) {
        if names(&dir.join(crate::project::FILE_NAME)).as_deref() == Some(name) {
            found.push(dir.to_path_buf());
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let file_name = e.file_name();
            let skip = file_name
                .to_str()
                .is_none_or(|n| n.starts_with('.') || n == "target");
            if !skip && e.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&e.path(), name, found);
            }
        }
    }
    let mut found = Vec::new();
    walk(repo, name, &mut found);
    found.sort();
    found
}

/// A cycle among the packages (their names, from the first back to it), if any.
fn find_cycle(
    project: &Project,
    packages: &BTreeMap<String, (Origin, Package)>,
) -> Option<Vec<String>> {
    fn visit(
        name: &str,
        packages: &BTreeMap<String, (Origin, Package)>,
        path: &mut Vec<String>,
        done: &mut BTreeSet<String>,
    ) -> Option<Vec<String>> {
        if let Some(i) = path.iter().position(|p| p == name) {
            let mut cycle = path[i..].to_vec();
            cycle.push(name.to_string());
            return Some(cycle);
        }
        if done.contains(name) {
            return None;
        }
        path.push(name.to_string());
        if let Some((_, p)) = packages.get(name) {
            for d in &p.dependencies {
                if let Some(c) = visit(d, packages, path, done) {
                    return Some(c);
                }
            }
        }
        path.pop();
        done.insert(name.to_string());
        None
    }
    let mut done = BTreeSet::new();
    for d in &project.dependencies {
        if let Some(c) = visit(&d.name, packages, &mut Vec::new(), &mut done) {
            return Some(c);
        }
    }
    None
}

impl Loaded {
    /// Whether `module` belongs to a dependency (not to the root package).
    pub fn is_dependency_module(&self, module: &str) -> bool {
        let head = module.split("::").next().unwrap_or(module);
        self.packages.contains_key(head)
    }

    /// Adds the modules of the dependencies to the modules collected for the root package, after naming the root's own
    /// modules under its name when it is a library. Fails when a module of the root takes the name of a dependency, or a
    /// module `use`s a package its package does not depend on.
    pub fn extend(&self, files: &mut Vec<SourceFile>) -> Result<(), Vec<CollectError>> {
        let mut errors = Vec::new();
        for f in files.iter_mut() {
            if f.is_migrations() || f.is_frozen_schema() {
                continue;
            }
            if self.root_lib {
                f.module = format!("{}::{}", self.root_name, f.module);
            }
            let head = f.module.split("::").next().unwrap_or_default();
            if self.packages.contains_key(head) {
                errors.push(CollectError::Located {
                    path: f.path.clone(),
                    line: 1,
                    col: 1,
                    code: "dependency_shadowed",
                    args: vec![("name", head.to_string()), ("module", f.module.clone())],
                });
            }
        }
        for f in files.iter() {
            self.check_uses(f, &self.root_name, &self.root_dependencies, &mut errors);
        }
        for f in &self.files {
            let head = f.module.split("::").next().unwrap_or_default();
            if let Some(p) = self.packages.get(head) {
                self.check_uses(f, &p.name, &p.dependencies, &mut errors);
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        files.extend(self.files.iter().cloned());
        Ok(())
    }

    fn check_uses(
        &self,
        f: &SourceFile,
        own: &str,
        declared: &BTreeSet<String>,
        errors: &mut Vec<CollectError>,
    ) {
        for (line, col, head) in use_heads(&f.source) {
            if head != own && self.packages.contains_key(&head) && !declared.contains(&head) {
                errors.push(CollectError::Located {
                    path: f.path.clone(),
                    line,
                    col,
                    code: "dependency_undeclared",
                    args: vec![("name", head), ("module", f.module.clone())],
                });
            }
        }
    }
}

/// The first words of the paths of the `use` lines of a source, with their lines and columns (1-based).
pub(crate) fn use_heads(source: &str) -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    for (i, line) in source.lines().enumerate() {
        let Some(rest) = line.strip_prefix("use") else {
            continue;
        };
        if !rest.starts_with([' ', '\t']) {
            continue;
        }
        let base = line.len() - rest.len();
        tree_heads(line, base, &mut |at, word| {
            let col = line[..at].chars().count() as u32 + 1;
            out.push((i as u32 + 1, col, word.to_string()));
        });
    }
    out
}

/// Calls `found` with the byte offset and the first word of each path of the import tree that starts at `at` in `line`.
fn tree_heads(line: &str, at: usize, found: &mut dyn FnMut(usize, &str)) {
    let rest = &line[at..];
    let skipped = rest.len() - rest.trim_start().len();
    let start = at + skipped;
    let rest = &line[start..];
    if rest.starts_with('{') {
        let mut depth = 0;
        let mut item = start + 1;
        for (i, c) in rest.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        tree_heads(&line[..start + i], item, found);
                        return;
                    }
                }
                ',' if depth == 1 => {
                    tree_heads(&line[..start + i], item, found);
                    item = start + i + 1;
                }
                _ => {}
            }
        }
        return;
    }
    let end = rest
        .char_indices()
        .find(|(_, c)| !yomi_core::is_name_char(*c))
        .map_or(rest.len(), |(i, _)| i);
    if end > 0 {
        found(start, &rest[..end]);
    }
}

/// Writes the modules of the dependencies under `dir` (`dir/<name>/<module path>`), replacing the directories of the
/// dependencies there.
#[expect(
    clippy::disallowed_methods,
    reason = "a name is a checked package name; a link itself is deleted"
)]
pub fn vendor(loaded: &Loaded, dir: &Path) -> std::io::Result<()> {
    for name in loaded.packages.keys() {
        let target = dir.join(name);
        if target.exists() {
            std::fs::remove_dir_all(&target)?;
        }
    }
    for f in &loaded.files {
        let path = dir.join(f.relative_path());
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        crate::files::replace(&path, f.source.as_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
