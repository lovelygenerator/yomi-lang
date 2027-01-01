//! `yomi mcp` (an MCP server that talks over standard input and output).
//!
//! The tools are `check`, `format`, `reserved_words`, `diagnostic_codes`, `allowed_values`, `reference`, `spec`, `run`, `test`, `verify`, `model`, `new`, `contract_skeleton` and the play tools
//! (`play_start`, `play_answer`, `play_inspect`, `play_eval`, `play_set`, `play_export`) and the text table tools
//! (`texts_check`, `texts_template`, `texts_update`, `texts_entries`). Descriptions are written in English and
//! can be translated with `mcp-*` keys (only when `YOMI_MCP_LOCALIZE_SCHEMA=true`). The text of results is always in the
//! display language.

mod play;
mod play_tools;
mod reference;
#[cfg(feature = "runs")]
mod runs_tools;
mod sandbox;
mod spec;
mod support;
mod texts_tools;
mod types;

pub use play::run_child as run_play_child;
use support::*;
pub use types::*;

use lingokit::Localizer;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router};
use serde::{Deserialize, Serialize};
use yomi_core::{
    BUILTIN_TYPE_NAMES, BUILTIN_VALUE_NAMES, CONTEXTUAL_KEYWORDS, ContextualPosition, KEYWORDS,
    Severity, all_codes,
};

use crate::commands::codes;
use crate::diag::diagnostic_message;
use crate::modules;

/// The time limit of `test`.
const TEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The upper bound of `jobs` of `verify`.
const VERIFY_JOBS_LIMIT: u64 = 16;
/// The upper bound of `fuzz_runs` of `verify`.
const VERIFY_FUZZ_RUNS_LIMIT: usize = 10_000;
/// The default and the upper bound of `max_states` of `test`.
const TEST_MAX_STATES_DEFAULT: usize = 10_000;

const TEST_MAX_STATES_LIMIT: usize = 100_000;

/// The MCP server.
pub struct Server {
    loc: Localizer,
    tool_router: ToolRouter<Self>,
    play: std::sync::Arc<std::sync::Mutex<play::States>>,
}

#[tool_router(vis = "pub")]
impl Server {
    /// A new server.
    pub fn new(loc: Localizer) -> Self {
        let router = Self::tool_router() + Self::play_router() + Self::texts_router();
        #[cfg(feature = "runs")]
        let router = router + Self::runs_router();
        let tool_router = lingokit::rmcp::localize_if_enabled(router, &loc);
        Self {
            loc,
            tool_router,
            play: Default::default(),
        }
    }

    /// Check a Yomi script without running it and return the diagnostics (errors and warnings)
    #[tool(name = "check")]
    async fn check(
        &self,
        Parameters(p): Parameters<CheckParams>,
    ) -> Result<Json<CheckResult>, ErrorData> {
        let project = self.project_of(&p.path)?;
        let (root, decls) = project_defaults(project.as_ref(), &p.root, &p.decls);
        let given = self.sources_of(&p.path, &p.source, &p.dsl, &root, &p.modules)?;
        let (files, entry) = (&given.files, given.entry);
        let reg = crate::commands::decls::registry_for(
            &self.loc,
            decls.as_deref().map(std::path::Path::new),
        )
        .map_err(|reason| self.invalid("mcp-error-decls", &[("reason", reason)]))?;
        let sources = modules::sources(files);
        let options = given
            .options()
            .entry_label(&format!("{}::start", files[entry].module));
        let lints = project.map(|p| p.lints).unwrap_or_default();
        let diags = match lints.apply_result(
            yomi_core::compile(&sources, &reg, &options),
            given.deps.as_ref(),
        ) {
            Ok((_, warnings)) => warnings,
            Err(diags) => diags,
        };
        let errors = diags
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        let diagnostics = diags
            .iter()
            .map(|d| self.diagnostic_item(files, d))
            .collect();
        Ok(Json(CheckResult {
            ok: errors == 0,
            errors: errors as u32,
            warnings: (diags.len() - errors) as u32,
            diagnostics,
        }))
    }

