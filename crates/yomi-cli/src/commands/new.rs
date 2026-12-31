//! `yomi new` and `yomi init`: make a project from a template, or add one file to a project (`yomi new --file`)
//! (`spec/host/06-cli/33-new.md`, 6.33).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use lingokit::{FluentArgs, Localizer};

use crate::diag::error_line;
use crate::modules;

/// The kind of a template (`--template`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum Template {
    /// A sketch game.
    #[default]
    Game,
    /// A script in the script DSL.
    Script,
    /// A flow that waits for a host's stop command, with its declaration file and contract.
    Flow,
    /// A library.
    Lib,
}

/// The kind of one file added to a project (`--file`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum FileKind {
    /// A module of the core language (`<name>.yomi`).
    Module,
    /// A module in the script DSL (`<name>.script.yomi`).
    Script,
    /// A module of tests of a module (`tests/<name>.yomi`).
    Test,
    /// The skeleton of a contract of a module (`<name>.contract.yomi` beside it).
    Contract,
}

#[cfg(feature = "mcp")]
impl FileKind {
    pub const ALL: [FileKind; 4] = [Self::Module, Self::Script, Self::Test, Self::Contract];

    /// The name written in `--file` and in MCP.
    pub fn name(self) -> &'static str {
        match self {
            Self::Module => "module",
            Self::Script => "script",
            Self::Test => "test",
            Self::Contract => "contract",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }
}

#[cfg(feature = "mcp")]
impl Template {
    pub const ALL: [Template; 4] = [Self::Game, Self::Script, Self::Flow, Self::Lib];

    /// The name written in `--template` and in MCP.
    pub fn name(self) -> &'static str {
        match self {
            Self::Game => "game",
            Self::Script => "script",
            Self::Flow => "flow",
            Self::Lib => "lib",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }
}

impl Template {
    /// The entry file, if the template has one.
    fn entry(self) -> Option<&'static str> {
        match self {
            Self::Game => Some("main.yomi"),
            Self::Script | Self::Flow => Some("main.script.yomi"),
            Self::Lib => None,
        }
    }

    /// The files other than `yomi.toml` as (path, English text, Japanese text).
    fn sources(self) -> &'static [(&'static str, &'static str, &'static str)] {
        macro_rules! file {
            ($kind:literal, $path:literal) => {
                (
                    $path,
                    include_str!(concat!("new/en/", $kind, "/", $path)),
                    include_str!(concat!("new/ja/", $kind, "/", $path)),
                )
            };
        }
        match self {
            Self::Game => &[file!("game", "main.yomi"), file!("game", "README.md")],
            Self::Script => &[
                file!("script", "main.script.yomi"),
                file!("script", "README.md"),
            ],
            Self::Flow => &[
                file!("flow", "main.script.yomi"),
                file!("flow", "host.decls.json"),
                file!("flow", "main.contract.yomi"),
                file!("flow", "README.md"),
            ],
            Self::Lib => &[file!("lib", "lib.yomi"), file!("lib", "README.md")],
        }
    }
}

/// The files of a template for the package `name`, as (path relative to the project directory, text), `yomi.toml`
/// first. The comments and the strings of the scripts are Japanese when `lang` starts with `ja`, English otherwise.
pub fn files(template: Template, name: &str, lang: &str) -> Vec<(String, String)> {
    let ja = lang.starts_with("ja");
    let version = yomi_core::version();
    let minor = version.split('.').take(2).collect::<Vec<_>>().join(".");
    let mut toml =
        format!("[project]\nname = \"{name}\"\nversion = \"0.1.0\"\nyomi-version = \"{minor}\"\n");
    match template.entry() {
        Some(entry) => toml.push_str(&format!("\n[modules]\nentry = \"{entry}\"\n")),
        None => toml.push_str("\n[lib]\n"),
    }
    if template == Template::Flow {
        toml.push_str("\n[host]\ndecls = \"host.decls.json\"\n\n[runs]\nstore = \"runs\"\n");
    }
    let mut out = vec![("yomi.toml".to_string(), toml)];
    for (path, en, jp) in template.sources() {
        let text = if ja { jp } else { en };
        out.push((path.to_string(), text.replace("PACKAGE_NAME", name)));
    }
    out
}

