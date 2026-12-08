//! `yomi mcp` (an MCP server that talks over standard input and output).
//!
//! The tools are `check`, `format`, `reserved_words`, `diagnostic_codes`, `allowed_values`, `spec`, `run`, `test` and the play tools
//! (`play_start`, `play_answer`, `play_inspect`, `play_eval`, `play_set`, `play_export`) and the text table tools
//! (`texts_check`, `texts_template`, `texts_update`, `texts_entries`). Descriptions are written in English and
//! can be translated with `mcp-*` keys (only when `YOMI_MCP_LOCALIZE_SCHEMA=true`). The text of results is always in the
//! display language.

mod play;
mod sandbox;
mod spec;
mod texts_tools;
mod types;

pub use play::run_child as run_play_child;
pub use types::*;

use lingokit::Localizer;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router};
use serde::{Deserialize, Serialize};
use yomi_core::{
    BUILTIN_TYPE_NAMES, BUILTIN_VALUE_NAMES, CONTEXTUAL_KEYWORDS, CompileOptions,
    ContextualPosition, KEYWORDS, Severity, all_codes,
};

use crate::commands::codes;
use crate::diag::diagnostic_message;
use crate::modules;

/// The time limit of `test`.
const TEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// The default and the upper bound of `max_states` of `test`.
const TEST_MAX_STATES_DEFAULT: usize = 10_000;

const TEST_MAX_STATES_LIMIT: usize = 100_000;

/// The MCP server.
pub struct Server {
    loc: Localizer,
    tool_router: ToolRouter<Self>,
    play: std::sync::Arc<std::sync::Mutex<play::States>>,
}

fn severity_name(s: Severity) -> &'static str {
    match s {
        Severity::Error => "error",
        _ => "warning",
    }
}

fn position_name(p: ContextualPosition) -> &'static str {
    match p {
        ContextualPosition::ChoiceOption => "choice_option",
        ContextualPosition::ImportAlias => "import_alias",
        ContextualPosition::ImportNamespace => "import_namespace",
        ContextualPosition::EachStatement => "each_statement",
        ContextualPosition::ConstDeclaration => "const_declaration",
        ContextualPosition::PrivateDeclaration => "private_declaration",
        ContextualPosition::LabelYields => "label_yields",
        ContextualPosition::MapLiteral => "map_literal",
        ContextualPosition::InfixDeclaration => "infix_declaration",
    }
}

impl Server {
    fn invalid(&self, key: &str, args: &[(&'static str, String)]) -> ErrorData {
        let mut fluent = lingokit::FluentArgs::new();
        for (name, value) in args {
            fluent.set(*name, value.clone());
        }
        ErrorData::invalid_params(self.loc.fmt(key, Some(&fluent)), None)
    }

    fn sandbox_error(&self, e: &sandbox::Invalid) -> ErrorData {
        match e {
            sandbox::Invalid::TooLarge { limit } => {
                self.invalid("mcp-error-too-large", &[("limit", limit.to_string())])
            }
            sandbox::Invalid::ModuleName(n) => {
                self.invalid("mcp-error-module-name", &[("name", n.clone())])
            }
            sandbox::Invalid::NoEntry => self.invalid("mcp-error-no-entry", &[]),
            sandbox::Invalid::Duplicate(n) => {
                self.invalid("mcp-error-duplicate-module", &[("name", n.clone())])
            }
        }
    }

    /// Checks a request against the limits and runs it in a child process of this executable.
    async fn sandboxed(
        &self,
        request: &sandbox::Request,
        limits: &sandbox::Limits,
    ) -> Result<sandbox::Outcome, ErrorData> {
        sandbox::validate(request, limits).map_err(|e| self.sandbox_error(&e))?;
        let spawn =
            |e: std::io::Error| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]);
        let exe = std::env::current_exe().map_err(spawn)?;
        sandbox::run(&exe, request, limits).await.map_err(spawn)
    }

    fn play_state(&self, id: &str) -> Result<play::PlayState, ErrorData> {
        let states = self.play.lock().unwrap_or_else(|e| e.into_inner());
        states
            .get(id)
            .cloned()
            .ok_or_else(|| self.invalid("mcp-error-play-state", &[("state", id.to_string())]))
    }