    /// Rewrite what the diagnostics with `fixable` point at (the same fixes as `yomi fix`: `mut`, `@`, missing `use`, arms
    /// a `match` lacks, forms of other languages, …), check again until nothing is left to fix, and return the fixed
    /// script with the diagnostics that remain (nothing is written)
    #[tool(name = "fix")]
    async fn fix(
        &self,
        Parameters(p): Parameters<CheckParams>,
    ) -> Result<Json<FixResult>, ErrorData> {
        let project = self.project_of(&p.path)?;
        let (root, decls) = project_defaults(project.as_ref(), &p.root, &p.decls);
        let mut given = self.sources_of(&p.path, &p.source, &p.dsl, &root, &p.modules)?;
        let options = given.options();
        let (files, entry) = (&mut given.files, given.entry);
        let reg = crate::commands::decls::registry_for(
            &self.loc,
            decls.as_deref().map(std::path::Path::new),
        )
        .map_err(|reason| self.invalid("mcp-error-decls", &[("reason", reason)]))?;
        let options = options.entry_label(&format!("{}::start", files[entry].module));
        let original: Vec<String> = files.iter().map(|f| f.source.clone()).collect();
        // The files of dependencies are not the caller's to change
        let targets: Vec<usize> = (0..files.len())
            .filter(|&i| files[i].package.is_none())
            .collect();
        let crate::commands::fix::Fixed {
            edits: fixed,
            remaining: diags,
            ..
        } = crate::commands::fix::fix_files(files, &targets, &reg, &options);
        let diags = match project.map(|p| p.lints).unwrap_or_default().apply_result(
            if diags.iter().any(|d| d.severity == Severity::Error) {
                Err(diags)
            } else {
                Ok(((), diags))
            },
            given.deps.as_ref(),
        ) {
            Ok(((), d)) | Err(d) => d,
        };
        Ok(Json(FixResult {
            ok: !diags.iter().any(|d| d.severity == Severity::Error),
            source: files[entry].source.clone(),
            modules: files
                .iter()
                .zip(&original)
                .enumerate()
                .filter(|(i, (f, old))| *i != entry && f.source != **old)
                .map(|(_, (f, _))| FixedModule {
                    name: f.module.clone(),
                    source: f.source.clone(),
                })
                .collect(),
            fixed: fixed
                .iter()
                .map(|(_, e)| FixedItem {
                    module: e.module.clone(),
                    line: e.line,
                    col: e.col,
                    code: e.code.as_str().into(),
                })
                .collect(),
            diagnostics: self.diagnostic_items(files, &diags),
        }))
    }

    /// Return the project model of a Yomi script as JSON: its modules, labels with their stop points, transitions,
    /// module variables, which labels read and write them, and the rules of the contract files with what they point at.
    /// The same JSON as `yomi model`. Nothing is run
    #[tool(name = "model")]
    async fn model(
        &self,
        Parameters(p): Parameters<ModelParams>,
    ) -> Result<Json<ModelResult>, ErrorData> {
        let project = self.project_of(&p.path)?;
        let (root, decls) = project_defaults(project.as_ref(), &p.root, &p.decls);
        let given = self.sources_of(&p.path, &p.source, &p.dsl, &root, &p.modules)?;
        let (files, entry) = (&given.files, given.entry);
        let reg = crate::commands::decls::registry_for(
            &self.loc,
            decls.as_deref().map(std::path::Path::new),
        )
        .map_err(|reason| self.invalid("mcp-error-decls", &[("reason", reason)]))?;
        let contracts = match (p.contracts, &p.path) {
            (Some(given), _) => given
                .into_iter()
                .map(|c| self.contract_file(c))
                .collect::<Result<_, _>>()?,
            (None, Some(path)) => self.contracts_under(path, &root)?,
            (None, None) => Vec::new(),
        };
        let sources = modules::sources(files);
        let start = modules::start_label(files, entry, None);
        let options = given.options().entry_label(&start);
        match yomi_core::compile(&sources, &reg, &options) {
            Ok((program, _)) => {
                let model = crate::commands::model::model_of(&program, files, &start, &contracts);
                Ok(Json(ModelResult {
                    model: serde_json::to_value(&model).ok(),
                    diagnostics: Vec::new(),
                }))
            }
            Err(diags) => Ok(Json(ModelResult {
                model: None,
                diagnostics: diags
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .map(|d| self.diagnostic_item(files, d))
                    .collect(),
            })),
        }
    }

