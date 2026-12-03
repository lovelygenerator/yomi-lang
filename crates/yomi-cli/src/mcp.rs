//! `yomi mcp` (an MCP server that talks over standard input and output).
//!
//! The tools are `check`, `format`, `reserved_words`, `diagnostic_codes`, `spec`, `run`, `test` and the play tools
//! (`play_start`, `play_answer`, `play_inspect`, `play_eval`, `play_set`, `play_export`) and the text table tools
//! (`texts_check`, `texts_template`, `texts_update`, `texts_entries`). Descriptions are written in English and
//! can be translated with `mcp-*` keys (only when `YOMI_MCP_LOCALIZE_SCHEMA=true`). The text of results is always in the
//! display language.

mod play;
mod sandbox;
mod spec;

pub use play::run_child as run_play_child;

use lingokit::Localizer;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router};
use serde::{Deserialize, Serialize};
use yomi_core::{
    CONTEXTUAL_KEYWORDS, CompileOptions, ContextualPosition, KEYWORDS, Severity, all_codes,
    compile_modules_with_options,
};

use crate::codes;
use crate::diag::diagnostic_message;
use crate::modules;

/// One module of a script.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ModuleSource {
    /// Module name (`story::ch1`; ASCII letters, digits and `_`, separated by `::`)
    pub name: String,
    /// The source text of the module
    pub source: String,
}

/// The arguments of `check`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CheckParams {
    /// Source text of the entry module (named `main`); give this or `path`
    pub source: Option<String>,
    /// Other modules that the entry module imports (with `source`)
    pub modules: Option<Vec<ModuleSource>>,
    /// Path of the entry script file on this machine; give this or `source`
    pub path: Option<String>,
    /// Directory to search for modules (with `path`); defaults to the directory of the script
    pub root: Option<String>,
    /// Path of a declaration file (the JSON written by `yomi decls`) on this machine; defaults to the built-in registry
    pub decls: Option<String>,
}

/// The arguments of `format`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FormatParams {
    /// Source text of the entry module (named `main`); give this or `path`
    pub source: Option<String>,
    /// Other modules that the entry module imports (with `source`)
    pub modules: Option<Vec<ModuleSource>>,
    /// Path of the entry script file on this machine; give this or `source`
    pub path: Option<String>,
    /// Directory to search for modules (with `path`); defaults to the directory of the script
    pub root: Option<String>,
}

/// One diagnostic.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct DiagnosticItem {
    /// Module name
    pub module: String,
    /// File path when the script was read from a file, otherwise the module name
    pub file: String,
    /// Line (1-based)
    pub line: u32,
    /// Column (1-based, counted in characters)
    pub column: u32,
    /// `error` or `warning`
    pub severity: String,
    /// Diagnostic code (see `diagnostic_codes`)
    pub code: String,
    /// Message in the display language
    pub message: String,
}

/// The result of `check`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct CheckResult {
    /// True when there are no errors (warnings are allowed)
    pub ok: bool,
    /// Number of errors
    pub errors: u32,
    /// Number of warnings
    pub warnings: u32,
    /// The diagnostics, in the order the compiler reports them
    pub diagnostics: Vec<DiagnosticItem>,
}

/// The result of `format`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct FormatResult {
    /// True when the script could be formatted
    pub ok: bool,
    /// The formatted script (absent when `ok` is false)
    pub formatted: Option<String>,
    /// True when the formatted script differs from the original
    pub changed: bool,
    /// The syntax errors (when `ok` is false)
    pub diagnostics: Vec<DiagnosticItem>,
}

/// One reserved word.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct KeywordItem {
    /// The word
    pub word: String,
    /// `declaration`, `statement`, `modifier`, `type` or `value`
    pub kind: String,
    /// True when the syntax that starts with this word opens a block with `{` at the end of the line
    pub opens_block: bool,
}

/// One contextual word.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ContextualItem {
    /// The word (not reserved; it has a meaning only in this position)
    pub word: String,
    /// `choice_option`, `import_alias` or `import_namespace`
    pub position: String,
}