    /// Runs one play job in the sandbox for the scripts of `base`.
    async fn play_job(
        &self,
        modules: &[(String, String)],
        scripts: &[String],
        entry: &str,
        decls: Option<&str>,
        job: &play::Job,
    ) -> Result<(play::ChildResult, bool), ErrorData> {
        let input = serde_json::to_string(job)
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
        let request = sandbox::Request {
            modules: modules.to_vec(),
            scripts: scripts.to_vec(),
            entry: entry.to_string(),
            input,
            seed: None,
            start: None,
            args: Vec::new(),
            test: None,
            play: Some(sandbox::PlayArgs {
                decls: decls.map(str::to_string),
                lang: self.loc.lang().to_string(),
            }),
        };
        let limits = sandbox::Limits::default();
        let out = self.sandboxed(&request, &limits).await?;
        if out.timed_out {
            return Ok((play::ChildResult::default(), true));
        }
        let result: play::ChildResult = serde_json::from_str(out.stdout.trim()).map_err(|_| {
            let reason = if out.stderr.is_empty() {
                out.stdout.clone()
            } else {
                out.stderr.clone()
            };
            self.invalid("mcp-error-spawn", &[("reason", reason)])
        })?;
        if let Some(message) = &result.invalid {
            return Err(ErrorData::invalid_params(message.clone(), None));
        }
        Ok((result, false))
    }

    /// Keeps the state in `result` (if any) for the scripts of `base`, and makes the result of a step.
    fn play_step(
        &self,
        base: &play::PlayState,
        result: play::ChildResult,
        timed_out: bool,
    ) -> PlayStepResult {
        let state = match (&result.save, &result.persistent) {
            (Some(save), Some(persistent)) => {
                let (Some(save), Some(persistent)) = (play::decode(save), play::decode(persistent))
                else {
                    return PlayStepResult {
                        state: None,
                        output: result.output,
                        stop: None,
                        ended: false,
                        error: Some("bad base64".into()),
                        stderr: result.stderr,
                        timed_out,
                    };
                };
                let mut states = self.play.lock().unwrap_or_else(|e| e.into_inner());
                Some(states.insert(play::PlayState {
                    save,
                    persistent,
                    ..base.clone()
                }))
            }
            _ => None,
        };
        PlayStepResult {
            stop: state.as_ref().and(result.stop),
            state,
            output: result.output,
            ended: result.ended,
            error: result.error,
            stderr: result.stderr,
            timed_out,
        }
    }

    /// Compiles the scripts with the built-in registry. On compile errors, returns their diagnostics.
    fn compile_for_texts(
        &self,
        files: &[modules::SourceFile],
        entry: usize,
    ) -> Result<yomi_core::Program, Vec<DiagnosticItem>> {
        let reg = crate::session::registry();
        let sources = modules::sources(files);
        let options =
            CompileOptions::default().entry_label(&format!("{}::start", files[entry].module));
        yomi_core::compile(&sources, &reg, &options)
            .map(|(program, _)| program)
            .map_err(|diags| self.diagnostic_items(files, &diags))
    }

    fn diagnostic_items(
        &self,
        files: &[modules::SourceFile],
        diags: &[yomi_core::Diagnostic],
    ) -> Vec<DiagnosticItem> {
        diags
            .iter()
            .map(|d| DiagnosticItem {
                module: d.module.clone(),
                file: files
                    .iter()
                    .find(|f| f.module == d.module)
                    .map(|f| f.path.clone())
                    .unwrap_or_else(|| d.module.clone()),
                line: d.line,
                column: d.col,
                severity: severity_name(d.severity).into(),
                code: d.code.as_str().into(),
                message: diagnostic_message(&self.loc, d),
            })
            .collect()
    }

    /// Reads the text table given as `table` or `table_path`, with its text.
    fn table_of(
        &self,
        table: &Option<String>,
        table_path: &Option<String>,
    ) -> Result<(yomi_core::TextTable, String), ErrorData> {
        let (text, shown) = match (table, table_path) {
            (Some(text), None) => (text.clone(), "table".to_string()),
            (None, Some(path)) => (
                std::fs::read_to_string(path).map_err(|e| {
                    self.invalid(
                        "mcp-error-table-read",
                        &[("path", path.clone()), ("reason", e.to_string())],
                    )
                })?,
                path.clone(),
            ),
            _ => return Err(self.invalid("mcp-error-table-or-path", &[])),
        };
        let parsed = yomi_core::TextTable::from_file(&text).map_err(|e| {
            let reason = crate::diag::text_error_line(&self.loc, &shown, &e);
            self.invalid("mcp-error-table", &[("reason", reason)])
        })?;
        Ok((parsed, text))
    }

    /// The file kind of a `dsl` argument (omitted: the core language).
    fn kind_of(&self, dsl: &Option<String>) -> Result<yomi_core::SourceKind, ErrorData> {
        match dsl {
            None => Ok(yomi_core::SourceKind::Core),
            Some(name) => yomi_core::SourceKind::from_dsl_name(name)
                .filter(|k| k.is_module())
                .ok_or_else(|| self.invalid("mcp-error-dsl", &[("name", name.clone())])),
        }
    }