    /// Return the files of a new Yomi project made from a template (`yomi.toml`, scripts that pass `check` and `test`,
    /// and a README.md of what to write next; `flow` also passes `verify`), or with `file`, one file to add to an existing
    /// project (a module, a script, tests of a module or the skeleton of a contract). The same templates as `yomi new`.
    /// Nothing is written
    #[tool(name = "new")]
    async fn new_project(
        &self,
        Parameters(p): Parameters<NewParams>,
    ) -> Result<Json<NewResult>, ErrorData> {
        if let Some(kind) = p.file.as_deref() {
            return self.new_file(kind, &p);
        }
        let kind = p.template.as_deref().unwrap_or("game");
        let template = crate::commands::new::Template::from_name(kind)
            .ok_or_else(|| self.invalid("mcp-error-template", &[("name", kind.to_string())]))?;
        let name = p
            .name
            .ok_or_else(|| self.invalid("mcp-error-new-name", &[]))?;
        if !crate::project::valid_package_name(&name) {
            return Err(self.invalid("new-name-invalid", &[("name", name)]));
        }
        let files = crate::commands::new::files(template, &name, &self.loc.lang().to_string())
            .into_iter()
            .map(|(path, text)| NewFile {
                path,
                text,
                action: "create".into(),
            })
            .collect();
        Ok(Json(NewResult {
            files,
            next: crate::commands::new::next_commands(template),
        }))
    }

    /// Return a skeleton of a contract file for a Yomi script: a `reach` for each label of the entry module but the start
    /// label, `can always end`, `input` lines with the answers that `verify` would try for each host's stop command, and
    /// `event` lines for the event names written at `event::wait`. The same text as `yomi verify --init`. Nothing is
    /// written
    #[tool(name = "contract_skeleton")]
    async fn contract_skeleton(
        &self,
        Parameters(p): Parameters<ContractSkeletonParams>,
    ) -> Result<Json<ContractSkeletonResult>, ErrorData> {
        let project = self.project_of(&p.path)?;
        let (root, decls) = project_defaults(project.as_ref(), &p.root, &p.decls);
        let given = self.sources_of(&p.path, &p.source, &p.dsl, &root, &p.modules)?;
        let (files, entry) = (&given.files, given.entry);
        let reg = crate::commands::decls::runnable_registry_for(
            &self.loc,
            decls.as_deref().map(std::path::Path::new),
        )
        .map_err(|reason| self.invalid("mcp-error-decls", &[("reason", reason)]))?;
        let sources = modules::sources(files);
        let module = files[entry].module.clone();
        let options = given.options().entry_label(&format!("{module}::start"));
        match yomi_core::compile(&sources, &reg, &options) {
            Ok((program, _)) => {
                let builtin = crate::session::registry();
                let stem = std::path::Path::new(&files[entry].path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.split('.').next())
                    .unwrap_or("main")
                    .to_string();
                Ok(Json(ContractSkeletonResult {
                    name: Some(format!("{stem}.contract.yomi")),
                    source: Some(crate::commands::verify::skeleton(
                        &self.loc, &program, &reg, &builtin, &module,
                    )),
                    diagnostics: Vec::new(),
                }))
            }
            Err(diags) => Ok(Json(ContractSkeletonResult {
                name: None,
                source: None,
                diagnostics: diags
                    .iter()
                    .filter(|d| d.severity == Severity::Error)
                    .map(|d| self.diagnostic_item(files, d))
                    .collect(),
            })),
        }
    }