/// The result of `reserved_words`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ReservedWords {
    /// The reserved words (they cannot be names, except after `.` in a member name)
    pub keywords: Vec<KeywordItem>,
    /// The words that have a meaning only in a fixed position
    pub contextual: Vec<ContextualItem>,
}

/// The arguments of `diagnostic_codes`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CodesParams {
    /// Also list the error codes of the built-in packages (standard and sketch) and the core commands (default false)
    pub packages: Option<bool>,
}

/// One code.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct CodeItem {
    /// `language`, `package` or `core`
    pub kind: String,
    /// The group of a language code (`parse`, `compile`, ...); empty for the others
    pub group: String,
    /// The code
    pub code: String,
    /// `error` or `warning`
    pub severity: String,
    /// The names of the arguments of the message
    pub args: Vec<String>,
    /// The message in the display language, with `<name>` in place of the arguments
    pub message: String,
}

/// The result of `diagnostic_codes`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct CodesResult {
    /// The codes
    pub codes: Vec<CodeItem>,
}

/// The arguments of `spec`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SpecParams {
    /// Document id such as `language/01-lexical`; omit to list the documents
    pub part: Option<String>,
}

/// The heading of one spec document.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SpecPart {
    /// Document id (the path under `spec/` without `.md`)
    pub id: String,
    /// The title
    pub title: String,
}

/// The result of `spec`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct SpecResult {
    /// The documents that can be read
    pub parts: Vec<SpecPart>,
    /// The id of the document in `text`
    pub id: Option<String>,
    /// The Markdown text of the requested document (in Japanese)
    pub text: Option<String>,
}

/// The arguments of `run`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RunParams {
    /// Source text of the entry module (named `main`)
    pub source: String,
    /// Other modules that the entry module imports
    pub modules: Option<Vec<ModuleSource>>,
    /// Lines for standard input: answers to choices and input.* stops (one per line)
    pub input: Option<String>,
    /// Seed for random (the run is deterministic with a seed)
    pub seed: Option<u64>,
    /// Label to start from (a label name or module.label; defaults to `start` of `main`)
    pub start: Option<String>,
}

/// The result of `run`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct RunResult {
    /// Standard output of the script (the text lines and stop points)
    pub stdout: String,
    /// Standard error (diagnostics and runtime errors, in the display language of the server)
    pub stderr: String,
    /// Exit code; null when the run was killed
    pub exit_code: Option<i32>,
    /// True when the time limit was exceeded and the run was killed
    pub timed_out: bool,
    /// True when the output exceeded the limit and the rest was dropped
    pub truncated: bool,
}

/// The arguments of `test`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TestParams {
    /// Source text of the entry module (named `main`); give this or `path`
    pub source: Option<String>,
    /// Other modules that the entry module imports (with `source`)
    pub modules: Option<Vec<ModuleSource>>,
    /// Path of the entry script file on this machine; give this or `source`
    pub path: Option<String>,
    /// Directory to search for modules (with `path`); defaults to the directory of the script
    pub root: Option<String>,
    /// Path of a declaration file (the JSON written by `yomi decls`) on this machine. Its commands are added to the built-in
    /// registry, so scripts using the host's commands can be explored
    pub decls: Option<String>,
    /// Answers to try at the host's stop commands: command name to a list of values in JSON (each is tried)
    pub answers: Option<std::collections::BTreeMap<String, Vec<serde_json::Value>>>,
    /// Label to start from (a label name or module.label; defaults to `start` of `main`)
    pub start: Option<String>,
    /// Number of random seeds to explore, `0` to `seeds - 1` (default 1; at least 1)
    pub seeds: Option<u64>,
    /// Upper bound of the number of states to visit (default 10000, at most 100000)
    pub max_states: Option<usize>,
    /// Upper bound of the cost (amount of work: instructions plus work that grows with the size of values) of one run
    /// (defaults to the VM default)
    pub max_cost: Option<u64>,
    /// Data of events to try at `event.wait`: event name to a list of data (each is tried); a name without data is
    /// tried with empty data
    pub events: Option<std::collections::BTreeMap<String, Vec<String>>>,
}

