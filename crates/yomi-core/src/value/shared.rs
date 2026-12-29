use crate::prelude::*;

use core::fmt;
use serde::{Deserialize, Serialize};

use super::Value;

/// The contents of an `Option` value: `Some` with a value, or `None`.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OptionValue(pub(crate) Option<Shared<Value>>);

impl OptionValue {
    /// `Some(value)`.
    pub fn some(value: Value) -> OptionValue {
        OptionValue(Some(Shared::new(value)))
    }

    /// `None`.
    pub const NONE: OptionValue = OptionValue(None);

    /// The value of `Some`, or `None`.
    pub fn get(&self) -> Option<&Value> {
        self.0.as_deref()
    }

    /// Whether it is `Some`.
    pub fn is_some(&self) -> bool {
        self.0.is_some()
    }

    /// Whether it is `None`.
    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }

    /// The value of `Some` (copied if another value shares it), or `None`.
    pub fn into_option(self) -> Option<Value> {
        self.0.map(Shared::unwrap_or_clone)
    }
}

impl From<Option<Value>> for OptionValue {
    fn from(o: Option<Value>) -> Self {
        OptionValue(o.map(Shared::new))
    }
}

impl fmt::Debug for OptionValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.get().fmt(f)
    }
}

/// The contents of a `Result` value: `Ok` or `Err` with a value.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ResultValue(pub(crate) Shared<Result<Value, Value>>);

impl ResultValue {
    /// `Ok(value)`.
    pub fn ok(value: Value) -> ResultValue {
        ResultValue(Shared::new(Ok(value)))
    }

    /// `Err(value)`.
    pub fn err(value: Value) -> ResultValue {
        ResultValue(Shared::new(Err(value)))
    }

    /// The value of `Ok` or of `Err`.
    pub fn get(&self) -> Result<&Value, &Value> {
        self.0.as_ref().as_ref()
    }

    /// Whether it is `Ok`.
    pub fn is_ok(&self) -> bool {
        self.0.is_ok()
    }

    /// Whether it is `Err`.
    pub fn is_err(&self) -> bool {
        self.0.is_err()
    }

    /// The value of `Ok` or of `Err` (copied if another value shares it).
    pub fn into_result(self) -> Result<Value, Value> {
        Shared::unwrap_or_clone(self.0)
    }
}

impl From<Result<Value, Value>> for ResultValue {
    fn from(r: Result<Value, Value>) -> Self {
        ResultValue(Shared::new(r))
    }
}

impl fmt::Debug for ResultValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.get().fmt(f)
    }
}
