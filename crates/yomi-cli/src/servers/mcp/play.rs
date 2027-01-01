//! The play tools of the MCP server (`play_*`, `spec/host/06-cli/` 6.11): the states kept by the server, and the child
//! process (the hidden `mcp-play` subcommand) that loads a state, does one job and saves the next state.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use lingokit::Localizer;
use rmcp::schemars;
use serde::{Deserialize, Serialize};
use yomi_core::tools::clock;
use yomi_core::{Input, Program, Registry, Value, Vm, Yield};
use yomi_present::audio::Audio;
use yomi_present::image::Image;
use yomi_present::screen::Screen;

use crate::diag::vm_error_message;
use crate::modules;
use crate::servers::dap::eval_failure;
use crate::session::{
    self, Answer, AnswerError, Expect, expectation, parse_answer, resume_stop, write_cues,
    write_stop, write_wait_over,
};

/// How many states the server keeps; past it, the oldest are dropped.
pub const MAX_STATES: usize = 256;

/// A place where the script waits for an answer.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StopInfo {
    /// `choice`, `input`, `event` or `host` (a command added by `decls`)
    pub kind: String,
    /// The name of the command in the registry
    pub command: String,
    /// The stop as `yomi run` shows it (options with their stable IDs; `[host] name(args)` for the host's commands)
    pub text: String,
    /// The options of a choice (only for `choice`)
    pub choices: Option<Vec<ChoiceInfo>>,
    /// The arguments, as shown
    pub args: Vec<String>,
    /// The module of the line
    pub module: String,
    /// The label or `fn` of the line
    pub label: String,
    /// The line number
    pub line: u32,
}

/// One option of a choice.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ChoiceInfo {
    /// The number to answer with (from 1)
    pub number: usize,
    /// The text of the option
    pub text: String,
    /// The stable ID (answer with `#id`); null if the option has none
    pub id: Option<String>,
}

/// One frame of the call stack.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FrameView {
    /// The label or `fn`
    pub name: String,
    /// The module
    pub module: String,
    /// The line (for outer frames, the line of the call)
    pub line: u32,
    /// The local variables (arguments included)
    pub locals: Vec<VarView>,
}

/// A variable.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct VarView {
    /// The name
    pub name: String,
    /// The module (null for local variables and the host's variables)
    pub module: Option<String>,
    /// The value, as the REPL shows it
    pub value: String,
}

/// What the child process is asked to do (its standard input, as JSON).
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Job {
    Start {
        seed: Option<u64>,
        start: Option<String>,
        #[serde(default)]
        args: Vec<String>,
    },
    Answer {
        save: String,
        persistent: String,
        /// The copy of the memory store (base64; empty for an empty store).
        #[serde(default)]
        store: String,
        answer: String,
    },
    Inspect {
        save: String,
        persistent: String,
    },
    Eval {
        save: String,
        persistent: String,
        expr: String,
        frame: usize,
    },
    Set {
        save: String,
        persistent: String,
        #[serde(default)]
        store: String,
        name: String,
        expr: String,
        frame: usize,
    },
}

/// What the child process returns (its standard output, as JSON).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ChildResult {
    /// The request does not fit the state (an answer that does not fit, an unknown variable...). No new state.
    pub invalid: Option<String>,
    /// The next state (base64), when there is one.
    pub save: Option<String>,
    pub persistent: Option<String>,
    /// The copy of the memory store after the step (base64).
    pub store: Option<String>,
    pub output: Vec<String>,
    pub stop: Option<StopInfo>,
    pub ended: bool,
    pub error: Option<String>,
    pub stderr: String,
    pub frames: Option<Vec<FrameView>>,
    pub globals: Option<Vec<VarView>>,
    pub value: Option<String>,
    pub ty: Option<String>,
}

/// A state kept by the server.
#[derive(Debug, Clone)]
pub struct PlayState {
    pub modules: Arc<Vec<(String, String)>>,
    /// The DSL of the modules that are not in the core language (written as `name.<dsl>.yomi` in the sandbox).
    pub dsls: Arc<Vec<(String, String)>>,
    pub entry: String,
    pub decls: Option<Arc<String>>,
    pub settings: crate::project::SandboxSettings,
    pub save: Vec<u8>,
    pub persistent: Vec<u8>,
    /// The copy of the memory store that answers `store` ([`yomi_store::MemoryStore::to_bytes`]; empty for an empty
    /// store). Each state has its own, so answering an older state starts from the store as it was then.
    pub store: Vec<u8>,
}

