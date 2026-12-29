//! The kinds of answers awaited at stop points (`Expect`), and interpreting one line of input.

use super::*;
use yomi_core::IntoValue;
use yomi_core::tools::debug::DebugYield;
use yomi_std::event::Outcome;

/// The name of the stop command that waits for a number of seconds (`flow` of `yomi-std`).
pub(super) const WAIT: &str = "flow::wait";

/// The name of the stop command that waits for input (`flow` of `yomi-std`).
pub(super) const WAIT_INPUT: &str = "flow::wait_input";

/// The name of the stop command that asks for string input (`input` of `yomi-std`).
pub(super) const INPUT_TEXT: &str = "input::text";

/// The name of the stop command that asks for integer input (`input` of `yomi-std`).
pub(super) const INPUT_INT: &str = "input::integer";

/// The name of the stop command that asks yes or no (`input` of `yomi-std`).
pub(super) const INPUT_CONFIRM: &str = "input::confirm";

/// The name of the stop command that waits for an event (`event` of `yomi-std`).
pub(super) const EVENT_WAIT: &str = "event::wait";

/// The name of the stop command that sets the size of a sketch's canvas (`frame` of `yomi-sketch`).
pub(super) const FRAME_SIZE: &str = "frame::size";

/// The name of the stop command that draws a frame of a sketch (`frame` of `yomi-sketch`).
pub(super) const FRAME_NEXT: &str = "frame::next";

/// The name of the stop command that waits for the next frame without drawing (`frame` of `yomi-sketch`).
pub(super) const FRAME_TICK: &str = "frame::tick";

/// The name of the stop command that shows a tree of parts (`ui` of `yomi-ui`).
pub(super) const UI_SHOW: &str = "ui::show";

/// The name of the stop command that shows a tree of parts for a frame (`ui` of `yomi-ui`).
pub(super) const UI_FRAME: &str = "ui::frame";

/// A part of a shown tree (`ui::show`, `ui::frame`) that a person can press or change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScreenPart {
    id: String,
    kind: ScreenPartKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ScreenPartKind {
    Press,
    Check { on: bool },
    Slider,
    Choice { options: usize },
    Text { lines: bool },
    Date,
    Color,
    Canvas { keys: Vec<String> },
}

/// The parts that a shown tree can be answered with.
fn screen_parts(args: &[Value]) -> Vec<ScreenPart> {
    use yomi_ui::Kind;
    let Some(tree) = yomi_ui::shown(args) else {
        return Vec::new();
    };
    let parts = tree.operable().into_iter().filter_map(|n| {
        let kind = match &n.kind {
            Kind::Check(on, _) => ScreenPartKind::Check { on: *on },
            Kind::Slider(..) => ScreenPartKind::Slider,
            Kind::TextInput(..) => ScreenPartKind::Text { lines: false },
            Kind::TextArea(..) => ScreenPartKind::Text { lines: true },
            Kind::Calendar(..) | Kind::DatePicker(..) => ScreenPartKind::Date,
            Kind::ColorPicker(..) => ScreenPartKind::Color,
            Kind::Canvas(_, keys) => ScreenPartKind::Canvas { keys: keys.clone() },
            kind => match kind.choices() {
                Some((options, _)) => ScreenPartKind::Choice {
                    options: options.len(),
                },
                None => ScreenPartKind::Press,
            },
        };
        Some(ScreenPart {
            id: n.id.clone()?,
            kind,
        })
    });
    parts.collect()
}

