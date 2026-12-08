//! Packages for drawing every frame (sketches) with yomi: [`gfx::Gfx`] (shapes, curves, groups, text, images and colors) and [`frame::Frame`] (the stop
//! point of each frame).
//!
//! A script draws with pure `fn`s that return a `list<gfx::Shape>`, keeps its state in local variables of a label, and
//! passes the shapes to `@frame::next(shapes)`. The host draws the shapes and resumes with the elapsed seconds and the input
//! of the frame (`frame::Tick`). Neither
//! package has state, and `frame::next` is not kept in the history once resumed, so a sketch can be saved, rolled back and
//! reloaded like any other script.
//!
//! ```
//! use yomi_core::{CompileOptions, Input, IntoValue, Registry, Source, Vm, VmConfig, Yield, compile};
//!
//! let mut reg = Registry::new();
//! yomi_sketch::register(&mut reg).unwrap();
//! let src = "use sketch::gfx\nuse sketch::frame\n\nfn draw(x: float) -> list<gfx::Shape> {\n  return [gfx::circle(x, 20, 5, gfx::fill(gfx::gray(1)))]\n}\n\nlabel start {\n  let x = 0.0\n  while x < 2 {\n    let { dt } = @frame::next(draw(x))\n    x += dt\n  }\n}\n";
//! let (program, _) = compile(&[Source::core("main", src)], &reg, &CompileOptions::default()).unwrap();
//! let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
//! let mut frames = 0;
//! while let Yield::Stop { args, .. } = vm.run().unwrap() {
//!     let shapes = yomi_sketch::frame::shapes(&args).unwrap();
//!     assert_eq!(shapes.len(), 1);
//!     frames += 1;
//!     vm.resume(Input::Return(yomi_sketch::frame::Tick::idle(1.0).into_value())).unwrap();
//! }
//! assert_eq!(frames, 2);
//! ```

#![forbid(unsafe_code)]

pub mod frame;
pub mod gfx;

use yomi_core::{ErrorCodeInfo, IntoValue, Registry, RegistryError, Value, Yield};

/// The seconds answered at `frame::next` when there is no real clock (tools and branch exploration): one frame at 60 fps.
pub const TOOL_FRAME_SECONDS: f64 = 1.0 / 60.0;

/// The answers to try at the stop commands of these packages when exploring the branches of a script
/// (`yomi_core::explore`): `()` for `frame::size`, a [`frame::Tick`] of [`TOOL_FRAME_SECONDS`] without input for
/// `frame::next`. `None` for other stop points.
pub fn test_answers(registry: &Registry, stop: &Yield) -> Option<Vec<Value>> {
    let Yield::Stop { command, .. } = stop else {
        return None;
    };
    match registry.command(*command).name.as_str() {
        "frame::size" => Some(vec![Value::Unit]),
        "frame::next" => Some(vec![frame::Tick::idle(TOOL_FRAME_SECONDS).into_value()]),
        _ => None,
    }
}

/// Registers `gfx` and then `frame` (`frame` uses the types of `gfx`). If registration fails, the registry is unchanged for
/// the package that failed.
pub fn register(reg: &mut Registry) -> Result<(), RegistryError> {
    reg.package::<gfx::Gfx>()?;
    reg.package::<frame::Frame>()
}

/// The list of error codes that these packages return as `CommandError` (in package order, then name order within a
/// package). Codes are `package.error_name`; the arguments are named values with no message text.
pub fn error_codes() -> &'static [ErrorCodeInfo] {
    const CODES: &[ErrorCodeInfo] = &[
        ErrorCodeInfo::new("gfx.color_out_of_range", &["command", "arg", "value"]),
        ErrorCodeInfo::new("gfx.negative_size", &["command", "arg", "value"]),
        ErrorCodeInfo::new("gfx.invalid_hex", &["code"]),
        ErrorCodeInfo::new("gfx.not_image", &["command"]),
        ErrorCodeInfo::new("gfx.too_few_points", &["command", "count"]),
        ErrorCodeInfo::new("gfx.path_without_start", &["command"]),
        ErrorCodeInfo::new("frame.invalid_size", &["width", "height"]),
        ErrorCodeInfo::new("frame.negative_delta", &["value"]),
    ];
    CODES
}