/// The result of `test`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TestResult {
    /// The report of the exploration (states, paths, errors, unanswered stops, unreached stops, unchosen options and
    /// unreached labels); null when no report could be made (compile errors, killed, output cut)
    pub report: Option<serde_json::Value>,
    /// Standard error (diagnostics, in the display language of the server)
    pub stderr: String,
    /// Exit code (1 also when the report has error paths or unanswered stops); null when the run was killed
    pub exit_code: Option<i32>,
    /// True when the time limit was exceeded and the run was killed
    pub timed_out: bool,
    /// True when the output exceeded the limit and the rest was dropped
    pub truncated: bool,
}

/// The arguments of `play_start`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlayStartParams {
    /// Source text of the entry module (named `main`); give this or `path`
    pub source: Option<String>,
    /// Other modules that the entry module imports (with `source`)
    pub modules: Option<Vec<ModuleSource>>,
    /// Path of the entry script file on this machine; give this or `source`
    pub path: Option<String>,
    /// Directory to search for modules (with `path`); defaults to the directory of the script
    pub root: Option<String>,
    /// Path of a declaration file (the JSON written by `yomi decls`) on this machine. Its commands are added to the built-in
    /// registry; the play stops at them and they are answered with JSON
    pub decls: Option<String>,
    /// Seed for random (the run is deterministic with a seed)
    pub seed: Option<u64>,
    /// Label to start from (a label name or module.label; defaults to `start` of `main`)
    pub start: Option<String>,
}

/// The arguments of `play_answer`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlayAnswerParams {
    /// The ID of the state to answer (`p1`, `p2`, ...)
    pub state: String,
    /// The answer, written as one line of input of `yomi run`: an option number or `#id` for a choice, the text for
    /// input.text, `y`/`n` for input.confirm, `name data` for event.wait (an empty string times out a wait with a time
    /// limit and gives the default of input.*). For the host's commands, a JSON value of the return type
    pub answer: String,
}

/// The arguments of `play_inspect` and `play_export`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlayStateParams {
    /// The ID of the state (`p1`, `p2`, ...)
    pub state: String,
}

/// The arguments of `play_eval`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlayEvalParams {
    /// The ID of the state (`p1`, `p2`, ...)
    pub state: String,
    /// The expression to evaluate
    pub expr: String,
    /// The frame of the call stack whose environment is used (0 is the innermost; default 0)
    pub frame: Option<usize>,
}

/// The arguments of `play_set`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlaySetParams {
    /// The ID of the state (`p1`, `p2`, ...)
    pub state: String,
    /// The variable: a local variable of the frame first, then a module variable (`module.name` also works)
    pub name: String,
    /// The expression whose value is written
    pub expr: String,
    /// The frame of the call stack (0 is the innermost; default 0)
    pub frame: Option<usize>,
}

/// The result of `play_start` and `play_answer`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct PlayStepResult {
    /// The ID of the state at the next stop; null at the end or after an error
    pub state: Option<String>,
    /// The lines shown on the way (as `yomi run` shows them)
    pub output: Vec<String>,
    /// Where the script waits for an answer; null at the end or after an error
    pub stop: Option<play::StopInfo>,
    /// True when the script reached its end
    pub ended: bool,
    /// The runtime error or the compile errors (in the display language of the server); null if none
    pub error: Option<String>,
    /// Warnings and other diagnostics (in the display language of the server)
    pub stderr: String,
    /// True when the time limit was exceeded and the run was killed
    pub timed_out: bool,
}

/// The result of `play_inspect`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct PlayInspectResult {
    /// Where the script waits for an answer
    pub stop: Option<play::StopInfo>,
    /// The call stack (0 is the innermost) with the local variables
    pub frames: Vec<play::FrameView>,
    /// The module variables and the host's variables
    pub globals: Vec<play::VarView>,
}

