//! The `frame` package: the stop points of a sketch (`spec/packages/frame.md`).
//!
//! - `frame::size(width: int, height: int)`: tells the host the size of the drawing area (logical pixels).
//! - `frame::next(shapes: list<gfx::Shape>) -> frame::Tick`: the host draws `shapes` and resumes with the seconds since the
//!   last frame and the input of the frame ([`Tick`]). It is not kept in the history once resumed.
//!
//! Neither has state. A script keeps the total time or the frame count in local variables if it needs them.

use crate::gfx::{Point, Shape};
use yomi_core::{CommandError, FromValue, Package, PackageReg, Value, YomiType};

/// The input of one frame.
#[derive(Debug, Clone, Default, PartialEq, YomiType)]
#[yomi(namespace = "frame")]
pub struct Input {
    /// The cursor on the canvas, or `None` when it is outside the window.
    pub mouse: Option<Point>,
    /// The mouse buttons held down: `"left"`, `"right"`, `"middle"`.
    pub mouse_down: Vec<String>,
    /// The mouse buttons pressed in this frame.
    pub mouse_pressed: Vec<String>,
    /// The mouse buttons released in this frame.
    pub mouse_released: Vec<String>,
    /// The keys held down, by the W3C `KeyboardEvent.code` names (`"KeyA"`, `"Space"`, `"ArrowLeft"`).
    pub keys_down: Vec<String>,
    /// The keys pressed in this frame.
    pub keys_pressed: Vec<String>,
    /// The keys released in this frame.
    pub keys_released: Vec<String>,
    /// The text typed in this frame.
    pub text: String,
    /// The wheel movement of this frame (up is positive).
    pub wheel: f64,
}

/// What `frame::next` returns: the seconds since the last frame and the input of this frame.
#[derive(Debug, Clone, Default, PartialEq, YomiType)]
#[yomi(namespace = "frame")]
pub struct Tick {
    /// The seconds since the last frame (0 or more).
    pub dt: f64,
    /// The input of this frame.
    pub input: Input,
}

impl Tick {
    /// A frame of `dt` seconds without input.
    pub fn idle(dt: f64) -> Self {
        Self {
            dt,
            input: Input::default(),
        }
    }
}

/// The `frame` package. Register [`crate::gfx::Gfx`] first ([`crate::register`] does both).
pub struct Frame;

/// The shapes of a `frame::next` stop (`args` of `Yield::Stop`). `None` if the arguments are not those of `frame::next`.
pub fn shapes(args: &[Value]) -> Option<Vec<Shape>> {
    match args {
        [v] => Vec::<Shape>::from_value(v),
        _ => None,
    }
}

/// The size of a `frame::size` stop (`args` of `Yield::Stop`). `None` if the arguments are not those of `frame::size`.
pub fn size(args: &[Value]) -> Option<(i64, i64)> {
    match args {
        [Value::Int(w), Value::Int(h)] => Some((*w, *h)),
        _ => None,
    }
}

impl Package for Frame {
    const NAME: &'static str = "frame";
    const NAMESPACE: Option<&'static str> = Some("sketch");
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.stop_checked::<(i64, i64), (), _>("frame::size", |(width, height)| {
            if width >= 1 && height >= 1 {
                Ok(())
            } else {
                Err(CommandError::with_code(
                    "frame.invalid_size",
                    [("width", width.into()), ("height", height.into())],
                ))
            }
        })
        .doc("描く範囲の大きさ（論理ピクセル。1 以上）をホストに伝える")
        .param_names(&["width", "height"]);
        reg.ty::<Input>().ty::<Tick>();
        reg.stop_validated::<(Vec<Shape>,), Tick, _, _>(
            "frame::next",
            |_| Ok(()),
            |_, tick| {
                if tick.dt >= 0.0 {
                    Ok(())
                } else {
                    Err(CommandError::with_code(
                        "frame.negative_delta",
                        [("value", tick.dt.to_string().into())],
                    ))
                }
            },
        )
        .doc("shapes を描き、次のフレームまで止まる。戻り値は経過時間（秒）とそのフレームの入力")
        .param_names(&["shapes"])
        .no_history();
    }
}
