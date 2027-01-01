//! `yomi dap`: a Debug Adapter Protocol server over standard input and output (`spec/host/06-cli/`, 6.19).
//!
//! The reading of messages is on its own thread, so that a running script can notice `pause` and `disconnect` at each line
//! event. Everything else happens on the calling thread.

mod eval;
mod inspect;
mod wire;

use crate::motion::Motion;
use std::collections::{HashMap, VecDeque};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use wire::{Incoming, Io, spawn_reader};

use lingokit::{FluentArgs, Localizer};
use serde_json::{Value as Json, json};
use yomi_core::tools::clock;
use yomi_core::tools::debug::DebugHook;
use yomi_core::tools::debug::DebugYield;
use yomi_core::tools::debug::Debugger;
use yomi_core::tools::debug::HookAction;
use yomi_core::tools::debug::LineEvent;
use yomi_core::tools::debug::StepMode;
use yomi_core::{Input, Program, Registry, Snapshot, Value, Vm, VmError, Yield};
use yomi_present::audio::Audio;
use yomi_present::image::Image;
use yomi_present::screen::Screen;

use crate::commands::texts;
use crate::diag::{error_line, vm_error_message};
use crate::modules::{self, SourceFile};
use crate::session::{
    self, Answer, AnswerError, Expect, expectation, one_arg, parse_answer, resume_stop, to_front,
    write_cues, write_stop, write_vars, write_wait_over,
};

pub(crate) mod cond;
pub(crate) mod hit;
pub(crate) mod logmsg;
pub(crate) mod setvalue;
use cond::{CondError, Condition};
use hit::HitCondition;
use logmsg::LogMessage;
use setvalue::{ValueError, evaluate_value};
use std::cell::RefCell;
use yomi_core::FiberId;
use yomi_core::tools::repl::EvalCache;
use yomi_core::tools::repl::EvalError;

/// The DAP thread of a fiber (thread ids start at 1).
fn thread_of(fiber: FiberId) -> i64 {
    i64::from(fiber.get()) + 1
}

/// Marks the stop of a fiber other than the main flow, as `yomi run` does.
fn fiber_prefix(buf: &mut Vec<u8>, fiber: FiberId) {
    if fiber != FiberId::MAIN {
        let _ = write!(buf, "[fiber {fiber}] ");
    }
}

/// The first frame id of the frames of a fiber that is not paused; their variables are not shown.
const OTHER_FRAMES: i64 = 1 << 20;

/// The exception filter that stops at runtime errors.
const ERROR_FILTER: &str = "error";

/// Where the script is while the adapter waits for requests.
#[expect(clippy::enum_variant_names)]
enum Stop {
    /// Not started, or finished.
    Idle,
    /// Paused before a line.
    Paused,
    /// At a stop point of the script, waiting for an answer.
    AtStop(Expect),
    /// Stopped at a runtime error: it can be inspected but not run on.
    Failed(VmError),
}

/// What the hook found while the script ran.
enum Quit {
    Request(Json),
    Eof,
}

/// The debugger as the hook of a run: also looks at the incoming messages at each line event.
struct Hook<'h, O> {
    dbg: &'h mut Debugger,
    rx: &'h Receiver<Incoming>,
    io: &'h mut Io<O>,
    loc: &'h Localizer,
    breaks: &'h HashMap<String, Vec<u32>>,
    pause_requested: bool,
    at_breakpoint: bool,
    quit: Option<Quit>,
    failure: Option<io::Error>,
}

impl<O: Write> DebugHook for Hook<'_, O> {
    fn on_line(&mut self, event: &LineEvent<'_>) -> HookAction {
        if self.dbg.on_line(event) == HookAction::Pause {
            self.at_breakpoint = self
                .breaks
                .get(event.module)
                .is_some_and(|lines| lines.contains(&event.line));
            return HookAction::Pause;
        }
        loop {
            match self.rx.try_recv() {
                Ok(Ok(request)) => match request["command"].as_str().unwrap_or_default() {
                    "pause" => {
                        if let Err(e) = self.io.respond(&request, Ok(json!({}))) {
                            self.failure = Some(e);
                        }
                        self.pause_requested = true;
                        return HookAction::Pause;
                    }
                    "disconnect" | "terminate" => {
                        self.quit = Some(Quit::Request(request));
                        return HookAction::Pause;
                    }
                    _ => {
                        let message = self.loc.fmt("dap-running", None);
                        if let Err(e) = self.io.respond(&request, Err(message)) {
                            self.failure = Some(e);
                            return HookAction::Pause;
                        }
                    }
                },
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => {
                    self.quit = Some(Quit::Eof);
                    return HookAction::Pause;
                }
                Err(TryRecvError::Empty) => return HookAction::Continue,
            }
        }
    }
}

