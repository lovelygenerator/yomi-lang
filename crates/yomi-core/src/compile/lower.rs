//! Rewrites of the compiled IR that keep its meaning: fused `list` method chains and inlined small `fn`s.

pub(super) mod chain;
pub(super) mod inline;
pub(super) mod stop_effects;
