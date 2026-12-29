//! The `log` package: records with a severity that scripts hand to the host (effect commands only;
//! `spec/packages/log.md`).
//!
//! A record follows the OpenTelemetry log data model: severity (number and text), body, typed attributes and the place in
//! the scripts (`code.*` attributes). The time, the trace context and the resource are added by the host that receives it
//! (the core has no clock). Records are cues: they are cleared at the start of the next `run` or `resume`.
//!
//! Spans are written with the label `log::span` of the package's source (`call log::span(name) { … }`). The open spans
//! stay in the state (and in saves); the spans that closed are cues.

use crate::prelude::*;

use yomi_core::Timestamp;

use serde::{Deserialize, Serialize};
use yomi_core::{
    CommandError, Ctx, Cues, IntoValue, MigrateError, Package, PackageReg, YomiMap, YomiType,
    decode_slice,
};

/// The most records kept between two `run`/`resume` calls; older ones are dropped beyond this.
pub const MAX_RECORDS: usize = 1024;

/// The most closed spans kept between two `run`/`resume` calls; older ones are dropped beyond this.
pub const MAX_ENDED_SPANS: usize = 1024;

/// The most spans open at once.
pub const MAX_OPEN_SPANS: usize = 64;

const SOURCE: &str = "use std::log

pub label span(name: str, attrs: map<str, log::Attr> = map {}) yields {
    @log::span_enter(name, attrs)
    yield
    @log::span_exit()
}
";

/// The value of an attribute (`log::Attr`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, YomiType)]
#[yomi(namespace = "log")]
#[non_exhaustive]
pub enum Attr {
    /// A string.
    Str(String),
    /// An integer.
    Int(i64),
    /// A decimal.
    Float(f64),
    /// A boolean.
    Bool(bool),
}

/// The severity of a record, as in OpenTelemetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Severity {
    /// `TRACE` (1).
    Trace,
    /// `DEBUG` (5).
    Debug,
    /// `INFO` (9).
    Info,
    /// `WARN` (13).
    Warn,
    /// `ERROR` (17).
    Error,
    /// `FATAL` (21).
    Fatal,
}

impl Severity {
    /// The OpenTelemetry severity number (the first of its range).
    pub fn number(self) -> i32 {
        match self {
            Severity::Trace => 1,
            Severity::Debug => 5,
            Severity::Info => 9,
            Severity::Warn => 13,
            Severity::Error => 17,
            Severity::Fatal => 21,
        }
    }

    /// The OpenTelemetry severity text.
    pub fn text(self) -> &'static str {
        match self {
            Severity::Trace => "TRACE",
            Severity::Debug => "DEBUG",
            Severity::Info => "INFO",
            Severity::Warn => "WARN",
            Severity::Error => "ERROR",
            Severity::Fatal => "FATAL",
        }
    }
}

/// One record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LogRecord {
    /// The severity.
    pub severity: Severity,
    /// The body.
    pub body: String,
    /// The attributes, in the order of the script's `map`.
    pub attrs: Vec<(String, Attr)>,
    /// The module that called the command.
    pub module: String,
    /// The label that called the command.
    pub function: String,
    /// The line that called the command (from 1).
    pub line: u32,
    /// The number of the innermost open span when the record was added.
    pub span: Option<u64>,
    /// When it was added, by the host's clock (`None` without one).
    pub time: Option<Timestamp>,
}

impl LogRecord {
    /// A record of `severity` with the text `body`, with no attributes, place, span or time.
    pub fn new(severity: Severity, body: impl Into<String>) -> LogRecord {
        LogRecord {
            severity,
            body: body.into(),
            attrs: Vec::new(),
            module: String::new(),
            function: String::new(),
            line: 0,
            span: None,
            time: None,
        }
    }
}

impl LogRecord {
    /// The OpenTelemetry `code.*` attributes: `code.function.name` (`module::label`) and `code.line.number`. The host adds
    /// `code.file.path`, as it knows which file each module came from.
    pub fn code_attributes(&self) -> [(&'static str, Attr); 2] {
        [
            (
                "code.function.name",
                Attr::Str(format!("{}::{}", self.module, self.function)),
            ),
            ("code.line.number", Attr::Int(i64::from(self.line))),
        ]
    }
}

/// A span written with `call log::span(…) { … }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Span {
    /// The number in the run, from 1 in the order the spans started.
    pub number: u64,
    /// The number of the span it is in.
    pub parent: Option<u64>,
    /// The name.
    pub name: String,
    /// The attributes, in the order of the script's `map`.
    pub attrs: Vec<(String, Attr)>,
    /// The module of the `call log::span(…)`.
    pub module: String,
    /// The label of the `call log::span(…)`.
    pub function: String,
    /// The line of the `call log::span(…)` (from 1).
    pub line: u32,
    /// The reason given to `log::fail` inside it (the last one).
    pub failure: Option<String>,
}

