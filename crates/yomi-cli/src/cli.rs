//! The command line: the clap definitions of the arguments and subcommands, and reading them with localized help.

use std::io::{self, Write};

use clap::{Parser, Subcommand};

use crate::{commands, start_args};

/// The version shown by `--version`: the CLI's version and the core's, which are released separately.
fn version_text() -> &'static str {
    static TEXT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TEXT.get_or_init(|| {
        format!(
            "{} (yomi-core {})",
            env!("CARGO_PKG_VERSION"),
            yomi_core::version()
        )
    })
}

/// Command line arguments.
#[derive(Debug, Parser)]
#[command(name = "yomi", version = version_text())]
pub(crate) struct Cli {
    /// The project file (`yomi.toml`) to use instead of searching for one.
    #[arg(long, global = true)]
    pub(crate) manifest_path: Option<std::path::PathBuf>,
    /// Fails instead of changing `yomi.lock`.
    #[arg(long, global = true)]
    pub(crate) locked: bool,
    /// Does not use the network to take dependencies.
    #[arg(long, global = true)]
    pub(crate) offline: bool,
    /// The member of the workspace to use.
    #[arg(short = 'p', long, global = true, value_name = "NAME")]
    pub(crate) package: Option<String>,
    /// Uses every member of the workspace.
    #[arg(long, global = true)]
    pub(crate) workspace: bool,
    #[command(subcommand)]
    pub(crate) command: Command,
}

