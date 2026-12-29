//! What is on the screen of a run: the tree of `ui::show` and the overlays, with the focus and the scroll positions of each
//! (`UiView`).

use std::collections::BTreeMap;

use yomi_core::{FiberId, IntoValue, Registry, Value, Vm, Yield};
use yomi_sketch::frame;
use yomi_sketch::gfx::{Point, Shape, Size};

use crate::draw::draw_toast;
#[cfg(feature = "frame")]
use crate::frame::{Taken, Tick};
use crate::input::{UiInput, UiState, events, settle};
use crate::layout::{Laid, Looks, layout};
use crate::node::{Event, Node};
use crate::package::{Toast, Ui, UiSlice, shown};
use crate::style::UiHost;

const ORIGIN: Point = Point { x: 0.0, y: 0.0 };

/// The trees that a run shows, for a host that calls [`UiView::advance`] (or [`UiView::frame`]) every frame. The trees are laid out again only when
/// they or the size of the screen change, or a list opens or closes.
#[derive(Debug, Clone, Default)]
pub struct UiView {
    shown: Tree,
    overlays: BTreeMap<String, Tree>,
    /// The number of the last notice, and the seconds that it is still shown.
    toast: Option<(i64, f64)>,
    #[cfg(feature = "frame")]
    taken: Taken,
}

/// The stop point that shows a tree.
pub(crate) struct Waiting {
    pub fiber: FiberId,
    pub node: Node,
    /// It is `ui::frame`.
    pub every_frame: bool,
}

/// The first stop point that waits with a tree (`ui::show` or `ui::frame`).
pub(crate) fn waiting(vm: &Vm<'_>, registry: &Registry) -> Option<Waiting> {
    vm.waiting().iter().find_map(|y| {
        let Yield::Stop {
            command,
            args,
            fiber,
            ..
        } = y
        else {
            return None;
        };
        let every_frame = match registry.command(*command).name.as_str() {
            "ui::show" => false,
            "ui::frame" => true,
            _ => return None,
        };
        Some(Waiting {
            fiber: *fiber,
            node: shown(args)?,
            every_frame,
        })
    })
}

/// A tree with its layout, and the state that stays when the script changes the tree.
#[derive(Debug, Clone, Default)]
struct Tree {
    laid: Option<(Node, Size, Laid)>,
    state: UiState,
}

/// What a frame draws, and what a person did in it.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct UiFrame {
    /// The shapes of the overlays from back to front, then those of the shown tree.
    pub shapes: Vec<Shape>,
    /// What to resume `ui::show` with (from [`UiView::frame`]).
    pub event: Option<Event>,
    /// The flow to resume, and the value (from [`UiView::advance`]).
    pub answer: Option<(FiberId, Value)>,
    /// The name that `.action` gave to the part pressed in an overlay.
    pub action: Option<String>,
    /// What happened that a game may play a sound for, in order.
    pub cues: Vec<UiCue>,
    /// Where the input method shows its candidates, while a person writes in a text. Without it, the host turns the input
    /// method (and the keyboard on the screen) off.
    pub ime: Option<Point>,
}

/// What happened on the trees in a frame, for a host that plays sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum UiCue {
    /// The pointer came over another part.
    Hover,
    /// The focus moved by a key or a gamepad.
    Focus,
    /// A button or an area was pressed.
    Press,
    /// Something was chosen or changed (not each letter of a text, each point on a canvas or the scale of a pan).
    Change,
    /// A list, a calendar, a color picker, a dialog or a popover opened.
    Open,
    /// The person went back (`Event::Dismissed`), or closed what was open.
    Back,
}

impl UiCue {
    /// The name in lower case (`"hover"`), for hosts in other languages.
    pub fn name(self) -> &'static str {
        match self {
            UiCue::Hover => "hover",
            UiCue::Focus => "focus",
            UiCue::Press => "press",
            UiCue::Change => "change",
            UiCue::Open => "open",
            UiCue::Back => "back",
        }
    }
}

impl UiView {
    /// Takes one frame of input and gives the shapes. `shown` is the tree of the `ui::show` that waits, `slice` the state of the
    /// package. The shown tree is in front and gets the keys; the pointer goes to the frontmost tree that has a part under
    /// it.
    pub fn frame(
        &mut self,
        shown: Option<&Node>,
        slice: &UiSlice,
        size: Size,
        host: &dyn UiHost,
        given: &UiInput,
    ) -> UiFrame {
        self.shown.state.every_frame = false;
        let (mut out, events) = self.pass(shown, slice, size, host, given);
        out.event = events.into_iter().next();
        out
    }