    /// Makes the modules of a script (name, source, display path) from the arguments.
    fn sources_of(
        &self,
        path: &Option<String>,
        source: &Option<String>,
        dsl: &Option<String>,
        root: &Option<String>,
        extra: &Option<Vec<ModuleSource>>,
    ) -> Result<(Vec<modules::SourceFile>, usize), ErrorData> {
        match (path, source) {
            (Some(_), Some(_)) | (None, None) => Err(self.invalid("mcp-error-path-or-source", &[])),
            (Some(path), None) => {
                let root = root.as_deref().map(std::path::Path::new);
                modules::collect(std::path::Path::new(path), root).map_err(|errors| {
                    let reason = errors
                        .iter()
                        .map(|e| {
                            crate::commands::texts::collect_error_line(
                                &self.loc,
                                std::path::Path::new(path),
                                e,
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    self.invalid("mcp-error-collect", &[("reason", reason)])
                })
            }
            (None, Some(source)) => {
                let mut files = vec![modules::SourceFile {
                    module: "main".into(),
                    path: "main".into(),
                    source: source.clone(),
                    kind: self.kind_of(dsl)?,
                }];
                for m in extra.iter().flatten() {
                    files.push(modules::SourceFile {
                        module: m.name.clone(),
                        path: m.name.clone(),
                        source: m.source.clone(),
                        kind: self.kind_of(&m.dsl)?,
                    });
                }
                let request = sandbox::Request {
                    modules: files
                        .iter()
                        .map(|f| (f.module.clone(), f.source.clone()))
                        .collect(),
                    scripts: scripts_of(&files),
                    entry: "main".into(),
                    input: String::new(),
                    seed: None,
                    start: None,
                    args: Vec::new(),
                    test: None,
                    play: None,
                };
                sandbox::validate(&request, &sandbox::Limits::default())
                    .map_err(|e| self.sandbox_error(&e))?;
                Ok((files, 0))
            }
        }
    }
}

#[tool_router(vis = "pub")]
impl Server {
    /// A new server.
    pub fn new(loc: Localizer) -> Self {
        let tool_router = lingokit::rmcp::localize_if_enabled(
            Self::tool_router() + Self::play_router() + Self::texts_router(),
            &loc,
        );
        Self {
            loc,
            tool_router,
            play: Default::default(),
        }
    }

    /// Check a yomi script without running it and return the diagnostics (errors and warnings)
    #[tool(name = "check")]
    async fn check(
        &self,
        Parameters(p): Parameters<CheckParams>,
    ) -> Result<Json<CheckResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let reg = crate::commands::decls::registry_for(
            &self.loc,
            p.decls.as_deref().map(std::path::Path::new),
        )
        .map_err(|reason| self.invalid("mcp-error-decls", &[("reason", reason)]))?;
        let sources = modules::sources(&files);
        let options =
            CompileOptions::default().entry_label(&format!("{}::start", files[entry].module));
        let diags = match yomi_core::compile(&sources, &reg, &options) {
            Ok((_, warnings)) => warnings,
            Err(diags) => diags,
        };
        let errors = diags
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        let diagnostics = diags
            .iter()
            .map(|d| DiagnosticItem {
                module: d.module.clone(),
                file: files
                    .iter()
                    .find(|f| f.module == d.module)
                    .map(|f| f.path.clone())
                    .unwrap_or_else(|| d.module.clone()),
                line: d.line,
                column: d.col,
                severity: severity_name(d.severity).into(),
                code: d.code.as_str().into(),
                message: diagnostic_message(&self.loc, d),
            })
            .collect();
        Ok(Json(CheckResult {
            ok: errors == 0,
            errors: errors as u32,
            warnings: (diags.len() - errors) as u32,
            diagnostics,
        }))
    }

    /// Format a yomi script in the standard form and return the result (nothing is written)
    #[tool(name = "format")]
    async fn format(
        &self,
        Parameters(p): Parameters<FormatParams>,
    ) -> Result<Json<FormatResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let target = &files[entry];
        Ok(Json(match modules::format_file(&files, target) {
            Ok(text) => FormatResult {
                ok: true,
                changed: text != target.source,
                formatted: Some(text),
                diagnostics: Vec::new(),
            },
            Err(e) => {
                let diags = match e {
                    yomi_core::FormatError::Syntax(d) => d,
                    _ => Vec::new(),
                };
                FormatResult {
                    ok: false,
                    changed: false,
                    formatted: None,
                    diagnostics: diags
                        .iter()
                        .map(|d| DiagnosticItem {
                            module: d.module.clone(),
                            file: target.path.clone(),
                            line: d.line,
                            column: d.col,
                            severity: severity_name(d.severity).into(),
                            code: d.code.as_str().into(),
                            message: diagnostic_message(&self.loc, d),
                        })
                        .collect(),
                }
            }
        }))
    }

    /// List the reserved words of the yomi language, the words that have a meaning only in a fixed position, and the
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

    /// List the diagnostic and error codes of yomi with their severity, arguments and messages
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
                severity: severity_name(c.severity).into(),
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

    /// Read the language specification and the guide (Japanese Markdown; the guide also in English under `guide/en/`); without `part` it lists the documents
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

    /// Run a yomi script in a sandbox (a child process with time, output and memory limits) in auto-play mode
    #[tool(name = "run")]
    async fn run(
        &self,
        Parameters(p): Parameters<RunParams>,
    ) -> Result<Json<RunResult>, ErrorData> {
        let mut scripts = Vec::new();
        if self.kind_of(&p.dsl)? == yomi_core::SourceKind::Script {
            scripts.push("main".to_string());
        }
        let mut modules = vec![("main".to_string(), p.source)];
        for m in p.modules.into_iter().flatten() {
            if self.kind_of(&m.dsl)? == yomi_core::SourceKind::Script {
                scripts.push(m.name.clone());
            }
            modules.push((m.name, m.source));
        }
        let request = sandbox::Request {
            modules,
            scripts,
            entry: "main".into(),
            input: p.input.unwrap_or_default(),
            seed: p.seed,
            start: p.start,
            args: json_args(p.args),
            test: None,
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

    /// Explore the branches of a yomi script in a sandbox and report the error paths, the stops that cannot be answered and what was not reached. With `decls` (and `answers`), scripts that use the host's commands can be explored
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
        let mut events = Vec::new();
        for (name, list) in p.events.into_iter().flatten() {
            if name.is_empty() || name.contains('=') {
                return Err(self.invalid("mcp-error-event-name", &[("name", name)]));
            }
            events.extend(list.into_iter().map(|d| (name.clone(), d)));
        }
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let decls = match &p.decls {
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
        let request = sandbox::Request {
            entry: files[entry].module.clone(),
            scripts: scripts_of(&files),
            modules: files.into_iter().map(|f| (f.module, f.source)).collect(),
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
            }),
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
}

#[tool_router(router = play_router, vis = "pub")]
impl Server {
    /// Start an interactive play of a yomi script in a sandbox: run it to the first place that needs an answer (a choice,
    /// input::*, event::wait, or a command of `decls`) and return the ID of that state. Lines shown on the way are collected
    #[tool(name = "play_start")]
    async fn play_start(
        &self,
        Parameters(p): Parameters<PlayStartParams>,
    ) -> Result<Json<PlayStepResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.dsl, &p.root, &p.modules)?;
        let decls = match &p.decls {
            Some(path) => Some(std::fs::read_to_string(path).map_err(|e| {
                self.invalid(
                    "mcp-error-decls-read",
                    &[("path", path.clone()), ("reason", e.to_string())],
                )
            })?),
            None => None,
        };
        let base = play::PlayState {
            entry: files[entry].module.clone(),
            scripts: std::sync::Arc::new(scripts_of(&files)),
            modules: std::sync::Arc::new(files.into_iter().map(|f| (f.module, f.source)).collect()),
            decls: decls.map(std::sync::Arc::new),
            save: Vec::new(),
            persistent: Vec::new(),
        };
        let job = play::Job::Start {
            seed: p.seed,
            start: p.start,
            args: json_args(p.args),
        };
        let (result, timed_out) = self
            .play_job(
                &base.modules,
                &base.scripts,
                &base.entry,
                base.decls.as_deref().map(String::as_str),
                &job,
            )
            .await?;
        Ok(Json(self.play_step(&base, result, timed_out)))
    }

    /// Answer the stop of a play state and run on to the next place that needs an answer. Returns a new state ID; the
    /// given state is unchanged, so answering an older state tries another branch
    #[tool(name = "play_answer")]
    async fn play_answer(
        &self,
        Parameters(p): Parameters<PlayAnswerParams>,
    ) -> Result<Json<PlayStepResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        let job = play::Job::Answer {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
            answer: p.answer,
        };
        let (result, timed_out) = self
            .play_job(
                &base.modules,
                &base.scripts,
                &base.entry,
                base.decls.as_deref().map(String::as_str),
                &job,
            )
            .await?;
        Ok(Json(self.play_step(&base, result, timed_out)))
    }

