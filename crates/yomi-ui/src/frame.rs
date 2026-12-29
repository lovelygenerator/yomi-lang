//! `ui::frame`: what it returns, and the input that is left for the script after the parts took theirs.

use std::collections::BTreeSet;

use yomi_core::{CommandError, YomiType};
use yomi_sketch::frame::Input;
use yomi_sketch::gfx::Point;

use crate::input::{own_keys, scrolls_at, takes_keys, writes};
use crate::layout::Laid;
use crate::node::{Event, Node, check_event};
use crate::{UiInput, UiState};

/// The keys that a part with the focus takes.
const KEYS: [&str; 9] = [
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Tab",
    "Enter",
    "NumpadEnter",
    "Space",
    "Escape",
];
/// The buttons with the keys that they are for a canvas.
const PADS: [(&str, &str); 6] = [
    ("DPadUp", "ArrowUp"),
    ("DPadDown", "ArrowDown"),
    ("DPadLeft", "ArrowLeft"),
    ("DPadRight", "ArrowRight"),
    ("South", "Enter"),
    ("East", "Escape"),
];

/// What `ui::frame` returns: a frame of a tree.
#[derive(Debug, Clone, Default, PartialEq, YomiType)]
#[yomi(namespace = "ui")]
pub struct Tick {
    /// The seconds since the last frame (0 or more).
    #[yomi(default)]
    pub dt: f64,
    /// The input of this frame that no part took.
    #[yomi(default)]
    pub input: Input,
    /// What the person did on the parts in this frame, in order.
    #[yomi(default)]
    pub events: Vec<Event>,
}

impl Tick {
    /// A frame of [`yomi_sketch::TOOL_FRAME_SECONDS`] without input besides the event, for tools and tests.
    pub fn idle(event: Option<Event>) -> Self {
        Self {
            dt: yomi_sketch::TOOL_FRAME_SECONDS,
            input: Input::default(),
            events: event.into_iter().collect(),
        }
    }

    /// Whether it can be the answer to the shown tree.
    pub(crate) fn check(&self, node: &Node) -> Result<(), CommandError> {
        yomi_sketch::frame::check_delta(self.dt)?;
        let mut events = self.events.iter();
        events.try_for_each(|e| check_event(node, e, "ui::frame"))
    }
}

/// Who has the keys in a frame.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Keys {
    /// The script, except Tab.
    Script,
    /// The part that has the focus, or the parts in front.
    Part,
    /// A part that a person writes in.
    Text,
}

/// What the parts took that is still held down, which stays theirs until it is let go.
#[derive(Debug, Clone, Default)]
pub(crate) struct Taken {
    keys: BTreeSet<String>,
    pads: BTreeSet<String>,
    mouse: bool,
    stick: bool,
}

impl Taken {
    /// The input that is left for the script. `shown` is the tree of `ui::frame`, laid out before it takes `given`, and
    /// `trees` are that one and the overlays.
    pub(crate) fn rest<'a>(
        &mut self,
        input: &Input,
        given: &UiInput,
        shown: (&Laid, &UiState),
        trees: impl Iterator<Item = (&'a Laid, &'a UiState)> + Clone,
    ) -> Input {
        let who = match shown {
            (laid, state) if writes(laid, state) => Keys::Text,
            (laid, state) if takes_keys(laid, state) => Keys::Part,
            _ => Keys::Script,
        };
        // Also in a dialog, a canvas shares its keys with the script
        let own = own_keys(shown.0, shown.1);
        let shared = |k: &str| own.iter().any(|o| o == k);
        let mut rest = input.clone();
        let theirs = |k: &str| match who {
            Keys::Script => k == "Tab",
            Keys::Part => KEYS.contains(&k) && !shared(k),
            Keys::Text => true,
        };
        without(
            &mut self.keys,
            &mut rest.keys_pressed,
            &mut rest.keys_down,
            theirs,
        );
        let theirs = |b: &str| {
            let pad = PADS.iter().find(|(pad, _)| *pad == b);
            who != Keys::Script && pad.is_some_and(|(_, k)| !shared(k))
        };
        without(
            &mut self.pads,
            &mut rest.pads_pressed,
            &mut rest.pads_down,
            theirs,
        );
        if who == Keys::Text {
            rest.text.clear();
            rest.preedit.clear();
        }

        let center = Point { x: 0.0, y: 0.0 };
        self.stick &= UiInput::from(input).is_tilted();
        let steers = PADS[..4].iter().any(|(_, k)| shared(k));
        self.stick |= who != Keys::Script && !steers && UiInput::from(input).is_tilted();
        if self.stick {
            rest.left_stick = center;
        }

        if let Some(at) = given.pointer {
            if given.pressed {
                self.mouse = trees.clone().any(|(laid, state)| laid.covers(state, at));
                if self.mouse {
                    rest.mouse_pressed.retain(|b| b != "left");
                }
            }
            if given.wheel != 0.0
                && trees
                    .clone()
                    .any(|(l, s)| scrolls_at(l, s, at, given.wheel))
            {
                rest.wheel = 0.0;
            }
        }
        if self.mouse {
            rest.mouse_down.retain(|b| b != "left");
        }
        self.mouse &= input.mouse_down.iter().any(|b| b == "left");
        rest
    }
}

/// Takes the names that are `theirs` out of those pressed, and those out of the ones held down until they are let go.
fn without(
    taken: &mut BTreeSet<String>,
    pressed: &mut Vec<String>,
    down: &mut Vec<String>,
    theirs: impl Fn(&str) -> bool,
) {
    taken.retain(|k| down.contains(k) && !pressed.contains(k));
    pressed.retain(|k| {
        let theirs = theirs(k);
        if theirs {
            taken.insert(k.clone());
        }
        !theirs
    });
    down.retain(|k| !taken.contains(k));
}