/// The states, by ID (`p1`, `p2`, ...), dropping the oldest past [`MAX_STATES`].
#[derive(Debug, Default)]
pub struct States {
    next: u64,
    order: VecDeque<String>,
    states: HashMap<String, PlayState>,
}

impl States {
    pub fn get(&self, id: &str) -> Option<&PlayState> {
        self.states.get(id)
    }

    pub fn insert(&mut self, state: PlayState) -> String {
        self.next += 1;
        let id = format!("p{}", self.next);
        self.order.push_back(id.clone());
        self.states.insert(id.clone(), state);
        while self.order.len() > MAX_STATES {
            if let Some(old) = self.order.pop_front() {
                self.states.remove(&old);
            }
        }
        id
    }
}

pub fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    STANDARD.decode(text).ok()
}

/// The hidden `mcp-play` subcommand: reads a [`Job`] from `input` and writes a [`ChildResult`] to `out`.
pub fn run_child<O: Write>(
    loc: &Localizer,
    file: &Path,
    root: Option<&Path>,
    decls: Option<&Path>,
    input: &str,
    out: &mut O,
) -> i32 {
    let result = child(loc, file, root, decls, input);
    match serde_json::to_string(&result) {
        Ok(text) => {
            let _ = writeln!(out, "{text}");
            0
        }
        Err(_) => 1,
    }
}

fn child(
    loc: &Localizer,
    file: &Path,
    root: Option<&Path>,
    decls: Option<&Path>,
    input: &str,
) -> ChildResult {
    let mut r = ChildResult::default();
    let job: Job = match serde_json::from_str(input) {
        Ok(j) => j,
        Err(e) => {
            r.error = Some(e.to_string());
            return r;
        }
    };
    let reg = match crate::commands::decls::runnable_registry_for(loc, decls) {
        Ok(reg) => Arc::new(reg),
        Err(line) => {
            r.error = Some(line);
            return r;
        }
    };
    let (files, entry) = match modules::collect(file, root) {
        Ok(found) => found,
        Err(errors) => {
            let name = crate::modules::shown(file);
            r.error = Some(
                errors
                    .iter()
                    .map(|e| crate::commands::texts::collect_error_line(loc, &name, e))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            return r;
        }
    };
    let start = match &job {
        Job::Start { start, .. } => modules::start_label(&files, entry, start.clone()),
        _ => modules::start_label(&files, entry, None),
    };
    let mut diags = Vec::new();
    let program = session::compile_files(loc, &reg, &files, &start, true, &mut diags);
    r.stderr = String::from_utf8_lossy(&diags).into_owned();
    let Some(program) = program else {
        r.error = Some(r.stderr.clone());
        return r;
    };
    let program = Arc::new(program);
    let store = match &job {
        Job::Answer { store, .. } | Job::Set { store, .. } if !store.is_empty() => {
            match decode(store).and_then(|b| yomi_store::MemoryStore::from_bytes(&b)) {
                Some(s) => s,
                None => {
                    r.error = Some("bad store".into());
                    return r;
                }
            }
        }
        _ => yomi_store::MemoryStore::new(),
    };
    let play = Play {
        loc,
        reg: &reg,
        builtin: session::registry(),
        store: std::cell::RefCell::new(yomi_store::StoreHost::new(store)),
    };
    match job {
        Job::Start { seed, args, .. } => {
            let cfg = crate::start_args::config(crate::project::vm_config(), &start, &args)
                .seed(seed.unwrap_or_else(session::time_seed));
            match Vm::new_shared(program.clone(), reg.clone(), cfg) {
                Ok(mut vm) => {
                    if let Err(kind) = crate::start_args::begin(&mut vm, &program, &start, &args) {
                        r.error = Some(crate::diag::vm_kind_message(loc, &kind));
                        return r;
                    }
                    let y = vm.run();
                    play.advance(&mut vm, y, &mut r);
                }
                Err(e) => r.error = Some(vm_error_message(loc, &e)),
            }
        }
        Job::Answer {
            save,
            persistent,
            answer,
            ..
        } => {
            let Some(mut vm) = play.load(&program, &save, &persistent, &mut r) else {
                return r;
            };
            match play.answer_value(&vm, &answer) {
                Ok(value) => {
                    let y = vm.resume(Input::Return(value)).and_then(|()| vm.run());
                    play.advance(&mut vm, y, &mut r);
                }
                Err(message) => r.invalid = Some(message),
            }
        }
        Job::Inspect { save, persistent } => {
            let Some(vm) = play.load(&program, &save, &persistent, &mut r) else {
                return r;
            };
            r.stop = play.stop_info(&vm);
            let stack = vm.call_stack().unwrap_or_default();
            let mut frames = Vec::new();
            for (i, f) in stack.iter().enumerate() {
                let locals = vm
                    .frame_variables(i)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|v| VarView {
                        name: v.name,
                        module: None,
                        value: v.value.to_repl_text(),
                    })
                    .collect();
                frames.push(FrameView {
                    name: f.name.clone(),
                    module: f.module.clone(),
                    line: f.line,
                    locals,
                });
            }
            r.frames = Some(frames);
            r.globals = Some(
                vm.variables()
                    .into_iter()
                    .filter(|v| !v.local)
                    .map(|v| VarView {
                        name: v.name,
                        module: v.module,
                        value: v.value.to_repl_text(),
                    })
                    .collect(),
            );
        }
        Job::Eval {
            save,
            persistent,
            expr,
            frame,
        } => {
            let Some(vm) = play.load(&program, &save, &persistent, &mut r) else {
                return r;
            };
            if !play.frame_exists(&vm, frame, &mut r) {
                return r;
            }
            match vm.evaluate(frame, expr.trim()) {
                Ok(e) => {
                    r.value = Some(e.value.to_repl_text());
                    r.ty = Some(e.ty.name());
                }
                Err(e) => r.error = Some(eval_failure(loc, &e, &expr)),
            }
        }
        Job::Set {
            save,
            persistent,
            name,
            expr,
            frame,
            ..
        } => {
            let Some(mut vm) = play.load(&program, &save, &persistent, &mut r) else {
                return r;
            };
            if !play.frame_exists(&vm, frame, &mut r) {
                return r;
            }
            if let Err(message) = play.set(&mut vm, &program, frame, &name, &expr, &mut r) {
                r.invalid = Some(message);
                return r;
            }
            r.stop = play.stop_info(&vm);
            play.keep(&vm, &mut r);
        }
    }
    r
}

