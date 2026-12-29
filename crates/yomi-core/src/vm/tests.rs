//! The unit tests of the VM that look at its internals (the tests of the rules are in `tests/language`, `tests/save` and
//! `tests/host`).

mod basic;
mod compound;
mod fiber_events;
mod fibers;
mod functions;
mod identifiers;
mod list;
mod map_for;
mod persistence;
mod read_points;
mod save_convert;
mod save_records;
mod schema;
mod texts;
mod texts_names;
mod typed;
mod util;
mod verify;
