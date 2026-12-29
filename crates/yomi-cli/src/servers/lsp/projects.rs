//! The projects of the Language Server: the documents under one `yomi.toml` form one unit of analysis, and the
//! documents outside every project form one more under the workspace root (section 6.22.6).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use lingokit::Localizer;
use lsp_types::{
    Diagnostic, DiagnosticSeverity, NumberOrString, Position, Range, SymbolInformation,
};
use yomi_core::{Registry, Severity};

use super::text::utf16_col;
use super::workspace::Workspace;
use crate::project::{self, Lints};

/// The projects and the documents opened in the editor.
pub struct Projects {
    workspace_root: Option<PathBuf>,
    /// The registry given with `--decls` (it takes priority over `host.decls`).
    registry: Option<Registry>,
    loc: Arc<Localizer>,
    docs: BTreeMap<PathBuf, String>,
    /// The units of analysis, by the path of their `yomi.toml` (`None` for the files outside every project).
    groups: BTreeMap<Option<PathBuf>, Workspace>,
    /// The diagnostics of the project files.
    file_diagnostics: BTreeMap<PathBuf, Vec<Diagnostic>>,
    /// The projects with `[store.tables]` and the text of their `yomi.toml`, checked against the types of their scripts.
    store_tables: BTreeMap<PathBuf, (project::Project, String)>,
    /// The declaration files that the projects read (a change reads the projects again).
    decls_files: BTreeSet<PathBuf>,
    /// The files that diagnostics were last sent for (to clear the ones that are gone).
    published: BTreeSet<PathBuf>,
}

impl Projects {
    /// New projects. `registry` is the one given with `--decls`.
    pub fn new(
        workspace_root: Option<PathBuf>,
        registry: Option<Registry>,
        loc: Localizer,
    ) -> Self {
        Projects {
            workspace_root,
            registry,
            loc: Arc::new(loc),
            docs: BTreeMap::new(),
            groups: BTreeMap::new(),
            file_diagnostics: BTreeMap::new(),
            store_tables: BTreeMap::new(),
            decls_files: BTreeSet::new(),
            published: BTreeSet::new(),
        }
    }

    /// The `yomi.toml` that a file belongs to.
    fn key_of(path: &Path) -> Option<PathBuf> {
        project::find(path.parent()?)
    }

    /// The unit of analysis of a file (made on first use).
    pub fn for_path(&mut self, path: &Path) -> &mut Workspace {
        let key = Self::key_of(path);
        if !self.groups.contains_key(&key) {
            let ws = self.make(key.as_deref());
            self.groups.insert(key.clone(), ws);
        }
        self.groups.get_mut(&key).expect("just inserted")
    }

    fn make(&mut self, file: Option<&Path>) -> Workspace {
        let builtin = || crate::session::registry();
        let Some(file) = file else {
            let mut ws = Workspace::new(
                self.workspace_root.clone(),
                self.registry.clone().unwrap_or_else(builtin),
                self.loc.clone(),
                Lints::default(),
                true,
            );
            for (p, text) in &self.docs {
                if Self::key_of(p).is_none() {
                    ws.set_document(p.clone(), text.clone());
                }
            }
            return ws;
        };
        let (found, issues, text) = project::load(file);
        let mut diags: Vec<Diagnostic> = issues
            .iter()
            .map(|i| issue_diagnostic(&self.loc, i, &text))
            .collect();
        let deps = match &found {
            Some(p) => match crate::deps::resolve(p, &crate::deps::Options::for_tools()) {
                Ok(loaded) => Some(loaded),
                Err(problems) => {
                    for problem in problems {
                        let at = if problem.file == file {
                            let (line, col) = problem.issue.line_col(&text);
                            let line_text = text.lines().nth(line as usize - 1).unwrap_or("");
                            Position::new(line - 1, utf16_col(line_text, col))
                        } else {
                            Position::default()
                        };
                        diags.push(Diagnostic {
                            range: Range::new(at, at),
                            severity: Some(DiagnosticSeverity::ERROR),
                            code: Some(NumberOrString::String(problem.issue.code.into())),
                            source: Some("yomi".into()),
                            message: project::problem_line(&self.loc, &problem),
                            ..Diagnostic::default()
                        });
                    }
                    None
                }
            },
            None => None,
        };
        let project = found.unwrap_or_else(|| project::Project {
            root: file.parent().map(Path::to_path_buf).unwrap_or_default(),
            ..project::Project::default()
        });
        if project.store.tables.is_empty() {
            self.store_tables.remove(file);
        } else {
            self.store_tables
                .insert(file.to_path_buf(), (project.clone(), text.clone()));
        }
        if let Some(decls) = &project.decls {
            self.decls_files.insert(decls.clone());
        }
        let registry = match (&self.registry, &project.decls) {
            (Some(r), _) => r.clone(),
            (None, Some(decls)) => {
                match crate::commands::decls::registry_for(&self.loc, Some(decls)) {
                    Ok(r) => r,
                    Err(message) => {
                        diags.push(Diagnostic {
                            range: Range::default(),
                            severity: Some(DiagnosticSeverity::ERROR),
                            source: Some("yomi".into()),
                            message,
                            ..Diagnostic::default()
                        });
                        builtin()
                    }
                }
            }
            (None, None) => builtin(),
        };
        let mut registry = registry;
        crate::store::allow_tables(&mut registry, &project.store.tables);
        self.file_diagnostics.insert(file.to_path_buf(), diags);
        let mut ws = Workspace::new(
            Some(project.root.clone()),
            registry,
            self.loc.clone(),
            project.lints.clone(),
            false,
        );
        let dialects = project.dialects_with(deps.as_ref());
        ws.set_dependencies(deps);
        ws.set_dialects(&dialects);
        for (p, text) in &self.docs {
            if Self::key_of(p).as_deref() == Some(file) {
                ws.set_document(p.clone(), text.clone());
            }
        }
        ws
    }