impl Span {
    /// A span numbered `number` and named `name`, with no parent, attributes, place or failure.
    pub fn new(number: u64, name: impl Into<String>) -> Span {
        Span {
            number,
            parent: None,
            name: name.into(),
            attrs: Vec::new(),
            module: String::new(),
            function: String::new(),
            line: 0,
            failure: None,
        }
    }

    /// The OpenTelemetry `code.*` attributes of where the span started, as [`LogRecord::code_attributes`].
    pub fn code_attributes(&self) -> [(&'static str, Attr); 2] {
        [
            (
                "code.function.name",
                Attr::Str(format!("{}::{}", self.module, self.function)),
            ),
            ("code.line.number", Attr::Int(i64::from(self.line))),
        ]
    }
}

/// A span that closed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EndedSpan {
    /// The span.
    pub span: Span,
    /// How many records this `run`/`resume` had added (dropped ones included) when it closed.
    pub at: u64,
    /// When it closed, by the host's clock (`None` without one).
    pub time: Option<Timestamp>,
}

/// A span that started, with the time by the host's clock (only when the host gave one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct StartedSpan {
    /// The number of the span.
    pub number: u64,
    /// When it started.
    pub time: Timestamp,
}

/// The state of `log`: the open spans (kept in saves).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LogState {
    /// The open spans, outermost first.
    pub open: Vec<Span>,
    /// The number of the next span (from 1).
    pub next_span: u64,
}

/// The cues of `log`: what was added since the last `run`/`resume` (never saved).
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct LogCues {
    /// The records, oldest first.
    pub records: Vec<LogRecord>,
    /// How many records were dropped because there were more than [`MAX_RECORDS`].
    pub dropped: u64,
    /// The spans that closed, in the order they closed.
    pub ended: Vec<EndedSpan>,
    /// How many closed spans were dropped because there were more than [`MAX_ENDED_SPANS`].
    pub dropped_spans: u64,
    /// The reason given to `log::fail` outside any span (the last one).
    pub step_failure: Option<String>,
    /// The spans that started, with their times (only with the host's clock; at most [`MAX_ENDED_SPANS`]).
    pub started: Vec<StartedSpan>,
}

impl Cues for LogCues {
    fn len(&self) -> usize {
        self.records.len() + self.ended.len()
    }
}

/// The `log` package. It has no persistent slice.
pub struct Log;

impl Package for Log {
    const NAME: &'static str = "log";
    const STD: bool = true;
    const VERSION: u32 = 3;
    const RULES_VERSION: u32 = 2;
    type State = LogState;
    type Persistent = ();
    type Cues = LogCues;

    fn migrate(old_version: u32, raw: &[u8]) -> Result<LogState, MigrateError> {
        // The cues of versions 1 and 2 are dropped (a load clears them anyway)
        match old_version {
            1 => Ok(LogState::default()),
            2 => {
                let old: old::V2 = decode_slice(raw)?;
                Ok(LogState {
                    open: old.open,
                    next_span: old.next_span,
                })
            }
            v => Err(MigrateError::unsupported_version(v)),
        }
    }

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Attr>();
        let no_attrs = || [("attrs", YomiMap::<String, Attr>(Vec::new()).into_value())];
        for (name, severity) in [
            ("log::trace", Severity::Trace),
            ("log::debug", Severity::Debug),
            ("log::info", Severity::Info),
            ("log::warn", Severity::Warn),
            ("log::error", Severity::Error),
            ("log::fatal", Severity::Fatal),
        ] {
            reg.effect(
                name,
                move |ctx: &mut Ctx<Log>, body: String, attrs: YomiMap<String, Attr>| {
                    add(ctx, name, severity, body, attrs)
                },
            )
            .param_names(&["body", "attrs"])
            .defaults(&no_attrs());
        }
        reg.effect("log::fail", |ctx: &mut Ctx<Log>, reason: String| {
            let (state, cues) = ctx.state_and_cues_mut();
            match state.open.last_mut() {
                Some(span) => span.failure = Some(reason),
                None => cues.step_failure = Some(reason),
            }
        })
        .param_names(&["reason"]);
        reg.effect(
            "log::span_enter",
            |ctx: &mut Ctx<Log>, name: String, attrs: YomiMap<String, Attr>| {
                enter(ctx, name, attrs)
            },
        )
        .internal();
        reg.effect("log::span_exit", |ctx: &mut Ctx<Log>| {
            let time = ctx.now();
            let (state, cues) = ctx.state_and_cues_mut();
            let Some(span) = state.open.pop() else {
                return;
            };
            if cues.ended.len() == MAX_ENDED_SPANS {
                cues.ended.remove(0);
                cues.dropped_spans += 1;
            }
            let at = cues.dropped + cues.records.len() as u64;
            cues.ended.push(EndedSpan { span, at, time });
        })
        .internal();
        reg.source(SOURCE);
    }
}

