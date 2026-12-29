//! Tests of screens: what answers `ui::show`, `ui::frame` and `ui::answer` in a `#[test]` label ([`yomi_sketch::play`]).

use yomi_core::{CommandError, FiberId, FromValue, IntoValue, Registry, Value, Vm};
use yomi_sketch::frame::Tick;
use yomi_sketch::gfx::Size;
use yomi_sketch::play::{Player, Role};

use crate::node::Event;
use crate::view::{Waiting, waiting};
use crate::{PlainHost, UiInput, UiView};

/// The size of the screen in tests.
const SCREEN: Size = Size {
    w: 1280.0,
    h: 720.0,
};
/// The pixels that one step of the wheel scrolls.
const WHEEL: f64 = 100.0;

/// Takes the trees of `ui` on in the tests of [`yomi_sketch::play::run_test`]
/// ([`yomi_sketch::play::TestOptions::player`]): the input of each frame goes to the parts of the tree that is shown, laid
/// out on a screen of 1280 × 720 with an estimate of the sizes of texts, and `ui::answer` gives an event.
#[derive(Debug, Default)]
pub struct UiPlayer {
    view: UiView,
}

impl Player for UiPlayer {
    fn begin(&mut self) {
        self.view = UiView::default();
    }

    fn role(&self, command: &str) -> Option<Role> {
        match command {
            "ui::answer" => Some(Role::Test),
            "ui::show" | "ui::frame" => Some(Role::Frame),
            _ => None,
        }
    }

    fn frame(
        &mut self,
        vm: &Vm<'_>,
        registry: &Registry,
        tick: &Tick,
        given: Option<&[Value]>,
    ) -> Result<Vec<(FiberId, Value)>, CommandError> {
        if let Some(args) = given {
            let Some(Waiting {
                fiber, every_frame, ..
            }) = waiting(vm, registry)
            else {
                return Err(CommandError::with_code("ui.nothing_shown", []));
            };
            let event = args.first().and_then(Event::from_value);
            let answer = event.map(|e| answer_of(every_frame, tick, e));
            return Ok(answer.into_iter().map(|a| (fiber, a)).collect());
        }
        let mut input = UiInput::from(tick);
        input.wheel *= WHEEL;
        let frame = self
            .view
            .advance(vm, registry, SCREEN, &PlainHost, Some(tick), &input);
        Ok(frame.and_then(|f| f.answer).into_iter().collect())
    }
}

#[cfg(feature = "frame")]
fn answer_of(every_frame: bool, tick: &Tick, event: Event) -> Value {
    if !every_frame {
        return event.into_value();
    }
    let tick = crate::frame::Tick {
        dt: tick.dt,
        input: tick.input.clone(),
        events: vec![event],
    };
    tick.into_value()
}

#[cfg(not(feature = "frame"))]
fn answer_of(_: bool, _: &Tick, event: Event) -> Value {
    event.into_value()
}