    /// Format a Yomi script in the standard form and return the result (nothing is written)
    #[tool(name = "format")]
    async fn format(
        &self,
        Parameters(p): Parameters<FormatParams>,
    ) -> Result<Json<FormatResult>, ErrorData> {
        let given = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let files = &given.files;
        let target = &files[given.entry];
        Ok(Json(
            match modules::format_file_with(files, target, &given.options()) {
                Ok(text) => FormatResult {
                    ok: true,
                    changed: text != target.source,
                    formatted: Some(text),
                    diagnostics: Vec::new(),
                },
                Err(e) => {
                    let diags = match e {
                        yomi_core::tools::format::FormatError::Syntax(d) => d,
                        _ => Vec::new(),
                    };
                    FormatResult {
                        ok: false,
                        changed: false,
                        formatted: None,
                        diagnostics: diags
                            .iter()
                            .map(|d| self.diagnostic_item(files, d))
                            .collect(),
                    }
                }
            },
        ))
    }

    /// List the reserved words of the Yomi language, the words that have a meaning only in a fixed position, and the
    /// built-in names
    #[tool(name = "reserved_words")]
    async fn reserved_words(&self) -> Result<Json<ReservedWords>, ErrorData> {
        Ok(Json(ReservedWords {
            keywords: KEYWORDS
                .iter()
                .map(|k| KeywordItem {
                    word: k.word.into(),
                    kind: crate::keyword::kind_name(k.kind).into(),
                    opens_block: k.opens_block,
                })
                .collect(),
            contextual: CONTEXTUAL_KEYWORDS
                .iter()
                .map(|k| ContextualItem {
                    word: k.word.into(),
                    position: position_name(k.position).into(),
                })
                .collect(),
            builtin: BUILTIN_TYPE_NAMES
                .iter()
                .map(|w| BuiltinItem {
                    word: (*w).into(),
                    kind: "type".into(),
                })
                .chain(BUILTIN_VALUE_NAMES.iter().map(|w| BuiltinItem {
                    word: (*w).into(),
                    kind: "value".into(),
                }))
                .collect(),
        }))
    }

    /// List the values the host allows in command arguments, such as the metric names it declared with their attributes,
    /// kinds and units. Check them before writing scripts that use the host's commands
    #[tool(name = "allowed_values")]
    async fn allowed_values(
        &self,
        Parameters(p): Parameters<AllowedParams>,
    ) -> Result<Json<AllowedResult>, ErrorData> {
        use crate::commands::allowed;
        let reg = crate::commands::decls::registry_for(
            &self.loc,
            p.decls.as_deref().map(std::path::Path::new),
        )
        .map_err(|reason| self.invalid("mcp-error-decls", &[("reason", reason)]))?;
        let commands = allowed::reg_commands(&reg, p.command.as_deref()).map_err(|id| {
            self.invalid(id, &[("command", p.command.clone().unwrap_or_default())])
        })?;
        let entries = allowed::entries(&commands)
            .into_iter()
            .map(|e| AllowedItem {
                command: e.command.to_string(),
                param: e.param,
                value: e.value.to_string(),
                doc: e.doc.map(str::to_string),
                keys: e.keys.map(|keys| {
                    keys.into_iter()
                        .map(|(key, doc)| AllowedKeyItem {
                            key: key.to_string(),
                            doc: doc.map(str::to_string),
                        })
                        .collect()
                }),
            })
            .collect();
        Ok(Json(AllowedResult { entries }))
    }

    /// Describe a command, type, variable or constant of the registry, or a built-in method (or all of a package's or a
    /// built-in type's) in the display language: signature, description, parameters, fields or variants, and examples
    #[tool(name = "reference")]
    async fn reference(
        &self,
        Parameters(p): Parameters<ReferenceParams>,
    ) -> Result<Json<ReferenceResult>, ErrorData> {
        let mut reg = crate::commands::decls::registry_for(
            &self.loc,
            p.decls.as_deref().map(std::path::Path::new),
        )
        .map_err(|reason| self.invalid("mcp-error-decls", &[("reason", reason)]))?;
        crate::diag::localize(&self.loc, &mut reg);
        Ok(Json(ReferenceResult {
            items: reference::items(&reg, &p.name),
        }))
    }

