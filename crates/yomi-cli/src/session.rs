//! The body of `yomi run`. Takes input and output as arguments and does not touch the terminal (to make it easy to test).

pub(crate) mod answer;
mod files;
mod output;

pub(crate) use answer::*;
pub(crate) use output::*;

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lingokit::{FluentArgs, Localizer};
use yomi_core::tools::clock;
use yomi_core::tools::explore::{Skipped, resume_skipped, skipped};
use yomi_core::tools::repl::Repl;
use yomi_core::{
    CommandId, Identity, Input, LoadError, LoadReport, Package, PersistentReport, Program,
    Registry, ResolvedBy, SnapshotLog, Sugar, TextTable, Value, Variable, Vm, VmError, VmErrorKind,
    Yield,
};

use yomi_present::audio::{Audio, AudioCue};
use yomi_present::image::{Image, ImageCue};
use yomi_present::screen::{Screen, ScreenCue};
use yomi_std::log::{Attr as LogAttr, Log};

use crate::diag::{diagnostic_line, error_line, load_error_message, vm_error_message};
use crate::modules::{self, SourceFile};

/// The name of the command that stops at plain lines.
const SAY: &str = "ui::say";

/// The name of the command that stops at quote lines (the speaker's identity and the body).
const SAY_AS: &str = "ui::say_as";

/// The name of the command that stops at `choice` (passes the list of options and returns the chosen number).
const CHOOSE: &str = "ui::choose";

/// The maximum number of stop points that `:back` can go back.
pub(crate) const ROLLBACK_LIMIT: usize = 200;

/// Settings of `yomi run` (what is decided as the host, besides the scripts).
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// The file for persistent data (`persistent var`s and passed stop points). If given, it is read at startup (new if
    /// absent) and written at each stop point and at the end.
    pub persistent: Option<PathBuf>,
    /// The random seed. If absent, made from the startup time.
    pub seed: Option<u64>,
    /// The file of the text table that replaces bodies (`--texts`). If given, it is read and set at startup.
    pub texts: Option<PathBuf>,
    /// Automatic play (`--auto`). At bodies and the stop points of `flow::wait` and `flow::wait_input`, proceeds without reading
    /// input. Only at choices and `input.*` stop points does it read a line from standard input. It also shows option IDs.
    pub auto: bool,
    /// Shows the stable IDs of options on the displayed lines (with `--auto`, shown even without this).
    pub show_ids: bool,
    /// `--lenient`: loads with `LoadPolicy::Lenient`.
    pub lenient: bool,
    /// Whether standard input is a terminal (decides whether to show prompts inside `:repl`).
    pub interactive: bool,
    /// The entry file, to collect the scripts again on `:reload`.
    pub entry: Option<PathBuf>,
    /// The search directory (`--root`), to collect the scripts again on `:reload`.
    pub root: Option<PathBuf>,
    /// The arguments of the start label, as JSON (`--arg`). With some, the label is started with them.
    pub args: Vec<String>,
    /// The declaration file whose host commands are added to the registry (`--decls`).
    pub decls: Option<PathBuf>,
    /// Answers `store` with a copy of the store in memory, never writing the file (the replays of `yomi test`).
    pub store_copy: bool,
    /// The fibers to answer, in this order (the replays of `yomi test`). When they run out, the virtual clock decides.
    pub order: Vec<u32>,
}