/// What `go` and the handlers tell the serving loop.
enum Flow {
    Stay,
    Quit,
}

/// The script as launched.
struct Launched {
    files: Vec<SourceFile>,
    program: Arc<Program>,
    reg: Arc<Registry>,
    vm: Vm<'static>,
    start_module: String,
    /// Answers the stop points of `store`.
    store: crate::store::Host,
}

struct Server<'a, O> {
    loc: &'a Localizer,
    io: Io<O>,
    rx: Receiver<Incoming>,
    launched: Option<Launched>,
    /// The arguments of `launch`, used again by `restart`.
    launch_args: Json,
    /// The expressions of conditions and watches, compiled once for each kind of frame.
    eval_cache: RefCell<EvalCache>,
    stop_on_entry: bool,
    /// The lines of the breakpoints that were placed, by module.
    breaks: HashMap<String, Vec<u32>>,
    /// The conditions of the breakpoints placed, by module and line.
    conds: HashMap<(String, u32), Condition>,
    /// The hit condition of a breakpoint, its source text (a changed text restarts the count) and the hits so far.
    hits: HashMap<(String, u32), (HitCondition, String, u64)>,
    logs: HashMap<(String, u32), LogMessage>,
    dbg: Debugger,
    last_motion: Motion,
    /// Where the last reported pause was (module, line, name, depth).
    last_pause: Option<(String, u32, String, usize)>,
    /// The fibers that runtime errors ended (with one, the exit code is 1).
    failures: crate::diag::ToldFailures,
    /// The warnings of commands shown already.
    told: crate::diag::ToldWarnings,
    /// A snapshot at each stop point passed (the last one is the latest), for `stepBack`.
    /// The last stop points, the oldest first. Not a `SnapshotLog`: the debugger also goes back into labels left.
    history: VecDeque<Snapshot>,
    stop: Stop,
    entry_pending: bool,
    /// Whether to stop at a runtime error (the `error` exception filter).
    break_on_error: bool,
}

/// Runs the server until the client disconnects or the input ends. Returns the exit code.
pub fn run<R: Read + Send + 'static, O: Write>(loc: &Localizer, input: R, out: O) -> i32 {
    let mut server = Server {
        loc,
        io: Io { out, seq: 0 },
        rx: spawn_reader(input),
        launched: None,
        launch_args: json!({}),
        eval_cache: RefCell::new(EvalCache::new()),
        stop_on_entry: true,
        breaks: HashMap::new(),
        conds: HashMap::new(),
        hits: HashMap::new(),
        logs: HashMap::new(),
        dbg: Debugger::new(),
        last_motion: Motion::Step,
        last_pause: None,
        failures: Default::default(),
        told: Default::default(),
        history: VecDeque::new(),
        stop: Stop::Idle,
        break_on_error: true,
        entry_pending: false,
    };
    match server.serve() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn arg_str<'j>(args: &'j Json, name: &str) -> Option<&'j str> {
    args.get(name).and_then(Json::as_str)
}

fn shown_path(path: &str) -> String {
    std::fs::canonicalize(path).map_or_else(|_| path.to_string(), |p| p.display().to_string())
}

