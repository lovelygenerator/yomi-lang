use std::fmt;

use yomi_core::{FiberId, LoadReport};
use yomi_std::event::Emitted;

use crate::RunsError;

/// A time: milliseconds since the UNIX epoch.
pub type Timestamp = u64;

/// The name the host gives a run: 1 to 128 bytes of UTF-8 without control characters. It does not repeat in a store.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunId(String);

impl RunId {
    /// Checks the name (`RunsError::InvalidId` if it breaks the rules above).
    pub fn new(name: impl Into<String>) -> Result<Self, RunsError> {
        let name = name.into();
        if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
            return Err(RunsError::InvalidId(name));
        }
        Ok(Self(name))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The name of a group that numbers runs: 1 to 32 bytes of ASCII lowercase letters, digits, `_` and `-`, starting with a
/// lowercase letter or a digit.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Group(String);

impl Group {
    /// Checks the name (`RunsError::InvalidGroup` if it breaks the rules above).
    pub fn new(name: impl Into<String>) -> Result<Self, RunsError> {
        let name = name.into();
        let ok = !name.is_empty()
            && name.len() <= 32
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
            && name
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        if !ok {
            return Err(RunsError::InvalidGroup(name));
        }
        Ok(Self(name))
    }

    /// A random name of 16 lowercase letters and digits.
    pub fn random() -> std::io::Result<Self> {
        const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
        let mut bytes = [0u8; 16];
        getrandom::fill(&mut bytes).map_err(std::io::Error::other)?;
        // 256 is not a multiple of 36, so the first characters are slightly more likely; it only has to avoid collisions.
        let name = bytes
            .iter()
            .map(|b| CHARS[*b as usize % CHARS.len()] as char)
            .collect();
        Ok(Self(name))
    }

    /// The name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Group {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The number `Runs` gives a run: a group and a sequence number in it (from 1, never reused). Shown as `group/seq`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunKey {
    /// The group.
    pub group: Group,
    /// The sequence number in the group.
    pub seq: u64,
}

impl fmt::Display for RunKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.group, self.seq)
    }
}

/// What a run is waiting for.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wait {
    /// `event::wait`: one of the named events, until the deadline if there is one.
    Event {
        /// The names of the events waited for.
        names: Vec<String>,
        /// The time limit.
        deadline: Option<Timestamp>,
    },
    /// `flow::wait`: until the deadline.
    Timer {
        /// The time limit.
        deadline: Timestamp,
    },
    /// Another stop command that the handler put to sleep (answered with `Runs::resume`).
    Host {
        /// The name of the command in the registry.
        command: String,
        /// The evaluated arguments as a JSON array, in the form of `yomi_core::Value::to_json` (`"[]"` in an index written
        /// before arguments were kept).
        args: String,
    },
}

impl Wait {
    /// The time limit, if any.
    pub fn deadline(&self) -> Option<Timestamp> {
        match self {
            Wait::Event { deadline, .. } => *deadline,
            Wait::Timer { deadline } => Some(*deadline),
            Wait::Host { .. } => None,
        }
    }
}

/// What one flow of a run waits for (`spec/host/12-runs.md`). A script without `spawn` has only the main flow.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiberWait {
    /// The flow.
    pub fiber: FiberId,
    /// The stop point, as `module::label#id` (`None` for stop points without a stable ID and for choices).
    pub key: Option<String>,
    /// What it waits for.
    pub wait: Wait,
}

impl FiberWait {
    /// Makes a wait of the flow `fiber` with no key.
    pub fn new(fiber: FiberId, wait: Wait) -> Self {
        Self {
            fiber,
            key: None,
            wait,
        }
    }

    /// Sets [`FiberWait::key`].
    pub fn with_key(mut self, key: Option<String>) -> Self {
        self.key = key;
        self
    }
}

/// The state of a run.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunState {
    /// Waiting: what each flow waits for, in the order they stopped (never empty).
    Waiting(Vec<FiberWait>),
    /// Reached the end of the script.
    Ended,
    /// The save or the persistent data could not be loaded. The save is kept.
    Quarantined {
        /// The load error, as text.
        reason: String,
    },
    /// A runtime error, or `Reply::Fail`. The save from before the resume is kept.
    Failed {
        /// The error, as text.
        error: String,
        /// The waits before the failure (`None` if it failed in `start`).
        wait: Option<Vec<FiberWait>>,
    },
}

/// One entry of the index.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunMeta {
    /// The name.
    pub id: RunId,
    /// The number.
    pub key: RunKey,
    /// The state.
    pub state: RunState,
    /// When the state was last written.
    pub saved_at: Timestamp,
    /// The context kept for observing the run (such as the trace of OpenTelemetry), returned by
    /// [`Observer::trace`](crate::Observer::trace).
    pub trace: Option<String>,
}

impl RunMeta {
    /// Makes an entry (for stores that read entries back).
    pub fn new(id: RunId, key: RunKey, state: RunState, saved_at: Timestamp) -> Self {
        Self {
            id,
            key,
            state,
            saved_at,
            trace: None,
        }
    }

    /// Sets [`RunMeta::trace`].
    pub fn with_trace(mut self, trace: Option<String>) -> Self {
        self.trace = trace;
        self
    }
}

/// The result of advancing a run once.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// The name.
    pub id: RunId,
    /// The number.
    pub key: RunKey,
    /// The state after advancing.
    pub state: RunState,
    /// The report of the load, when the run was loaded from its save.
    pub load_report: Option<LoadReport>,
    /// The events the script handed over with `event::emit` while advancing, in order (also those before a failure;
    /// empty when the load failed). `Runs` does not deliver them; the host does, for example with [`crate::Runs::deliver`].
    pub emitted: Vec<Emitted>,
}

/// The result of [`crate::Runs::replay`]: whether running the current program with the answers of the journal stops at
/// the same places.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    /// The replay matched the whole journal.
    pub same: bool,
    /// The number (`n`) of the first entry that differed.
    pub at: Option<u64>,
    /// That entry of the journal (JSON, without `n` and `at`).
    pub expected: Option<String>,
    /// What the replay did there instead (JSON in the same form; `None` when the replay had nothing there).
    pub actual: Option<String>,
}