/// `id` for a part to press or a check (its other state), and `id value` for the others. An id can have spaces.
fn screen_answer(parts: &[ScreenPart], line: &str) -> Option<yomi_ui::Event> {
    use yomi_ui::Event;
    let bare = line.trim();
    if let Some(p) = parts.iter().find(|p| p.id == bare && !p.is_text(line)) {
        return match p.kind {
            ScreenPartKind::Press => Some(Event::Pressed(p.id.clone())),
            ScreenPartKind::Check { on } => {
                Some(Event::Changed(p.id.clone(), if on { 0.0 } else { 1.0 }))
            }
            ScreenPartKind::Text { lines: false } => Some(Event::Pressed(p.id.clone())),
            _ => None,
        };
    }
    // The longest id, when one begins with another
    let given = parts.iter().filter_map(|p| {
        let rest = line.trim_start().strip_prefix(p.id.as_str())?;
        rest.starts_with(char::is_whitespace).then_some((p, rest))
    });
    let (part, rest) = given.max_by_key(|(p, _)| p.id.len())?;
    let id = part.id.clone();
    let number = |s: &str| s.parse().ok().filter(|v: &f64| v.is_finite());
    match &part.kind {
        ScreenPartKind::Press => None,
        ScreenPartKind::Slider => Some(Event::Changed(id, number(rest.trim())?)),
        ScreenPartKind::Check { .. } => number(rest.trim())
            .filter(|v| *v == 0.0 || *v == 1.0)
            .map(|v| Event::Changed(id, v)),
        ScreenPartKind::Choice { options } => number(rest.trim())
            .filter(|v| v.fract() == 0.0 && (0.0..*options as f64).contains(v))
            .map(|v| Event::Changed(id, v)),
        ScreenPartKind::Text { lines } => {
            let text: String = rest.chars().skip(1).collect();
            let text = if *lines { unescaped(&text) } else { text };
            Some(Event::Edited(id, text))
        }
        ScreenPartKind::Date => {
            let mut numbers = rest.trim().splitn(3, '-').map(|s| s.parse().ok());
            let (year, month, day) = (numbers.next()??, numbers.next()??, numbers.next()??);
            Some(Event::Dated(
                id,
                yomi_std::time::Date::new(year, month, day)?,
            ))
        }
        ScreenPartKind::Color => {
            let c = yomi_std::color::Color::from_hex(rest.trim())?;
            Some(Event::Colored(id, c))
        }
        ScreenPartKind::Canvas { keys } if keys.iter().any(|k| k == rest.trim()) => {
            Some(Event::Key(id, rest.trim().to_string()))
        }
        ScreenPartKind::Canvas { .. } => {
            let words: Vec<&str> = rest.split_whitespace().collect();
            let (touch, at) = match words[..] {
                ["move", x, y] => (yomi_ui::Touch::Move, (x, y)),
                ["up", x, y] => (yomi_ui::Touch::Up, (x, y)),
                ["down", x, y] | [x, y] => (yomi_ui::Touch::Down, (x, y)),
                _ => return None,
            };
            let at = yomi_sketch::gfx::Point {
                x: number(at.0)?,
                y: number(at.1)?,
            };
            Some(Event::Touched(id, touch, at))
        }
    }
}

impl ScreenPart {
    /// Whether the line writes in this text: an id with a space after it writes an empty text.
    fn is_text(&self, line: &str) -> bool {
        matches!(self.kind, ScreenPartKind::Text { .. }) && line.trim_start().len() > self.id.len()
    }
}

/// The text of a line where `\n` is a line break and `\\` a backslash.
fn unescaped(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (c, chars.as_str().chars().next()) {
            ('\\', Some(next @ ('n' | '\\'))) => {
                chars.next();
                out.push(if next == 'n' { '\n' } else { next });
            }
            _ => out.push(c),
        }
    }
    out
}

/// The line that gives the event ([`screen_answer`]).
pub(crate) fn event_line(event: yomi_ui::Event) -> String {
    use yomi_ui::{Event, Touch};
    match event {
        Event::Pressed(id) => id,
        Event::Changed(id, value) => format!("{id} {value}"),
        // A line has no line break, so only a text of many lines has something to escape
        Event::Edited(id, text) if text.contains('\n') => {
            let text = text.replace('\\', "\\\\").replace('\n', "\\n");
            format!("{id} {text}")
        }
        Event::Edited(id, text) => format!("{id} {text}"),
        Event::Dated(id, d) => format!("{id} {}", super::output::date_text(&d)),
        Event::Colored(id, c) => format!("{id} {}", c.to_hex()),
        Event::Touched(id, touch, at) => {
            let touch = match touch {
                Touch::Down => "",
                Touch::Move => "move ",
                Touch::Up => "up ",
            };
            format!("{id} {touch}{} {}", at.x, at.y)
        }
        Event::Key(id, key) => format!("{id} {key}"),
        Event::Dismissed => String::new(),
    }
}