impl<'a, O: Write> Server<'a, O> {
    fn serve(&mut self) -> io::Result<i32> {
        loop {
            let request = match self.rx.recv() {
                Ok(Ok(request)) => request,
                Ok(Err(e)) => {
                    eprintln!("{e}");
                    return Ok(1);
                }
                Err(_) => return Ok(0),
            };
            let handled =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.handle(&request)));
            match handled {
                Ok(flow) => {
                    if let Flow::Quit = flow? {
                        return Ok(0);
                    }
                }
                // A bug of Yomi: the run cannot be trusted any more, so the session ends with a message
                Err(_) => {
                    let message = self.msg("dap-error-panic");
                    self.io.respond(&request, Err(message.clone()))?;
                    self.io.output("stderr", &format!("{message}\n"))?;
                    self.io.event("terminated", json!({}))?;
                    return Ok(1);
                }
            }
        }
    }

    fn msg(&self, key: &str) -> String {
        self.loc.fmt(key, None)
    }

    fn handle(&mut self, request: &Json) -> io::Result<Flow> {
        let args = request.get("arguments").cloned().unwrap_or(json!({}));
        let command = request["command"].as_str().unwrap_or_default();
        match command {
            "initialize" => {
                self.io.respond(
                    request,
                    Ok(json!({
                        "supportsConfigurationDoneRequest": true,
                        "supportsConditionalBreakpoints": true,
                        "supportsHitConditionalBreakpoints": true,
                        "supportsLogPoints": true,
                        "supportsStepBack": true,
                        "supportsSetVariable": true,
                        "supportsRestartRequest": true,
                        "supportsExceptionInfoRequest": true,
                        "exceptionBreakpointFilters": [{
                            "filter": ERROR_FILTER,
                            "label": self.msg("dap-error-filter"),
                            "default": true,
                        }],
                    })),
                )?;
                self.io.event("initialized", json!({}))?;
            }
            "launch" => self.launch(request, &args)?,
            "setBreakpoints" => {
                let r = self.set_breakpoints(&args);
                self.io.respond(request, r)?;
            }
            "setExceptionBreakpoints" => {
                self.break_on_error = args["filters"]
                    .as_array()
                    .is_some_and(|f| f.iter().any(|x| x == ERROR_FILTER));
                self.io.respond(request, Ok(json!({})))?;
            }
            "exceptionInfo" => {
                let r = match &self.stop {
                    Stop::Failed(e) => Ok(json!({
                        "exceptionId": e.kind.code(),
                        "description": vm_error_message(self.loc, e),
                        "breakMode": "always",
                    })),
                    _ => Err(self.stop_message()),
                };
                self.io.respond(request, r)?;
            }
            "configurationDone" => {
                self.io.respond(request, Ok(json!({})))?;
                if self.launched.is_some() {
                    return self.begin();
                }
            }
            "restart" => return self.restart(request, &args),
            "threads" => {
                let threads = self.threads();
                self.io
                    .respond(request, Ok(json!({ "threads": threads })))?;
            }
            "stackTrace" => {
                let thread = args["threadId"].as_i64();
                let r = self.stack_trace(thread);
                self.io.respond(request, r)?;
            }
            "scopes" => {
                let frame = args["frameId"].as_i64().unwrap_or(0);
                self.io.respond(
                    request,
                    Ok(json!({ "scopes": [
                        { "name": "Locals", "variablesReference": frame * 2 + 1, "expensive": false },
                        { "name": "Globals", "variablesReference": frame * 2 + 2, "expensive": false },
                    ] })),
                )?;
            }
            "variables" => {
                let r = self.variables(args["variablesReference"].as_i64().unwrap_or(0));
                self.io.respond(request, r)?;
            }
            "setVariable" => {
                let r = self.set_variable(
                    args["variablesReference"].as_i64().unwrap_or(0),
                    args["name"].as_str().unwrap_or(""),
                    args["value"].as_str().unwrap_or(""),
                );
                self.io.respond(request, r)?;
            }
            "stepBack" | "reverseContinue" => {
                return self.step_back(request, command == "reverseContinue");
            }
            "continue" | "next" | "stepIn" | "stepOut" => {
                let motion = match command {
                    "continue" => Motion::Continue,
                    "next" => Motion::Next,
                    "stepIn" => Motion::Step,
                    _ => Motion::Finish,
                };
                return self.motion(request, motion);
            }
            "pause" => self.io.respond(request, Ok(json!({})))?,
            "evaluate" => return self.evaluate(request, &args),
            "disconnect" | "terminate" => {
                self.io.respond(request, Ok(json!({})))?;
                return Ok(Flow::Quit);
            }
            other => {
                let mut a = FluentArgs::new();
                a.set("command", other.to_string());
                let message = self.loc.fmt("dap-unknown-request", Some(&a));
                self.io.respond(request, Err(message))?;
            }
        }
        Ok(Flow::Stay)
    }

    /// Starts running the script launched (after `configurationDone`, or after a restart).
    fn begin(&mut self) -> io::Result<Flow> {
        self.dbg.set_mode(if self.stop_on_entry {
            StepMode::In
        } else {
            StepMode::Continue
        });
        self.entry_pending = self.stop_on_entry;
        self.last_motion = if self.stop_on_entry {
            Motion::Step
        } else {
            Motion::Continue
        };
        self.go()
    }

    /// `restart`: compiles and starts the script again with the arguments of the launch (the ones in the request, if any,
    /// replace them). The breakpoints stay and their hit counts start again.
    fn restart(&mut self, request: &Json, args: &Json) -> io::Result<Flow> {
        let mut launch = self.launch_args.clone();
        if let (Some(base), Some(new)) = (launch.as_object_mut(), args["arguments"].as_object()) {
            base.extend(new.clone());
        }
        match self.prepare(&launch) {
            Ok(launched) => {
                self.stop_on_entry = launch["stopOnEntry"].as_bool().unwrap_or(true);
                self.launch_args = launch;
                self.launched = Some(launched);
                for (_, _, count) in self.hits.values_mut() {
                    *count = 0;
                }
                self.history.clear();
                self.last_pause = None;
                self.stop = Stop::Idle;
                self.io.respond(request, Ok(json!({})))?;
                self.begin()
            }
            Err(message) => {
                self.io.respond(request, Err(message))?;
                self.io.event("terminated", json!({}))?;
                Ok(Flow::Stay)
            }
        }
    }

    fn launch(&mut self, request: &Json, args: &Json) -> io::Result<()> {
        match self.prepare(args) {
            Ok(launched) => {
                self.launch_args = args.clone();
                self.stop_on_entry = args["stopOnEntry"].as_bool().unwrap_or(true);
                self.launched = Some(launched);
                self.io.respond(request, Ok(json!({})))
            }
            Err(message) => {
                self.io.respond(request, Err(message))?;
                self.io.event("terminated", json!({}))
            }
        }
    }

    /// Collects, compiles and starts the script. Diagnostics go to standard error.
    fn prepare(&mut self, args: &Json) -> Result<Launched, String> {
        let Some(program_path) = arg_str(args, "program") else {
            return Err(self.msg("dap-launch-needs-program"));
        };
        // `yomi.toml` gives the default root and the lint levels (section 6.22.6). The first launch decides it.
        if crate::project::current().is_none() {
            match crate::project::load_for(
                self.loc,
                None,
                Some(Path::new(program_path)),
                &mut io::stderr().lock(),
            ) {
                Ok(Some(project)) => {
                    match crate::deps::resolve(&project, &crate::deps::Options::for_tools()) {
                        Ok(loaded) => crate::deps::set_current(loaded),
                        Err(problems) => {
                            for p in &problems {
                                eprintln!("{}", crate::project::problem_line(self.loc, p));
                            }
                            return Err(self.msg("dap-launch-failed"));
                        }
                    }
                    crate::project::set_current(project)
                }
                Ok(None) => {}
                Err(_) => return Err(self.msg("dap-launch-failed")),
            }
        }
        let given_root = arg_str(args, "root").map(Path::new);
        if let Some(root) = given_root
            && crate::project::is_drive_top(root)
        {
            let mut args = lingokit::FluentArgs::new();
            args.set("path", root.display().to_string());
            let text = self.loc.fmt("root-drive-top", Some(&args));
            eprintln!("{}", crate::diag::error_line(self.loc, "yomi", &text));
            return Err(self.msg("dap-launch-failed"));
        }
        let root = given_root.or_else(|| crate::project::current().map(|p| p.root.as_path()));
        let (files, entry) = match modules::collect(Path::new(program_path), root) {
            Ok(found) => found,
            Err(errors) => {
                for e in &errors {
                    eprintln!("{}", texts::collect_error_line(self.loc, program_path, e));
                }
                return Err(self.msg("dap-launch-failed"));
            }
        };
        let start = modules::start_label(&files, entry, arg_str(args, "start").map(str::to_string));
        let reg = Arc::new(session::registry());
        let Some(program) = session::compile_files(
            self.loc,
            &reg,
            &files,
            &start,
            true,
            &mut io::stderr().lock(),
        ) else {
            return Err(self.msg("dap-launch-failed"));
        };
        let program = Arc::new(program);
        let seed = args["seed"].as_u64().unwrap_or_else(session::time_seed);
        let start_args: Vec<String> = match &args["args"] {
            Json::Null => Vec::new(),
            Json::Array(values) => values.iter().map(Json::to_string).collect(),
            _ => return Err(self.msg("dap-launch-args-array")),
        };
        let mut vm = Vm::new_shared(
            program.clone(),
            reg.clone(),
            crate::start_args::config(crate::project::vm_config(), &start, &start_args).seed(seed),
        )
        .map_err(|e| self.describe(&files, &start, &e))?;
        crate::start_args::begin(&mut vm, &program, &start, &start_args).map_err(|kind| {
            let module = start.split_once("::").map_or("", |(m, _)| m);
            let message = crate::diag::vm_kind_message(self.loc, &kind);
            error_line(self.loc, &modules::path_of(&files, module), &message)
        })?;
        if let Some(path) = arg_str(args, "texts") {
            let table = texts::read_table(self.loc, Path::new(path))?;
            vm.set_texts(Some(table)).map_err(|issues| {
                issues
                    .iter()
                    .map(|i| texts::issue_line(self.loc, path, i))
                    .collect::<Vec<_>>()
                    .join("\n")
            })?;
        }
        let start_module = start.rsplit_once("::").map_or("", |(m, _)| m).to_string();
        let store = crate::store::open(
            self.loc,
            arg_str(args, "store").map(Path::new),
            Some(program.types()),
        )?;
        Ok(Launched {
            files,
            program,
            reg,
            vm,
            start_module,
            store,
        })
    }

    fn describe(&self, files: &[SourceFile], start: &str, e: &VmError) -> String {
        let module = start.rsplit_once("::").map_or("", |(m, _)| m);
        let file = modules::path_of(files, e.module.as_deref().unwrap_or(module));
        error_line(self.loc, &file, &vm_error_message(self.loc, e))
    }

    fn set_breakpoints(&mut self, args: &Json) -> Result<Json, String> {
        let path = arg_str(&args["source"], "path").map(shown_path);
        let requested: Vec<Json> = args["breakpoints"].as_array().cloned().unwrap_or_default();
        let module = path.as_deref().and_then(|p| {
            let l = self.launched.as_ref()?;
            l.files
                .iter()
                .find(|f| shown_path(&f.path) == p && !f.module.is_empty())
                .map(|f| f.module.clone())
        });
        let breakable = match (&module, &self.launched) {
            (Some(m), Some(l)) => Debugger::breakable_lines(&l.program, m),
            _ => Vec::new(),
        };
        let mut placed: Vec<u32> = Vec::new();
        let mut conds: Vec<(u32, Condition)> = Vec::new();
        let mut hit_conds: Vec<(u32, HitCondition, String)> = Vec::new();
        let mut logs: Vec<(u32, LogMessage)> = Vec::new();
        let mut reported = Vec::new();
        for bp in &requested {
            let line = bp["line"].as_u64().unwrap_or(0) as u32;
            let condition = bp["condition"]
                .as_str()
                .map(str::trim)
                .filter(|c| !c.is_empty());
            let parsed = condition.and_then(Condition::parse);
            let hit_text = bp["hitCondition"]
                .as_str()
                .map(str::trim)
                .filter(|c| !c.is_empty());
            let hit = hit_text.map(HitCondition::parse);
            let log = bp["logMessage"]
                .as_str()
                .filter(|m| !m.is_empty())
                .map(LogMessage::parse);
            if matches!(log, Some(None)) {
                reported.push(json!({ "verified": false, "line": line, "message": self.msg("dap-log-syntax") }));
            } else if matches!(hit, Some(None)) {
                reported.push(json!({ "verified": false, "line": line, "message": self.msg("dap-hit-condition-syntax") }));
            } else if module.is_none() {
                reported.push(json!({ "verified": false, "line": line, "message": self.msg("dap-not-a-script") }));
            } else if let Some(&at) = breakable.iter().find(|&&l| l >= line) {
                placed.push(at);
                if let Some(c) = parsed {
                    conds.push((at, c));
                }
                if let Some(Some(m)) = log {
                    logs.push((at, m));
                }
                if let Some(Some(h)) = hit {
                    let signature =
                        format!("{}\0{}", condition.unwrap_or(""), hit_text.unwrap_or(""));
                    hit_conds.push((at, h, signature));
                }
                reported.push(json!({ "verified": true, "line": at }));
            } else {
                reported.push(
                    json!({ "verified": false, "line": line, "message": self.msg("dap-no-line") }),
                );
            }
        }
        if let Some(m) = module {
            self.dbg.set_breakpoints(&m, &placed);
            self.conds.retain(|(module, _), _| *module != m);
            self.conds
                .extend(conds.into_iter().map(|(line, c)| ((m.clone(), line), c)));
            self.logs.retain(|(module, _), _| *module != m);
            self.logs
                .extend(logs.into_iter().map(|(line, l)| ((m.clone(), line), l)));
            let mut previous = std::mem::take(&mut self.hits);
            self.hits = previous.extract_if(|(module, _), _| *module != m).collect();
            for (line, h, signature) in hit_conds {
                let count = match previous.remove(&(m.clone(), line)) {
                    Some((_, old, count)) if old == signature => count,
                    _ => 0,
                };
                self.hits.insert((m.clone(), line), (h, signature, count));
            }
            if placed.is_empty() {
                self.breaks.remove(&m);
            } else {
                self.breaks.insert(m, placed);
            }
        }
        Ok(json!({ "breakpoints": reported }))
    }

    fn stop_message(&self) -> String {
        self.msg("dap-not-stopped")
    }

    fn motion(&mut self, request: &Json, motion: Motion) -> io::Result<Flow> {
        if let Stop::Failed(_) = self.stop {
            self.io.respond(request, Ok(json!({})))?;
            return self.end_failed();
        }
        if let Stop::AtStop(_) = self.stop {
            let message = self.msg("dap-answer-first");
            self.io.respond(request, Err(message))?;
            return Ok(Flow::Stay);
        }
        if !matches!(self.stop, Stop::Paused) {
            let message = self.stop_message();
            self.io.respond(request, Err(message))?;
            return Ok(Flow::Stay);
        }
        self.last_motion = motion;
        self.dbg.set_mode(motion.mode());
        let body = if request["command"] == "continue" {
            json!({ "allThreadsContinued": true })
        } else {
            json!({})
        };
        self.io.respond(request, Ok(body))?;
        self.go()
    }

    /// `stepBack` (the stop point before) and `reverseContinue` (the oldest one remembered). The script goes back to a stop
    /// point, where it waits for an answer again.
    fn step_back(&mut self, request: &Json, oldest: bool) -> io::Result<Flow> {
        let at_stop = matches!(self.stop, Stop::AtStop(_));
        if !at_stop && !matches!(self.stop, Stop::Paused | Stop::Failed(_)) {
            let message = self.stop_message();
            self.io.respond(request, Err(message))?;
            return Ok(Flow::Stay);
        }
        // At a stop point the last snapshot is the current one, which is not a place to go back to.
        let needed = if at_stop { 2 } else { 1 };
        if self.history.len() < needed {
            let message = self.msg("dap-no-previous");
            self.io.respond(request, Err(message))?;
            return Ok(Flow::Stay);
        }
        if at_stop {
            self.history.pop_back();
        }
        let mut target = self.history.pop_back().expect("長さを確かめた");
        if oldest {
            while let Some(older) = self.history.pop_back() {
                target = older;
            }
        }
        let Some(l) = self.launched.as_mut() else {
            return Ok(Flow::Stay);
        };
        if let Err(e) = l.vm.restore(&target) {
            return self.fail(&e);
        }
        self.history.push_back(target);
        self.io.respond(request, Ok(json!({})))?;
        let l = self.launched.as_ref().expect("確かめた");
        let Some(Yield::Stop {
            command,
            args,
            fiber,
            ..
        }) = l.vm.current().cloned()
        else {
            return Ok(Flow::Stay);
        };
        let thread = thread_of(fiber);
        let mut buf: Vec<u8> = Vec::new();
        cues(self.loc, &l.vm, &mut buf);
        fiber_prefix(&mut buf, fiber);
        let _ = write_stop(self.loc, &l.reg, &mut buf, false, command, &args);
        let expect = expectation(&l.reg, command, &args);
        self.last_pause = None;
        self.entry_pending = false;
        self.stop = Stop::AtStop(expect);
        self.io.output("stdout", &String::from_utf8_lossy(&buf))?;
        self.io.event(
            "stopped",
            json!({
                "reason": "step",
                "description": self.loc.fmt("dap-stop-point", None),
                "threadId": thread,
                "allThreadsStopped": true,
            }),
        )?;
        Ok(Flow::Stay)
    }

    /// Reports a runtime error. With the `error` exception filter (the default), stops there so that it can be inspected;
    /// otherwise ends the session of the script.
    fn fail(&mut self, e: &VmError) -> io::Result<Flow> {
        let Some(l) = &self.launched else {
            return Ok(Flow::Stay);
        };
        let file = modules::path_of(
            &l.files,
            e.module.as_deref().unwrap_or(l.start_module.as_str()),
        );
        let message = vm_error_message(self.loc, e);
        let text = format!("{}\n", error_line(self.loc, &file, &message));
        self.io.output("stderr", &text)?;
        if self.break_on_error && l.vm.call_stack().is_ok() {
            let thread = thread_of(l.vm.current_fiber());
            self.stop = Stop::Failed(e.clone());
            self.last_pause = None;
            self.io.event(
                "stopped",
                json!({
                    "reason": "exception",
                    "description": self.msg("dap-stopped-error"),
                    "text": message,
                    "threadId": thread,
                    "allThreadsStopped": true,
                }),
            )?;
            return Ok(Flow::Stay);
        }
        self.end_failed()
    }

    /// Ends the session of the script after a runtime error.
    fn end_failed(&mut self) -> io::Result<Flow> {
        self.stop = Stop::Idle;
        self.io.event("terminated", json!({}))?;
        self.io.event("exited", json!({ "exitCode": 1 }))?;
        Ok(Flow::Stay)
    }

    /// Runs the script until it pauses, reaches a stop point or ends, and reports it to the client.
    fn go(&mut self) -> io::Result<Flow> {
        loop {
            let Some(l) = self.launched.as_mut() else {
                return Ok(Flow::Stay);
            };
            self.stop = Stop::Idle;
            let mut hook = Hook {
                dbg: &mut self.dbg,
                rx: &self.rx,
                io: &mut self.io,
                loc: self.loc,
                breaks: &self.breaks,
                pause_requested: false,
                at_breakpoint: false,
                quit: None,
                failure: None,
            };
            let outcome = to_front(&mut l.vm, |vm| vm.run_debug(&mut hook));
            let (pause_requested, at_breakpoint, quit, failure) = (
                hook.pause_requested,
                hook.at_breakpoint,
                hook.quit.take(),
                hook.failure.take(),
            );
            if let Some(e) = failure {
                return Err(e);
            }
            if let Some(quit) = quit {
                if let Quit::Request(request) = quit {
                    self.io.respond(&request, Ok(json!({})))?;
                }
                return Ok(Flow::Quit);
            }
            let paused = matches!(outcome, Ok(DebugYield::Paused));
            let new = self.failures.new_of(l.vm.failed_fibers(), paused);
            let mut lines = crate::diag::fiber_failure_lines(self.loc, new, |module| {
                modules::path_of(&l.files, module.unwrap_or(l.start_module.as_str()))
            });
            let warned = l.vm.command_warnings();
            lines.extend((self.told).lines(self.loc, warned, |m| modules::path_of(&l.files, m)));
            for line in lines {
                self.io.output("stderr", &format!("{line}\n"))?;
            }
            match outcome {
                Err(e) => return self.fail(&e),
                Ok(DebugYield::Paused) => {
                    let frames = l.vm.call_stack().unwrap_or_default();
                    let mut at_breakpoint = at_breakpoint;
                    if at_breakpoint
                        && !pause_requested
                        && !self.entry_pending
                        && let Some(f) = frames.first()
                    {
                        let key = (f.module.clone(), f.line);
                        let mut stops = true;
                        let mut undecided = false;
                        if let Some(condition) = self.conds.get(&key) {
                            match self.check(condition) {
                                Ok(b) => stops = b,
                                Err(message) => {
                                    undecided = true;
                                    self.io.output("stderr", &format!("{message}\n"))?;
                                }
                            }
                        }
                        if stops
                            && !undecided
                            && let Some((hit, _, count)) = self.hits.get_mut(&key)
                        {
                            *count += 1;
                            stops = hit.stops_at(*count);
                        }
                        if stops && let Some(message) = self.logs.get(&key) {
                            let text = message.render(
                                &|name| self.find(name, 0).ok().flatten().map(|v| v.to_repl_text()),
                                &|name| {
                                    self.loc
                                        .fmt("dap-log-undefined", Some(&one_arg("name", name)))
                                },
                            );
                            self.io.output("console", &format!("{text}\n"))?;
                            stops = false;
                        }
                        if !stops {
                            if self.last_motion == Motion::Continue {
                                continue;
                            }
                            at_breakpoint = false;
                        }
                    }
                    if let Some(f) = frames.first() {
                        let here = (f.module.clone(), f.line, f.name.clone(), frames.len());
                        let same = !pause_requested
                            && !at_breakpoint
                            && self.last_motion != Motion::Continue
                            && self.last_pause.as_ref() == Some(&here)
                            && !self.entry_pending;
                        if same {
                            self.dbg.set_mode(self.last_motion.mode());
                            continue;
                        }
                        self.last_pause = Some(here);
                    }
                    let reason = if self.entry_pending {
                        "entry"
                    } else if pause_requested {
                        "pause"
                    } else if at_breakpoint {
                        "breakpoint"
                    } else {
                        "step"
                    };
                    self.entry_pending = false;
                    self.stop = Stop::Paused;
                    let thread = self
                        .launched
                        .as_ref()
                        .map_or(thread_of(FiberId::MAIN), |l| {
                            thread_of(l.vm.current_fiber())
                        });
                    self.io.event(
                        "stopped",
                        json!({ "reason": reason, "threadId": thread, "allThreadsStopped": true }),
                    )?;
                    return Ok(Flow::Stay);
                }
                Ok(DebugYield::Stop(y)) if l.store.handles(&l.reg, &y) => {
                    let Some(answer) = l.store.answer(&l.reg, &y) else {
                        continue;
                    };
                    match answer {
                        Ok(input) => {
                            if let Err(e) = l.vm.resume(input) {
                                return self.fail(&e);
                            }
                        }
                        Err(e) => {
                            let file = modules::path_of(&l.files, l.vm.module_name());
                            let message = crate::store::failure(self.loc, &e);
                            let text = format!("{}\n", error_line(self.loc, &file, &message));
                            self.io.output("stderr", &text)?;
                            return self.end_failed();
                        }
                    }
                }
                Ok(DebugYield::Stop(Yield::Stop {
                    command,
                    args,
                    fiber,
                    ..
                })) => {
                    let thread = thread_of(fiber);
                    let mut buf: Vec<u8> = Vec::new();
                    cues(self.loc, &l.vm, &mut buf);
                    fiber_prefix(&mut buf, fiber);
                    if clock::is_over(&l.vm) {
                        let _ = write_wait_over(self.loc, &mut buf, &args);
                        self.io.output("stdout", &String::from_utf8_lossy(&buf))?;
                        if let Err(e) = clock::resume(&mut l.vm, Input::Return(Value::Unit)) {
                            return self.fail(&e);
                        }
                        continue;
                    }
                    let _ = write_stop(self.loc, &l.reg, &mut buf, false, command, &args);
                    let expect = expectation(&l.reg, command, &args);
                    if let Ok(snapshot) = l.vm.snapshot() {
                        if self.history.len() >= crate::session::ROLLBACK_LIMIT {
                            self.history.pop_front();
                        }
                        self.history.push_back(snapshot);
                    }
                    self.entry_pending = false;
                    self.stop = Stop::AtStop(expect);
                    self.io.output("stdout", &String::from_utf8_lossy(&buf))?;
                    self.io.event(
                        "stopped",
                        json!({
                            "reason": "step",
                            "description": self.loc.fmt("dap-stop-point", None),
                            "threadId": thread,
                            "allThreadsStopped": true,
                        }),
                    )?;
                    return Ok(Flow::Stay);
                }
                Ok(DebugYield::Stop(_)) => {
                    let mut buf: Vec<u8> = Vec::new();
                    cues(self.loc, &l.vm, &mut buf);
                    let _ = writeln!(buf, "{}", self.loc.fmt("run-end", None));
                    self.stop = Stop::Idle;
                    self.io.output("stdout", &String::from_utf8_lossy(&buf))?;
                    self.io.event("terminated", json!({}))?;
                    self.io.event(
                        "exited",
                        json!({ "exitCode": i32::from(self.failures.any) }),
                    )?;
                    return Ok(Flow::Stay);
                }
                Ok(_) => return Ok(Flow::Stay),
            }
        }
    }
}