    /// Takes one frame on for `vm`: like [`UiView::frame`] with the tree of the first `ui::show` or `ui::frame` that waits,
    /// and gives the answer for it. `tick` is the frame as for `frame::next` (`None`: only draw), and `given` the same input
    /// for the parts, usually `UiInput::from(tick)` with the wheel in pixels. `None` when nothing is shown.
    pub fn advance(
        &mut self,
        vm: &Vm<'_>,
        registry: &Registry,
        size: Size,
        host: &dyn UiHost,
        tick: Option<&frame::Tick>,
        given: &UiInput,
    ) -> Option<UiFrame> {
        let waits = waiting(vm, registry);
        let empty = UiSlice::default();
        let slice = vm.package_state::<Ui>().unwrap_or(&empty);
        if waits.is_none() && slice.is_empty() {
            return None;
        }
        let every_frame = waits.as_ref().is_some_and(|w| w.every_frame);
        self.shown.state.every_frame = every_frame;
        let node = waits.as_ref().map(|w| &w.node);
        #[cfg(feature = "frame")]
        let rest = match (node, tick) {
            (Some(node), Some(tick)) if every_frame => {
                self.shown.lay(node, size, host);
                // An overlay added since the last frame covers the script's input from its first frame
                self.overlays
                    .retain(|id, _| slice.overlays.iter().any(|o| o.id == *id));
                for o in &slice.overlays {
                    let tree = self.overlays.entry(o.id.clone()).or_default();
                    tree.lay(&o.node, size, host);
                }
                self.rest(&tick.input, given)
            }
            _ => {
                self.taken = Taken::default();
                None
            }
        };
        let (mut out, events) = self.pass(node, slice, size, host, given);
        out.answer = waits.zip(tick).and_then(|(w, _tick)| {
            #[cfg(feature = "frame")]
            if every_frame {
                let tick = Tick {
                    dt: _tick.dt,
                    input: rest.unwrap_or_default(),
                    events,
                };
                return Some((w.fiber, tick.into_value()));
            }
            Some((w.fiber, events.into_iter().next()?.into_value()))
        });
        Some(out)
    }

    /// The input that the parts leave for the script.
    #[cfg(feature = "frame")]
    fn rest(&mut self, input: &frame::Input, given: &UiInput) -> Option<frame::Input> {
        let (_, _, shown) = self.shown.laid.as_ref()?;
        let trees = std::iter::once(&self.shown).chain(self.overlays.values());
        let trees = trees.filter_map(|t| Some((&t.laid.as_ref()?.2, &t.state)));
        let shown = (shown, &self.shown.state);
        Some(self.taken.rest(input, given, shown, trees))
    }

    fn pass(
        &mut self,
        shown: Option<&Node>,
        slice: &UiSlice,
        size: Size,
        host: &dyn UiHost,
        given: &UiInput,
    ) -> (UiFrame, Vec<Event>) {
        let mut out = UiFrame::default();
        let mut events = Vec::new();
        let overlays = &slice.overlays;
        self.overlays
            .retain(|id, _| overlays.iter().any(|o| o.id == *id));
        let mut rest = given.clone();
        let theme = slice.theme.as_deref();
        if let Some(node) = shown {
            self.shown.state.set_theme(theme);
            events = self.shown.input(node, size, host, &rest, &mut out.cues);
            rest = self.shown.behind(rest);
        }
        rest = UiInput {
            dt: rest.dt,
            pointer: rest.pointer,
            pressed: rest.pressed,
            released: rest.released,
            wheel: rest.wheel,
            ..UiInput::default()
        };
        for o in overlays.iter().rev() {
            let tree = self.overlays.entry(o.id.clone()).or_default();
            tree.state.set_theme(theme);
            let did = tree.input(&o.node, size, host, &rest, &mut out.cues);
            if let Some(Event::Pressed(id)) = did.into_iter().next() {
                let laid = tree.laid.as_ref().map(|(_, _, laid)| laid);
                out.action = laid.and_then(|l| l.action(&id)).map(str::to_string);
            }
            rest = tree.behind(rest);
        }
        for o in overlays {
            if let Some(tree) = self.overlays.get(&o.id) {
                tree.draw(host, &mut out.shapes);
            }
        }
        if shown.is_some() {
            self.shown.draw(host, &mut out.shapes);
            let laid = self.shown.laid.as_ref();
            out.ime = laid.and_then(|(_, _, laid)| laid.ime(&self.shown.state, host));
        }
        if let Some(toast) = &slice.toast
            && self.shows(toast, given.dt)
        {
            let theme = &host.theme(theme);
            draw_toast(&toast.text, size, Looks { host, theme }, &mut out.shapes);
        }
        (out, events)
    }