/// The line for going back at a `ui::frame`, where an empty line is a frame without input.
const GO_BACK: &str = "Escape";

/// The line that answers a `ui::frame` with the events of a frame. A line gives one event, so the others are left out.
pub(crate) fn frame_line(events: Vec<yomi_ui::Event>) -> String {
    match events.into_iter().next() {
        Some(yomi_ui::Event::Dismissed) => GO_BACK.to_string(),
        Some(e) => event_line(e),
        None => String::new(),
    }
}

/// The arguments of the message for an answer that no part of a shown tree gives.
pub(crate) fn bad_part_args(expect: &Expect, text: &str) -> FluentArgs<'static> {
    let mut args = one_arg("text", text);
    let ids = match expect {
        Expect::Screen { parts, .. } => parts.iter().map(|p| p.id.as_str()).collect(),
        _ => Vec::new(),
    };
    args.set("ids", ids.join(", "));
    args
}

/// What kind of input a stop point waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Expect {
    /// Bodies and the like. Enter goes to the next.
    Next,
    /// A choice. The stable IDs of the options (in list order; `None` for options without one; the length is the number of
    /// options).
    Choice(Vec<Option<String>>),
    /// A string. An empty line (and EOF) gives the default.
    Text(String),
    /// An integer. An empty line (and EOF) gives the default.
    Int(i64),
    /// Yes or no. An empty line (and EOF) means "yes".
    Confirm,
    /// An event. `names` are the events waited for; with a time limit (`timed`), an empty line (and EOF) means that it ran out.
    Event { names: Vec<String>, timed: bool },
    /// A frame of a sketch (`frame::next`, `frame::tick`). Enter goes to the next frame, one 60th of a second later; EOF ends the run.
    Frame,
    /// A tree of parts: the parts to press or change. At `ui::show` an empty line goes back (`Dismissed`). With
    /// `every_frame` (`ui::frame`) it goes to the next frame, `Escape` goes back and EOF ends the run.
    Screen {
        parts: Vec<ScreenPart>,
        every_frame: bool,
    },
    /// A stop command of the host, added from a declaration file. Its value is typed as JSON, unless it returns `()` (then
    /// Enter goes on, as at a body).
    Host { command: CommandId, unit: bool },
}

impl Expect {
    /// Whether the answer is a frame, which takes [`yomi_sketch::TOOL_FRAME_SECONDS`].
    pub(crate) fn is_frame(&self) -> bool {
        matches!(
            self,
            Expect::Frame
                | Expect::Screen {
                    every_frame: true,
                    ..
                }
        )
    }
}

/// Reads the answer typed at a host's command as a value of its return type.
pub(crate) fn host_value(
    loc: &Localizer,
    reg: &Registry,
    expect: &Expect,
    text: &str,
) -> Result<Value, AnswerError> {
    let Expect::Host { command, .. } = expect else {
        return Err(AnswerError::BadHost(text.to_string(), String::new()));
    };
    reg.value_from_json(&reg.command(*command).ret, text)
        .map_err(|e| {
            let reason = format!(": {}", crate::diag::decl_error_message(loc, &e));
            AnswerError::BadHost(text.to_string(), reason)
        })
}

/// The built-in registry, for telling host commands apart (kept by [`remember_builtin`] when the registry to run is built,
/// so it is not built twice).
static BUILTIN: std::sync::OnceLock<Registry> = std::sync::OnceLock::new();

/// Keeps a copy of the built-in registry (before a declaration file adds to it), unless one is kept already.
pub(crate) fn remember_builtin(reg: &Registry) {
    BUILTIN.get_or_init(|| reg.clone());
}

