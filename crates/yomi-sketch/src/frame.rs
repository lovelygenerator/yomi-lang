//! The `frame` package: the stop points of a sketch (`spec/packages/frame.md`).
//!
//! - `frame::size(width: int, height: int)`: tells the host the size of the drawing area (logical pixels).
//! - `frame::next(shapes: list<gfx::Shape>) -> frame::Tick`: the host draws `shapes` and resumes with the seconds since the
//!   last frame and the input of the frame ([`Tick`]). While `shapes` hold a `gfx::Shape::Ime`, the host turns the input
//!   method on ([`ime`]). It is not kept in the history once resumed.
//! - `frame::tick() -> frame::Tick`: waits for the next frame without drawing and resumes with the same [`Tick`] as
//!   `frame::next`. Any number of fibers may wait at it; only one fiber per canvas may wait at `frame::next`. It is not
//!   kept in the history either.
//!
//! Neither has state. A script keeps the total time or the frame count in local variables if it needs them.

use crate::gfx::{Point, Shape};
use yomi_core::{
    CommandError, FromValue, IntoValue, Package, PackageReg, Registry, Ty, Value, YomiType,
};

/// The input of one frame.
#[derive(Debug, Clone, Default, PartialEq, YomiType)]
#[yomi(namespace = "frame")]
pub struct Input {
    /// The cursor on the canvas, or `None` when it is outside the window.
    #[yomi(default)]
    pub mouse: Option<Point>,
    /// The mouse buttons held down: `"left"`, `"right"`, `"middle"`.
    #[yomi(default)]
    pub mouse_down: Vec<String>,
    /// The mouse buttons pressed in this frame.
    #[yomi(default)]
    pub mouse_pressed: Vec<String>,
    /// The mouse buttons released in this frame.
    #[yomi(default)]
    pub mouse_released: Vec<String>,
    /// The keys held down, by the W3C `KeyboardEvent.code` names (`"KeyA"`, `"Space"`, `"ArrowLeft"`).
    #[yomi(default)]
    pub keys_down: Vec<String>,
    /// The keys pressed in this frame.
    #[yomi(default)]
    pub keys_pressed: Vec<String>,
    /// The keys released in this frame.
    #[yomi(default)]
    pub keys_released: Vec<String>,
    /// The text typed in this frame.
    #[yomi(default)]
    pub text: String,
    /// The wheel movement of this frame (up is positive).
    #[yomi(default)]
    pub wheel: f64,
    /// The gamepad buttons held down (of all gamepads), by the names of their places: `"South"`, `"East"`, `"West"`,
    /// `"North"`, `"LeftTrigger"`, `"LeftTrigger2"`, `"RightTrigger"`, `"RightTrigger2"`, `"Select"`, `"Start"`, `"Mode"`,
    /// `"LeftThumb"`, `"RightThumb"`, `"DPadUp"`, `"DPadDown"`, `"DPadLeft"`, `"DPadRight"`.
    #[yomi(default)]
    pub pads_down: Vec<String>,
    /// The gamepad buttons pressed in this frame.
    #[yomi(default)]
    pub pads_pressed: Vec<String>,
    /// The gamepad buttons released in this frame.
    #[yomi(default)]
    pub pads_released: Vec<String>,
    /// The left stick, from -1 to 1 on each axis (right and down are positive); (0, 0) without a gamepad.
    #[yomi(default)]
    pub left_stick: Point,
    /// The right stick, the same as `left_stick`.
    #[yomi(default)]
    pub right_stick: Point,
    /// The text being composed in the input method (not yet committed; committed text goes to `text`). Empty when
    /// nothing is being composed.
    #[yomi(default)]
    pub preedit: String,
}

/// What `frame::next` returns: the seconds since the last frame and the input of this frame.
#[derive(Debug, Clone, Default, PartialEq, YomiType)]
#[yomi(namespace = "frame")]
pub struct Tick {
    /// The seconds since the last frame (0 or more).
    #[yomi(default)]
    pub dt: f64,
    /// The input of this frame.
    #[yomi(default)]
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

/// A recorded run of frames: the seed and the start label of the run, and the [`Tick`] given at each frame.
///
/// Its JSON form is the file that `play::recorded` reads in tests ([`crate::play`]) and that the Playground saves:
/// `{ "seed": 7, "start": "main::start", "ticks": [{ "dt": 0.016, "input": { … } }] }`. `start` and the fields of
/// `input` can be left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameRecording {
    /// The seed of the random numbers of the run.
    pub seed: u64,
    /// The start label of the run.
    pub start: String,
    /// The `frame::Tick` given at each frame, in order.
    pub ticks: Vec<Tick>,
}

