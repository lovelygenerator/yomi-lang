//! Runs the host example that cancels a fiber another one waits for (`examples/cancel_fiber.rs`).

#[path = "../examples/cancel_fiber.rs"]
mod example;

use example::After;

#[test]
fn the_main_flow_goes_on_after_the_fiber_it_waits_for_is_cancelled() {
    for (after, line) in [
        (After::Close, "調べるのをやめた"),
        (After::GoBack, "別のことをする"),
        (After::Jump, "別のことをする"),
    ] {
        assert_eq!(example::run(after).unwrap(), [line], "{after:?}");
    }
}