/// A failure that stops the run.
enum Fatal {
    /// A runtime error.
    Vm(VmError),
    /// A failure to read a save.
    Load(LoadError),
    /// A failure of the persistent data file (path and reason).
    Persistent(&'static str, String, String),
    /// An output failure (a closed pipe or the like).
    Io(io::Error),
    /// An input line could not be turned into a value (the Fluent key and the input string).
    BadInput(&'static str, String),
    /// With `--auto`, standard input ended before reading the answer to a choice.
    AutoInputEnded,
    /// Standard input ended at an event wait that has no time limit.
    EventInputEnded,
    /// The text table cannot be read or set (the line to write to standard error).
    Texts(Vec<String>),
    /// The start label could not be started with the arguments.
    Start(VmErrorKind),
    /// The store failed to answer a read (the message to show).
    Store(String),
}

impl From<VmError> for Fatal {
    fn from(e: VmError) -> Self {
        Fatal::Vm(e)
    }
}

impl From<LoadError> for Fatal {
    fn from(e: LoadError) -> Self {
        Fatal::Load(e)
    }
}

impl From<io::Error> for Fatal {
    fn from(e: io::Error) -> Self {
        Fatal::Io(e)
    }
}

/// The registry. Registers the standard packages (`flow`, `math`, `text`, `audio`, `image`, `input` and more), the sketch
/// packages (`sketch::gfx`, `sketch::frame`) and `ui`, and binds stop commands to plain lines, quote lines and choices.
pub(crate) fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>(SAY)
        .expect("ui::say は一度だけ登録する");
    r.stop::<(Option<Identity>, String), ()>(SAY_AS)
        .expect("ui::say_as は一度だけ登録する");
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>(CHOOSE)
        .expect("ui::choose は一度だけ登録する");
    yomi_std::register_all(&mut r).expect("標準パッケージは一度だけ登録する");
    yomi_present::register(&mut r).expect("演出のパッケージは一度だけ登録する");
    yomi_sketch::register(&mut r).expect("スケッチのパッケージは一度だけ登録する");
    yomi_ui::register(&mut r).expect("画面の部品のパッケージは一度だけ登録する");
    yomi_store::register(&mut r).expect("保存先のパッケージは一度だけ登録する");
    r.package::<yomi_core::tools::dialect::Dialect>()
        .expect("方言のパッケージは一度だけ登録する");
    r.bind(Sugar::Plain, SAY)
        .expect("ui::say は素の行に束縛できる");
    r.bind(Sugar::Quote, SAY_AS)
        .expect("ui::say_as は引用行に束縛できる");
    r.bind(Sugar::Choice, CHOOSE)
        .expect("ui::choose は選択に束縛できる");
    if let Some(p) = crate::project::current() {
        crate::store::allow_tables(&mut r, &p.store.tables);
    }
    r
}

/// Compiles the collected modules. The levels of `[lints]` in `yomi.toml` apply. Warnings are printed to standard error and it continues. If there are errors, prints
/// the diagnostics to standard error and returns `None`.
///
/// `start` is the start label (`module::label`; not warned about even if it is not called from anywhere). With
/// `keep_variables`, values of variables are not moved out on their last read (for debuggers).
pub(crate) fn compile_files<E: Write>(
    loc: &Localizer,
    reg: &Registry,
    files: &[SourceFile],
    start: &str,
    keep_variables: bool,
    err: &mut E,
) -> Option<Program> {
    let sources = modules::sources(files);
    let options = crate::project::compile_options()
        .keep_variables(keep_variables)
        .entry_label(start);
    match crate::project::lints().apply_result(
        yomi_core::compile(&sources, reg, &options),
        crate::deps::current(),
    ) {
        Ok((p, warnings)) => {
            for d in &warnings {
                let _ = writeln!(
                    err,
                    "{}",
                    diagnostic_line(loc, &modules::path_of(files, &d.module), d)
                );
            }
            Some(p)
        }
        Err(diags) => {
            for d in &diags {
                // If writing fails, there is nothing more that can be done.
                let _ = writeln!(
                    err,
                    "{}",
                    diagnostic_line(loc, &modules::path_of(files, &d.module), d)
                );
            }
            None
        }
    }
}

/// Runs the scripts. Returns the exit code (0 for success, 1 for failure).
///
/// `files` are the collected modules (including the module of `start`'s `module::label`).
/// Diagnostics and errors are written to `err`, and bodies and responses to interactive commands to `out`.
pub fn run_script<R: BufRead, O: Write, E: Write>(
    loc: &Localizer,
    files: &[SourceFile],
    start: &str,
    options: &RunOptions,
    input: &mut R,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let reg = match crate::commands::decls::runnable_registry_for(loc, options.decls.as_deref()) {
        Ok(r) => r,
        Err(line) => {
            let _ = writeln!(err, "{line}");
            return 1;
        }
    };
    let Some(program) = compile_files(loc, &reg, files, start, false, err) else {
        return 1;
    };
    run_compiled(
        loc,
        Arc::new(reg),
        Arc::new(program),
        files,
        start,
        options,
        input,
        out,
        err,
    )
}

/// Runs a program already compiled from `files` ([`run_script`] without the compilation).
#[expect(clippy::too_many_arguments)]
pub(crate) fn run_compiled<R: BufRead, O: Write, E: Write>(
    loc: &Localizer,
    reg: Arc<Registry>,
    program: Arc<Program>,
    files: &[SourceFile],
    start: &str,
    options: &RunOptions,
    input: &mut R,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let start_module = start.rsplit_once("::").map_or("", |(m, _)| m);
    let opened = if options.store_copy {
        crate::store::open_copy(loc, Some(program.types()))
    } else {
        crate::store::open(loc, None, Some(program.types()))
    };
    let store = match opened {
        Ok(s) => s,
        Err(message) => {
            let _ = writeln!(err, "{}", error_line(loc, "yomi", &message));
            return 1;
        }
    };
    let mut session = Session {
        loc,
        program,
        reg,
        start,
        args: &options.args,
        seed: options.seed.unwrap_or_else(time_seed),
        persistent: options.persistent.as_deref(),
        persistent_written: None,
        texts_path: options.texts.as_deref(),
        texts: None,
        auto: options.auto,
        show_ids: options.show_ids,
        policy: load_policy(options.lenient),
        interactive: options.interactive,
        entry: options.entry.as_deref(),
        root: options.root.as_deref(),
        store,
        files,
        fiber_failed: false,
        told: Default::default(),
        order: options.order.iter().copied().collect(),
        input,
        out,
        err,
    };
    match session.drive() {
        Ok(()) => i32::from(session.fiber_failed),
        Err(fatal) => {
            if let Fatal::Texts(lines) = &fatal {
                for l in lines {
                    let _ = writeln!(err, "{l}");
                }
                return 1;
            }
            let line = match fatal {
                Fatal::Vm(e) => {
                    let file = modules::path_of(files, e.module.as_deref().unwrap_or(start_module));
                    Some(error_line(loc, &file, &vm_error_message(loc, &e)))
                }
                Fatal::Load(e) => Some(error_line(
                    loc,
                    &modules::path_of(files, start_module),
                    &load_error_message(loc, &e),
                )),
                Fatal::Persistent(key, path, reason) => {
                    let mut args = one_arg("path", &path);
                    args.set("reason", reason);
                    Some(error_line(loc, &path, &loc.fmt(key, Some(&args))))
                }
                Fatal::Io(e) => Some(error_line(
                    loc,
                    &modules::path_of(files, start_module),
                    &e.to_string(),
                )),
                Fatal::BadInput(key, text) => Some(error_line(
                    loc,
                    &modules::path_of(files, start_module),
                    &loc.fmt(key, Some(&one_arg("text", &text))),
                )),
                Fatal::AutoInputEnded => Some(error_line(
                    loc,
                    &modules::path_of(files, start_module),
                    &loc.fmt("run-auto-input-ended", None),
                )),
                Fatal::EventInputEnded => Some(error_line(
                    loc,
                    &modules::path_of(files, start_module),
                    &loc.fmt("run-event-input-ended", None),
                )),
                Fatal::Texts(_) => None,
                Fatal::Store(message) => Some(error_line(
                    loc,
                    &modules::path_of(files, start_module),
                    &message,
                )),
                Fatal::Start(kind) => Some(error_line(
                    loc,
                    &modules::path_of(files, start_module),
                    &crate::diag::vm_kind_message(loc, &kind),
                )),
            };
            if let Some(line) = line {
                let _ = writeln!(err, "{line}");
            }
            1
        }
    }
}

/// A random seed made from the startup time (when none was given).
pub(crate) fn time_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

/// The load policy for `--lenient`.
pub(crate) fn load_policy(lenient: bool) -> yomi_core::LoadPolicy {
    if lenient {
        yomi_core::LoadPolicy::Lenient
    } else {
        yomi_core::LoadPolicy::Strict
    }
}

/// One interactive run.
struct Session<'a, R, O, E> {
    policy: yomi_core::LoadPolicy,
    loc: &'a Localizer,
    /// Shared, so that a program compiled again by `:reload` is freed with the VMs that use it.
    program: Arc<Program>,
    reg: Arc<Registry>,
    start: &'a str,
    args: &'a [String],
    seed: u64,
    persistent: Option<&'a Path>,
    /// `Vm::persistent_revision` when the persistent data was last written (`None`: not written yet, or the VM was
    /// replaced since). The file is written only when the number differs.
    persistent_written: Option<u64>,
    /// The table file of `--texts` (read at startup).
    texts_path: Option<&'a Path>,
    /// The text table currently set (changed by `:texts`; set again on a loaded VM too).
    texts: Option<TextTable>,
    /// Automatic play (`--auto`).
    auto: bool,
    /// Shows the IDs of options (`--show-ids`).
    show_ids: bool,
    /// Whether standard input is a terminal (prompts of `:repl`).
    interactive: bool,
    entry: Option<&'a Path>,
    root: Option<&'a Path>,
    /// Answers the stop points of `store`.
    store: crate::store::Host,
    files: &'a [SourceFile],
    /// A fiber ended by a runtime error: the exit code is 1.
    fiber_failed: bool,
    /// The warnings of commands shown already.
    told: crate::diag::ToldWarnings,
    /// [`RunOptions::order`], what is left.
    order: std::collections::VecDeque<u32>,
    input: &'a mut R,
    out: &'a mut O,
    err: &'a mut E,
}