/// Whether a command is not in the built-in registry (a host's command added from a declaration file).
pub(crate) fn is_host_command(reg: &Registry, command: CommandId) -> bool {
    BUILTIN
        .get_or_init(registry)
        .command_id(&reg.command(command).name)
        .is_none()
}

/// Takes the stable ID of the `i`-th option from the arguments of a choice stop point (the list of option IDs).
pub(super) fn choice_id(ids: &Value, i: usize) -> Option<String> {
    match ids {
        Value::List(l) => match l.get(i) {
            Some(Value::Option(o)) => o.get().and_then(Value::as_str).map(str::to_string),
            _ => None,
        },
        _ => None,
    }
}

/// The interpreted result of one line of answer at a stop point.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Answer {
    /// Go on (an empty line at a body or wait).
    Advance,
    /// An option number (0-based) was chosen.
    Pick(usize),
    /// The value of `input.*`.
    Return(Value),
    /// The input ended where there is no answer to fall back on (an event wait without a time limit).
    EndOfInput,
    /// A line starting with `:` (an interactive command).
    Command,
    /// The JSON of a value, for a host's command (read with the command's return type).
    Json(String),
    /// Input that is not an answer (at a body or wait, neither an empty line nor a line starting with `:`).
    Other,
}

/// Input that was not an answer (holds the input string).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum AnswerError {
    /// Not an integer.
    BadInt(String),
    /// Not yes or no.
    BadConfirm(String),
    /// The answer to a choice is out of range, not a number, or an empty line.
    Invalid(String),
    /// An ID not in the list of options (still with `#`).
    UnknownId(String),
    /// The first word is not one of the events waited for.
    UnknownEvent(String),
    /// Not an answer of a part of the shown tree.
    BadPart(String),
    /// An empty line at an event wait without a time limit.
    EmptyEvent,
    /// Not a value of the return type of a host's command (the input and why).
    BadHost(String, String),
}

/// Interprets one line at a stop point (without the newline) as an answer (section 6.3.2 of `spec/host/06-cli/`).
pub(crate) fn parse_answer(expect: &Expect, raw: &str) -> Result<Answer, AnswerError> {
    let line = raw.trim();
    // Lines starting with `:` are interactive commands at any stop point
    if line.starts_with(':') {
        return Ok(Answer::Command);
    }
    match expect {
        Expect::Text(default) => Ok(Answer::Return(Value::Str(if raw.is_empty() {
            default.clone().into()
        } else {
            raw.to_string().into()
        }))),
        Expect::Int(default) => {
            if line.is_empty() {
                return Ok(Answer::Return(Value::Int(*default)));
            }
            line.parse::<i64>()
                .map(|n| Answer::Return(Value::Int(n)))
                .map_err(|_| AnswerError::BadInt(line.to_string()))
        }
        Expect::Confirm => match line.to_lowercase().as_str() {
            "" | "y" | "yes" | "はい" => Ok(Answer::Return(Value::Bool(true))),
            "n" | "no" | "いいえ" => Ok(Answer::Return(Value::Bool(false))),
            _ => Err(AnswerError::BadConfirm(line.to_string())),
        },
        Expect::Choice(ids) => {
            // Answer with a number or the stable ID of an option (with `#`)
            match line.strip_prefix('#') {
                Some(id) => ids
                    .iter()
                    .position(|i| i.as_deref() == Some(id))
                    .map(Answer::Pick)
                    .ok_or_else(|| AnswerError::UnknownId(line.to_string())),
                None => match line.parse::<usize>() {
                    Ok(n) if (1..=ids.len()).contains(&n) => Ok(Answer::Pick(n - 1)),
                    _ => Err(AnswerError::Invalid(line.to_string())),
                },
            }
        }
        Expect::Event { names, timed } => {
            if raw.is_empty() {
                return if *timed {
                    Ok(Answer::Return(Outcome::TimedOut.into_value()))
                } else {
                    Err(AnswerError::EmptyEvent)
                };
            }
            // The first word is the name; the rest after the first whitespace is the data (kept as it is)
            let (name, data) = raw.split_once(char::is_whitespace).unwrap_or((raw, ""));
            if names.iter().any(|n| n == name) {
                Ok(Answer::Return(
                    Outcome::Arrived(name.to_string(), data.to_string()).into_value(),
                ))
            } else {
                Err(AnswerError::UnknownEvent(name.to_string()))
            }
        }
        Expect::Screen { parts, every_frame } => {
            use yomi_ui::{Event, Tick};
            let event = match line {
                "" if *every_frame => return Ok(Answer::Return(Tick::idle(None).into_value())),
                "" => Some(Event::Dismissed),
                _ => screen_answer(parts, raw)
                    .or_else(|| (*every_frame && line == GO_BACK).then_some(Event::Dismissed)),
            };
            let event = event.ok_or_else(|| AnswerError::BadPart(line.to_string()))?;
            Ok(Answer::Return(if *every_frame {
                Tick::idle(Some(event)).into_value()
            } else {
                event.into_value()
            }))
        }
        Expect::Host { unit: true, .. } | Expect::Next if line.is_empty() => Ok(Answer::Advance),
        Expect::Host { unit: false, .. } if line.is_empty() => {
            Err(AnswerError::BadHost(String::new(), String::new()))
        }
        Expect::Host { unit: false, .. } => Ok(Answer::Json(line.to_string())),
        Expect::Frame if line.is_empty() => Ok(Answer::Return(
            yomi_sketch::frame::Tick::idle(yomi_sketch::TOOL_FRAME_SECONDS).into_value(),
        )),
        Expect::Next | Expect::Frame | Expect::Host { unit: true, .. } => Ok(Answer::Other),
    }
}