/// The package name made from a directory name: ASCII lowercase with `-` as `_`.
pub fn name_from_dir(dir: &Path) -> Option<String> {
    let base = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let base = base.file_name()?.to_str()?;
    Some(base.to_ascii_lowercase().replace('-', "_"))
}

/// The commands to run next in the project directory.
pub fn next_commands(template: Template) -> Vec<String> {
    let names: &[&str] = match template {
        Template::Game | Template::Script => &["yomi run", "yomi test"],
        Template::Flow => &["yomi verify", "yomi test"],
        Template::Lib => &["yomi test"],
    };
    names.iter().map(|s| s.to_string()).collect()
}

/// One file that a command makes.
#[derive(Debug, Clone)]
pub struct Planned {
    /// Where it is written.
    pub path: PathBuf,
    pub text: String,
    /// The file exists and is kept as it is.
    pub keep: bool,
}

/// The files that a command makes and the commands to run next (as they would be typed in the current directory).
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub files: Vec<Planned>,
    pub next: Vec<String>,
}

/// Why a file cannot be added (a message key and its arguments). Every refusal is an argument error (exit code 2).
#[derive(Debug, Clone)]
pub struct Refusal {
    pub key: &'static str,
    pub args: Vec<(&'static str, String)>,
}

impl Refusal {
    fn new(key: &'static str, args: Vec<(&'static str, String)>) -> Self {
        Self { key, args }
    }
}

/// Whether `name` is a module name made of identifiers separated by `::` (6.33.3).
fn valid_module_name(name: &str) -> bool {
    name.split("::").all(|seg| {
        let mut chars = seg.chars();
        chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
            && chars.all(|c| c.is_alphanumeric() || c == '_')
            && !yomi_core::is_reserved(seg)
    }) && !matches!(
        name.split("::").next(),
        Some("std" | "present" | "sketch" | "migrations" | "schema" | "crate" | "self" | "super")
    )
}

/// The module file named `name` under `root` (any kind but contracts), if there is one.
fn module_file(root: &Path, name: &str) -> Option<PathBuf> {
    let segs: Vec<&str> = name.split("::").collect();
    let (last, dirs) = segs.split_last()?;
    let base = if root.as_os_str().is_empty() {
        Path::new(".")
    } else {
        root
    };
    let dir = dirs.iter().fold(base.to_path_buf(), |d, s| d.join(s));
    let mut found: Vec<PathBuf> = fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.is_file()
                && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.ends_with(".yomi")
                        && !n.ends_with(".contract.yomi")
                        && n.split('.').next() == Some(*last)
                })
        })
        .collect();
    found.sort();
    let first = found.into_iter().next()?;
    Some(
        first
            .strip_prefix(".")
            .map(Path::to_path_buf)
            .unwrap_or(first),
    )
}

/// The text of the file template `file` with its placeholders replaced.
fn file_template(kind: &str, lang: &str, pairs: &[(&str, &str)]) -> String {
    let ja = lang.starts_with("ja");
    let text = match (kind, ja) {
        ("module", false) => include_str!("new/en/file/module.yomi"),
        ("module", true) => include_str!("new/ja/file/module.yomi"),
        ("script", false) => include_str!("new/en/file/script.script.yomi"),
        ("script", true) => include_str!("new/ja/file/script.script.yomi"),
        ("flow", false) => include_str!("new/en/file/flow.script.yomi"),
        ("flow", true) => include_str!("new/ja/file/flow.script.yomi"),
        ("test", false) => include_str!("new/en/file/test.yomi"),
        _ => include_str!("new/ja/file/test.yomi"),
    };
    pairs
        .iter()
        .fold(text.to_string(), |t, (from, to)| t.replace(from, to))
}

