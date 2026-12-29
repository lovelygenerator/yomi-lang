//! A host that cancels a fiber another one waits for, and does not end in a `deadlock` (chapter 12 of the guide).
//!
//! `cargo run -p yomi-std --example cancel_fiber`

use yomi_core::{
    CompileOptions, FiberId, FiberState, Input, Registry, Source, Value, Vm, VmConfig, VmError,
    VmErrorKind, Yield, compile,
};

/// `search` does not close its channel when it is cancelled: with `defer tx.close()` the host would have nothing to do.
const SCRIPT: &str = r#"
label search(tx: Sender<int>) {
    @ui::say("調べている")
    tx.send(3)
}

pub label gave_up {
    @ui::say("別のことをする")
    end
}

label start {
    let (tx, rx) = channel::<int>()
    let _h = spawn search(tx)
    match recv rx {
        Some(n) => @ui::say("${n} 個見つけた")
        None => @ui::say("調べるのをやめた")
    }
}
"#;

/// What the host does about the main flow, which waits for the fiber it cancels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum After {
    /// Closes the channel, so that the main flow gets `None`.
    Close,
    /// Nothing: the next `run` fails with `deadlock`, and the host goes back.
    GoBack,
    /// Does not cancel one fiber but leaves the whole scene.
    Jump,
}

/// Cancels `fiber`, and closes the channel that the main flow waits for.
fn cancel_and_close(vm: &mut Vm<'_>, fiber: FiberId) -> Result<(), VmError> {
    vm.cancel_fiber(fiber)?;
    if let Some(FiberState::Receiving(channel)) = vm.fiber_state(FiberId::MAIN) {
        vm.close_channel(channel)?;
    }
    Ok(())
}

/// Runs the script, cancelling the first fiber that stops. Returns the lines shown.
pub fn run(after: After) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say")?;
    let (program, _warnings) = compile(
        &[Source::core("main", SCRIPT)],
        &reg,
        &CompileOptions::default(),
    )
    .map_err(|d| format!("{d:?}"))?;
    let mut vm = Vm::new(&program, &reg, VmConfig::default())?;
    vm.run()?;
    let fiber = vm.current_fiber();

    match after {
        After::Close => cancel_and_close(&mut vm, fiber)?,
        After::Jump => vm.jump_label("main::gave_up", vec![])?,
        After::GoBack => {
            let before = vm.snapshot()?;
            vm.cancel_fiber(fiber)?;
            match vm.run() {
                Err(e) if matches!(e.kind, VmErrorKind::Deadlock { .. }) => {
                    eprintln!("{e}");
                    vm.restore(&before)?;
                    vm.jump_label("main::gave_up", vec![])?;
                }
                other => _ = other?,
            }
        }
    }

    let mut shown = Vec::new();
    while let Yield::Stop { args, .. } = vm.run()? {
        if let Some(Value::Str(text)) = args.first() {
            shown.push(text.to_string());
        }
        vm.resume(Input::Return(Value::Unit))?;
    }
    Ok(shown)
}

#[allow(dead_code)] // the test includes this file
fn main() -> Result<(), Box<dyn std::error::Error>> {
    for after in [After::Close, After::GoBack, After::Jump] {
        println!("{after:?}: {}", run(after)?.join(" / "));
    }
    Ok(())
}
