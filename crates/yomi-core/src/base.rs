//! Low-level building blocks shared by the other layers: operand types, arenas, identifier rules, random numbers,
//! interruption and source positions.

pub(crate) mod clock;
pub(crate) mod ident;
pub(crate) mod interrupt;
pub(crate) mod ops;
pub(crate) mod pool;
pub(crate) mod rng;
pub(crate) mod source_pos;