/// The names of the events waited for, joined for messages (empty if the stop point is not an event wait).
pub(crate) fn event_names(expect: &Expect) -> String {
    match expect {
        Expect::Event { names, .. } => names.join(", "),
        _ => String::new(),
    }
}

/// The default answer at the end of standard input (EOF).
pub(crate) fn eof_answer(expect: &Expect) -> Answer {
    match expect {
        Expect::Choice(_) => Answer::Pick(0),
        Expect::Next | Expect::Host { unit: true, .. } => Answer::Advance,
        Expect::Host { unit: false, .. } => Answer::EndOfInput,
        Expect::Text(default) => Answer::Return(Value::Str(default.clone().into())),
        Expect::Int(default) => Answer::Return(Value::Int(*default)),
        Expect::Confirm => Answer::Return(Value::Bool(true)),
        Expect::Event { timed: true, .. } => Answer::Return(Outcome::TimedOut.into_value()),
        Expect::Event { timed: false, .. } | Expect::Frame | Expect::Screen { .. } => {
            Answer::EndOfInput
        }
    }
}

/// The kind of input a stop point waits for.
pub(crate) fn expectation(reg: &Registry, command: CommandId, args: &[Value]) -> Expect {
    if is_host_command(reg, command) {
        return Expect::Host {
            command,
            unit: reg.command(command).ret == yomi_core::Ty::Unit,
        };
    }
    match (reg.command(command).name.as_str(), args) {
        (INPUT_TEXT, [_, Value::Str(default), _]) => Expect::Text(default.to_string()),
        (INPUT_INT, [_, Value::Int(default), _, _]) => Expect::Int(*default),
        (INPUT_CONFIRM, _) => Expect::Confirm,
        (FRAME_NEXT | FRAME_TICK, _) => Expect::Frame,
        (UI_SHOW | UI_FRAME, _) => Expect::Screen {
            parts: screen_parts(args),
            every_frame: reg.command(command).name == UI_FRAME,
        },
        (EVENT_WAIT, [Value::List(names), timeout]) => Expect::Event {
            names: names.iter().map(|v| v.to_text()).collect(),
            timed: timeout.as_option().is_some_and(|o| o.is_some()),
        },
        (_, [Value::List(items), ids]) => {
            Expect::Choice((0..items.len()).map(|i| choice_id(ids, i)).collect())
        }
        _ => Expect::Next,
    }
}