/// The result of one line of input at a stop point.
enum Step {
    /// Go on to the next.
    Advance,
    /// Moved to another stop point (or the end).
    Moved(Yield),
    /// End.
    Quit,
    /// Wait for the next input at the same stop point.
    Stay,
    /// An option number was chosen (a 0-based number in the given list).
    Pick(usize),
    /// Returns the input value (the return value of `input.*`).
    Return(Value),
    /// The same stop point was rebuilt with a changed text table (`:texts`). Show it again and wait at the same stop point.
    Redraw(Yield),
    /// Lets this time pass on the virtual clock (`:wait`).
    Pass(Duration),
}

impl<'a, R: BufRead, O: Write, E: Write> Session<'a, R, O, E> {
    /// Prints message `id` to standard output as one line.
    fn say(&mut self, id: &str, args: Option<&FluentArgs>) -> Result<(), Fatal> {
        writeln!(self.out, "{}", self.loc.fmt(id, args))?;
        Ok(())
    }

    /// Prints message `id` to standard error as one line.
    fn complain(&mut self, id: &str, args: Option<&FluentArgs>) -> Result<(), Fatal> {
        writeln!(self.err, "{}", self.loc.fmt(id, args))?;
        Ok(())
    }

    /// Runs the script until the end or an interruption. At each stop point, repeats showing, reading input and resuming.
    fn drive(&mut self) -> Result<(), Fatal> {
        let cfg = crate::start_args::config(crate::project::vm_config(), self.start, self.args)
            .seed(self.seed)
            .load_policy(self.policy);
        let mut vm = Vm::new_shared(self.program.clone(), self.reg.clone(), cfg)?;
        self.read_persistent(&mut vm)?;
        self.read_start_texts(&mut vm)?;
        let program = self.program.clone();
        crate::start_args::begin(&mut vm, &program, self.start, self.args).map_err(Fatal::Start)?;
        let mut history = SnapshotLog::new(ROLLBACK_LIMIT);
        let mut current = self.run_vm(&mut vm)?;
        // The time of `:wait` still to pass
        let mut passing = Duration::ZERO;
        loop {
            if let Some(fiber) = self.order.pop_front()
                && let Some(y) = clock::bring(&mut vm, yomi_core::FiberId::new(fiber))
            {
                current = y;
            }
            if let Some(s) = skipped(&vm) {
                let value = self.skipped_value(&s)?;
                resume_skipped(&mut vm, value)?;
                current = self.run_vm(&mut vm)?;
                continue;
            }
            if let Some(answer) = self.store.answer(&self.reg, &current) {
                let input =
                    answer.map_err(|e| Fatal::Store(crate::store::failure(self.loc, &e)))?;
                vm.resume(input)?;
                current = self.run_vm(&mut vm)?;
                continue;
            }
            let (command, args, fiber) = match &current {
                Yield::Stop {
                    command,
                    args,
                    fiber,
                    ..
                } => (*command, args.clone(), *fiber),
                _ => {
                    self.write_persistent(&vm)?;
                    self.say("run-end", None)?;
                    return Ok(());
                }
            };
            let next_wait = clock::next_wait(&vm);
            if clock::is_over(&vm)
                || (!passing.is_zero() && next_wait.is_some_and(|(_, left)| left.is_zero()))
            {
                self.show_over(&args, fiber)?;
                clock::resume(&mut vm, Input::Return(Value::Unit))?;
                current = self.run_vm(&mut vm)?;
                continue;
            }
            if !passing.is_zero() {
                let step = next_wait.map_or(passing, |(_, left)| left.min(passing));
                clock::pass(&mut vm, step)?;
                passing -= step;
                current = clock::front(&mut vm).expect("still stopped");
                continue;
            }
            // For a choice, print the options with numbers (the VM never passes a list with 0 options).
            let expect = expectation(&self.reg, command, &args);
            self.show_stop(command, &args, fiber)?;
            // In automatic play, body and wait stop points proceed without reading input. Going back to one of them would
            // proceed again at once, so only the stop points that read input are kept for `:back`
            let advances = self.auto
                && matches!(
                    expect,
                    Expect::Next | Expect::Host { unit: true, .. } | Expect::Frame
                );
            if !advances {
                history.push(vm.snapshot()?);
            }
            self.write_persistent(&vm)?;
            loop {
                let step = if advances && expect != Expect::Frame {
                    Step::Advance
                } else if advances {
                    Step::Return(yomi_core::IntoValue::into_value(
                        yomi_sketch::frame::Tick::idle(yomi_sketch::TOOL_FRAME_SECONDS),
                    ))
                } else {
                    self.step(&mut vm, &mut history, &expect)?
                };
                match step {
                    Step::Stay => {}
                    Step::Advance => {
                        resume_stop(&mut vm, &expect, Value::Unit)?;
                        current = self.run_vm(&mut vm)?;
                        break;
                    }
                    Step::Pick(i) => {
                        resume_stop(&mut vm, &expect, Value::Int(i as i64))?;
                        current = self.run_vm(&mut vm)?;
                        break;
                    }
                    Step::Return(v) => {
                        resume_stop(&mut vm, &expect, v)?;
                        current = self.run_vm(&mut vm)?;
                        break;
                    }
                    Step::Moved(y) => {
                        current = clock::front(&mut vm).unwrap_or(y);
                        break;
                    }
                    Step::Pass(time) => {
                        passing = time;
                        current = vm.current().cloned().expect("still stopped");
                        break;
                    }
                    Step::Redraw(y) => {
                        if let Yield::Stop {
                            command,
                            args,
                            fiber,
                            ..
                        } = &y
                        {
                            self.show_stop(*command, args, *fiber)?;
                        }
                    }
                    Step::Quit => return Ok(()),
                }
            }
        }
    }