/// The plan of `yomi new --file <kind> <name>` in `project` (6.33.3). The next commands show paths with `show`. Compile errors of the target of `contract` are
/// printed to `err` and give `Ok(None)`.
pub fn plan_file<E: Write>(
    loc: &Localizer,
    project: &crate::project::Project,
    kind: FileKind,
    name: &str,
    show: &dyn Fn(&Path) -> String,
    err: &mut E,
) -> Result<Option<Plan>, Refusal> {
    if !valid_module_name(name) {
        return Err(Refusal::new(
            "new-file-name-invalid",
            vec![("name", name.to_string())],
        ));
    }
    let root = &project.root;
    let under = |rel: String| -> PathBuf {
        if root.as_os_str().is_empty() || root == Path::new(".") {
            PathBuf::from(rel)
        } else {
            root.join(rel)
        }
    };
    let lang = loc.lang().to_string();
    let rel = name.replace("::", "/");
    let last = name.rsplit("::").next().unwrap_or(name);
    let target = || {
        module_file(root, name)
            .ok_or_else(|| Refusal::new("new-file-no-module", vec![("name", name.to_string())]))
    };
    let fresh = |path: PathBuf, module: &str| -> Result<PathBuf, Refusal> {
        if let Some(found) = module_file(root, module) {
            return Err(Refusal::new(
                "new-file-module-exists",
                vec![
                    ("name", module.to_string()),
                    ("path", modules::shown(&found)),
                ],
            ));
        }
        if path.exists() {
            return Err(Refusal::new(
                "new-file-exists",
                vec![("path", modules::shown(&path))],
            ));
        }
        Ok(path)
    };
    let (path, text, next) = match kind {
        FileKind::Module | FileKind::Script => {
            // With a declaration file, plain lines and choices have no command unless the host binds one (6.33.3)
            let (template, ext) = match kind {
                FileKind::Module => ("module", ".yomi"),
                _ if project.decls.is_some() => ("flow", ".script.yomi"),
                _ => ("script", ".script.yomi"),
            };
            let path = fresh(under(format!("{rel}{ext}")), name)?;
            let use_path = if project.lib {
                format!("crate::{name}")
            } else {
                name.to_string()
            };
            let text = file_template(
                template,
                &lang,
                &[
                    ("MODULE_USE", &use_path),
                    ("MODULE_NAME", name),
                    ("MODULE_LAST", last),
                ],
            );
            let next = if kind == FileKind::Module {
                vec!["yomi check".to_string(), "yomi test".to_string()]
            } else {
                vec![
                    "yomi check".to_string(),
                    format!("yomi run {}", show(&path)),
                ]
            };
            (path, text, next)
        }
        FileKind::Test => {
            target()?;
            let module = format!("tests::{name}");
            let path = fresh(under(format!("tests/{rel}.yomi")), &module)?;
            let use_path = format!("crate::{name}");
            let text = file_template(
                "test",
                &lang,
                &[
                    ("MODULE_NAME", name),
                    ("TARGET_PATH", &use_path),
                    ("TARGET_LAST", last),
                ],
            );
            (path, text, vec!["yomi test".to_string()])
        }
        FileKind::Contract => {
            let file = target()?;
            let Some((path, text)) = crate::commands::verify::skeleton_file(
                loc,
                &file,
                Some(root),
                project.decls.as_deref(),
                err,
            ) else {
                return Ok(None);
            };
            if path.exists() {
                return Err(Refusal::new(
                    "new-file-exists",
                    vec![("path", modules::shown(&path))],
                ));
            }
            let next = vec![format!(
                "yomi verify {} --contract {}",
                show(&file),
                show(&path)
            )];
            (path, text, next)
        }
    };
    Ok(Some(Plan {
        files: vec![Planned {
            path,
            text,
            keep: false,
        }],
        next,
    }))
}

/// The settings of `yomi new` and `yomi init`.
#[derive(Debug, Clone)]
pub struct Options {
    /// The directory of the project.
    pub dir: PathBuf,
    pub template: Template,
    pub name: Option<String>,
    /// `yomi init` (the directory exists) rather than `yomi new` (it must not).
    pub init: bool,
    /// Prints the result as JSON.
    pub json: bool,
    /// Writes nothing.
    pub dry_run: bool,
}