fn enter(
    ctx: &mut Ctx<Log>,
    name: String,
    attrs: YomiMap<String, Attr>,
) -> Result<(), CommandError> {
    if attrs.0.iter().any(|(k, _)| k.is_empty()) {
        return Err(CommandError::with_code(
            "log.empty_key",
            [("command", "log::span".into())],
        ));
    }
    if ctx.state().open.len() == MAX_OPEN_SPANS {
        return Err(CommandError::with_code(
            "log.too_deep",
            [("limit", (MAX_OPEN_SPANS as i64).into())],
        ));
    }
    let caller = ctx.caller();
    let time = ctx.now();
    let (module, function, line) = (
        caller.module.to_string(),
        caller.function.to_string(),
        caller.line,
    );
    let (state, cues) = ctx.state_and_cues_mut();
    state.next_span = state.next_span.max(1);
    let span = Span {
        number: state.next_span,
        parent: state.open.last().map(|s| s.number),
        name,
        attrs: attrs.0,
        module,
        function,
        line,
        failure: None,
    };
    state.next_span += 1;
    if let Some(time) = time {
        if cues.started.len() == MAX_ENDED_SPANS {
            cues.started.remove(0);
        }
        cues.started.push(StartedSpan {
            number: span.number,
            time,
        });
    }
    state.open.push(span);
    Ok(())
}

fn add(
    ctx: &mut Ctx<Log>,
    command: &'static str,
    severity: Severity,
    body: String,
    attrs: YomiMap<String, Attr>,
) -> Result<(), CommandError> {
    if attrs.0.iter().any(|(k, _)| k.is_empty()) {
        return Err(CommandError::with_code(
            "log.empty_key",
            [("command", command.into())],
        ));
    }
    let caller = ctx.caller();
    let record = LogRecord {
        severity,
        body,
        attrs: attrs.0,
        module: caller.module.to_string(),
        function: caller.function.to_string(),
        line: caller.line,
        span: None,
        time: ctx.now(),
    };
    let (state, cues) = ctx.state_and_cues_mut();
    let record = LogRecord {
        span: state.open.last().map(|s| s.number),
        ..record
    };
    if cues.records.len() == MAX_RECORDS {
        cues.records.remove(0);
        cues.dropped += 1;
    }
    cues.records.push(record);
    Ok(())
}

/// The state slice as version 2 saved it (cues included).
mod old {
    use crate::prelude::*;
    use serde::Deserialize;

    use super::{Attr, Severity, Span};

    #[derive(Deserialize)]
    #[expect(dead_code)]
    pub(super) struct Record {
        severity: Severity,
        body: String,
        attrs: Vec<(String, Attr)>,
        module: String,
        function: String,
        line: u32,
        span: Option<u64>,
    }

    #[derive(Deserialize)]
    #[expect(dead_code)]
    pub(super) struct Ended {
        span: Span,
        at: u64,
    }

    #[derive(Deserialize)]
    #[expect(dead_code)]
    pub(super) struct V2 {
        records: Vec<Record>,
        dropped: u64,
        ended: Vec<Ended>,
        dropped_spans: u64,
        step_failure: Option<String>,
        pub open: Vec<Span>,
        pub next_span: u64,
    }
}

#[cfg(test)]
mod tests {
    use serde::Serialize;
    use yomi_core::encode_slice;

    use super::*;

    fn span(number: u64) -> Span {
        Span {
            number,
            parent: None,
            name: "配達".into(),
            attrs: vec![("item".into(), Attr::Str("薬草".into()))],
            module: "main".into(),
            function: "start".into(),
            line: 3,
            failure: None,
        }
    }

    #[test]
    fn version_2_keeps_the_open_spans_and_drops_the_cues() {
        #[derive(Serialize)]
        struct Record {
            severity: Severity,
            body: String,
            attrs: Vec<(String, Attr)>,
            module: String,
            function: String,
            line: u32,
            span: Option<u64>,
        }
        #[derive(Serialize)]
        struct Ended {
            span: Span,
            at: u64,
        }
        #[derive(Serialize)]
        struct V2 {
            records: Vec<Record>,
            dropped: u64,
            ended: Vec<Ended>,
            dropped_spans: u64,
            step_failure: Option<String>,
            open: Vec<Span>,
            next_span: u64,
        }
        let raw = encode_slice(&V2 {
            records: vec![Record {
                severity: Severity::Info,
                body: "出発".into(),
                attrs: Vec::new(),
                module: "main".into(),
                function: "start".into(),
                line: 4,
                span: Some(1),
            }],
            dropped: 2,
            ended: vec![Ended {
                span: span(2),
                at: 1,
            }],
            dropped_spans: 0,
            step_failure: Some("x".into()),
            open: vec![span(1)],
            next_span: 3,
        })
        .unwrap();
        let state = Log::migrate(2, &raw).unwrap();
        assert_eq!(
            state,
            LogState {
                open: vec![span(1)],
                next_span: 3,
            }
        );
    }
}