fn cues(loc: &Localizer, vm: &Vm<'static>, buf: &mut Vec<u8>) {
    let _ = write_cues(
        loc,
        buf,
        vm.package_cues::<Audio>(),
        vm.package_cues::<Image>(),
        vm.package_cues::<Screen>(),
        vm.package_cues::<yomi_std::log::Log>(),
        vm.package_cues::<yomi_std::metrics::Metrics>(),
        vm.package_cues::<yomi_std::event::Event>()
            .map(Vec::as_slice),
    );
}

/// The text for an answer that does not fit the stop point.
fn answer_error_message(loc: &Localizer, expect: &Expect, e: AnswerError) -> String {
    let count = match expect {
        Expect::Choice(ids) => ids.len() as i64,
        _ => 0,
    };
    match e {
        AnswerError::BadInt(text) => {
            loc.fmt("run-input-invalid-int", Some(&one_arg("text", &text)))
        }
        AnswerError::BadConfirm(text) => {
            loc.fmt("run-input-invalid-confirm", Some(&one_arg("text", &text)))
        }
        AnswerError::BadHost(text, reason) => {
            let mut a = one_arg("text", &text);
            a.set("reason", reason);
            loc.fmt("run-host-invalid", Some(&a))
        }
        AnswerError::UnknownEvent(text) => {
            let mut a = one_arg("name", &text);
            a.set("names", session::event_names(expect));
            loc.fmt("run-event-unknown", Some(&a))
        }
        AnswerError::BadPart(text) => loc.fmt(
            "run-ui-unknown",
            Some(&session::bad_part_args(expect, &text)),
        ),
        AnswerError::EmptyEvent => loc.fmt(
            "run-event-empty",
            Some(&one_arg("names", &session::event_names(expect))),
        ),
        AnswerError::UnknownId(text) | AnswerError::Invalid(text) => {
            let key = if text.starts_with('#') {
                "run-choose-unknown-id"
            } else {
                "run-choose-invalid"
            };
            let mut a = FluentArgs::new();
            a.set("count", count);
            a.set("id", text.trim_start_matches('#').to_string());
            loc.fmt(key, Some(&a))
        }
    }
}

/// Whether `text` is only a name (possibly with the module: `module::name`), as a watch of a variable is.
pub(crate) fn is_plain_name(text: &str) -> bool {
    text.chars().next().is_some_and(|c| !c.is_ascii_digit())
        && text.chars().all(|c| yomi_core::is_name_char(c) || c == ':')
}

/// The message for a failure to evaluate the expression `text`.
pub(crate) fn eval_failure(loc: &Localizer, e: &EvalError, text: &str) -> String {
    match e {
        EvalError::Runtime(e) | EvalError::Misuse(e) => vm_error_message(loc, e),
        _ => loc.fmt("debug-set-bad-value", Some(&one_arg("text", text))),
    }
}
