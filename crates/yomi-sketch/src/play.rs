//! The `play` package and the runner of tests (`spec/packages/play.md`): a `#[test]` label starts the game with `spawn`
//! and takes it on frame by frame with these stop commands.
//!
//! - `play::frame(input: frame::Input)`: one frame with this input.
//! - `play::frames(count: int, input: frame::Input)`: `count` frames, each with this input.
//! - `play::recorded(name: str)`: the frames of a recording ([`FrameRecording`]).
//!
//! In a frame, every other flow that waits at `frame::next` or `frame::tick` gets the same [`Tick`], and all run until they
//! wait again. A `flow::wait` ends on a virtual clock ([`yomi_core::tools::clock`]): each frame passes its `dt`, and when only
//! waits are left, the clock goes on to the next one. Only [`run_test`] answers these commands. A host with packages of its own calls it from its own tests:
//!
//! ```
//! use yomi_core::{CompileOptions, Registry, StepRate, Source, compile};
//! use yomi_sketch::play::{TestOptions, run_test};
//!
//! let mut reg = Registry::new();
//! yomi_sketch::register(&mut reg).unwrap();
//! let src = "use sketch::frame\nuse sketch::play\n\nsave var x: float = 0.0\n\nlabel start {\n  loop {\n    let { dt } = @frame::tick()\n    x += dt\n  }\n}\n\n#[test]\nlabel moves_one_a_second {\n  spawn start()\n  @play::frames(60, frame::Input::default())\n  assert(x > 0.99 && x < 1.01)\n}\n";
//! let (program, _) = compile(&[Source::core("main", src)], &reg, &CompileOptions::default()).unwrap();
//! for test in program.tests() {
//!     let report = run_test(&program, &reg, test, &mut TestOptions::new());
//!     assert_eq!(report.error, None, "{}", test.name());
//!     assert_eq!(report.frames, 60);
//! }
//! ```

use std::collections::VecDeque;

use crate::frame::{FrameRecording, Input, Tick, shapes};
use crate::gfx::Shape;
use yomi_core::tools::clock;
use yomi_core::{
    CommandError, FiberId, FromValue, Input as Answer, IntoValue, Package, PackageReg, Program,
    Registry, StepRate, TestInfo, Value, Vm, VmConfig, VmError, Yield,
};

/// The most frames of one test, unless [`TestOptions::max_frames`] says otherwise.
pub const MAX_FRAMES: usize = 100_000;

/// The `play` package. Register [`crate::frame::Frame`] first ([`crate::register`] does all).
pub struct Play;

impl Package for Play {
    const NAME: &'static str = "play";
    const NAMESPACE: Option<&'static str> = Some("sketch");
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.stop::<(Input,), ()>("play::frame")
            .param_names(&["input"])
            .no_history();
        reg.stop_checked::<(i64, Input), (), _>("play::frames", |(count, _)| {
            if count >= 0 {
                Ok(())
            } else {
                Err(CommandError::with_code(
                    "play.negative_count",
                    [("count", count.into())],
                ))
            }
        })
        .param_names(&["count", "input"])
        .no_history();
        reg.stop::<(String,), ()>("play::recorded")
            .param_names(&["name"])
            .no_history();
    }
}

type ReadRecording<'a> = Box<dyn FnMut(&str) -> Option<String> + 'a>;
type Draw<'a> = Box<dyn FnMut(Vec<Shape>) + 'a>;

/// What a stop command of another package does in a test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The game waits at it, and the frames of the test go to it.
    Frame,
    /// The test takes the game on with it by one frame without input.
    Test,
}

/// Takes the stop commands of another package on in a test ([`TestOptions::player`]).
pub trait Player {
    /// A test begins.
    fn begin(&mut self);

    /// What the stop command does (`None`: it is not one of the package).
    fn role(&self, command: &str) -> Option<Role>;

    /// Gives a frame to the flows that wait at the commands of [`Role::Frame`]: the flows that go on, and their values.
    /// `given` are the arguments of the command of [`Role::Test`] that the frame is from.
    fn frame(
        &mut self,
        vm: &Vm<'_>,
        registry: &Registry,
        tick: &Tick,
        given: Option<&[Value]>,
    ) -> Result<Vec<(FiberId, Value)>, CommandError>;
}

/// How [`run_test`] runs a test.
pub struct TestOptions<'a> {
    max_frames: usize,
    max_cost: Option<u64>,
    recordings: Option<ReadRecording<'a>>,
    draw: Option<Draw<'a>>,
    step_rate: Option<StepRate>,
    player: Option<Box<dyn Player + 'a>>,
}

impl Default for TestOptions<'_> {
    fn default() -> Self {
        Self {
            max_frames: MAX_FRAMES,
            max_cost: None,
            recordings: None,
            draw: None,
            step_rate: None,
            player: None,
        }
    }
}

impl<'a> TestOptions<'a> {
    /// [`MAX_FRAMES`] frames, the default limit of work, and no recordings.
    pub fn new() -> Self {
        Self::default()
    }

