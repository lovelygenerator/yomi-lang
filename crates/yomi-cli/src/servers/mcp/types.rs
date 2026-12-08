//! The parameters and results of the tools (their doc comments are the descriptions of the JSON schemas).

use super::*;

/// One module of a script.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ModuleSource {
    /// Module name (`story::ch1`; ASCII letters, digits and `_`, separated by `::`)
    pub name: String,
    /// The source text of the module
    pub source: String,
    /// DSL of the module: `script` (script syntax). Omit for the core language
    pub dsl: Option<String>,
}

/// The arguments of `check`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CheckParams {
    /// Source text of the entry module (named `main`); give this or `path`
    pub source: Option<String>,
    /// DSL of the entry module given with `source`: `script` (script syntax: plain lines, quote lines, stable IDs). Omit for
    /// the core language. With `path`, the file name decides (`name.script.yomi`)
    pub dsl: Option<String>,
    /// Other modules that the entry module uses (`use`) (with `source`)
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
    /// DSL of the entry module given with `source`: `script` (script syntax: plain lines, quote lines, stable IDs). Omit for
    /// the core language. With `path`, the file name decides (`name.script.yomi`)
    pub dsl: Option<String>,
    /// Other modules that the entry module uses (`use`) (with `source`)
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
    /// `declaration`, `statement`, `modifier`, `type`, `value` or `reserved` (kept for future syntax)
    pub kind: String,
    /// True when the syntax that starts with this word opens a block with `{` at the end of the line
    pub opens_block: bool,
}

/// One contextual word.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ContextualItem {
    /// The word (not reserved; it has a meaning only in this position)
    pub word: String,
    /// `choice_option`, `import_alias`, `import_namespace`, `each_statement`, `const_declaration`, `private_declaration`,
    /// `label_yields`, `map_literal` or `infix_declaration`
    pub position: String,
}

/// One built-in name (not reserved).
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct BuiltinItem {
    /// The name
    pub word: String,
    /// `type` (can name variables, labels and fns, but no type) or `value` (cannot name variables, labels, fns or
    /// variants)
    pub kind: String,
}

/// The result of `reserved_words`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct ReservedWords {
    /// The reserved words (they cannot be names, except after `::` or `.` in a member name)
    pub keywords: Vec<KeywordItem>,
    /// The words that have a meaning only in a fixed position
    pub contextual: Vec<ContextualItem>,
    /// The built-in type names and value names (not reserved)
    pub builtin: Vec<BuiltinItem>,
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

/// The arguments of `allowed_values`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AllowedParams {
    /// Only the allowed values of this command (such as `metrics::counter`); omit for all commands
    pub command: Option<String>,
    /// Path of a declaration file (the JSON written by the host or `yomi decls`) on this machine; defaults to the built-in registry
    pub decls: Option<String>,
}

/// One allowed key of a map parameter.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AllowedKeyItem {
    /// The key
    pub key: String,
    /// Its description (Markdown), if any
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
}

/// One allowed value of a parameter.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AllowedItem {
    /// The command (such as `metrics::counter`)
    pub command: String,
    /// The parameter
    pub param: String,
    /// The allowed value (such as a metric name)
    pub value: String,
    /// Its description (Markdown; for metrics, the kind and unit, then the description), if any
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    /// The keys allowed in the map parameter for this value (such as the attributes of a metric); absent when the value
    /// decides no keys
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<AllowedKeyItem>>,
}

/// The result of `allowed_values`.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct AllowedResult {
    /// The allowed values, by command name, parameter order and value
    pub entries: Vec<AllowedItem>,
}

/// The arguments of `spec`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SpecParams {
    /// Document id such as `language/01-lexical`, `guide/01-getting-started` or `guide/en/01-getting-started`; omit to list the documents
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
    /// DSL of the entry module: `script` (script syntax: plain lines, quote lines, stable IDs). Omit for the core language
    pub dsl: Option<String>,
    /// Other modules that the entry module uses (`use`)
    pub modules: Option<Vec<ModuleSource>>,
    /// Lines for standard input: answers to choices and input::* stops (one per line)
    pub input: Option<String>,
    /// Seed for random (the run is deterministic with a seed)
    pub seed: Option<u64>,
    /// Label to start from (a label name or module.label; defaults to `start` of `main`)
    pub start: Option<String>,
    /// Arguments of the start label, in order (JSON values read with the parameter types; trailing parameters with defaults can be left out)
    pub args: Option<Vec<serde_json::Value>>,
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
    /// DSL of the entry module given with `source`: `script` (script syntax: plain lines, quote lines, stable IDs). Omit for
    /// the core language. With `path`, the file name decides (`name.script.yomi`)
    pub dsl: Option<String>,
    /// Other modules that the entry module uses (`use`) (with `source`)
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
    /// Arguments of the start label, in order (JSON values read with the parameter types; trailing parameters with defaults can be left out)
    pub args: Option<Vec<serde_json::Value>>,
    /// Number of random seeds to explore, `0` to `seeds - 1` (default 1; at least 1)
    pub seeds: Option<u64>,
    /// Upper bound of the number of states to visit (default 10000, at most 100000)
    pub max_states: Option<usize>,
    /// Upper bound of the cost (amount of work: instructions plus work that grows with the size of values) of one run
    /// (defaults to the VM default)
    pub max_cost: Option<u64>,
    /// Explore the start label as a label started in every frame, up to this number of frames (at least 1; golden files
    /// are not used)
    pub frames: Option<usize>,
    /// With `frames`: the candidates for the arguments of each frame, each an array of JSON values read with the parameter
    /// types (each is tried)
    pub frame_args: Option<Vec<Vec<serde_json::Value>>>,
    /// Data of events to try at `event::wait`: event name to a list of data (each is tried); a name without data is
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
    /// DSL of the entry module given with `source`: `script` (script syntax: plain lines, quote lines, stable IDs). Omit for
    /// the core language. With `path`, the file name decides (`name.script.yomi`)
    pub dsl: Option<String>,
    /// Other modules that the entry module uses (`use`) (with `source`)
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
    /// Arguments of the start label, in order (JSON values read with the parameter types; trailing parameters with defaults can be left out)
    pub args: Option<Vec<serde_json::Value>>,
}

/// The arguments of `play_answer`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PlayAnswerParams {
    /// The ID of the state to answer (`p1`, `p2`, ...)
    pub state: String,
    /// The answer, written as one line of input of `yomi run`: an option number or `#id` for a choice, the text for
    /// input::text, `y`/`n` for input::confirm, `name data` for event::wait (an empty string times out a wait with a time
    /// limit and gives the default of input::*). For the host's commands, a JSON value of the return type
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
    /// The variable: a local variable of the frame first, then a module variable (`module::name` also works)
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
    /// DSL of the entry module given with `source`: `script` (script syntax: plain lines, quote lines, stable IDs). Omit for
    /// the core language. With `path`, the file name decides (`name.script.yomi`)
    pub dsl: Option<String>,
    /// Other modules that the entry module uses (`use`) (with `source`)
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
    /// DSL of the entry module given with `source`: `script` (script syntax: plain lines, quote lines, stable IDs). Omit for
    /// the core language. With `path`, the file name decides (`name.script.yomi`)
    pub dsl: Option<String>,
    /// Other modules that the entry module uses (`use`) (with `source`)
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