/// The result of `play_eval`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct PlayEvalResult {
    /// The value, as the REPL shows it; null on error
    pub value: Option<String>,
    /// The type of the expression; null on error
    #[serde(rename = "type")]
    pub ty: Option<String>,
    /// Why the expression could not be evaluated (in the display language of the server); null if it could
    pub error: Option<String>,
}

/// The result of `play_set`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct PlaySetResult {
    /// The ID of the new state with the variable written (the given state is unchanged)
    pub state: String,
    /// The value written, as the REPL shows it
    pub value: String,
    /// The type of the expression
    #[serde(rename = "type")]
    pub ty: String,
}

/// The result of `play_export`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct PlayExportResult {
    /// The save (standard base64 with padding); readable with `Vm::load` with the same scripts and registry
    pub save: String,
    /// The persistent data (standard base64 with padding); readable with `VmConfig::persistent_data`
    pub persistent: String,
}

/// The arguments of `texts_check`, `texts_update` and `texts_entries`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TextsTableParams {
    /// Source text of the entry module (named `main`); give this or `path`
    pub source: Option<String>,
    /// Other modules that the entry module imports (with `source`)
    pub modules: Option<Vec<ModuleSource>>,
    /// Path of the entry script file on this machine; give this or `source`
    pub path: Option<String>,
    /// Directory to search for modules (with `path`); defaults to the directory of the script
    pub root: Option<String>,
    /// The text table (the text of a `.texts` file); give this or `table_path`
    pub table: Option<String>,
    /// Path of the text table file on this machine; give this or `table`. It is not written
    pub table_path: Option<String>,
}

/// The arguments of `texts_template`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TextsTemplateParams {
    /// Source text of the entry module (named `main`); give this or `path`
    pub source: Option<String>,
    /// Other modules that the entry module imports (with `source`)
    pub modules: Option<Vec<ModuleSource>>,
    /// Path of the entry script file on this machine; give this or `source`
    pub path: Option<String>,
    /// Directory to search for modules (with `path`); defaults to the directory of the script
    pub root: Option<String>,
    /// The language name of the bodies written on the `@lang` line (such as `en`; default empty)
    pub language: Option<String>,
    /// Leave the values empty and write only the keys and the fingerprints of the originals (default false)
    pub keys_only: Option<bool>,
}

/// One result of checking a text table.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TextIssueItem {
    /// `error` or `warning`
    pub severity: String,
    /// `missing`, `unused`, `stale` or `bad_number`
    pub code: String,
    /// The key
    pub key: String,
    /// The message in the display language
    pub message: String,
}

/// The result of `texts_check`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TextsCheckResult {
    /// The results of checking the table against the scripts
    pub issues: Vec<TextIssueItem>,
    /// The number of errors
    pub errors: u32,
    /// The number of warnings
    pub warnings: u32,
    /// The diagnostics when the scripts do not compile (the other fields are empty then)
    pub diagnostics: Vec<DiagnosticItem>,
}

/// The result of `texts_template`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TextsTemplateResult {
    /// The template table (the text of a `.texts` file); empty when the scripts do not compile
    pub table: String,
    /// The diagnostics when the scripts do not compile
    pub diagnostics: Vec<DiagnosticItem>,
}

/// A key moved by `texts_update`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct MovedKey {
    /// The key before
    pub old: String,
    /// The key after
    pub new: String,
}

/// The result of `texts_update`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TextsUpdateResult {
    /// The rewritten table (the text of a `.texts` file; in the order of the scripts, without comments). Nothing is
    /// written
    pub table: String,
    /// Items moved to the new key of an edited body
    pub moved: Vec<MovedKey>,
    /// Keys added with the original text
    pub added: Vec<String>,
    /// The number of items kept although the scripts have no body for them
    pub kept: u32,
    /// True when the rewritten table differs from the given one
    pub changed: bool,
    /// The diagnostics when the scripts do not compile (the other fields are empty then)
    pub diagnostics: Vec<DiagnosticItem>,
}