    /// List the diagnostic and error codes of Yomi with their severity, arguments and messages
    #[tool(name = "diagnostic_codes")]
    async fn diagnostic_codes(
        &self,
        Parameters(p): Parameters<CodesParams>,
    ) -> Result<Json<CodesResult>, ErrorData> {
        let mut items: Vec<CodeItem> = all_codes()
            .iter()
            .map(|c| CodeItem {
                kind: "language".into(),
                group: c.group.name().into(),
                code: c.code.into(),
                severity: c.severity.as_str().into(),
                args: c.args.iter().map(|a| a.to_string()).collect(),
                message: codes::describe(&self.loc, c),
            })
            .collect();
        if p.packages.unwrap_or(false) {
            items.extend(
                codes::command_codes()
                    .into_iter()
                    .map(|(kind, c)| CodeItem {
                        kind: kind.name().into(),
                        group: String::new(),
                        code: c.code.into(),
                        severity: "error".into(),
                        args: c.args.iter().map(|a| a.to_string()).collect(),
                        message: codes::command_message(&self.loc, c),
                    }),
            );
        }
        Ok(Json(CodesResult { codes: items }))
    }

    /// Read the language specification and the guide (Japanese Markdown, with English summaries of the language and the script DSL under `en/`; the guide also in English under `guide/en/`); without `part` it lists the documents
    #[tool(name = "spec")]
    async fn spec(
        &self,
        Parameters(p): Parameters<SpecParams>,
    ) -> Result<Json<SpecResult>, ErrorData> {
        let parts = spec::PARTS
            .iter()
            .map(|(id, text)| SpecPart {
                id: (*id).into(),
                title: spec::title(text).into(),
            })
            .collect();
        let (id, text) = match p.part {
            None => (None, None),
            Some(id) => match spec::find(&id) {
                Some(text) => (Some(id), Some(text.to_string())),
                None => {
                    let known = spec::PARTS
                        .iter()
                        .map(|(i, _)| *i)
                        .collect::<Vec<_>>()
                        .join(", ");
                    return Err(
                        self.invalid("mcp-error-unknown-part", &[("part", id), ("known", known)])
                    );
                }
            },
        };
        Ok(Json(SpecResult { parts, id, text }))
    }

    /// Run a Yomi script in a sandbox (a child process with time, output and memory limits) in auto-play mode
    #[tool(name = "run")]
    async fn run(
        &self,
        Parameters(p): Parameters<RunParams>,
    ) -> Result<Json<RunResult>, ErrorData> {
        let mut dsls = Vec::new();
        if self.kind_of(&p.dsl)? == yomi_core::SourceKind::Script {
            dsls.push(("main".to_string(), "script".to_string()));
        }
        let mut modules = vec![("main".to_string(), p.source)];
        for m in p.modules.into_iter().flatten() {
            if self.kind_of(&m.dsl)? == yomi_core::SourceKind::Script {
                dsls.push((m.name.clone(), "script".to_string()));
            }
            modules.push((m.name, m.source));
        }
        let request = sandbox::Request {
            settings: Default::default(),
            modules,
            dsls,
            entry: "main".into(),
            input: p.input.unwrap_or_default(),
            seed: p.seed,
            start: p.start,
            args: json_args(p.args),
            test: None,
            verify: None,
            play: None,
        };
        let limits = sandbox::Limits::default();
        let out = self.sandboxed(&request, &limits).await?;
        Ok(Json(RunResult {
            stdout: out.stdout,
            stderr: out.stderr,
            exit_code: out.exit_code,
            timed_out: out.timed_out,
            truncated: out.truncated,
        }))
    }