    /// The value a label not gone into returns, read from its line ([`skipped_line`]) when there is more than one.
    fn skipped_value(&mut self, s: &Skipped) -> Result<Value, Fatal> {
        if let [only] = &s.values[..] {
            return Ok(only.clone());
        }
        let mut line = String::new();
        if self.input.read_line(&mut line)? == 0 {
            return Err(Fatal::AutoInputEnded);
        }
        let line = line.trim_end_matches(['\r', '\n']);
        (s.values.iter())
            .find(|v| skipped_line(&s.label, v).as_deref() == Some(line))
            .cloned()
            .ok_or_else(|| Fatal::BadInput("run-invalid-value", line.to_string()))
    }

    /// Runs to the next stop point (the one to answer first on the virtual clock), with a warning for each fiber that
    /// failed on the way, the warnings of commands and the cues (sound, images) added.
    fn run_vm(&mut self, vm: &mut Vm<'static>) -> Result<Yield, Fatal> {
        let r = vm.run();
        let lines = crate::diag::fiber_failure_lines(self.loc, vm.failed_fibers(), |module| {
            modules::path_of(self.files, module.unwrap_or_default())
        });
        for line in lines {
            self.fiber_failed = true;
            writeln!(self.err, "{line}")?;
        }
        let warned = vm.command_warnings();
        let lines = (self.told).lines(self.loc, warned, |m| modules::path_of(self.files, m));
        for line in lines {
            writeln!(self.err, "{line}")?;
        }
        let end = r?;
        self.show_cues(vm)?;
        Ok(clock::front(vm).unwrap_or(end))
    }