/// The line for the value a label not gone into (`#[explore(skip)]`) returned: `main::tidy -> true`. `None` for `()`.
pub(crate) fn skipped_line(label: &str, value: &Value) -> Option<String> {
    let value = match value {
        Value::Unit => return None,
        Value::Enum(e) => e.variant().to_string(),
        v => v.to_text(),
    };
    Some(format!("{label} -> {value}"))
}

/// Runs `vm` with `run`, and gives the stop point to answer first ([`clock::front`]) in place of the one it returned.
pub(crate) fn to_front<'a>(
    vm: &mut Vm<'a>,
    run: impl FnOnce(&mut Vm<'a>) -> Result<DebugYield, VmError>,
) -> Result<DebugYield, VmError> {
    Ok(match run(vm)? {
        DebugYield::Stop(y) => DebugYield::Stop(clock::front(vm).unwrap_or(y)),
        other => other,
    })
}

/// Answers the current stop point on the virtual clock: a `flow::wait` ends after the time it had left, and a frame of a
/// sketch takes [`yomi_sketch::TOOL_FRAME_SECONDS`]. That time passes for every other `flow::wait` too.
pub(crate) fn resume_stop(vm: &mut Vm<'_>, expect: &Expect, value: Value) -> Result<(), VmError> {
    if expect.is_frame() {
        clock::pass(vm, clock::duration(yomi_sketch::TOOL_FRAME_SECONDS))?;
    }
    clock::resume(vm, Input::Return(value))
}

/// What to do with input that is not a valid answer: a message to show before waiting again (`Ok`), or a fatal error (the
/// message key and the input; `Err`).
/// Numbers and yes/no that do not parse are fatal. With `auto` (answers from a file), every misfit is fatal, because later
/// answers would be misaligned.
pub(crate) fn answer_complaint(
    expect: &Expect,
    e: AnswerError,
    auto: bool,
) -> Result<(&'static str, FluentArgs<'static>), (&'static str, String)> {
    match e {
        AnswerError::BadInt(text) => Err(("run-input-invalid-int", text)),
        AnswerError::BadConfirm(text) => Err(("run-input-invalid-confirm", text)),
        AnswerError::BadHost(text, _) if auto => Err(("run-auto-host-invalid", text)),
        AnswerError::BadHost(text, reason) => {
            let mut args = one_arg("text", &text);
            args.set("reason", reason);
            Ok(("run-host-invalid", args))
        }
        AnswerError::UnknownEvent(text) if auto => Err(("run-auto-unknown-event", text)),
        AnswerError::EmptyEvent if auto => Err(("run-auto-event-empty", String::new())),
        AnswerError::BadPart(text) if auto => Err(("run-auto-ui-unknown", text)),
        AnswerError::BadPart(text) => Ok(("run-ui-unknown", bad_part_args(expect, &text))),
        AnswerError::UnknownId(text) if auto => Err(("run-auto-unknown-id", text)),
        AnswerError::Invalid(text) if auto => Err(("run-auto-invalid-answer", text)),
        AnswerError::UnknownEvent(text) => {
            let mut args = one_arg("name", &text);
            args.set("names", event_names(expect));
            Ok(("run-event-unknown", args))
        }
        AnswerError::EmptyEvent => Ok(("run-event-empty", one_arg("names", &event_names(expect)))),
        AnswerError::UnknownId(text) | AnswerError::Invalid(text) => {
            let key = if text.starts_with('#') {
                "run-choose-unknown-id"
            } else {
                "run-choose-invalid"
            };
            let count = match expect {
                Expect::Choice(ids) => ids.len(),
                _ => 0,
            };
            let mut args = FluentArgs::new();
            args.set("count", count as i64);
            args.set("id", text.trim_start_matches('#').to_string());
            Ok((key, args))
        }
    }
}