    /// Whether the notice is still there, `dt` seconds later.
    fn shows(&mut self, toast: &Toast, dt: f64) -> bool {
        let left = match self.toast {
            Some((serial, left)) if serial == toast.serial => left - dt,
            _ => toast.seconds,
        };
        self.toast = Some((toast.serial, left));
        left > 0.0
    }

    /// Lays every tree out again at the next frame: for a host whose styles, fonts or images changed.
    pub fn refresh(&mut self) {
        self.shown.laid = None;
        self.overlays.values_mut().for_each(|t| t.laid = None);
    }

    /// The focus and the scroll positions of the shown tree.
    pub fn state(&self) -> &UiState {
        &self.shown.state
    }

    /// The focus and the scroll positions of the shown tree, to change them.
    pub fn state_mut(&mut self) -> &mut UiState {
        &mut self.shown.state
    }
}

impl Tree {
    fn input(
        &mut self,
        node: &Node,
        size: Size,
        host: &dyn UiHost,
        given: &UiInput,
        cues: &mut Vec<UiCue>,
    ) -> Vec<Event> {
        let front = |t: &Tree| {
            t.laid
                .as_ref()
                .is_some_and(|(.., laid)| laid.front.is_some())
        };
        let had_front = front(self);
        self.lay(node, size, host);
        // The first tree that a person sees with a dialog opens it too
        if front(self) && !had_front {
            cues.push(UiCue::Open);
        }
        let Some((_, _, laid)) = self.laid.as_ref() else {
            return Vec::new();
        };
        let (hovered, focused, opened) = (
            self.state.hovered().map(str::to_string),
            self.state.focused().map(str::to_string),
            self.state.opened().map(str::to_string),
        );
        let events = events(laid, &mut self.state, given, host);
        let now = &self.state;
        if now.hovered().is_some() && now.hovered() != hovered.as_deref() {
            cues.push(UiCue::Hover);
        }
        // A press gives the focus too, and the part of a closed dialog's tree gets it back
        let by_key = !given.pressed && (!given.keys.is_empty() || given.stick != ORIGIN);
        let kept = opened.as_deref() == now.opened();
        if by_key && kept && now.focused().is_some() && now.focused() != focused.as_deref() {
            cues.push(UiCue::Focus);
        }
        cues.extend(events.iter().filter_map(|e| match e {
            Event::Pressed(_) => Some(UiCue::Press),
            Event::Changed(id, _) if laid.is_pan(id) => None,
            Event::Changed(..) | Event::Dated(..) | Event::Colored(..) => Some(UiCue::Change),
            Event::Edited(..) | Event::Touched(..) | Event::Key(..) => None,
            Event::Dismissed => Some(UiCue::Back),
        }));
        if events.is_empty() && !kept {
            cues.push(match now.opened() {
                Some(_) => UiCue::Open,
                None => UiCue::Back,
            });
        }
        // What opened is drawn in the same frame
        self.lay(node, size, host);
        events
    }

    /// Lays the tree out, unless it is the same as before.
    fn lay(&mut self, node: &Node, size: Size, host: &dyn UiHost) {
        let same = self
            .laid
            .as_ref()
            .is_some_and(|(n, s, laid)| n == node && *s == size && !laid.is_stale(&self.state));
        if !same {
            let laid = layout(node, size, &self.state, host);
            settle(&laid, &mut self.state);
            self.laid = Some((node.clone(), size, laid));
        }
    }

    /// The input left for the trees behind this one.
    fn behind(&self, given: UiInput) -> UiInput {
        let covered = self.laid.as_ref().is_some_and(|(_, _, laid)| {
            given.pointer.is_some_and(|at| laid.covers(&self.state, at))
        });
        if covered {
            UiInput {
                pointer: None,
                ..given
            }
        } else {
            given
        }
    }

    fn draw(&self, host: &dyn UiHost, out: &mut Vec<Shape>) {
        if let Some((_, _, laid)) = &self.laid {
            out.append(&mut laid.shapes(&self.state, host));
        }
    }
}