    /// Run the `#[test]` fns and labels of a Yomi script and explore its branches in a sandbox, and report the failed tests, the error paths, the stops that cannot be answered and what was not reached. With `decls` (and `answers`), scripts that use the host's commands can be explored
    #[tool(name = "test")]
    async fn test(
        &self,
        Parameters(p): Parameters<TestParams>,
    ) -> Result<Json<TestResult>, ErrorData> {
        let seeds = p.seeds.unwrap_or(1);
        if seeds == 0 {
            return Err(self.invalid("mcp-error-seeds", &[]));
        }
        let max_states = p.max_states.unwrap_or(TEST_MAX_STATES_DEFAULT);
        if max_states == 0 || max_states > TEST_MAX_STATES_LIMIT {
            return Err(self.invalid(
                "mcp-error-max-states",
                &[("limit", TEST_MAX_STATES_LIMIT.to_string())],
            ));
        }
        let orders = self.orders_of(p.orders)?;
        let mut events = Vec::new();
        for (name, list) in p.events.into_iter().flatten() {
            if name.is_empty() || name.contains('=') {
                return Err(self.invalid("mcp-error-event-name", &[("name", name)]));
            }
            events.extend(list.into_iter().map(|d| (name.clone(), d)));
        }
        let project = self.project_of(&p.path)?;
        let (root, decls_path) = project_defaults(project.as_ref(), &p.root, &p.decls);
        let given = self.sources_of(&p.path, &p.source, &p.dsl, &root, &p.modules)?;
        let (files, entry) = (&given.files, given.entry);
        let decls = match &decls_path {
            Some(path) => Some(std::fs::read_to_string(path).map_err(|e| {
                self.invalid(
                    "mcp-error-decls-read",
                    &[("path", path.clone()), ("reason", e.to_string())],
                )
            })?),
            None => None,
        };
        let mut answers = Vec::new();
        for (name, values) in p.answers.into_iter().flatten() {
            answers.extend(values.into_iter().map(|v| (name.clone(), v.to_string())));
        }
        let mut recordings = match (&root, &p.path) {
            (Some(dir), _) => recordings_under(std::path::Path::new(dir)),
            (None, Some(path)) => std::path::Path::new(path)
                .parent()
                .map_or_else(Vec::new, recordings_under),
            _ => Vec::new(),
        };
        for (name, value) in p.recordings.into_iter().flatten() {
            if !is_recording_name(&name) {
                return Err(self.invalid("mcp-error-recording-name", &[("name", name)]));
            }
            recordings.push((name, value.to_string()));
        }
        let request = sandbox::Request {
            settings: given.settings(project.as_ref()),
            entry: files[entry].module.clone(),
            dsls: dsls_of(files),
            modules: modules_of(files),
            input: String::new(),
            seed: None,
            start: p.start,
            args: json_args(p.args),
            test: Some(sandbox::TestArgs {
                seeds,
                max_states,
                max_cost: p.max_cost,
                events,
                decls,
                answers,
                frames: p.frames,
                frame_args: p
                    .frame_args
                    .into_iter()
                    .flatten()
                    .map(|a| serde_json::Value::Array(a).to_string())
                    .collect(),
                filter: p.filter,
                recordings,
                orders,
            }),
            verify: None,
            play: None,
        };
        let limits = sandbox::Limits {
            timeout: TEST_TIMEOUT,
            ..sandbox::Limits::default()
        };
        let out = self.sandboxed(&request, &limits).await?;
        let report = serde_json::from_str::<serde_json::Value>(&out.stdout)
            .ok()
            .map(|mut v| {
                if let Some(o) = v.as_object_mut() {
                    o.remove("golden");
                }
                // The answers tell a path that ran to the end; `path` is only for the charts there
                for path in v["paths"].as_array_mut().into_iter().flatten() {
                    if let Some(o) = path.as_object_mut() {
                        o.remove("path");
                    }
                }
                v
            });
        Ok(Json(TestResult {
            report,
            stderr: out.stderr,
            exit_code: out.exit_code,
            timed_out: out.timed_out,
            truncated: out.truncated,
        }))
    }