    /// Prints the sound, image and screen cues before the stop point.
    fn show_cues(&mut self, vm: &Vm<'static>) -> Result<(), Fatal> {
        write_vm_cues(self.loc, self.out, vm)?;
        Ok(())
    }

    /// Prints the contents of the stop point to standard output.
    fn show_stop(
        &mut self,
        command: CommandId,
        args: &[Value],
        fiber: yomi_core::FiberId,
    ) -> Result<(), Fatal> {
        self.show_fiber(fiber)?;
        write_stop(
            self.loc,
            &self.reg,
            self.out,
            self.auto || self.show_ids,
            command,
            args,
        )?;
        Ok(())
    }

    /// Prints that a `flow::wait` ended by the time that passed.
    fn show_over(&mut self, args: &[Value], fiber: yomi_core::FiberId) -> Result<(), Fatal> {
        self.show_fiber(fiber)?;
        write_wait_over(self.loc, self.out, args)?;
        Ok(())
    }

    fn show_fiber(&mut self, fiber: yomi_core::FiberId) -> Result<(), Fatal> {
        if fiber != yomi_core::FiberId::MAIN {
            write!(self.out, "[fiber {fiber}] ")?;
        }
        Ok(())
    }

    /// `:wait`: the time to the end of the next `flow::wait`, or the seconds given.
    fn wait(&mut self, vm: &Vm<'static>, arg: &str) -> Result<Step, Fatal> {
        let Some((_, left)) = clock::next_wait(vm) else {
            self.complain("run-wait-none", None)?;
            return Ok(Step::Stay);
        };
        let time = if arg.is_empty() {
            left
        } else {
            match arg.parse::<f64>() {
                Ok(s) if s.is_finite() && s >= 0.0 => clock::duration(s),
                _ => {
                    self.complain("run-wait-invalid", Some(&one_arg("text", arg)))?;
                    return Ok(Step::Stay);
                }
            }
        };
        if time.is_zero() {
            // Nothing passes: only a `flow::wait(0)` at the front can end
            return Ok(if left.is_zero() {
                Step::Advance
            } else {
                Step::Stay
            });
        }
        let seconds = Value::Float(time.as_secs_f64()).to_text();
        self.say("run-wait-passed", Some(&one_arg("seconds", &seconds)))?;
        Ok(Step::Pass(time))
    }

