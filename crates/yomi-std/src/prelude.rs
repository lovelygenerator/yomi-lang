//! The names that the standard library's prelude gives, for a crate that is always `no_std`.

// Unused with `std`, whose inherent methods win
#[allow(unused_imports)]
pub(crate) use crate::float::FloatExt as _;
pub(crate) use alloc::format;
pub(crate) use alloc::string::{String, ToString};
pub(crate) use alloc::vec;
pub(crate) use alloc::vec::Vec;
