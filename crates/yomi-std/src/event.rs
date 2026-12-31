//! The `event` package: waiting for events from outside and handing named events to the host
//! (`spec/packages/event.md`).
//!
//! `event::emit` does not stop: it adds an [`Emitted`] to the cues, which the host reads at the next stop.
//! `event::wait` is a stop command. The host waits for an event to arrive and passes the result with `Input::Return`. It has
//! neither state nor a persistent slice. The time limit is measured by the host. Arguments that break the constraints are
//! runtime errors before stopping, and a value returned by the host that does not fit the arguments is a runtime error from
//! `resume` (`PackageReg::stop_validated`).

use crate::prelude::*;

use alloc::collections::BTreeSet;

use yomi_core::{CommandError, Ctx, Package, PackageReg, Value, YomiType};

/// The result of `event::wait` (the type `event::Outcome` in scripts).
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "event")]
#[non_exhaustive]
pub enum Outcome {
    /// An event arrived: its name (one of the names waited for) and its data (the form is up to the host).
    Arrived(String, String),
    /// The time limit passed.
    TimedOut,
}

/// An event that a script handed to the host with `event::emit` (a cue of [`Event`]; never saved).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Emitted {
    /// The name of the event (not empty).
    pub name: String,
    /// The data of the event (the form is up to the host; empty when the script left it out).
    pub data: String,
}

impl Emitted {
    /// The event `name` with `data`.
    pub fn new(name: impl Into<String>, data: impl Into<String>) -> Emitted {
        Emitted {
            name: name.into(),
            data: data.into(),
        }
    }
}

/// The `event` package. It has no state. Its cues are the events emitted since the last `run`/`resume`, in order.
///
/// - `event::emit(name, data = "")`: hands the event `name` with `data` to the host as a cue. It does not stop. An empty
///   `name` is a runtime error.
/// - `event::wait(names, timeout = None) -> event::Outcome`: waits until one of the events named in `names` arrives. If
///   `timeout` is `Some(seconds)`, the wait ends with `TimedOut` after that many seconds (measured by the host).
pub struct Event;

impl Package for Event {
    const NAME: &'static str = "event";
    const STD: bool = true;
    type State = ();
    type Persistent = ();
    type Cues = Vec<Emitted>;

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Outcome>();
        reg.stop_validated::<(Vec<String>, Option<f64>), Outcome, _, _>(
            "event::wait",
            |(names, timeout)| check_args(names, *timeout),
            |(names, timeout), outcome| check_outcome(names, *timeout, outcome),
        )
        .param_names(&["names", "timeout"])
        .defaults(&[("timeout", Value::none())]);
        reg.effect(
            "event::emit",
            |ctx: &mut Ctx<Event>, name: String, data: String| {
                if name.is_empty() {
                    return Err(CommandError::with_code("event.empty_emit_name", []));
                }
                ctx.cues_mut().push(Emitted { name, data });
                Ok(())
            },
        )
        .param_names(&["name", "data"])
        .defaults(&[("data", Value::Str("".into()))]);
    }
}

fn check_args(names: &[String], timeout: Option<f64>) -> Result<(), CommandError> {
    if names.is_empty() {
        return Err(CommandError::with_code("event.no_names", []));
    }
    let mut seen = BTreeSet::new();
    for (i, name) in names.iter().enumerate() {
        if name.is_empty() {
            return Err(CommandError::with_code(
                "event.empty_name",
                [("index", i.into())],
            ));
        }
        if !seen.insert(name) {
            return Err(CommandError::with_code(
                "event.duplicate_name",
                [("name", name.as_str().into())],
            ));
        }
    }
    if let Some(t) = timeout
        && t < 0.0
    {
        return Err(CommandError::with_code(
            "event.negative_timeout",
            [("timeout", t.to_string().into())],
        ));
    }
    Ok(())
}

fn check_outcome(
    names: &[String],
    timeout: Option<f64>,
    outcome: &Outcome,
) -> Result<(), CommandError> {
    match outcome {
        Outcome::Arrived(name, _) if !names.contains(name) => Err(CommandError::with_code(
            "event.unknown_event",
            [("name", name.as_str().into())],
        )),
        Outcome::TimedOut if timeout.is_none() => {
            Err(CommandError::with_code("event.unexpected_timeout", []))
        }
        _ => Ok(()),
    }
}