    /// The most frames of one test, and the most `flow::wait`s that end in it.
    #[must_use]
    pub fn max_frames(mut self, frames: usize) -> Self {
        self.max_frames = frames;
        self
    }

    /// The most work between two stop points ([`VmConfig::max_cost_per_run`]).
    #[must_use]
    pub fn max_cost(mut self, cost: u64) -> Self {
        self.max_cost = Some(cost);
        self
    }

    /// Counts `flow::wait` in fixed steps ([`VmConfig::step_rate`]).
    #[must_use]
    pub fn step_rate(mut self, rate: Option<StepRate>) -> Self {
        self.step_rate = rate;
        self
    }

    /// Reads the text of the recording of a name, `None` when there is none.
    #[must_use]
    pub fn recordings(mut self, read: impl FnMut(&str) -> Option<String> + 'a) -> Self {
        self.recordings = Some(Box::new(read));
        self
    }

    /// Takes the stop commands of another package on, such as those of `ui` (`yomi_ui::UiPlayer`).
    #[must_use]
    pub fn player(mut self, player: impl Player + 'a) -> Self {
        self.player = Some(Box::new(player));
        self
    }

    /// Receives the shapes of every frame that is drawn (`frame::next`).
    #[must_use]
    pub fn draw(mut self, draw: impl FnMut(Vec<Shape>) + 'a) -> Self {
        self.draw = Some(Box::new(draw));
        self
    }
}

/// The result of a test.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TestReport {
    /// The frames given to the game.
    pub frames: usize,
    /// Why the test failed, or `None` when it passed.
    pub error: Option<VmError>,
}

/// Runs a test of `program` ([`Program::tests`]), a `fn` or a label, in a new VM with the seed of the test.
///
/// A label fails at a runtime error of any flow, at a warning of a command ([`Vm::command_warnings`]), at a stop point other than those of `frame`, `play` and [`TestOptions::player`] and `flow::wait`
/// (`play.unanswered`), where a command of `play` cannot go on (`play.nothing_waits`, `play.too_many_frames` and the
/// errors of recordings), and after more than [`TestOptions::max_frames`] waits (`play.too_many_waits`).
pub fn run_test(
    program: &Program,
    registry: &Registry,
    test: &TestInfo,
    options: &mut TestOptions<'_>,
) -> TestReport {
    let mut frames = 0;
    let error = run(program, registry, test, options, &mut frames).err();
    TestReport { frames, error }
}

struct Stop {
    fiber: FiberId,
    command: String,
    args: Vec<Value>,
}

fn waiting(vm: &Vm<'_>, registry: &Registry) -> Vec<Stop> {
    vm.waiting()
        .into_iter()
        .filter_map(|y| match y {
            Yield::Stop {
                command,
                args,
                fiber,
                ..
            } => Some(Stop {
                fiber,
                command: registry.command(command).name.to_string(),
                args: args.to_vec(),
            }),
            _ => None,
        })
        .collect()
}