/// Why [`FrameRecording::from_json`] cannot read a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingError {
    /// The frame (from 0) whose tick cannot be read, or `None` when the text as a whole is not a recording.
    pub frame: Option<usize>,
}

impl core::fmt::Display for RecordingError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.frame {
            Some(n) => write!(f, "the tick of frame {n} of the recording cannot be read"),
            None => write!(f, "not a recording of frames"),
        }
    }
}

impl core::error::Error for RecordingError {}

impl FrameRecording {
    /// The JSON form (one line).
    pub fn to_json(&self) -> String {
        let start = serde_json::Value::from(self.start.as_str());
        let ticks: Vec<String> = self
            .ticks
            .iter()
            .map(|t| t.clone().into_value().to_json())
            .collect();
        format!(
            r#"{{"seed":{},"start":{start},"ticks":[{}]}}"#,
            self.seed,
            ticks.join(",")
        )
    }

    /// Reads the JSON form. `registry` has the types of this package.
    pub fn from_json(registry: &Registry, json: &str) -> Result<Self, RecordingError> {
        let whole = RecordingError { frame: None };
        let doc: serde_json::Value = serde_json::from_str(json).map_err(|_| whole.clone())?;
        let seed = doc["seed"].as_u64().ok_or_else(|| whole.clone())?;
        let start = match &doc["start"] {
            serde_json::Value::Null => String::new(),
            s => s.as_str().ok_or_else(|| whole.clone())?.to_string(),
        };
        let ty: Ty = Tick::ty();
        let blank = Tick::default().into_value().to_json();
        let blank: serde_json::Value = serde_json::from_str(&blank).map_err(|_| whole.clone())?;
        let ticks = doc["ticks"]
            .as_array()
            .ok_or(whole)?
            .iter()
            .enumerate()
            .map(|(n, t)| {
                registry
                    .value_from_json(&ty, &with_defaults(t, &blank).to_string())
                    .ok()
                    .and_then(|v| Tick::from_value(&v))
                    .ok_or(RecordingError { frame: Some(n) })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { seed, start, ticks })
    }
}

/// `tick` with the fields it leaves out (of the tick and of its input) taken from `blank`.
fn with_defaults(tick: &serde_json::Value, blank: &serde_json::Value) -> serde_json::Value {
    let (serde_json::Value::Object(given), serde_json::Value::Object(blank)) = (tick, blank) else {
        return tick.clone();
    };
    let mut all = blank.clone();
    for (name, value) in given {
        let value = match (name.as_str(), blank.get(name)) {
            ("input", Some(b)) => with_defaults(value, b),
            _ => value.clone(),
        };
        all.insert(name.clone(), value);
    }
    all.into()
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

/// Where a `frame::next` stop asks for the input method (`args` of `Yield::Stop`): the point of the first
/// `gfx::Shape::Ime` in the shapes (in canvas coordinates, after the transforms of the enclosing groups), or `None` when
/// the input method should be off.
pub fn ime(args: &[Value]) -> Option<Point> {
    crate::gfx::ime_point(&shapes(args)?)
}

/// The size of a `frame::size` stop (`args` of `Yield::Stop`). `None` if the arguments are not those of `frame::size`.
pub fn size(args: &[Value]) -> Option<(i64, i64)> {
    match args {
        [Value::Int(w), Value::Int(h)] => Some((*w, *h)),
        _ => None,
    }
}

/// Whether the seconds since the last frame are not negative (`frame.negative_delta`), for a stop command that also
/// returns a frame.
pub fn check_delta(dt: f64) -> Result<(), CommandError> {
    if dt >= 0.0 {
        Ok(())
    } else {
        Err(CommandError::with_code(
            "frame.negative_delta",
            [("value", dt.to_string().into())],
        ))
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
        .param_names(&["width", "height"]);
        reg.ty::<Input>().ty::<Tick>();
        reg.stop_validated::<(Vec<Shape>,), Tick, _, _>(
            "frame::next",
            |_| Ok(()),
            |_, tick| check_delta(tick.dt),
        )
        .param_names(&["shapes"])
        .no_history();
        reg.stop_validated::<(), Tick, _, _>(
            "frame::tick",
            |_| Ok(()),
            |_, tick| check_delta(tick.dt),
        )
        .no_history();
    }
}