    /// Show where a play state is stopped, the call stack with its local variables, and the module variables
    #[tool(name = "play_inspect")]
    async fn play_inspect(
        &self,
        Parameters(p): Parameters<PlayStateParams>,
    ) -> Result<Json<PlayInspectResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        let job = play::Job::Inspect {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
        };
        let (result, timed_out) = self
            .play_job(
                &base.modules,
                &base.scripts,
                &base.entry,
                base.decls.as_deref().map(String::as_str),
                &job,
            )
            .await?;
        if timed_out || result.error.is_some() {
            let reason = result.error.unwrap_or_else(|| "timed out".into());
            return Err(self.invalid("mcp-error-spawn", &[("reason", reason)]));
        }
        Ok(Json(PlayInspectResult {
            stop: result.stop,
            frames: result.frames.unwrap_or_default(),
            globals: result.globals.unwrap_or_default(),
        }))
    }

    /// Evaluate an expression in the environment of a frame of a play state (the state is unchanged)
    #[tool(name = "play_eval")]
    async fn play_eval(
        &self,
        Parameters(p): Parameters<PlayEvalParams>,
    ) -> Result<Json<PlayEvalResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        let job = play::Job::Eval {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
            expr: p.expr,
            frame: p.frame.unwrap_or(0),
        };
        let (result, timed_out) = self
            .play_job(
                &base.modules,
                &base.scripts,
                &base.entry,
                base.decls.as_deref().map(String::as_str),
                &job,
            )
            .await?;
        let error = if timed_out {
            Some("timed out".to_string())
        } else {
            result.error
        };
        Ok(Json(PlayEvalResult {
            value: result.value,
            ty: result.ty,
            error,
        }))
    }

    /// Write the value of an expression to a variable of a play state, and return a new state ID with the variable
    /// written (the given state is unchanged)
    #[tool(name = "play_set")]
    async fn play_set(
        &self,
        Parameters(p): Parameters<PlaySetParams>,
    ) -> Result<Json<PlaySetResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        let job = play::Job::Set {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
            name: p.name,
            expr: p.expr,
            frame: p.frame.unwrap_or(0),
        };
        let (result, timed_out) = self
            .play_job(
                &base.modules,
                &base.scripts,
                &base.entry,
                base.decls.as_deref().map(String::as_str),
                &job,
            )
            .await?;
        let (Some(value), Some(ty)) = (result.value.clone(), result.ty.clone()) else {
            let reason = match (timed_out, &result.error) {
                (true, _) => "timed out".to_string(),
                (_, Some(e)) => e.clone(),
                _ => String::new(),
            };
            return Err(self.invalid("mcp-error-spawn", &[("reason", reason)]));
        };
        let step = self.play_step(&base, result, timed_out);
        let state = step.state.ok_or_else(|| {
            self.invalid(
                "mcp-error-spawn",
                &[("reason", step.error.unwrap_or_default())],
            )
        })?;
        Ok(Json(PlaySetResult { state, value, ty }))
    }

    /// Return the save and the persistent data of a play state in base64, for a host to load
    #[tool(name = "play_export")]
    async fn play_export(
        &self,
        Parameters(p): Parameters<PlayStateParams>,
    ) -> Result<Json<PlayExportResult>, ErrorData> {
        let base = self.play_state(&p.state)?;
        Ok(Json(PlayExportResult {
            save: play::encode(&base.save),
            persistent: play::encode(&base.persistent),
        }))
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("yomi", yomi_core::version()))
            .with_instructions(lingokit::rmcp::instructions(
                &self.loc,
                "Tools for the yomi scripting language: check a script (check), format it (format), list the reserved words (reserved_words), the diagnostic codes (diagnostic_codes) and the values the host allows in command arguments such as metric names (allowed_values; check them before writing scripts that use the host's commands), read the specification and the guide (spec), run a script in a sandbox (run), explore its branches (test; with `decls`, also scripts that use the host's commands), and play it a stop at a time (play_start, play_answer; inspect, evaluate and change variables with play_inspect, play_eval and play_set; export a state with play_export). Each play step returns a new state ID; answering an older one tries another branch. For text tables (localization): texts_check, texts_template, texts_update and texts_entries. Source text is read as the core language; pass `dsl: \"script\"` for scripts with plain lines, quote lines or stable IDs (files named `name.script.yomi`).",
            ))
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

/// The names of the modules that are scripts.
fn scripts_of(files: &[modules::SourceFile]) -> Vec<String> {
    files
        .iter()
        .filter(|f| f.kind == yomi_core::SourceKind::Script)
        .map(|f| f.module.clone())
        .collect()
}