/// One body of the scripts, with its translation.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TextEntry {
    /// The key
    pub key: String,
    /// The original, as a value of the table (`${n}` for the n-th `${expr}`)
    pub source: String,
    /// The translation in the table; null if there is none
    pub translation: Option<String>,
    /// `missing` (no translation), `stale` (the original changed after it was translated) or `ok`
    pub status: String,
}

/// The result of `texts_entries`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TextsEntriesResult {
    /// The language name of the table (`@lang`)
    pub language: String,
    /// The bodies of the scripts, in order
    pub entries: Vec<TextEntry>,
    /// Keys of the table that the scripts do not have
    pub unused: Vec<String>,
    /// The diagnostics when the scripts do not compile (the other fields are empty then)
    pub diagnostics: Vec<DiagnosticItem>,
}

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
        ContextualPosition::TypeName => "type_name",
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
        entry: &str,
        decls: Option<&str>,
        job: &play::Job,
    ) -> Result<(play::ChildResult, bool), ErrorData> {
        let input = serde_json::to_string(job)
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
        let request = sandbox::Request {
            modules: modules.to_vec(),
            entry: entry.to_string(),
            input,
            seed: None,
            start: None,
            test: None,
            play: Some(sandbox::PlayArgs {
                decls: decls.map(str::to_string),
                lang: self.loc.lang().to_string(),
            }),
        };
        let limits = sandbox::Limits::default();
        sandbox::validate(&request, &limits).map_err(|e| self.sandbox_error(&e))?;
        let exe = std::env::current_exe()
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
        let out = sandbox::run(&exe, &request, &limits)
            .await
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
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
        let options = modules::options(files, CompileOptions::default())
            .entry_label(&format!("{}.start", files[entry].module));
        compile_modules_with_options(&sources, &reg, &options)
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

    /// Makes the modules of a script (name, source, display path) from the arguments.
    fn sources_of(
        &self,
        path: &Option<String>,
        source: &Option<String>,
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
                            crate::texts::collect_error_line(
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
                }];
                for m in extra.iter().flatten() {
                    files.push(modules::SourceFile {
                        module: m.name.clone(),
                        path: m.name.clone(),
                        source: m.source.clone(),
                    });
                }
                let request = sandbox::Request {
                    modules: files
                        .iter()
                        .map(|f| (f.module.clone(), f.source.clone()))
                        .collect(),
                    entry: "main".into(),
                    input: String::new(),
                    seed: None,
                    start: None,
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
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.root, &p.modules)?;
        let reg =
            crate::decls::registry_for(&self.loc, p.decls.as_deref().map(std::path::Path::new))
                .map_err(|reason| self.invalid("mcp-error-decls", &[("reason", reason)]))?;
        let sources = modules::sources(&files);
        let options = modules::options(&files, CompileOptions::default())
            .entry_label(&format!("{}.start", files[entry].module));
        let diags = match compile_modules_with_options(&sources, &reg, &options) {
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
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.root, &p.modules)?;
        let all = modules::all_sources(&files);
        let target = &files[entry];
        Ok(Json(match yomi_core::format_source(&all, &target.module) {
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

    /// List the reserved words of the yomi language and the words that have a meaning only in a fixed position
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
        }))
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

    /// Read the language specification and the guide (Japanese Markdown); without `part` it lists the documents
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
        let mut modules = vec![("main".to_string(), p.source)];
        modules.extend(p.modules.into_iter().flatten().map(|m| (m.name, m.source)));
        let request = sandbox::Request {
            modules,
            entry: "main".into(),
            input: p.input.unwrap_or_default(),
            seed: p.seed,
            start: p.start,
            test: None,
            play: None,
        };
        let limits = sandbox::Limits::default();
        sandbox::validate(&request, &limits).map_err(|e| self.sandbox_error(&e))?;
        let exe = std::env::current_exe()
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
        let out = sandbox::run(&exe, &request, &limits)
            .await
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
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
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.root, &p.modules)?;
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
            modules: files.into_iter().map(|f| (f.module, f.source)).collect(),
            input: String::new(),
            seed: None,
            start: p.start,
            test: Some(sandbox::TestArgs {
                seeds,
                max_states,
                max_cost: p.max_cost,
                events,
                decls,
                answers,
            }),
            play: None,
        };
        let limits = sandbox::Limits {
            timeout: TEST_TIMEOUT,
            ..sandbox::Limits::default()
        };
        sandbox::validate(&request, &limits).map_err(|e| self.sandbox_error(&e))?;
        let exe = std::env::current_exe()
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
        let out = sandbox::run(&exe, &request, &limits)
            .await
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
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
    /// input.*, event.wait, or a command of `decls`) and return the ID of that state. Lines shown on the way are collected
    #[tool(name = "play_start")]
    async fn play_start(
        &self,
        Parameters(p): Parameters<PlayStartParams>,
    ) -> Result<Json<PlayStepResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.root, &p.modules)?;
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
            modules: std::sync::Arc::new(files.into_iter().map(|f| (f.module, f.source)).collect()),
            decls: decls.map(std::sync::Arc::new),
            save: Vec::new(),
            persistent: Vec::new(),
        };
        let job = play::Job::Start {
            seed: p.seed,
            start: p.start,
        };
        let (result, timed_out) = self
            .play_job(
                &base.modules,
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

#[tool_router(router = texts_router, vis = "pub")]
impl Server {
    /// Check a text table (localization) against a yomi script: missing, unused and stale translations, and numbers in
    /// translations that exceed the `${expr}` of the original
    #[tool(name = "texts_check")]
    async fn texts_check(
        &self,
        Parameters(p): Parameters<TextsTableParams>,
    ) -> Result<Json<TextsCheckResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.root, &p.modules)?;
        let (table, _) = self.table_of(&p.table, &p.table_path)?;
        let program = match self.compile_for_texts(&files, entry) {
            Ok(program) => program,
            Err(diagnostics) => {
                return Ok(Json(TextsCheckResult {
                    issues: Vec::new(),
                    errors: 0,
                    warnings: 0,
                    diagnostics,
                }));
            }
        };
        let issues: Vec<TextIssueItem> = table
            .check(&program)
            .iter()
            .map(|i| TextIssueItem {
                severity: severity_name(i.severity).into(),
                code: i.kind.code().into(),
                key: i.key.clone(),
                message: crate::diag::text_issue_message(&self.loc, i),
            })
            .collect();
        let errors = issues.iter().filter(|i| i.severity == "error").count() as u32;
        Ok(Json(TextsCheckResult {
            warnings: issues.len() as u32 - errors,
            errors,
            issues,
            diagnostics: Vec::new(),
        }))
    }

    /// Make a template text table (localization) from a yomi script: every body with its original as the value
    #[tool(name = "texts_template")]
    async fn texts_template(
        &self,
        Parameters(p): Parameters<TextsTemplateParams>,
    ) -> Result<Json<TextsTemplateResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.root, &p.modules)?;
        let program = match self.compile_for_texts(&files, entry) {
            Ok(program) => program,
            Err(diagnostics) => {
                return Ok(Json(TextsTemplateResult {
                    table: String::new(),
                    diagnostics,
                }));
            }
        };
        let language = p.language.unwrap_or_default();
        let mut table = yomi_core::TextTable::template(&program, language.clone());
        if p.keys_only.unwrap_or(false) {
            let mut keys = yomi_core::TextTable::new(language);
            for (key, _) in table.iter() {
                let added = match table.source(key) {
                    Some(source) => keys.insert_with_source(key, "", source),
                    None => keys.insert(key, ""),
                };
                added.map_err(|e| {
                    let reason = crate::diag::text_error_message(&self.loc, &e);
                    self.invalid("mcp-error-table", &[("reason", reason)])
                })?;
            }
            table = keys;
        }
        Ok(Json(TextsTemplateResult {
            table: table.to_file(),
            diagnostics: Vec::new(),
        }))
    }

    /// Rewrite a text table (localization) to match a yomi script: move the translations of edited bodies to their new
    /// keys and add the missing bodies with their originals. Returns the new table; nothing is written
    #[tool(name = "texts_update")]
    async fn texts_update(
        &self,
        Parameters(p): Parameters<TextsTableParams>,
    ) -> Result<Json<TextsUpdateResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.root, &p.modules)?;
        let (table, text) = self.table_of(&p.table, &p.table_path)?;
        let program = match self.compile_for_texts(&files, entry) {
            Ok(program) => program,
            Err(diagnostics) => {
                return Ok(Json(TextsUpdateResult {
                    table: String::new(),
                    moved: Vec::new(),
                    added: Vec::new(),
                    kept: 0,
                    changed: false,
                    diagnostics,
                }));
            }
        };
        let (updated, report) = table.update(&program);
        let new_text = updated.to_file();
        Ok(Json(TextsUpdateResult {
            changed: new_text != text,
            table: new_text,
            moved: report
                .moved
                .into_iter()
                .map(|(old, new)| MovedKey { old, new })
                .collect(),
            added: report.added,
            kept: report.kept.len() as u32,
            diagnostics: Vec::new(),
        }))
    }

    /// List the bodies of a yomi script with their keys, originals, translations in a text table and states (missing,
    /// stale, ok), to ask for translations
    #[tool(name = "texts_entries")]
    async fn texts_entries(
        &self,
        Parameters(p): Parameters<TextsTableParams>,
    ) -> Result<Json<TextsEntriesResult>, ErrorData> {
        let (files, entry) = self.sources_of(&p.path, &p.source, &p.root, &p.modules)?;
        let (table, _) = self.table_of(&p.table, &p.table_path)?;
        let program = match self.compile_for_texts(&files, entry) {
            Ok(program) => program,
            Err(diagnostics) => {
                return Ok(Json(TextsEntriesResult {
                    language: table.language().to_string(),
                    entries: Vec::new(),
                    unused: Vec::new(),
                    diagnostics,
                }));
            }
        };
        let issues = table.check(&program);
        let with = |code: &str| -> std::collections::HashSet<&str> {
            issues
                .iter()
                .filter(|i| i.kind.code() == code)
                .map(|i| i.key.as_str())
                .collect()
        };
        let (missing, stale) = (with("missing"), with("stale"));
        let template = yomi_core::TextTable::template(&program, "");
        let entries = template
            .iter()
            .map(|(key, source)| TextEntry {
                key: key.to_string(),
                source: source.to_string(),
                translation: if missing.contains(key) {
                    None
                } else {
                    table.get(key).map(str::to_string)
                },
                status: if missing.contains(key) {
                    "missing"
                } else if stale.contains(key) {
                    "stale"
                } else {
                    "ok"
                }
                .into(),
            })
            .collect();
        Ok(Json(TextsEntriesResult {
            language: table.language().to_string(),
            entries,
            unused: issues
                .iter()
                .filter(|i| i.kind.code() == "unused")
                .map(|i| i.key.clone())
                .collect(),
            diagnostics: Vec::new(),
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
                "Tools for the yomi scripting language: check a script (check), format it (format), list the reserved words (reserved_words) and the diagnostic codes (diagnostic_codes), read the specification and the guide (spec), run a script in a sandbox (run), explore its branches (test; with `decls`, also scripts that use the host's commands), and play it a stop at a time (play_start, play_answer; inspect, evaluate and change variables with play_inspect, play_eval and play_set; export a state with play_export). Each play step returns a new state ID; answering an older one tries another branch. For text tables (localization): texts_check, texts_template, texts_update and texts_entries.",
            ))
    }
}

/// `yomi mcp`. Runs over standard input and output until the client closes.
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