    /// Check the contracts (`*.contract.yomi`) of a Yomi script in a sandbox: `uses` and `modifies` without running it, and
    /// the other rules (invariant, ensures, requires, protocol, reach, terminates within, can always end) by exploring its
    /// branches. Reports the breaches, for each broken rule the shortest answers that reach it, for each `reach` met the
    /// shortest answers that get there, and the rules that no path tried (`untried`: they are not shown to hold). The contract attributes of the scripts (`#[requires]`, `#[ensures]`,
    /// `#![invariant]`) are checked while exploring too, and a broken one is reported as a runtime error
    #[tool(name = "verify")]
    async fn verify(
        &self,
        Parameters(p): Parameters<VerifyParams>,
    ) -> Result<Json<VerifyResult>, ErrorData> {
        let seeds = p.seeds.unwrap_or(1);
        if seeds == 0 {
            return Err(self.invalid("mcp-error-seeds", &[]));
        }
        let max_states = p.max_states.unwrap_or(TEST_MAX_STATES_DEFAULT);
        if max_states == 0 || max_states > TEST_MAX_STATES_LIMIT {
            return Err(self.invalid(
                "mcp-error-max-states",
                &[("limit", TEST_MAX_STATES_LIMIT.to_string())],
            ));
        }
        let search = p.search.unwrap_or_else(|| "bfs".to_string());
        if search != "bfs" && search != "iddfs" {
            return Err(self.invalid("mcp-error-search", &[("search", search)]));
        }
        let jobs = p.jobs.unwrap_or(1);
        if jobs == 0 || jobs > VERIFY_JOBS_LIMIT {
            return Err(self.invalid(
                "mcp-error-jobs",
                &[("limit", VERIFY_JOBS_LIMIT.to_string())],
            ));
        }
        let fuzz_runs = p
            .fuzz_runs
            .unwrap_or(crate::commands::verify::DEFAULT_FUZZ_RUNS);
        if fuzz_runs > VERIFY_FUZZ_RUNS_LIMIT {
            return Err(self.invalid(
                "mcp-error-fuzz-runs",
                &[("limit", VERIFY_FUZZ_RUNS_LIMIT.to_string())],
            ));
        }
        let orders = self.orders_of(p.orders)?;
        let mut events = Vec::new();
        for (name, list) in p.events.into_iter().flatten() {
            if name.is_empty() || name.contains('=') {
                return Err(self.invalid("mcp-error-event-name", &[("name", name)]));
            }
            events.extend(list.into_iter().map(|d| (name.clone(), d)));
        }
        let project = self.project_of(&p.path)?;
        let (root, decls_path) = project_defaults(project.as_ref(), &p.root, &p.decls);
        let given = self.sources_of(&p.path, &p.source, &p.dsl, &root, &p.modules)?;
        let (files, entry) = (&given.files, given.entry);
        let decls = match &decls_path {
            Some(path) => Some(std::fs::read_to_string(path).map_err(|e| {
                self.invalid(
                    "mcp-error-decls-read",
                    &[("path", path.clone()), ("reason", e.to_string())],
                )
            })?),
            None => None,
        };
        let contracts = match (p.contracts, &p.path) {
            (Some(given), _) => given
                .into_iter()
                .map(|c| self.contract_file(c))
                .collect::<Result<_, _>>()?,
            (None, Some(path)) => self.contracts_under(path, &root)?,
            (None, None) => Vec::new(),
        };
        let mut answers = Vec::new();
        for (name, values) in p.answers.into_iter().flatten() {
            answers.extend(values.into_iter().map(|v| (name.clone(), v.to_string())));
        }
        let request = sandbox::Request {
            settings: given.settings(project.as_ref()),
            entry: files[entry].module.clone(),
            dsls: dsls_of(files),
            modules: modules_of(files),
            input: String::new(),
            seed: None,
            start: p.start,
            args: json_args(p.args),
            test: None,
            verify: Some(sandbox::VerifyArgs {
                contracts,
                seeds,
                max_states,
                max_depth: p.max_depth.unwrap_or(0),
                max_cost: p.max_cost,
                events,
                decls,
                answers,
                all: p.all.unwrap_or(false),
                search,
                jobs,
                fuzz_runs,
                orders,
            }),
            play: None,
        };
        let limits = sandbox::Limits {
            timeout: TEST_TIMEOUT,
            ..sandbox::Limits::default()
        };
        let out = self.sandboxed(&request, &limits).await?;
        Ok(Json(VerifyResult {
            report: serde_json::from_str(&out.stdout).ok(),
            stderr: out.stderr,
            exit_code: out.exit_code,
            timed_out: out.timed_out,
            truncated: out.truncated,
        }))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    /// Calls a tool. A panic (a bug of Yomi) in a tool becomes an internal error of that call, so that the server and
    /// the other calls go on.
    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, ErrorData> {
        let tcc = rmcp::handler::server::tool::ToolCallContext::new(self, request, context);
        match CatchUnwind(Box::pin(self.tool_router.call(tcc))).await {
            Some(result) => result,
            None => Err(ErrorData::internal_error(
                self.loc.fmt("mcp-error-panic", None),
                None,
            )),
        }
    }

    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("yomi", yomi_core::version()))
            .with_instructions(lingokit::rmcp::instructions(
                &self.loc,
                "Tools for the Yomi scripting language. Before writing a script, read the one-page summary of the language: call `spec` with `part: \"guide/en/00-one-page\"`. The tools: check a script (check), fix what the diagnostics with `fixable` point at (fix), format it (format), list the reserved words (reserved_words), the diagnostic codes (diagnostic_codes) and the values the host allows in command arguments such as metric names (allowed_values; check them before writing scripts that use the host's commands), describe commands and types with examples (reference), read the specification and the guide (spec), run a script in a sandbox (run), explore its branches (test; with `decls`, also scripts that use the host's commands), check its contracts (`*.contract.yomi`: uses, modifies, invariants, conditions at the end and at the entry of labels, protocols, reachability and termination) (verify), return its project model (labels, stop points, transitions, variables and contract rules) as JSON (model), make the files of a new project from a template, or one file to add to a project (new; game, script, flow or lib; module, script, test or contract), write a skeleton of a contract file (contract_skeleton), and play it a stop at a time (play_start, play_answer; inspect, evaluate and change variables with play_inspect, play_eval and play_set; export a state with play_export). Each play step returns a new state ID; answering an older one tries another branch. `store` is answered by an empty memory (test and play keep a copy of it for each branch). Sleeping runs in a store on this machine, which agents and people share as a task board: start one (runs_start), list what each run waits for (runs_list, runs_show), answer a request (runs_answer), deliver an event (runs_deliver), resume those whose time limit came (runs_tick), read the journal (runs_log) and replay it with the current script (runs_replay). For text tables (localization): texts_check, texts_template, texts_update and texts_entries. Source text is read as the core language; pass `dsl: \"script\"` for scripts with plain lines, quote lines or stable IDs (files named `name.script.yomi`).",
            ))
    }
}

/// A future that gives `None` when the future it holds panics.
struct CatchUnwind<F>(std::pin::Pin<Box<F>>);

impl<F: Future> Future for CatchUnwind<F> {
    type Output = Option<F::Output>;

    fn poll(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Self::Output> {
        let inner = self.0.as_mut();
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| inner.poll(cx))) {
            Ok(std::task::Poll::Ready(v)) => std::task::Poll::Ready(Some(v)),
            Ok(std::task::Poll::Pending) => std::task::Poll::Pending,
            Err(_) => std::task::Poll::Ready(None),
        }
    }
}

/// `yomi mcp`. Runs over standard input and output until the client closes.
/// The `args` of a tool as the JSON texts `--arg` takes.
fn json_args(args: Option<Vec<serde_json::Value>>) -> Vec<String> {
    args.into_iter().flatten().map(|v| v.to_string()).collect()
}

pub fn run(loc: Localizer) -> i32 {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let result = runtime.block_on(async {
        let service = Server::new(loc)
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| e.to_string())?;
        service.waiting().await.map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    });
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod tests;
