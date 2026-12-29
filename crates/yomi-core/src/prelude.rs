//! The names that the standard library's prelude gives, for a crate that is always `no_std`.

// Unused with `std`, whose inherent methods win
#[cfg_attr(feature = "std", expect(unused_imports))]
pub(crate) use crate::base::float::FloatExt as _;
pub(crate) use alloc::borrow::ToOwned;
pub(crate) use alloc::boxed::Box;
pub(crate) use alloc::string::{String, ToString};
pub(crate) use alloc::sync::Arc;
pub(crate) use alloc::vec::Vec;
// The handles inside values and types
pub(crate) use crate::base::shared::Shared;