/// Subcommands.
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Prints the version.
    Version,
    /// Makes a new project directory from a template (`yomi.toml` and scripts).
    New {
        /// The directory to make (with `--file`, the module name).
        path: std::path::PathBuf,
        /// The kind of the template.
        #[arg(long, value_enum, default_value_t = commands::new::Template::Game)]
        template: commands::new::Template,
        /// The name of the package (defaults to the directory's name in lowercase with `-` as `_`).
        #[arg(long, conflicts_with = "file")]
        name: Option<String>,
        /// Adds one file of this kind to the project instead of making a project.
        #[arg(long, value_enum, value_name = "KIND", conflicts_with = "template")]
        file: Option<commands::new::FileKind>,
        /// Prints the files and the next commands as JSON.
        #[arg(long)]
        json: bool,
        /// Writes nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Makes a project from a template in an existing directory.
    Init {
        /// The directory (the current directory if absent).
        path: Option<std::path::PathBuf>,
        /// The kind of the template.
        #[arg(long, value_enum, default_value_t = commands::new::Template::Game)]
        template: commands::new::Template,
        /// The name of the package (defaults to the directory's name in lowercase with `-` as `_`).
        #[arg(long)]
        name: Option<String>,
        /// Prints the files and the next commands as JSON.
        #[arg(long)]
        json: bool,
        /// Writes nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Resolves and takes the dependencies of the project, and writes `yomi.lock`.
    Fetch,
    /// Resolves the dependencies again without `yomi.lock` (takes the commits that the tags point to now).
    Update {
        /// The packages to resolve again (all if absent).
        names: Vec<String>,
    },
    /// Writes the modules of the dependencies under a directory, as `<directory>/<package>/…`.
    Vendor {
        /// The directory to write to.
        dir: std::path::PathBuf,
    },
    /// Runs a script.
    Run {
        /// The script file to run (the entry file). Defaults to `modules.entry` of `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The label to start from.
        #[arg(long)]
        start: Option<String>,
        /// An argument of the start label, as JSON (repeatable; in order). With arguments, the label is started with them and its end is the end of the run.
        #[arg(long = "arg", value_name = "JSON", allow_hyphen_values = true, value_parser = start_args::parse_json_arg)]
        args: Vec<String>,
        /// The file for persistent data (persistent vars and passed stop points).
        #[arg(long)]
        persistent: Option<std::path::PathBuf>,
        /// The random seed.
        #[arg(long)]
        seed: Option<u64>,
        /// The file of the text table that replaces bodies.
        #[arg(long)]
        texts: Option<std::path::PathBuf>,
        /// Automatic play. Does not read input for bodies and waits; reads only choices and input from standard input.
        #[arg(long)]
        auto: bool,
        /// Shows the stable IDs of options.
        #[arg(long)]
        show_ids: bool,
        /// Resets variables whose type changed to their initial values when loading, instead of failing.
        #[arg(long)]
        lenient: bool,
        /// Watches the scripts and the text table, and reloads them when they change.
        #[arg(long, conflicts_with = "auto")]
        watch: bool,
        /// A declaration file whose commands are added to the built-in registry (answer the host's stop commands by hand).
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// The SQLite file that answers the stop commands of `store` (created if absent); defaults to an empty store in memory (with a yomi.toml, its store.path).
        #[arg(long)]
        store: Option<std::path::PathBuf>,
    },
    /// Runs a Debug Adapter Protocol server over standard input and output.
    Dap,
    /// Runs a script a source line at a time, with breakpoints and inspection.
    Debug {
        /// The script file to debug (the entry file). Defaults to `modules.entry` of `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The label to start from.
        #[arg(long)]
        start: Option<String>,
        /// An argument of the start label, as JSON (repeatable; in order). With arguments, the label is started with them and its end is the end of the run.
        #[arg(long = "arg", value_name = "JSON", allow_hyphen_values = true, value_parser = start_args::parse_json_arg)]
        args: Vec<String>,
        /// The random seed.
        #[arg(long)]
        seed: Option<u64>,
        /// The file of the text table that replaces bodies.
        #[arg(long)]
        texts: Option<std::path::PathBuf>,
        /// The SQLite file that answers the stop commands of `store` (created if absent); defaults to an empty store in memory (with a yomi.toml, its store.path).
        #[arg(long)]
        store: Option<std::path::PathBuf>,
    },
    /// Explores the branches of a script and compares what each path shows with golden files.
    Test {
        /// The script file to test (the entry file). Defaults to `modules.entry` of `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The label to start from.
        #[arg(long)]
        start: Option<String>,
        /// An argument of the start label, as JSON (repeatable; in order). With arguments, the label is started with them and its end is the end of the run.
        #[arg(long = "arg", value_name = "JSON", allow_hyphen_values = true, value_parser = start_args::parse_json_arg)]
        args: Vec<String>,
        /// Explores with the random seeds 0 to this number minus 1.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..))]
        seeds: u64,
        /// The maximum number of states to examine.
        #[arg(long, default_value_t = yomi_core::tools::explore::DEFAULT_MAX_STATES)]
        max_states: usize,
        /// The maximum cost (amount of work) of one run.
        #[arg(long)]
        max_cost: Option<u64>,
        /// The data of an event to try at `event::wait` (`NAME=DATA`; repeatable).
        #[arg(long = "event", value_name = "NAME=DATA", value_parser = parse_event)]
        events: Vec<(String, String)>,
        /// The directory of golden files.
        #[arg(long)]
        golden: Option<std::path::PathBuf>,
        /// Rewrites the golden files instead of comparing.
        #[arg(long)]
        update: bool,
        /// Also fails when some stop point, option or label was never reached, or the search was cut off.
        #[arg(long)]
        require_coverage: bool,
        /// Prints the result as JSON.
        #[arg(long)]
        json: bool,
        /// Adds the graph of the states of each seed to the JSON (`graphs`).
        #[arg(long, requires = "json")]
        graph: bool,
        /// Also writes a report with charts (the coverage, each failing path and the states) to this HTML file.
        #[arg(long, value_name = "FILE")]
        html: Option<std::path::PathBuf>,
        /// A declaration file whose commands are added to the built-in registry (golden files are then not used).
        #[arg(long, conflicts_with_all = ["golden", "update"])]
        decls: Option<std::path::PathBuf>,
        /// An answer to try at a host's stop command (`COMMAND=JSON`; repeatable).
        #[arg(long = "answer", value_name = "COMMAND=JSON", value_parser = parse_answer_arg, conflicts_with_all = ["golden", "update"])]
        answers: Vec<(String, String)>,
        /// Explores the start label as a label started in every frame, up to this number of frames.
        #[arg(long, value_parser = clap::value_parser!(u64).range(1..), conflicts_with_all = ["args", "golden", "update"])]
        frames: Option<u64>,
        /// The arguments of one start of the frame label, as a JSON array (repeatable; each is a candidate).
        #[arg(long = "frame-arg", value_name = "JSON", requires = "frames", value_parser = start_args::parse_json_array)]
        frame_args: Vec<String>,
        /// Runs only the tests (`#[test]` fns and labels) whose path contains this text.
        #[arg(long)]
        filter: Option<String>,
        /// The most frames one test label can give with `sketch::play`.
        #[arg(long, default_value_t = yomi_sketch::play::MAX_FRAMES)]
        max_frames: usize,
        /// The orders in which flows that wait at the same time are answered: `all`, or `stopped` (only the order in which they stopped).
        #[arg(long, value_enum, default_value_t = commands::testcmd::OrdersArg::All)]
        orders: commands::testcmd::OrdersArg,
    },
    /// Checks the contracts (`*.contract.yomi`) of a script: `uses` and `modifies` without running it, and the invariants by
    /// exploring its branches.
    Verify {
        /// The script file to verify (the entry file). Defaults to `modules.entry` of `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// A contract file (repeatable). Defaults to every `*.contract.yomi` under the search directory.
        #[arg(long = "contract", value_name = "FILE")]
        contracts: Vec<std::path::PathBuf>,
        /// The label to start from.
        #[arg(long)]
        start: Option<String>,
        /// An argument of the start label, as JSON (repeatable; in order).
        #[arg(long = "arg", value_name = "JSON", allow_hyphen_values = true, value_parser = start_args::parse_json_arg)]
        args: Vec<String>,
        /// Explores with the random seeds 0 to this number minus 1.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..))]
        seeds: u64,
        /// The maximum number of states to examine.
        #[arg(long, default_value_t = yomi_core::tools::explore::DEFAULT_MAX_STATES)]
        max_states: usize,
        /// The maximum number of answers on one path (0 for no limit).
        #[arg(long, default_value_t = 0)]
        max_depth: usize,
        /// The maximum cost (amount of work) of one run.
        #[arg(long)]
        max_cost: Option<u64>,
        /// The data of an event to try at `event::wait` (`NAME=DATA`; repeatable).
        #[arg(long = "event", value_name = "NAME=DATA", value_parser = parse_event)]
        events: Vec<(String, String)>,
        /// A declaration file whose commands are added to the built-in registry.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// An answer to try at a host's stop command (`COMMAND=JSON`; repeatable).
        #[arg(long = "answer", value_name = "COMMAND=JSON", value_parser = parse_answer_arg)]
        answers: Vec<(String, String)>,
        /// Goes on after the first broken invariant and reports every one.
        #[arg(long)]
        all: bool,
        /// Fails (exit code 1) when a rule of the contracts was never tried.
        #[arg(long)]
        require_tried: bool,
        /// How the states are searched: `bfs` (breadth first) or `iddfs` (iterative deepening, which keeps less in memory).
        #[arg(long, value_enum, default_value_t = commands::verify::Search::Bfs)]
        search: commands::verify::Search,
        /// The orders in which flows that wait at the same time are answered: `all`, or `stopped` (only the order in which they stopped).
        #[arg(long, value_enum, default_value_t = commands::testcmd::OrdersArg::All)]
        orders: commands::testcmd::OrdersArg,
        /// The number of threads that try the states of one depth (breadth first only).
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u64).range(1..))]
        jobs: u64,
        /// The number of runs with answers picked at random when the search stops at the maximum number of states (0 for
        /// none).
        #[arg(long, default_value_t = commands::verify::DEFAULT_FUZZ_RUNS)]
        fuzz_runs: usize,
        /// Prints the result as JSON.
        #[arg(long)]
        json: bool,
        /// Adds the graph of the states of each seed to the JSON (`graphs`).
        #[arg(long, requires = "json")]
        graph: bool,
        /// Also writes a report with charts (the coverage, each path and the states) to this HTML file.
        #[arg(long, value_name = "FILE")]
        html: Option<std::path::PathBuf>,
        /// Writes a skeleton of a contract beside the entry file instead of checking.
        #[arg(long, conflicts_with_all = ["contracts", "html", "graph"])]
        init: bool,
        /// With `--init`, writes nothing.
        #[arg(long, requires = "init")]
        dry_run: bool,
    },
    /// Prints the project model as JSON: the modules, labels and their transitions, stop points, module variables and
    /// where they are read and written, and the contracts.
    Model {
        /// The script file (the entry file). Defaults to `modules.entry` of `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// A contract file (repeatable). Defaults to every `*.contract.yomi` under the search directory.
        #[arg(long = "contract", value_name = "FILE")]
        contracts: Vec<std::path::PathBuf>,
        /// A declaration file whose commands are added to the built-in registry.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
    },
    /// Draws a chart of the scripts (`labels`, `variables`) or of the results of `yomi verify --json` (`path`, `coverage`,
    /// `states`) as text, SVG or HTML.
    Diagram {
        /// The chart.
        #[arg(value_enum)]
        kind: commands::model::DiagramKind,
        /// The script file (the entry file; for `labels`, `variables` and `coverage`). Defaults to `modules.entry` of
        /// `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// A contract file (repeatable). Defaults to every `*.contract.yomi` under the search directory.
        #[arg(long = "contract", value_name = "FILE")]
        contracts: Vec<std::path::PathBuf>,
        /// A declaration file whose commands are added to the built-in registry.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// The JSON written by `yomi verify --json` or `yomi test --json` (for `path`, `coverage` and `states`), or by
        /// `yomi compat --json` (for `path`).
        #[arg(long, value_name = "FILE")]
        report: Option<std::path::PathBuf>,
        /// Which path of the report to draw (`path`), from 0.
        #[arg(long, default_value_t = 0)]
        nth: usize,
        /// The form: `ascii`, `svg` or `html` (defaults to the extension of `--out`, or `ascii`).
        #[arg(long, value_enum)]
        format: Option<commands::model::Format>,
        /// Writes to this file instead of standard output.
        #[arg(long, value_name = "FILE")]
        out: Option<std::path::PathBuf>,
    },
    /// An interactive environment (REPL). Tries expressions, statements, declarations and script lines on the spot.
    Repl {
        /// The entry file. If absent, starts with an empty environment without a script.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The random seed.
        #[arg(long)]
        seed: Option<u64>,
        /// The file for persistent data (persistent vars and passed stop points). Only read, never written back.
        #[arg(long)]
        persistent: Option<std::path::PathBuf>,
        /// Resets variables whose type changed to their initial values when loading, instead of failing.
        #[arg(long)]
        lenient: bool,
        /// The DSL to read input as (`script`); without it, the core language.
        #[arg(long, value_parser = ["script"])]
        dsl: Option<String>,
        /// A declaration file whose commands are added to the built-in registry (answer the host's stop commands by hand).
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// The SQLite file that answers the stop commands of `store` (created if absent); defaults to an empty store in memory (with a yomi.toml, its store.path).
        #[arg(long)]
        store: Option<std::path::PathBuf>,
    },
    /// Writes the declaration file (JSON) of the built-in registry (the standard, presentation, store and sketch packages) to standard output.
    Decls,
    /// Lists the allowed values of the registry (such as the metrics a host declared).
    Allowed {
        /// Only the allowed values of this command (such as `metrics::counter`).
        command: Option<String>,
        /// The declaration file (the JSON written by `yomi decls`). If absent, uses the built-in registry.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// Prints in machine-readable form (JSON).
        #[arg(long)]
        json: bool,
    },
    /// Compiles scripts and writes the compiled program, which `yomi run` runs without compiling.
    Build {
        /// The script file to compile (the entry file). Defaults to `modules.entry` of `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The file to write.
        #[arg(long, short)]
        output: std::path::PathBuf,
    },
    /// Checks scripts without the host's Rust code (does not run them).
    Check {
        /// The script file to check (the entry file). Defaults to `modules.entry` of `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The declaration file (the JSON written by `yomi decls`). If absent, checks with the built-in registry.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
    },
    /// Appends automatic IDs to lines without a stable ID.
    AssignIds {
        /// The script files to rewrite (for a directory, all `.yomi` under it). Defaults to `modules.root` of `yomi.toml`.
        #[arg(num_args = 0..)]
        paths: Vec<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The declaration file.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// The seed of the random generator for IDs.
        #[arg(long)]
        seed: Option<u64>,
        /// If there are lines without IDs, exits with code 1 without writing.
        #[arg(long)]
        check: bool,
        /// Shows the IDs to add and their positions without writing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Rewrites what diagnostics point at into the new form (adds or removes `mut`).
    Fix {
        /// The script files to rewrite (for a directory, all `.yomi` under it). Defaults to `modules.root` of `yomi.toml`.
        #[arg(num_args = 0..)]
        paths: Vec<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The declaration file.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// If there is something to fix, exits with code 1 without writing.
        #[arg(long)]
        check: bool,
        /// Prints the changed lines without writing.
        #[arg(long)]
        diff: bool,
        /// Also rewrites what was written for an earlier meaning of the language (once, after updating).
        #[arg(long)]
        migrate: bool,
    },
    /// Formats scripts in the standard form.
    Fmt {
        /// The script files (for a directory, all `.yomi` under it), or `-` for the standard input. Defaults to `modules.root`
        /// of `yomi.toml`.
        #[arg(num_args = 0..)]
        paths: Vec<std::path::PathBuf>,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// Does not write; lists the files that need formatting and exits with code 1 if there are any.
        #[arg(long)]
        check: bool,
        /// Prints the result instead of rewriting the file.
        #[arg(long)]
        stdout: bool,
        /// The path of the file the standard input stands for.
        #[arg(long)]
        stdin_path: Option<std::path::PathBuf>,
    },
    /// Shows the list of codes (diagnostics, runtime errors and so on).
    Codes {
        /// Prints in machine-readable form (JSON).
        #[arg(long)]
        json: bool,
        /// Also shows the error codes of standard package and core commands.
        #[arg(long)]
        packages: bool,
    },
    /// Runs the Language Server over standard input and output (for editors).
    #[cfg(feature = "lsp")]
    Lsp {
        /// The declaration file (the JSON written by `yomi decls`). If absent, uses the built-in registry.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
    },
    /// Runs the MCP server over standard input and output.
    #[cfg(feature = "mcp")]
    Mcp,
    /// Runs one job of the MCP play tools (used by `yomi mcp`; reads the job from standard input).
    #[cfg(feature = "mcp")]
    #[command(hide = true, name = "mcp-play")]
    McpPlay {
        /// The entry script.
        file: std::path::PathBuf,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The declaration file.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
    },
    /// Tools for text tables that replace bodies (localization).
    #[command(disable_help_subcommand = true)]
    Texts {
        #[command(subcommand)]
        action: TextsCommand,
    },
    /// Tools for making dialects (unstable): a new converter, tests of lowering, and what a file lowers to.
    #[command(disable_help_subcommand = true)]
    Dialect {
        #[command(subcommand)]
        action: DialectCommand,
    },
    /// Tools for the schema of saves (freezing it at a release).
    #[command(disable_help_subcommand = true)]
    Schema {
        #[command(subcommand)]
        action: SchemaCommand,
    },
    /// Runs sleeping runs of a script in a directory store, which agents and people share as a task board.
    #[cfg(feature = "runs")]
    #[command(disable_help_subcommand = true)]
    Runs {
        #[command(subcommand)]
        action: RunsCommand,
    },
    /// Tools for the tables of `store` (`[store.tables]` of `yomi.toml`).
    #[command(disable_help_subcommand = true)]
    Store {
        #[command(subcommand)]
        action: StoreCommand,
    },
    /// Checks the scripts strictly and freezes the schema and the save samples (run it before a release).
    Release {
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The declaration file.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// Saves and persistent data (files or directories) to check loading of.
        #[arg(long, num_args = 1..)]
        saves: Vec<std::path::PathBuf>,
        /// Makes lines without a stable ID an error (otherwise they are only reported).
        #[arg(long)]
        require_ids: bool,
        /// Only checks; does not write the frozen schema or the save samples.
        #[arg(long)]
        dry_run: bool,
        /// Makes saves that lost their position a warning (otherwise they are a failure).
        #[arg(long)]
        allow_lost_positions: bool,
    },
    /// Checks that old saves (the samples frozen by `release` and given saves) load into the current scripts and go on.
    Compat {
        /// The directory to search for modules and `schema/`.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// Saves and persistent data (files or directories) to check besides the samples.
        #[arg(long, num_args = 1..)]
        saves: Vec<std::path::PathBuf>,
        /// The maximum number of states explored after each load.
        #[arg(long, default_value_t = commands::compat::MAX_STATES_DEFAULT)]
        max_states: usize,
        /// Makes saves that lost their position a warning (otherwise they are a failure).
        #[arg(long)]
        allow_lost_positions: bool,
        /// Prints the result as JSON.
        #[arg(long)]
        json: bool,
        /// Also writes a report with charts (the result of each save and each failing path) to this HTML file.
        #[arg(long, value_name = "FILE")]
        html: Option<std::path::PathBuf>,
        /// A declaration file (the JSON `yomi decls` writes): the host's commands are answered from their types.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
    },
    /// Runs every check of a project (`check`, `fmt --check`, `test`, `verify`, `compat`) and shows the overall result and the
    /// state of each at a glance.
    Report {
        /// The script file (the entry file). Defaults to `modules.entry` of `yomi.toml`.
        file: Option<std::path::PathBuf>,
        /// The directory to search for modules, contract files and `schema/`.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// A declaration file whose commands are added to the built-in registry.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// The maximum number of states to examine.
        #[arg(long, default_value_t = yomi_core::tools::explore::DEFAULT_MAX_STATES)]
        max_states: usize,
        /// Prints the result as JSON.
        #[arg(long)]
        json: bool,
        /// Also writes the report as one HTML file with charts.
        #[arg(long, value_name = "FILE")]
        html: Option<std::path::PathBuf>,
    },
    /// Evaluates an expression of a script without running it, and prints the value (a `str` as it is).
    Eval {
        /// The script file (the entry file).
        file: std::path::PathBuf,
        /// The expression to evaluate.
        #[arg(allow_hyphen_values = true)]
        expr: String,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The module whose names the expression sees (defaults to the entry file's module).
        #[arg(long)]
        module: Option<String>,
        /// Writes the value to this file instead of standard output.
        #[arg(short, long)]
        output: Option<std::path::PathBuf>,
        /// A declaration file whose commands are added to the built-in registry.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
    },
    /// Makes a template of a `migrate` block from the latest frozen schema.
    MigrateInit {
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The declaration file.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
        /// Appends the template to the save migration file (`save.migrations.yomi` if there is none) instead of printing it.
        #[arg(long)]
        write: bool,
    },
}

/// Subcommands of `yomi dialect`.
#[derive(Debug, Subcommand)]
pub(crate) enum DialectCommand {
    /// Makes a converter, a case under `tests/dialects/<name>/` and the line of `[dialects]` in `yomi.toml`.
    New {
        /// The name of the dialect (the files are `*.<name>.yomi`).
        name: String,
    },
    /// Lowers the cases under `tests/dialects/<dialect>/` and compares them with their expected files.
    Test {
        /// The dialects to test (all if absent).
        dialects: Vec<String>,
        /// The directory of the cases (`tests/dialects` beside `yomi.toml` if absent).
        #[arg(long)]
        dir: Option<std::path::PathBuf>,
        /// Writes the expected files instead of comparing (removes the ones without a case).
        #[arg(long)]
        update: bool,
    },
    /// Prints the core source that a dialect file lowers to.
    Lower {
        /// The dialect file (`*.<dialect>.yomi`).
        file: std::path::PathBuf,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// Prints JSON with the line mapping, the spans and the problems.
        #[arg(long)]
        json: bool,
    },
}

/// Subcommands of `yomi schema`.
#[derive(Debug, Subcommand)]
pub(crate) enum SchemaCommand {
    /// Writes the schema of the current scripts to `schema/v<version>.schema.yomi`.
    Freeze {
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The declaration file.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
    },
    /// Rebuilds the content of a frozen schema from the schema inside a save (and persistent data).
    Extract {
        /// The save file.
        save: std::path::PathBuf,
        /// The persistent data file.
        persistent: Option<std::path::PathBuf>,
        /// The file to write (standard output if absent).
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
}

/// The options every `yomi runs` subcommand takes.
#[cfg(feature = "runs")]
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct RunsCommon {
    /// The script file (the entry file). Defaults to `modules.entry` of `yomi.toml`.
    #[arg(long, value_name = "FILE")]
    pub(crate) script: Option<std::path::PathBuf>,
    /// The directory to search for modules.
    #[arg(long)]
    pub(crate) root: Option<std::path::PathBuf>,
    /// A declaration file whose commands are added to the built-in registry.
    #[arg(long)]
    pub(crate) decls: Option<std::path::PathBuf>,
    /// The directory of the store. Defaults to `runs.store` of `yomi.toml`.
    #[arg(long, value_name = "DIR")]
    pub(crate) store: Option<std::path::PathBuf>,
    /// Prints the result as JSON.
    #[arg(long)]
    pub(crate) json: bool,
}

/// The states `yomi runs list --state` picks.
#[cfg(feature = "runs")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum RunStateFilter {
    Waiting,
    Ended,
    Failed,
    Quarantined,
}

/// Subcommands of `yomi runs`.
#[cfg(feature = "runs")]
#[derive(Debug, Subcommand)]
pub(crate) enum RunsCommand {
    /// Starts a run and advances it to its first wait.
    Start {
        #[command(flatten)]
        common: RunsCommon,
        /// The name of the run.
        #[arg(long)]
        id: String,
        /// The label to start from.
        #[arg(long)]
        start: Option<String>,
    },
    /// Lists the runs and what each flow waits for.
    List {
        #[command(flatten)]
        common: RunsCommon,
        /// Only the runs in this state.
        #[arg(long, value_enum)]
        state: Option<RunStateFilter>,
        /// Only the runs with a flow waiting at this command.
        #[arg(long)]
        command: Option<String>,
    },
    /// Shows a run and the stop points its flows wait at.
    Show {
        #[command(flatten)]
        common: RunsCommon,
        /// The name of the run.
        id: String,
    },
    /// Answers a flow that waits at a stop point, with a value of its return type as JSON.
    Answer {
        #[command(flatten)]
        common: RunsCommon,
        /// The name of the run.
        id: String,
        /// The value, as JSON.
        value: String,
        /// The flow to answer (may be left out when only one flow waits for an answer).
        #[arg(long)]
        fiber: Option<u32>,
    },
    /// Delivers an event to the runs waiting for it.
    Deliver {
        #[command(flatten)]
        common: RunsCommon,
        /// The name of the event.
        name: String,
        /// The data of the event.
        data: Option<String>,
        /// Only this run.
        #[arg(long)]
        to: Option<String>,
    },
    /// Resumes the runs whose time limit has come.
    Tick {
        #[command(flatten)]
        common: RunsCommon,
        /// The time to compare the limits with (UNIX time in milliseconds); defaults to the clock.
        #[arg(long)]
        now: Option<u64>,
    },
    /// Prints the journal of a run.
    Log {
        #[command(flatten)]
        common: RunsCommon,
        /// The name of the run.
        id: String,
    },
    /// Runs the current script with the answers of the journal of a run and tells whether it stops at the same places.
    Replay {
        #[command(flatten)]
        common: RunsCommon,
        /// The name of the run.
        id: String,
    },
    /// Loads a quarantined run again with the current script.
    Retry {
        #[command(flatten)]
        common: RunsCommon,
        /// The name of the run.
        id: String,
    },
    /// Removes a run and its journal from the store.
    Remove {
        #[command(flatten)]
        common: RunsCommon,
        /// The name of the run.
        id: String,
    },
}

#[cfg(feature = "runs")]
impl RunsCommand {
    /// The options every subcommand takes.
    pub(crate) fn common_mut(&mut self) -> &mut RunsCommon {
        match self {
            RunsCommand::Start { common, .. }
            | RunsCommand::List { common, .. }
            | RunsCommand::Show { common, .. }
            | RunsCommand::Answer { common, .. }
            | RunsCommand::Deliver { common, .. }
            | RunsCommand::Tick { common, .. }
            | RunsCommand::Log { common, .. }
            | RunsCommand::Replay { common, .. }
            | RunsCommand::Retry { common, .. }
            | RunsCommand::Remove { common, .. } => common,
        }
    }
}

/// Subcommands of `yomi store`.
#[derive(Debug, Subcommand)]
pub(crate) enum StoreCommand {
    /// Writes the SQL that makes the tables of `[store.tables]` fit their structs, after `store.migrations`.
    Schema {
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The declaration file.
        #[arg(long)]
        decls: Option<std::path::PathBuf>,
    },
}

/// Subcommands of `yomi texts`.
#[derive(Debug, Subcommand)]
pub(crate) enum TextsCommand {
    /// Checks scripts against a text table (missing translations, extra translations, number errors).
    Check {
        /// The script file (the entry file).
        script: std::path::PathBuf,
        /// The text table file.
        table: std::path::PathBuf,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
    },
    /// Rewrites a text table to match the scripts (moves the items of edited bodies to their new keys, adds the missing ones).
    Update {
        /// The script file (the entry file).
        script: std::path::PathBuf,
        /// The text table file (rewritten).
        table: std::path::PathBuf,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// Only prints the changes; does not write the table.
        #[arg(long)]
        dry_run: bool,
    },
    /// Writes to standard output a template text table whose values are the originals, from the body lines of the scripts.
    Template {
        /// The script file (the entry file).
        script: std::path::PathBuf,
        /// The directory to search for modules.
        #[arg(long)]
        root: Option<std::path::PathBuf>,
        /// The language name of the bodies written in the template (the `@lang` line).
        #[arg(long)]
        text_language: Option<String>,
        /// Leaves the values empty (the keys and the fingerprints of the originals only).
        #[arg(long)]
        keys_only: bool,
    },
}

/// Parses `NAME=DATA` of `yomi test --event` (split at the first `=`; the name cannot be empty).
fn parse_event(s: &str) -> Result<(String, String), String> {
    match s.split_once('=') {
        Some((name, data)) if !name.is_empty() => Ok((name.to_string(), data.to_string())),
        _ => Err("expected NAME=DATA".to_string()),
    }
}

/// Parses `COMMAND=JSON` of `yomi test --answer` (split at the first `=`; the command cannot be empty).
fn parse_answer_arg(s: &str) -> Result<(String, String), String> {
    match s.split_once('=') {
        Some((name, value)) if !name.is_empty() => Ok((name.to_string(), value.to_string())),
        _ => Err("expected COMMAND=JSON".to_string()),
    }
}

/// A mark for printing `{n}`, which clap interprets (as a newline), as literal characters in help strings.
/// It is placed between `{` and `n` in FTL and removed before printing help (clap unconditionally replaces `{n}` with a
/// newline).
const HELP_LITERAL_MARK: char = '\u{200B}';

/// Reads the arguments. Help is printed after restoring the `{n}` that clap would turn into newlines. Everything else is
/// left to lingokit.
pub(crate) fn parse_args() -> (Cli, lingokit::Localizer) {
    use clap::FromArgMatches;

    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let loc = lingokit::Localizer::from_env(
        &crate::LOCALES,
        lingokit::locale::pre_scan_lang(args.clone()).as_deref(),
    );
    // Localizing every command's help takes most of the start-up of a short command, and changes only what is shown. So
    // parse with the plain command first, and build the localized one only to show help or an error
    let matches = match plain_command().try_get_matches_from(args.iter()) {
        Ok(m) => m,
        Err(_) => localized_matches(args, &loc),
    };
    if let Some(root) = given_root(&matches)
        && crate::project::is_drive_top(root)
    {
        let mut args = lingokit::FluentArgs::new();
        args.set("path", root.display().to_string());
        let text = loc.fmt("root-drive-top", Some(&args));
        eprintln!("{}", crate::diag::error_line(&loc, "yomi", &text));
        std::process::exit(2);
    }
    let cli = Cli::from_arg_matches(&matches)
        .unwrap_or_else(|e| lingokit::clap::exit_with_clap_error(e, &loc));
    (cli, loc)
}

/// `--root` of the subcommand that was given.
fn given_root(matches: &clap::ArgMatches) -> Option<&std::path::PathBuf> {
    let here = matches.try_get_one::<std::path::PathBuf>("root");
    here.ok()
        .flatten()
        .or_else(|| matches.subcommand().and_then(|(_, m)| given_root(m)))
}

/// The command without localized help, with the `--lang` that lingokit adds (parses the same as the localized one).
fn plain_command() -> clap::Command {
    use clap::CommandFactory;
    Cli::command().arg(
        clap::Arg::new("lang")
            .long("lang")
            .global(true)
            .value_name("LANG"),
    )
}

/// Parses with the localized command, which prints the help or the error and exits (the plain command failed).
fn localized_matches(args: Vec<std::ffi::OsString>, loc: &lingokit::Localizer) -> clap::ArgMatches {
    use clap::error::ErrorKind;
    use std::io::IsTerminal;

    let cmd = lingokit::clap::command::<Cli>(loc);
    match cmd.try_get_matches_from(args) {
        Ok(m) => m,
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            ) =>
        {
            let to_stderr = e.use_stderr();
            let color = if to_stderr {
                io::stderr().is_terminal()
            } else {
                io::stdout().is_terminal()
            } && std::env::var_os("NO_COLOR").is_none();
            let rendered = e.render();
            let text = if color {
                rendered.ansi().to_string()
            } else {
                rendered.to_string()
            };
            let text = text.replace(HELP_LITERAL_MARK, "");
            if to_stderr {
                eprint!("{text}");
            } else {
                print!("{text}");
                let _ = io::stdout().flush();
            }
            std::process::exit(e.exit_code());
        }
        Err(e) => lingokit::clap::exit_with_clap_error(e, loc),
    }
}