fn say(loc: &Localizer, key: &str, pairs: &[(&'static str, String)]) -> String {
    let mut args = FluentArgs::new();
    for (k, v) in pairs {
        args.set(*k, v.clone());
    }
    loc.fmt(key, Some(&args))
}

fn refuse<E: Write>(
    loc: &Localizer,
    err: &mut E,
    key: &str,
    pairs: &[(&'static str, String)],
) -> i32 {
    let _ = writeln!(err, "{}", error_line(loc, "yomi", &say(loc, key, pairs)));
    2
}

/// Runs `yomi new` or `yomi init`. Returns the exit code (2 for a bad name or directory, 1 when a file cannot be
/// written).
pub fn run<O: Write, E: Write>(loc: &Localizer, opts: &Options, out: &mut O, err: &mut E) -> i32 {
    let shown_dir = modules::shown(&opts.dir);
    if opts.init {
        if !opts.dir.is_dir() {
            return refuse(loc, err, "new-not-dir", &[("path", shown_dir)]);
        }
        let toml = opts.dir.join("yomi.toml");
        if toml.exists() {
            return refuse(
                loc,
                err,
                "new-toml-exists",
                &[("path", modules::shown(&toml))],
            );
        }
    } else if opts.dir.exists() {
        return refuse(loc, err, "new-path-exists", &[("path", shown_dir)]);
    }
    let given = opts.name.is_some();
    let Some(name) = opts.name.clone().or_else(|| name_from_dir(&opts.dir)) else {
        return refuse(loc, err, "new-name-from-dir", &[("path", shown_dir)]);
    };
    if !crate::project::valid_package_name(&name) {
        let key = if given {
            "new-name-invalid"
        } else {
            "new-name-from-dir-invalid"
        };
        return refuse(loc, err, key, &[("name", name)]);
    }
    let in_dir = if shown_dir.is_empty() || shown_dir == "." {
        String::new()
    } else {
        format!("cd {shown_dir} && ")
    };
    let plan = Plan {
        files: files(opts.template, &name, &loc.lang().to_string())
            .into_iter()
            .map(|(path, text)| {
                let path = if in_dir.is_empty() {
                    PathBuf::from(path)
                } else {
                    opts.dir.join(path)
                };
                Planned {
                    keep: path.exists(),
                    path,
                    text,
                }
            })
            .collect(),
        next: next_commands(opts.template)
            .into_iter()
            .map(|c| format!("{in_dir}{c}"))
            .collect(),
    };
    emit(loc, &plan, opts.json, opts.dry_run, out, err)
}

/// Runs `yomi new --file <kind> <name>` in the project of this process.
pub fn run_file<O: Write, E: Write>(
    loc: &Localizer,
    kind: FileKind,
    name: &str,
    json: bool,
    dry_run: bool,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some(project) = crate::project::current() else {
        return refuse(loc, err, "project-required", &[]);
    };
    match plan_file(loc, project, kind, name, &|p| modules::shown(p), err) {
        Ok(Some(plan)) => emit(loc, &plan, json, dry_run, out, err),
        Ok(None) => 1,
        Err(r) => refuse(loc, err, r.key, &r.args),
    }
}

/// Writes the files of `plan` (none with `dry_run`; the kept ones never) and reports them: a line for each file and the
/// commands to run next, or JSON (6.33.4). Returns 1 when a file cannot be written, 0 otherwise.
pub fn emit<O: Write, E: Write>(
    loc: &Localizer,
    plan: &Plan,
    json: bool,
    dry_run: bool,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let mut failed = false;
    for file in &plan.files {
        let shown = modules::shown(&file.path);
        if !json {
            let key = match (file.keep, dry_run) {
                (true, _) => "new-kept",
                (false, true) => "new-would-create",
                (false, false) => "new-created",
            };
            if dry_run || file.keep {
                let _ = writeln!(out, "{}", say(loc, key, &[("path", shown.clone())]));
            }
        }
        if file.keep || dry_run {
            continue;
        }
        let written = match file.path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => fs::create_dir_all(dir),
            _ => Ok(()),
        }
        .and_then(|()| yomi_resolver::files::write_new(&file.path, file.text.as_bytes()));
        match written {
            Ok(()) if !json => {
                let _ = writeln!(out, "{}", say(loc, "new-created", &[("path", shown)]));
            }
            Ok(()) => {}
            Err(e) => {
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(
                        loc,
                        &shown,
                        &say(loc, "new-write-error", &[("reason", e.to_string())])
                    )
                );
                failed = true;
            }
        }
    }
    if json {
        let files: Vec<serde_json::Value> = plan
            .files
            .iter()
            .map(|f| {
                serde_json::json!({
                    "path": modules::shown(&f.path),
                    "text": f.text,
                    "action": if f.keep { "keep" } else { "create" },
                })
            })
            .collect();
        let value = serde_json::json!({ "files": files, "next": plan.next, "dry_run": dry_run });
        let _ = writeln!(out, "{value}");
    } else if !failed && !dry_run {
        let _ = writeln!(
            out,
            "{}",
            say(loc, "new-next", &[("commands", plan.next.join(" / "))])
        );
    }
    i32::from(failed)
}
