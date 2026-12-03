use std::{fmt, io};

use yomi_core::VmError;

use crate::RunId;

/// An error of [`crate::Runs`].
#[non_exhaustive]
#[derive(Debug)]
pub enum RunsError {
    /// The name breaks the rules of [`crate::RunId`].
    InvalidId(String),
    /// The name breaks the rules of [`crate::Group`].
    InvalidGroup(String),
    /// A run with the name already exists.
    DuplicateId(RunId),
    /// There is no run with the name.
    UnknownRun(RunId),
    /// The run is not in a state the operation can advance.
    NotWaiting(RunId),
    /// Reading or writing the store failed.
    Store(io::Error),
    /// The index in the store cannot be read (a wrong format, or two entries with the same name).
    Index(String),
    /// A new run cannot be made (a missing label, a command missing from the registry, unreadable persistent data).
    Vm(VmError),
}

impl fmt::Display for RunsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunsError::InvalidId(name) => write!(f, "invalid run id {name:?}"),
            RunsError::InvalidGroup(name) => write!(f, "invalid group name {name:?}"),
            RunsError::DuplicateId(id) => write!(f, "run {id:?} already exists"),
            RunsError::UnknownRun(id) => write!(f, "no run {id:?}"),
            RunsError::NotWaiting(id) => {
                write!(f, "run {id:?} is not in a state this operation can advance")
            }
            RunsError::Store(e) => write!(f, "store error: {e}"),
            RunsError::Index(msg) => write!(f, "cannot read the index: {msg}"),
            RunsError::Vm(e) => write!(f, "cannot make the run: {e}"),
        }
    }
}

impl std::error::Error for RunsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RunsError::Store(e) => Some(e),
            RunsError::Vm(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for RunsError {
    fn from(e: io::Error) -> Self {
        RunsError::Store(e)
    }
}