fn run(
    program: &Program,
    registry: &Registry,
    test: &TestInfo,
    options: &mut TestOptions<'_>,
    frames: &mut usize,
) -> Result<(), VmError> {
    let mut config = VmConfig::default()
        .start("")
        .seed(test.seed())
        .step_rate(options.step_rate);
    if options.max_cost.is_some() {
        config = config.max_cost_per_run(options.max_cost);
    }
    let mut vm = Vm::new(program, registry, config)?;
    if !test.is_label() {
        return vm.call_fn(test.name(), Vec::new()).map(|_| ());
    }
    vm.start_label(test.name(), Vec::new())?;
    if let Some(p) = &mut options.player {
        p.begin();
    }
    let mut waits_ended = 0;
    let mut resumed = true;
    // The flow at a command of `play` and the frames it still has to give
    let mut playing: Option<Playing> = None;
    loop {
        // Runs every flow until it waits (a frame that only passes time resumes none)
        if !vm.is_stopped() || resumed {
            let stop = vm.run()?;
            if let Some(f) = vm.failed_fibers().first() {
                return Err(f.error.clone());
            }
            if let Some(w) = vm.command_warnings().first() {
                return Err(w.to_error());
            }
            if !matches!(stop, Yield::Stop { .. }) {
                return Ok(());
            }
        }
        resumed = true;
        let stops = waiting(&vm, registry);
        if let Some(s) = stops.iter().find(|s| s.command == "frame::size") {
            vm.resume_fiber(s.fiber, Answer::Return(Value::Unit))?;
            continue;
        }
        let unanswered = |vm: &mut Vm<'_>, s: &Stop| {
            let e =
                CommandError::with_code("play.unanswered", [("stop", s.command.as_str().into())]);
            vm.stop_error(s.fiber, e)
        };
        let is_frame = |s: &&Stop| matches!(s.command.as_str(), "frame::next" | "frame::tick");
        let role = |s: &Stop| options.player.as_ref().and_then(|p| p.role(&s.command));
        let shows = stops.iter().any(|s| role(s) == Some(Role::Frame));
        let is_play = |s: &&Stop| {
            matches!(
                s.command.as_str(),
                "play::frame" | "play::frames" | "play::recorded"
            ) || role(s) == Some(Role::Test)
        };
        let is_wait = |s: &&Stop| s.command == "flow::wait";
        if let Some(s) = stops
            .iter()
            .find(|s| !is_frame(s) && !is_play(s) && !is_wait(s) && role(s).is_none())
        {
            return Err(unanswered(&mut vm, s));
        }
        let next_wait = clock::next_wait(&vm);
        if let Some((fiber, left)) = next_wait
            && (left.is_zero() || (playing.is_none() && !stops.iter().any(|s| is_play(&s))))
        {
            if waits_ended >= options.max_frames {
                let e = CommandError::with_code(
                    "play.too_many_waits",
                    [("max", (options.max_frames as i64).into())],
                );
                return Err(vm.stop_error(fiber, e));
            }
            waits_ended += 1;
            clock::pass(&mut vm, left)?;
            vm.resume_fiber(fiber, Answer::Return(Value::Unit))?;
            continue;
        }
        let now = match &mut playing {
            Some(p) => p,
            None => {
                let Some(s) = stops.iter().find(is_play) else {
                    // Only the game waits: no flow takes it on
                    return Err(unanswered(&mut vm, &stops[0]));
                };
                let given = role(s).is_some().then(|| s.args.clone());
                let ticks = match given {
                    Some(_) => VecDeque::from([Tick::idle(crate::TOOL_FRAME_SECONDS)]),
                    None => ticks_of(s, registry, test, options)
                        .map_err(|e| vm.stop_error(s.fiber, e))?,
                };
                playing.insert(Playing {
                    fiber: s.fiber,
                    ticks,
                    given,
                })
            }
        };
        let fiber = now.fiber;
        let Some(tick) = now.ticks.pop_front() else {
            playing = None;
            vm.resume_fiber(fiber, Answer::Return(Value::Unit))?;
            continue;
        };
        if *frames >= options.max_frames {
            let e = CommandError::with_code(
                "play.too_many_frames",
                [("max", (options.max_frames as i64).into())],
            );
            return Err(vm.stop_error(fiber, e));
        }
        clock::pass(&mut vm, clock::duration(tick.dt))?;
        resumed = false;
        let answers = match &mut options.player {
            Some(p) => p
                .frame(&vm, registry, &tick, now.given.as_deref())
                .map_err(|e| vm.stop_error(fiber, e))?,
            None => Vec::new(),
        };
        for (fiber, value) in answers {
            resumed = true;
            vm.resume_fiber(fiber, Answer::Return(value))?;
        }
        for s in stops.iter().filter(is_frame) {
            resumed = true;
            if s.command == "frame::next"
                && let Some(draw) = &mut options.draw
                && let Some(shapes) = shapes(&s.args)
            {
                draw(shapes);
            }
            vm.resume_fiber(s.fiber, Answer::Return(tick.clone().into_value()))?;
        }
        if !resumed && !shows && next_wait.is_none() {
            let e = CommandError::with_code("play.nothing_waits", []);
            return Err(vm.stop_error(fiber, e));
        }
        *frames += 1;
    }
}

/// The flow at a command that takes the game on, and the frames it still has to give.
struct Playing {
    fiber: FiberId,
    ticks: VecDeque<Tick>,
    /// The arguments of a command of [`Role::Test`].
    given: Option<Vec<Value>>,
}

/// The frames that a stop at a command of `play` gives.
fn ticks_of(
    stop: &Stop,
    registry: &Registry,
    test: &TestInfo,
    options: &mut TestOptions<'_>,
) -> Result<VecDeque<Tick>, CommandError> {
    let tick = |input: &Value| Tick {
        dt: crate::TOOL_FRAME_SECONDS,
        input: Input::from_value(input).unwrap_or_default(),
    };
    match stop.args.as_slice() {
        [Value::Int(count), input] => {
            // One more than the most is enough to go past the limit. A count that is no `usize` (32 bits) is not negative
            let count = usize::try_from(*count)
                .unwrap_or(usize::MAX)
                .min(options.max_frames.saturating_add(1));
            Ok(std::iter::repeat_n(tick(input), count).collect())
        }
        [Value::Str(name)] => {
            let error = |code| CommandError::with_code(code, [("name", name.to_string().into())]);
            let text = options
                .recordings
                .as_mut()
                .and_then(|read| read(name))
                .ok_or_else(|| error("play.recording_not_found"))?;
            let recording = FrameRecording::from_json(registry, &text)
                .map_err(|_| error("play.invalid_recording"))?;
            if recording.seed != test.seed() {
                return Err(error("play.seed_mismatch")
                    .arg("recorded", recording.seed.to_string())
                    .arg("seed", test.seed().to_string()));
            }
            Ok(recording.ticks.into())
        }
        [input] => Ok(VecDeque::from([tick(input)])),
        _ => Ok(VecDeque::new()),
    }
}