    /// Reads one line at a stop point and handles it.
    ///
    /// At body stop points, EOF and an empty line mean "next". At a choice (`choices` is the number of options), EOF chooses
    /// number 1. Empty lines and out-of-range or non-numeric input ask for a number again.
    fn step(
        &mut self,
        vm: &mut Vm<'static>,
        history: &mut SnapshotLog,
        expect: &Expect,
    ) -> Result<Step, Fatal> {
        let mut line = String::new();
        if self.input.read_line(&mut line)? == 0 {
            // In automatic play, when the answers to choices run out, it cannot continue (do not proceed by choosing the first)
            if self.auto && matches!(expect, Expect::Choice(_)) {
                return Err(Fatal::AutoInputEnded);
            }
            return match eof_answer(expect) {
                Answer::Pick(i) => Ok(Step::Pick(i)),
                Answer::Return(v) => Ok(Step::Return(v)),
                // A sketch draws frames forever; the end of the input ends the run
                Answer::EndOfInput if expect.is_frame() => Ok(Step::Quit),
                Answer::EndOfInput if matches!(expect, Expect::Host { .. }) => {
                    Err(Fatal::BadInput("run-host-input-ended", String::new()))
                }
                Answer::EndOfInput if matches!(expect, Expect::Screen { .. }) => {
                    Err(Fatal::BadInput("run-ui-input-ended", String::new()))
                }
                Answer::EndOfInput => Err(Fatal::EventInputEnded),
                _ => Ok(Step::Advance),
            };
        }
        let raw = line.trim_end_matches(['\n', '\r']);
        let line = raw.trim();
        let rest = match parse_answer(expect, raw) {
            Ok(Answer::Command) => line.strip_prefix(':').unwrap_or_default(),
            Ok(Answer::Advance) => return Ok(Step::Advance),
            Ok(Answer::Pick(i)) => return Ok(Step::Pick(i)),
            Ok(Answer::Return(v)) => return Ok(Step::Return(v)),
            Ok(Answer::Json(text)) => match host_value(self.loc, &self.reg, expect, &text) {
                Ok(v) => return Ok(Step::Return(v)),
                Err(e) => {
                    let (key, args) = answer_complaint(expect, e, self.auto)
                        .map_err(|(key, text)| Fatal::BadInput(key, text))?;
                    self.complain(key, Some(&args))?;
                    return Ok(Step::Stay);
                }
            },
            Ok(Answer::EndOfInput) if matches!(expect, Expect::Host { .. }) => {
                return Err(Fatal::BadInput("run-host-input-ended", String::new()));
            }
            Ok(Answer::EndOfInput) => return Err(Fatal::EventInputEnded),
            Ok(Answer::Other) => {
                self.complain("run-unknown-input", None)?;
                return Ok(Step::Stay);
            }
            Err(e) => {
                let (key, args) = answer_complaint(expect, e, self.auto)
                    .map_err(|(key, text)| Fatal::BadInput(key, text))?;
                self.complain(key, Some(&args))?;
                return Ok(Step::Stay);
            }
        };
        let (name, arg) = match rest.split_once(char::is_whitespace) {
            Some((n, a)) => (n, a.trim()),
            None => (rest, ""),
        };
        match name {
            "quit" => Ok(Step::Quit),
            "vars" => {
                // With multiple modules, show module variables as `module::name`
                let qualify = self.program.module_names().count() > 1;
                write_vars(self.out, &vm.variables(), qualify)?;
                Ok(Step::Stay)
            }
            "wait" => self.wait(vm, arg),
            "repl" => self.enter_repl(vm, history),
            "reload" => self.reload(vm, history),
            "save" => {
                if arg.is_empty() {
                    self.missing_path(":save")?;
                    return Ok(Step::Stay);
                }
                match yomi_resolver::files::output(arg.as_ref(), &vm.save()?) {
                    Ok(()) => self.say("run-saved", Some(&one_arg("path", arg)))?,
                    Err(e) => self.io_failure(arg, &e)?,
                }
                Ok(Step::Stay)
            }
            "load" => {
                if arg.is_empty() {
                    self.missing_path(":load")?;
                    return Ok(Step::Stay);
                }
                let bytes = match std::fs::read(arg) {
                    Ok(b) => b,
                    Err(e) => {
                        self.io_failure(arg, &e)?;
                        return Ok(Step::Stay);
                    }
                };
                self.restore(vm, &bytes, arg)
            }
            "texts" => {
                if arg.is_empty() {
                    self.missing_path(":texts")?;
                    return Ok(Step::Stay);
                }
                self.switch_texts(vm, arg)
            }
            "back" => {
                let count = match arg {
                    "" => Some(1),
                    _ => arg.parse::<usize>().ok().filter(|&n| n > 0),
                };
                let Some(count) = count else {
                    self.complain("run-back-invalid", Some(&one_arg("text", arg)))?;
                    return Ok(Step::Stay);
                };
                // The last one is the current stop point
                let available = history.len().saturating_sub(1);
                if available == 0 {
                    self.say("run-no-previous", None)?;
                    return Ok(Step::Stay);
                }
                if count > available {
                    let args = one_arg("count", &available.to_string());
                    self.say("run-back-too-far", Some(&args))?;
                    return Ok(Step::Stay);
                }
                // `persistent var`s and passed stop points (`seen`) do not go back (rollback covers only the save state).
                for _ in 0..count {
                    history.pop_back();
                }
                let snapshot = history.pop_back().expect("長さを確かめた");
                vm.restore(&snapshot)?;
                let y = vm.current().cloned().expect("戻した VM は停止している");
                Ok(Step::Moved(y))
            }
            _ => {
                let args = one_arg("command", &format!(":{name}"));
                // The old name `:lang` points to `:texts`
                let key = if name == "lang" {
                    "run-unknown-command-lang"
                } else {
                    "run-unknown-command"
                };
                self.complain(key, Some(&args))?;
                Ok(Step::Stay)
            }
        }
    }

