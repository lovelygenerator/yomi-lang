//! The `str` value (`StrValue`). Holds a shared string with one thin pointer.

use crate::prelude::*;

use super::*;

/// A `str` value. The contents are shared (cloning only copies the `Arc`; an update copies the contents if shared).
///
/// Held as one thin pointer (8 bytes) to keep `Value` small. As a string, it derefs to `&str` via [`core::ops::Deref`].
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StrValue(Arc<String>);

impl StrValue {
    /// A reference to the string.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The shared string (saves hold the same `Arc`).
    pub(crate) fn shared(&self) -> &Arc<String> {
        &self.0
    }

    /// Appends `s` in place, copying the contents first if they are shared. Returns the number of bytes copied.
    pub(crate) fn push_str(&mut self, s: &str) -> usize {
        let copied = if Arc::strong_count(&self.0) > 1 {
            self.0.len()
        } else {
            0
        };
        Arc::make_mut(&mut self.0).push_str(s);
        copied
    }
}

impl core::ops::Deref for StrValue {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for StrValue {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl alloc::borrow::Borrow<str> for StrValue {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl core::fmt::Debug for StrValue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.as_str().fmt(f)
    }
}

impl core::fmt::Display for StrValue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.as_str().fmt(f)
    }
}

impl From<Arc<String>> for StrValue {
    fn from(s: Arc<String>) -> StrValue {
        StrValue(s)
    }
}

impl From<String> for StrValue {
    fn from(s: String) -> Self {
        Self(Arc::new(s))
    }
}

impl From<&str> for StrValue {
    fn from(s: &str) -> Self {
        Self(Arc::new(s.to_owned()))
    }
}

impl From<&String> for StrValue {
    fn from(s: &String) -> Self {
        Self(Arc::new(s.clone()))
    }
}

impl From<Shared<str>> for StrValue {
    fn from(s: Shared<str>) -> Self {
        Self(Arc::new(s.to_string()))
    }
}

impl From<Box<str>> for StrValue {
    fn from(s: Box<str>) -> Self {
        Self(Arc::new(s.into_string()))
    }
}

impl From<alloc::borrow::Cow<'_, str>> for StrValue {
    fn from(s: alloc::borrow::Cow<'_, str>) -> Self {
        Self(Arc::new(s.into_owned()))
    }
}

impl PartialEq<str> for StrValue {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == other
    }
}

impl PartialEq<&str> for StrValue {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl Serialize for StrValue {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        ser.serialize_str(self)
    }
}

impl<'de> Deserialize<'de> for StrValue {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        Ok(String::deserialize(de)?.into())
    }
}
