//! The `flow` package: waiting in the flow (stop commands only; `spec/packages/flow.md`).

use crate::prelude::*;

use yomi_core::{CommandError, Package, PackageReg};

/// The `flow` package. It has neither a state slice nor a persistent slice.
///
/// - `flow::wait(seconds: float)`: stops for `seconds` seconds. A negative value is a runtime error (it does not stop).
/// - `flow::wait_input()`: stops until there is input.
///
/// Measuring time and receiving input are the host's job. A host that counts waits in fixed steps uses
/// [`yomi_core::StepRate`].
pub struct Flow;

impl Package for Flow {
    const NAME: &'static str = "flow";
    const STD: bool = true;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.stop_checked::<(f64,), (), _>("flow::wait", |(seconds,)| {
            if seconds < 0.0 {
                Err(CommandError::with_code(
                    "flow.negative_seconds",
                    [("seconds", seconds.to_string().into())],
                ))
            } else {
                Ok(())
            }
        })
        .param_names(&["seconds"]);
        reg.stop::<(), ()>("flow::wait_input").param_names(&[]);
    }
}