    /// `:repl`. Enters the REPL on a copy of the environment of the current stop point, and returns to the same stop point
    /// when done.
    ///
    /// If variables were applied with `:apply`, the rebuilt stop point is shown again (the same as after `:texts`).
    fn enter_repl(
        &mut self,
        vm: &mut Vm<'static>,
        history: &mut SnapshotLog,
    ) -> Result<Step, Fatal> {
        let mut repl = match Repl::attach(vm) {
            Err(e) if e.kind == yomi_core::VmErrorKind::NoSources => {
                self.complain("run-repl-unavailable", None)?;
                return Ok(Step::Stay);
            }
            r => r?,
        };
        let module = vm.module_name().to_string();
        self.say("repl-enter", None)?;
        let mut driver = crate::commands::repl::Driver {
            loc: self.loc,
            reg: &self.reg,
            show_ids: self.auto || self.show_ids,
            prompt: self.interactive,
            qualify: self.program.module_names().count() > 1,
            current: Some(&module),
            store: &mut self.store,
            input: &mut *self.input,
            out: &mut *self.out,
            err: &mut *self.err,
        };
        let end = driver.run(&mut repl, Some((vm, history)))?;
        match end {
            crate::commands::repl::End::Quit => Ok(Step::Quit),
            crate::commands::repl::End::Exit { applied: true } => {
                let y = vm.current().cloned().expect("反映した VM は停止している");
                Ok(Step::Redraw(y))
            }
            crate::commands::repl::End::Exit { applied: false } => Ok(Step::Stay),
        }
    }
}