    /// Records the contents of a file opened or changed in the editor.
    pub fn set_document(&mut self, path: PathBuf, text: String) {
        if is_project_file(&path) {
            self.reload();
            return;
        }
        self.docs.insert(path.clone(), text.clone());
        self.for_path(&path).set_document(path, text);
    }

    /// A file closed in the editor.
    pub fn close_document(&mut self, path: &Path) {
        self.docs.remove(path);
        if !is_project_file(path) {
            self.for_path(path).close_document(path);
        }
    }

    /// A file on disk changed (`None` when not known). A change of a project file or a declaration file reads every
    /// project again.
    pub fn changed_on_disk(&mut self, path: Option<&Path>) {
        match path {
            Some(p) if !is_project_file(p) && !self.decls_files.contains(p) => {
                for ws in self.groups.values_mut() {
                    ws.invalidate();
                }
            }
            _ => self.reload(),
        }
    }

    /// The texts' language.
    pub fn loc(&self) -> Arc<Localizer> {
        self.loc.clone()
    }

    /// Drops every analysis, keeping the open documents, after a panic may have left one half updated. The projects
    /// are read again when used.
    pub fn reset_analysis(&mut self) {
        self.groups.clear();
        self.file_diagnostics.clear();
        self.decls_files.clear();
    }

    /// Reads every project again (on the next use).
    fn reload(&mut self) {
        self.groups.clear();
        self.file_diagnostics.clear();
        self.decls_files.clear();
        let opened: Vec<PathBuf> = self.docs.keys().cloned().collect();
        for p in opened {
            self.for_path(&p);
        }
    }

    /// The diagnostics of every file, including empty lists for the files that no longer have any.
    pub fn diagnostics(&mut self) -> Vec<(PathBuf, Vec<Diagnostic>)> {
        let mut out: Vec<(PathBuf, Vec<Diagnostic>)> = Vec::new();
        let mut files = self.file_diagnostics.clone();
        for (key, ws) in &mut self.groups {
            out.extend(ws.diagnostics());
            let Some((file, (project, text))) = key
                .as_ref()
                .and_then(|k| Some((k, self.store_tables.get(k)?)))
            else {
                continue;
            };
            let Some(types) = ws.types() else {
                continue;
            };
            let found = project::store_table_issues(project, &types);
            files
                .entry(file.clone())
                .or_default()
                .extend(found.iter().map(|i| issue_diagnostic(&self.loc, i, text)));
        }
        out.extend(files);
        let now: BTreeSet<PathBuf> = out.iter().map(|(p, _)| p.clone()).collect();
        for gone in self.published.difference(&now) {
            out.push((gone.clone(), Vec::new()));
        }
        self.published = now;
        out
    }

    /// Top-level declarations of every unit whose name contains `query`.
    pub fn workspace_symbols(&mut self, query: &str) -> Vec<SymbolInformation> {
        if self.groups.is_empty() {
            let ws = self.make(None);
            self.groups.insert(None, ws);
        }
        let mut out = Vec::new();
        for ws in self.groups.values_mut() {
            out.extend(ws.workspace_symbols(query));
        }
        out
    }
}

fn is_project_file(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == project::FILE_NAME)
}

/// The diagnostic of a problem in the project file whose text is `text`.
fn issue_diagnostic(loc: &Localizer, i: &project::Issue, text: &str) -> Diagnostic {
    let (line, col) = i.line_col(text);
    let line_text = text.lines().nth(line as usize - 1).unwrap_or("");
    let at = Position::new(line - 1, utf16_col(line_text, col));
    Diagnostic {
        range: Range::new(at, at),
        severity: Some(match i.severity {
            Severity::Error => DiagnosticSeverity::ERROR,
            _ => DiagnosticSeverity::WARNING,
        }),
        code: Some(NumberOrString::String(i.code.into())),
        source: Some("yomi".into()),
        message: project::issue_message(loc, i),
        ..Diagnostic::default()
    }
}
