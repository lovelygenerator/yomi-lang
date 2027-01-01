//! The project of this process, the texts of the problems of project files, and what only the tools of this crate take from
//! a project. Reading `yomi.toml` is in `yomi_resolver::project`.

use std::path::Path;
use std::sync::OnceLock;

use lingokit::Localizer;
use yomi_core::VmConfig;

pub use yomi_resolver::project::*;

/// What the child process of an MCP tool keeps of the project: the parts that do not name files.
#[cfg(feature = "mcp")]
#[derive(Debug, Clone, Default)]
pub struct SandboxSettings {
    pub lints: Lints,
    pub step_rate: Option<yomi_core::StepRate>,
    /// The dialects of the project and of its dependencies whose converters are modules of the program (dialect name,
    /// converter module as named in the program).
    pub dialects: Vec<(String, String)>,
}

#[cfg(feature = "mcp")]
impl SandboxSettings {
    /// The text of a `yomi.toml` with a placeholder `[project]`.
    pub fn to_toml(&self) -> String {
        let mut out = String::from("[project]\nname = \"sandbox\"\nversion = \"0.0.0\"\n");
        if let Some(rate) = self.step_rate {
            out.push_str(&format!(
                "[time]\nsteps-per-second = {}\n",
                rate.per_second()
            ));
        }
        // The names are identifiers and the converters are modules of the program, so neither needs escapes
        if !self.dialects.is_empty() {
            out.push_str("[dialects]\n");
        }
        for (name, module) in &self.dialects {
            out.push_str(&format!("\"{name}\" = \"{module}\"\n"));
        }
        if self.lints.iter().next().is_none() {
            return out;
        }
        out.push_str("[lints]\n");
        for (code, level) in self.lints.iter() {
            let level = match level {
                Level::Allow => "allow",
                Level::Warn => "warn",
                Level::Deny => "deny",
            };
            out.push_str(&format!("{code} = \"{level}\"\n"));
        }
        out
    }
}

/// The compile options of this process's project: its dialects and those of its dependencies.
pub fn compile_options() -> yomi_core::CompileOptions {
    match crate::deps::current() {
        Some(loaded) => with_packages(options_with(&loaded.dialects), loaded),
        None => options_with(&current().map(|p| p.dialects_with(None)).unwrap_or_default()),
    }
}

/// The problems of `[store.tables]` against the types of the compiled program: a type that cannot be the rows of a table
/// (`project_file_store_table`).
pub fn store_table_issues(project: &Project, types: &[yomi_core::TypeDecl]) -> Vec<Issue> {
    project
        .store
        .tables
        .iter()
        .filter_map(|t| {
            let problem = yomi_store::schema::row_type_problem(types, &t.ty)?;
            Some(Issue::error(
                t.offset,
                "project_file_store_table",
                vec![
                    ("key", format!("store.tables.{}", t.name)),
                    ("type", t.ty.clone()),
                    ("reason", problem.as_str().to_string()),
                ],
            ))
        })
        .collect()
}

/// The text in the display language.
pub fn issue_message(loc: &Localizer, issue: &Issue) -> String {
    let mut args = lingokit::FluentArgs::new();
    for (name, value) in &issue.args {
        args.set(*name, value.clone());
    }
    let mut key = issue.code.replace('_', "-");
    if issue.code == "project_file_version"
        && issue
            .args
            .iter()
            .any(|(n, v)| *n == "current" && v.is_empty())
    {
        key.push_str("-invalid");
    }
    loc.fmt(&key, Some(&args))
}

/// One line `<file>:<line>:<col>: <severity>: <text>`.
pub fn issue_line(loc: &Localizer, issue: &Issue, file: &str, text: &str) -> String {
    let (line, col) = issue.line_col(text);
    format!(
        "{file}:{line}:{col}: {}: {}",
        crate::diag::severity_name(loc, issue.severity),
        issue_message(loc, issue)
    )
}

/// One line for a problem found while resolving the dependencies ([`issue_line`]).
pub fn problem_line(loc: &Localizer, p: &crate::deps::Problem) -> String {
    issue_line(loc, &p.issue, &crate::modules::shown(&p.file), &p.text)
}

static CURRENT: OnceLock<Project> = OnceLock::new();

/// Sets the project of this process (once, from `main`).
pub fn set_current(project: Project) {
    let _ = CURRENT.set(project);
}

/// The project of this process, if any.
pub fn current() -> Option<&'static Project> {
    CURRENT.get()
}

/// `VmConfig::default()` with the settings of the project of this process (`[time]`).
pub fn vm_config() -> VmConfig {
    VmConfig::default().step_rate(current().and_then(|p| p.step_rate))
}

/// The lint levels of this process's project (none when there is no project).
pub fn lints() -> &'static Lints {
    static NONE: OnceLock<Lints> = OnceLock::new();
    match CURRENT.get() {
        Some(p) => &p.lints,
        None => NONE.get_or_init(Lints::default),
    }
}

/// Finds and reads the project for `file` (or the current directory), or reads `manifest` when given. Prints the issues
/// to `err`. `Err(())` when there were errors (or the given manifest does not exist; then `Err` with `true` for an
/// argument error).
pub fn load_for<E: std::io::Write>(
    loc: &Localizer,
    manifest: Option<&Path>,
    file: Option<&Path>,
    err: &mut E,
) -> Result<Option<Project>, bool> {
    let path = match manifest {
        Some(p) => {
            if !p.is_file() {
                let shown = crate::modules::shown(p);
                let mut args = lingokit::FluentArgs::new();
                args.set("path", shown.clone());
                let _ = writeln!(
                    err,
                    "{}",
                    crate::diag::error_line(
                        loc,
                        &shown,
                        &loc.fmt("project-file-missing", Some(&args))
                    )
                );
                return Err(true);
            }
            p.to_path_buf()
        }
        None => match find(&start_of(file)) {
            Some(p) => p,
            None => return Ok(None),
        },
    };
    let (project, issues, text) = load(&path);
    let shown = crate::modules::shown(&path);
    for i in &issues {
        let _ = writeln!(err, "{}", issue_line(loc, i, &shown, &text));
    }
    match project {
        Some(p) => Ok(Some(p)),
        None => Err(false),
    }
}