struct Play<'a> {
    loc: &'a Localizer,
    reg: &'a Arc<Registry>,
    /// The built-in registry: commands not in it are the host's commands of `decls`.
    builtin: Registry,
    store: std::cell::RefCell<yomi_store::StoreHost<yomi_store::MemoryStore>>,
}

impl Play<'_> {
    fn load(
        &self,
        program: &Arc<Program>,
        save: &str,
        persistent: &str,
        r: &mut ChildResult,
    ) -> Option<Vm<'static>> {
        let (Some(save), Some(persistent)) = (decode(save), decode(persistent)) else {
            r.error = Some("bad base64".into());
            return None;
        };
        let cfg = crate::project::vm_config().persistent_data(persistent);
        match Vm::load_shared(program.clone(), self.reg.clone(), cfg, &save) {
            Ok((vm, _)) => Some(vm),
            Err(e) => {
                r.error = Some(e.to_string());
                None
            }
        }
    }

    fn frame_exists(&self, vm: &Vm<'static>, frame: usize, r: &mut ChildResult) -> bool {
        let count = vm.call_stack().map_or(0, |s| s.len());
        if frame >= count {
            let mut args = lingokit::FluentArgs::new();
            args.set("frame", frame as i64);
            args.set("max", count.saturating_sub(1) as i64);
            r.invalid = Some(self.loc.fmt("debug-frame-range", Some(&args)));
            return false;
        }
        true
    }

    fn is_host(&self, name: &str) -> bool {
        self.builtin.command_id(name).is_none()
    }

    /// Runs on from `y`, going past the stops that need no answer, until a stop that needs one or the end.
    fn advance(
        &self,
        vm: &mut Vm<'static>,
        mut y: Result<Yield, yomi_core::VmError>,
        r: &mut ChildResult,
    ) {
        let mut out = Vec::new();
        let mut told = crate::diag::ToldWarnings::default();
        loop {
            let mut lines =
                crate::diag::fiber_failure_lines(self.loc, vm.failed_fibers(), |module| {
                    module.unwrap_or_default().to_string()
                });
            lines.extend(told.lines(self.loc, vm.command_warnings(), str::to_string));
            for line in lines {
                r.stderr.push_str(&line);
                r.stderr.push('\n');
            }
            let _ = write_cues(
                self.loc,
                &mut out,
                vm.package_cues::<Audio>(),
                vm.package_cues::<Image>(),
                vm.package_cues::<Screen>(),
                vm.package_cues::<yomi_std::log::Log>(),
                vm.package_cues::<yomi_std::metrics::Metrics>(),
                vm.package_cues::<yomi_std::event::Event>()
                    .map(Vec::as_slice),
            );
            if y.is_ok()
                && let Some(front) = clock::front(vm)
            {
                y = Ok(front);
            }
            let stop = match &y {
                Err(e) => {
                    r.error = Some(vm_error_message(self.loc, e));
                    break;
                }
                Ok(Yield::Stop { command, args, .. }) => (*command, args.clone()),
                Ok(_) => {
                    r.ended = true;
                    break;
                }
            };
            let (command, args) = stop;
            if crate::store::is_command(&self.reg.command(command).name) {
                let answered = match &y {
                    Ok(stop) => self.store.borrow_mut().answer(self.reg, stop),
                    Err(_) => None,
                };
                match answered {
                    Some(Ok(input)) => {
                        y = vm.resume(input).and_then(|()| vm.run());
                        continue;
                    }
                    Some(Err(e)) => {
                        r.error = Some(crate::store::failure(self.loc, &e));
                        break;
                    }
                    None => break,
                }
            }
            if self.is_host(&self.reg.command(command).name) {
                break;
            }
            if clock::is_over(vm) {
                let _ = write_wait_over(self.loc, &mut out, &args);
                y = clock::resume(vm, Input::Return(Value::Unit)).and_then(|()| vm.run());
                continue;
            }
            let expect = expectation(self.reg, command, &args);
            let answer = match &expect {
                Expect::Next => Value::Unit,
                Expect::Frame => yomi_core::IntoValue::into_value(yomi_sketch::frame::Tick::idle(
                    yomi_sketch::TOOL_FRAME_SECONDS,
                )),
                _ => break,
            };
            let _ = write_stop(self.loc, self.reg, &mut out, true, command, &args);
            y = resume_stop(vm, &expect, answer).and_then(|()| vm.run());
        }
        r.output = String::from_utf8_lossy(&out)
            .lines()
            .map(str::to_string)
            .collect();
        if r.error.is_none() && !r.ended {
            r.stop = self.stop_info(vm);
            self.keep(vm, r);
        }
    }

    /// Puts the state of `vm` (save and persistent data) into the result.
    fn keep(&self, vm: &Vm<'static>, r: &mut ChildResult) {
        match vm.save() {
            Ok(bytes) => {
                let persistent = match vm.save_persistent() {
                    Ok(p) => p,
                    Err(e) => {
                        r.error = Some(vm_error_message(self.loc, &e));
                        return;
                    }
                };
                r.save = Some(encode(&bytes));
                r.persistent = Some(encode(&persistent));
                r.store = Some(encode(&self.store.borrow().store().to_bytes()));
            }
            Err(e) => r.error = Some(vm_error_message(self.loc, &e)),
        }
    }

    fn stop_info(&self, vm: &Vm<'static>) -> Option<StopInfo> {
        let Some(Yield::Stop { command, args, .. }) = vm.current() else {
            return None;
        };
        let name = self.reg.command(*command).name.clone();
        let shown: Vec<String> = args.iter().map(Value::to_text).collect();
        let (kind, text, choices) = if self.is_host(&name) {
            ("host", format!("[host] {name}({})", shown.join(", ")), None)
        } else {
            let mut buf = Vec::new();
            let _ = write_stop(self.loc, self.reg, &mut buf, true, *command, args);
            let text = String::from_utf8_lossy(&buf).trim_end().to_string();
            match expectation(self.reg, *command, args) {
                Expect::Choice(ids) => {
                    let items = match args.first() {
                        Some(Value::List(items)) => items.iter().map(|v| v.to_text()).collect(),
                        _ => Vec::new(),
                    };
                    let choices = ids
                        .into_iter()
                        .zip(items)
                        .enumerate()
                        .map(|(i, (id, text))| ChoiceInfo {
                            number: i + 1,
                            text,
                            id,
                        })
                        .collect();
                    ("choice", text, Some(choices))
                }
                Expect::Event { .. } => ("event", text, None),
                _ => ("input", text, None),
            }
        };
        let line = vm
            .call_stack()
            .ok()
            .and_then(|s| s.first().map(|f| f.line))
            .unwrap_or(0);
        Some(StopInfo {
            kind: kind.into(),
            command: name,
            text,
            choices,
            args: shown,
            module: vm.module_name().to_string(),
            label: vm.label_name().to_string(),
            line,
        })
    }

    /// Reads an answer to the current stop (6.3.2 for the built-in stops, JSON of the return type for the host's commands).
    fn answer_value(&self, vm: &Vm<'static>, answer: &str) -> Result<Value, String> {
        let Some(Yield::Stop { command, args, .. }) = vm.current() else {
            return Err(self.loc.fmt("mcp-error-play-not-stopped", None));
        };
        let decl = self.reg.command(*command);
        let bad = |reason: String| {
            let mut a = lingokit::FluentArgs::new();
            a.set("answer", answer.to_string());
            a.set(
                "reason",
                if reason.is_empty() {
                    "none".to_string()
                } else {
                    reason
                },
            );
            self.loc.fmt("mcp-error-play-answer", Some(&a))
        };
        if self.is_host(&decl.name) {
            return self
                .reg
                .value_from_json(&decl.ret, answer)
                .map_err(|e| bad(crate::diag::decl_error_message(self.loc, &e)));
        }
        let expect = expectation(self.reg, *command, args);
        match parse_answer(&expect, answer) {
            Ok(Answer::Pick(i)) => Ok(Value::Int(i as i64)),
            Ok(Answer::Return(v)) => Ok(v),
            Ok(_) => Err(bad(String::new())),
            Err(e) => Err(bad(match e {
                AnswerError::BadInt(t)
                | AnswerError::BadConfirm(t)
                | AnswerError::Invalid(t)
                | AnswerError::UnknownId(t)
                | AnswerError::UnknownEvent(t)
                | AnswerError::BadPart(t) => t,
                AnswerError::EmptyEvent => String::new(),
                AnswerError::BadHost(t, _) => t,
            })),
        }
    }

    /// Writes the value of `expr` to the variable `name` (a local variable of `frame` first, then a module variable).
    fn set(
        &self,
        vm: &mut Vm<'static>,
        program: &Program,
        frame: usize,
        name: &str,
        expr: &str,
        r: &mut ChildResult,
    ) -> Result<(), String> {
        let unknown = || {
            self.loc
                .fmt("debug-var-unknown", Some(&session::one_arg("name", name)))
        };
        let local = vm
            .frame_variables(frame)
            .ok()
            .and_then(|vs| vs.into_iter().find(|v| v.name == name));
        let (current, module) = match local {
            Some(v) => (v.value, None),
            None => {
                let found = vm.variables().into_iter().find(|v| {
                    !v.local
                        && (v.name == name
                            || v.module
                                .as_deref()
                                .is_some_and(|m| format!("{m}::{}", v.name) == name))
                });
                let v = found.ok_or_else(unknown)?;
                let module = v.module.clone().unwrap_or_default();
                if !program.module_names().any(|m| m == module) {
                    return Err(self.loc.fmt("debug-set-host", None));
                }
                (v.value, Some((module, v.name)))
            }
        };
        let evaluated = vm
            .evaluate(frame, expr.trim())
            .map_err(|e| eval_failure(self.loc, &e, expr))?;
        let value = match (&current, evaluated.value) {
            (Value::Float(_), Value::Int(i)) => Value::Float(i as f64),
            (Value::Fixed(_), Value::Int(i)) => {
                yomi_core::Fixed::from_int(i).map_or(Value::Int(i), Value::Fixed)
            }
            (Value::Fixed(_), Value::Float(x)) => {
                yomi_core::Fixed::from_f64(x).map_or(Value::Float(x), Value::Fixed)
            }
            (_, v) => v,
        };
        let written = match &module {
            None => vm.set_frame_variable(frame, name, value.clone()),
            Some((m, n)) => vm.set_module_variable(m, n, value.clone()),
        };
        written.map_err(|e| vm_error_message(self.loc, &e))?;
        r.value = Some(value.to_repl_text());
        r.ty = Some(evaluated.ty.name());
        Ok(())
    }
}
