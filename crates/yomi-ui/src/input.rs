//! The input on a laid-out tree: which part is under the pointer or has the focus, pressing, dragging and scrolling, and
//! the event that ends a `ui::show`.

use std::collections::BTreeMap;

use yomi_sketch::frame;
use yomi_sketch::gfx::{Color, Point, Rect};
use yomi_std::time::Date;

use crate::compose;
use crate::dates;
use crate::draw::Now;
use crate::edit::{Draft, Typed, fitting, line_of};
use crate::layout::{Laid, Part, SLIDER_KNOB, Shown, inner};
use crate::node::{Event, Kind, Touch};
use crate::style::{PartState, UiHost};

/// How far the pointer moves before a press in a `scroll` or a `pan` moves what is inside it.
const SCROLL_START: f64 = 8.0;
/// The share of the range of a slider without steps that an arrow key moves.
const KEY_STEP: f64 = 0.05;
/// How much larger the wheel makes what is inside a `pan` for each pixel (the natural logarithm).
const ZOOM_STEP: f64 = 0.002;
/// How far a stick is tilted before it moves the focus.
const STICK_TILT: f64 = 0.5;
/// The share of the width of a picker, from the left, that a press goes back in.
const PICKER_BACK: f64 = 1.0 / 3.0;
/// The seconds before a key held down counts again, and between the times after that.
const REPEAT_AFTER: f64 = 0.4;
const REPEAT_EVERY: f64 = 0.05;

/// What a key or a button of a gamepad asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UiKey {
    /// The focus goes up.
    Up,
    /// The focus goes down.
    Down,
    /// The focus goes left, a slider goes down by a step, or a picker goes to the choice before.
    Left,
    /// The focus goes right, a slider goes up by a step, or a picker goes to the next choice.
    Right,
    /// The focus goes to the next part (Tab).
    Next,
    /// The focus goes to the part before (Shift+Tab).
    Previous,
    /// Presses the part that has the focus, or ends the line of a text (Enter).
    Accept,
    /// Presses the part that has the focus, unless it is a text, where the space comes with [`UiInput::text`].
    Space,
    /// Goes back (Escape).
    Cancel,
    /// Erases the letter before the caret.
    Backspace,
    /// Erases the letter after the caret.
    Delete,
    /// The caret goes to the start of the line.
    Home,
    /// The caret goes to the end of the line.
    End,
}

impl UiKey {
    /// Of a name of `keys_pressed` in [`frame::Input`].
    fn of_key(name: &str, shift: bool) -> Option<UiKey> {
        Some(match name {
            "ArrowUp" => UiKey::Up,
            "ArrowDown" => UiKey::Down,
            "ArrowLeft" => UiKey::Left,
            "ArrowRight" => UiKey::Right,
            "Tab" if shift => UiKey::Previous,
            "Tab" => UiKey::Next,
            "Enter" | "NumpadEnter" => UiKey::Accept,
            "Space" => UiKey::Space,
            "Escape" => UiKey::Cancel,
            "Backspace" => UiKey::Backspace,
            "Delete" => UiKey::Delete,
            "Home" => UiKey::Home,
            "End" => UiKey::End,
            _ => return None,
        })
    }

    /// The name in [`frame::Input`].
    fn name(self) -> &'static str {
        match self {
            UiKey::Up => "ArrowUp",
            UiKey::Down => "ArrowDown",
            UiKey::Left => "ArrowLeft",
            UiKey::Right => "ArrowRight",
            UiKey::Next | UiKey::Previous => "Tab",
            UiKey::Accept => "Enter",
            UiKey::Space => "Space",
            UiKey::Cancel => "Escape",
            UiKey::Backspace => "Backspace",
            UiKey::Delete => "Delete",
            UiKey::Home => "Home",
            UiKey::End => "End",
        }
    }

    /// Whether it counts again while it is held down.
    fn repeats(self) -> bool {
        use UiKey::*;
        matches!(self, Up | Down | Left | Right | Backspace | Delete)
    }
}

/// The input since the last call of [`input`], in the pixels of the design.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct UiInput {
    /// The seconds since the last call. With 0, looks change at once, notices stay and keys do not repeat.
    pub dt: f64,
    /// Where the pointer is (`None`: outside, or no pointer).
    pub pointer: Option<Point>,
    /// The main button went down (or a finger touched).
    pub pressed: bool,
    /// The main button went up.
    pub released: bool,
    /// How far the wheel scrolls, in pixels (up is positive).
    pub wheel: f64,
    /// The keys pressed, in order.
    pub keys: Vec<UiKey>,
    /// The names of the keys pressed that are none of [`UiKey`] (as in [`frame::Input`]), for a `ui::canvas` with `keys`.
    pub others: Vec<String>,
    /// The keys held down.
    pub held: Vec<UiKey>,
    /// The text typed.
    pub text: String,
    /// The text being composed in the input method.
    pub preedit: String,
    /// The tilt of the left stick of a gamepad (-1 to 1, right and down are positive). Each time it is tilted, it counts
    /// once as the key of its direction.
    pub stick: Point,
}

impl From<&frame::Input> for UiInput {
    /// The left button, the wheel, the text, the keys that [`UiKey`] tells of, and the cross, the left stick and the lower and
    /// right buttons of a gamepad.
    fn from(i: &frame::Input) -> UiInput {
        let has = |names: &[String], name: &str| names.iter().any(|n| n == name);
        let shift = has(&i.keys_down, "ShiftLeft") || has(&i.keys_down, "ShiftRight");
        let keys = |names: &[String]| -> Vec<UiKey> {
            let keys = names.iter().filter_map(|k| UiKey::of_key(k, shift));
            keys.collect()
        };
        let pads = i.pads_pressed.iter().filter_map(|b| match b.as_str() {
            "DPadUp" => Some(UiKey::Up),
            "DPadDown" => Some(UiKey::Down),
            "DPadLeft" => Some(UiKey::Left),
            "DPadRight" => Some(UiKey::Right),
            "South" => Some(UiKey::Accept),
            "East" => Some(UiKey::Cancel),
            _ => None,
        });
        UiInput {
            dt: 0.0,
            pointer: i.mouse,
            pressed: has(&i.mouse_pressed, "left"),
            released: has(&i.mouse_released, "left"),
            wheel: i.wheel,
            keys: keys(&i.keys_pressed).into_iter().chain(pads).collect(),
            others: (i.keys_pressed.iter())
                .filter(|k| UiKey::of_key(k, false).is_none())
                .cloned()
                .collect(),
            held: keys(&i.keys_down),
            text: i.text.clone(),
            preedit: i.preedit.clone(),
            stick: i.left_stick,
        }
    }
}

impl From<&frame::Tick> for UiInput {
    /// The input of the frame, and its seconds.
    fn from(t: &frame::Tick) -> UiInput {
        UiInput {
            dt: t.dt,
            ..UiInput::from(&t.input)
        }
    }
}

#[cfg(feature = "frame")]
impl UiInput {
    /// Whether the stick is tilted far enough to count as a key.
    pub(crate) fn is_tilted(&self) -> bool {
        direction(self.stick).is_some()
    }
}

/// What the host keeps between the calls of [`input`]: the pointer, the focus, the caret, the drag, the scroll positions and
/// what is open. It is not part of a save. The parts are remembered by their ids, so it goes on when the script shows a changed tree; keep one
/// for `ui::show` and one for each overlay.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UiState {
    hovered: Option<String>,
    focused: Option<String>,
    /// The part that had the focus before a `ui::dialog` came in front of it, which gets it back.
    left: Option<String>,
    /// Where the stick is tilted.
    tilt: Option<UiKey>,
    press: Option<Press>,
    scrolls: BTreeMap<String, f64>,
    /// The point inside each `pan` that is in the middle of it.
    centers: BTreeMap<String, Point>,
    /// The `pan` that the wheel gives another scale, which the next tree may have.
    zooming: Option<Zooming>,
    /// The text that has a caret, and the place in it.
    caret: Option<(String, usize)>,
    /// The text being composed in the input method.
    preedit: String,
    /// The key held down, and the seconds until it counts again.
    repeat: Option<(UiKey, f64)>,
    /// The part to bring into sight when the tree is laid out again.
    reveal: bool,
    /// How each part goes from one state to another.
    fades: BTreeMap<String, Now>,
    pub(crate) shown: Shown,
    /// The tree is one of `ui::frame`, whose keys are for the script unless a part has the focus.
    pub(crate) every_frame: bool,
}

#[derive(Debug, Clone, PartialEq)]
struct Zooming {
    id: String,
    /// The scale before.
    zoom: f64,
    /// The point inside the `pan` that stays where it is, and how far it is from the middle of the `pan`.
    point: Point,
    from_middle: Point,
}

#[derive(Debug, Clone, PartialEq)]
struct Press {
    /// The part pressed (`None`: only a `scroll` or a `pan` is dragged).
    id: Option<String>,
    from: Point,
    /// The value of the slider being dragged.
    value: Option<f64>,
    /// The last point on a canvas.
    touched: Option<Point>,
    /// Let go in the call that it was pressed in, which gives only `Down` for a canvas.
    let_go: bool,
    /// The `scroll` or the `pan` around it and its position at the start (of a `scroll`, `y`).
    scroll: Option<(String, Point)>,
    scrolling: bool,
}

impl UiState {
    /// The id of the part under the pointer.
    pub fn hovered(&self) -> Option<&str> {
        self.hovered.as_deref().map(compose::outer)
    }

    /// The id of the part that has the focus.
    pub fn focused(&self) -> Option<&str> {
        self.focused.as_deref().map(compose::outer)
    }

    /// The id of the part that has the focus, also inside another part.
    pub(crate) fn focused_part(&self) -> Option<&str> {
        self.focused.as_deref()
    }

    /// The id of the part whose list, calendar or color picker is open.
    pub fn opened(&self) -> Option<&str> {
        self.shown.open.as_deref()
    }

    /// Sets the name of the theme (`ui::theme`), which the next layout uses.
    pub fn set_theme(&mut self, name: Option<&str>) {
        if self.shown.theme.as_deref() != name {
            self.shown.theme = name.map(str::to_string);
        }
    }

    fn open(&mut self, id: &str, kind: &Kind) {
        self.shown.open = Some(id.to_string());
        self.focused = compose::first_id(id, kind);
        self.left = Some(id.to_string());
        self.reveal = true;
    }

    /// Closes what is open. The part gets the focus back.
    pub(crate) fn close(&mut self) {
        if let Some(id) = self.shown.open.take() {
            self.shown.months.remove(&id);
        }
    }

    /// The first day of the month that the calendar of the id shows, which was given `month`.
    pub(crate) fn month(&self, id: &str, month: &Date) -> Date {
        let given = Date { day: 1, ..*month };
        match self.shown.months.get(id) {
            Some((of, shown)) if *of == given => *shown,
            _ => given,
        }
    }

    pub(crate) fn turn_month(&mut self, id: &str, month: &Date, by: i64) {
        if let Some(to) = dates::turned(&self.month(id, month), by) {
            let given = Date { day: 1, ..*month };
            self.shown.months.insert(id.to_string(), (given, to));
        }
    }

    /// The hue of a color in the color picker of the id: the one chosen last where the color has it (gray has every hue).
    pub(crate) fn hue(&self, id: &str, c: Color) -> f64 {
        let (h, s, v) = c.to_hsv();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let has = |hue: &&f64| {
            let made = Color::from_hsv(**hue, s, v);
            near(made.r, c.r) && near(made.g, c.g) && near(made.b, c.b)
        };
        self.shown.hues.get(id).filter(has).copied().unwrap_or(h)
    }

    pub(crate) fn set_hue(&mut self, id: &str, hue: f64) {
        self.shown.hues.insert(id.to_string(), hue);
    }

    /// The text being composed.
    pub(crate) fn composed(&self) -> &str {
        &self.preedit
    }

    /// The caret in the text of the part, when it has the focus.
    pub(crate) fn caret(&self, p: &Part, text: &str) -> Option<usize> {
        let id = p.id.as_deref()?;
        if self.focused_part() != Some(id) {
            return None;
        }
        let at = self.caret.as_ref().filter(|(of, _)| of == id);
        Some(at.map_or(text.len(), |(_, at)| fitting(text, *at)))
    }

    /// The states that the part goes between.
    pub(crate) fn now(&self, p: &Part) -> Now {
        let to = self.of(p);
        let fade = p.id.as_deref().and_then(|id| self.fades.get(id));
        fade.filter(|f| f.to == to).copied().unwrap_or(Now {
            from: to,
            to,
            share: 1.0,
        })
    }

    /// Goes on with the looks of the parts by `dt` seconds.
    fn fade(&mut self, laid: &Laid, dt: f64, seconds: f64) {
        let mut fades = std::mem::take(&mut self.fades);
        for p in laid.parts.iter().filter(|p| p.kind.is_single()) {
            let Some(id) = &p.id else { continue };
            let to = self.of(p);
            let mut now = fades.remove(id).unwrap_or(Now {
                from: to,
                to,
                share: 1.0,
            });
            if now.to != to {
                // Going back halfway starts from there
                let share = if now.from == to { 1.0 - now.share } else { 0.0 };
                now = Now {
                    from: now.to,
                    to,
                    share,
                };
            }
            now.share = if seconds > 0.0 && dt > 0.0 {
                (now.share + dt / seconds).min(1.0)
            } else {
                1.0
            };
            self.fades.insert(id.clone(), now);
        }
    }

    /// Gives the focus to the part of the id, or to none.
    pub fn focus(&mut self, id: Option<&str>) {
        self.focused = id.map(str::to_string);
    }

    /// The scroll position of the `scroll` of the id (0: the top).
    pub fn scroll(&self, id: &str) -> f64 {
        self.scrolls.get(id).copied().unwrap_or(0.0)
    }

    /// Sets the scroll position of the `scroll` of the id.
    pub fn set_scroll(&mut self, id: &str, position: f64) {
        self.scrolls.insert(id.to_string(), position);
    }

    /// The point inside the `pan` of the id that is in the middle of it, in the pixels of the parts inside. `None` until it is
    /// moved.
    pub fn center(&self, id: &str) -> Option<Point> {
        self.centers.get(id).copied()
    }

    /// Moves the `pan` of the id so that the point inside it is in the middle.
    pub fn set_center(&mut self, id: &str, point: Point) {
        self.centers.insert(id.to_string(), point);
        self.zooming = None;
    }

    /// The part whose tooltip is shown.
    pub(crate) fn pointed(&self) -> Option<&str> {
        if self.press.is_some() {
            return None;
        }
        self.hovered.as_deref().or(self.focused_part())
    }

    pub(crate) fn of(&self, p: &Part) -> PartState {
        let is = |id: Option<&str>| p.id.is_some() && p.id.as_deref() == id;
        let press = self.press.as_ref().filter(|d| !d.scrolling);
        if !p.enabled {
            PartState::Disabled
        } else if is(press.and_then(|d| d.id.as_deref())) {
            PartState::Pressed
        } else if is(self.focused_part()) {
            PartState::Focused
        } else if is(self.hovered.as_deref()) {
            PartState::Hovered
        } else {
            PartState::Normal
        }
    }

    /// The value of a slider while it is dragged.
    pub(crate) fn dragged(&self, p: &Part) -> Option<f64> {
        let press = self.press.as_ref()?;
        (press.id.is_some() && press.id == p.id)
            .then_some(press.value)
            .flatten()
    }
}

/// Moves the pointer, the focus, the caret and the scroll positions on by the input, and gives the event it made (the first
/// one; the keys after it are dropped, since the script shows the next tree). A slider that is not `live` gives `Changed`
/// once, when it is let go.
///
/// The tree has to be laid out again before the next call when [`Laid::is_stale`] says so.
pub fn input(
    laid: &Laid,
    state: &mut UiState,
    input: &UiInput,
    host: &dyn UiHost,
) -> Option<Event> {
    events(laid, state, input, host).into_iter().next()
}

/// [`input`] with every event of a tree of `ui::frame`, and the first one of others.
pub(crate) fn events(
    laid: &Laid,
    state: &mut UiState,
    input: &UiInput,
    host: &dyn UiHost,
) -> Vec<Event> {
    settle(laid, state);
    state.preedit.clone_from(&input.preedit);
    let zoomed = zoom(laid, state, input);
    let mut out = Vec::new();
    let pointed = act(laid, state, input, host);
    let goes_on = pointed.is_none() || state.every_frame;
    out.extend(pointed.and_then(|e| understood(laid, state, e)));
    if goes_on {
        press_keys(laid, state, input, &mut out);
    }
    if out.is_empty() || state.every_frame {
        out.extend(zoomed);
    }
    state.fade(laid, input.dt, host.motion());
    out
}

/// Lets go of the parts that are not there any more, and brings a part that got the focus in a list into sight.
pub(crate) fn settle(laid: &Laid, state: &mut UiState) {
    if laid.is_stale(state) {
        return;
    }
    if let Some(z) = &state.zooming
        && let Some(at) = laid.find(&z.id)
        && let Kind::Pan(now, ..) = laid.parts[at].kind
        && now != z.zoom
    {
        let center = Point {
            x: z.point.x - z.from_middle.x / now,
            y: z.point.y - z.from_middle.y / now,
        };
        let id = z.id.clone();
        state.set_center(&id, center);
    }
    let open = state.opened().map(|id| laid.find(id));
    if let Some(at) = open {
        let front = laid.front.and_then(|f| laid.parts[f].owner);
        if at.is_none() || front != at || !laid.parts[at.unwrap_or(0)].enabled {
            state.close();
        }
    }
    let gone = |id: &str| !laid.find(id).is_some_and(|i| laid.parts[i].answers());
    // A part made of others gives the focus to the one chosen
    if let Some(i) = state.focused_part().and_then(|id| laid.find(id))
        && let Some(id) = laid.parts[i].id.as_deref()
        && laid.parts[i].kind.is_group()
    {
        state.focused = compose::first_id(id, &laid.parts[i].kind);
    }
    if state.focused_part().is_some_and(gone) {
        let id = state.focused.take();
        let behind = |id: &String| laid.find(id).is_some_and(|i| laid.parts[i].behind);
        state.left = id.filter(behind).or(state.left.take());
    }
    if state.focused.is_none() && state.left.as_deref().is_some_and(|id| !gone(id)) {
        state.focused = state.left.take();
    }
    if state.focused.is_none() {
        let order = laid.focus_order();
        let mut parts = order.iter().map(|i| &laid.parts[*i]);
        let first = parts.find(|p| !p.kind.keys().is_empty());
        state.focused = first.and_then(|p| p.id.clone());
    }
    if state
        .press
        .as_ref()
        .and_then(|d| d.id.as_deref())
        .is_some_and(gone)
    {
        state.press = None;
    }
    if std::mem::take(&mut state.reveal)
        && let Some(i) = state.focused_part().and_then(|id| laid.find(id))
    {
        focus(laid, state, i);
    }
}

/// What the event of a part means for the script: that of a part made for another one is for the other one, and a press may
/// only open a list.
fn understood(laid: &Laid, state: &mut UiState, event: Event) -> Option<Event> {
    let Some(i) = event.id().and_then(|id| laid.find(id)) else {
        return Some(event);
    };
    let p = &laid.parts[i];
    if let Some(owner) = p.owner {
        let owner = &laid.parts[owner];
        let id = owner.id.as_deref()?;
        return compose::meaning(id, &owner.kind, event, p.rect, state);
    }
    if matches!(event, Event::Pressed(_))
        && let Some(id) = &p.id
        && matches!(
            p.kind,
            Kind::Dropdown(..) | Kind::DatePicker(..) | Kind::ColorPicker(..)
        )
    {
        // Closing it gives the focus back to a canvas that takes keys
        let canvas = state.focused.take().filter(|id| {
            laid.find(id)
                .is_some_and(|i| !laid.parts[i].kind.keys().is_empty())
        });
        state.open(id, &p.kind);
        state.left = canvas.or(state.left.take());
        return None;
    }
    Some(event)
}

fn act(laid: &Laid, state: &mut UiState, input: &UiInput, host: &dyn UiHost) -> Option<Event> {
    let mut under = input.pointer.and_then(|at| part_at(laid, state, at));
    if input.wheel != 0.0
        && let Some(at) = input.pointer
        && let Some(s) = scroll_at(laid, state, at, input.wheel)
        && !zoomable(&laid.parts[s].kind)
    {
        let by = -input.wheel / laid.zoom_in(s);
        move_by(laid, state, s, Point { x: 0.0, y: by });
        under = part_at(laid, state, at);
    }
    let id_of = |i: usize| laid.parts[i].id.clone();
    state.hovered = under.and_then(id_of);
    if input.pressed
        && let Some(at) = input.pointer
    {
        if outside_popover(laid, state, at) {
            state.press = None;
            return back(laid, state);
        }
        press(laid, state, at, under, host);
    }
    let dragged = input.pointer.and_then(|at| drag(laid, state, at));
    if input.released
        && matches!(dragged, Some(Event::Touched(_, Touch::Down, _)))
        && let Some(press) = &mut state.press
    {
        press.let_go = true;
        return dragged;
    }
    let released = input.released || state.press.as_ref().is_some_and(|p| p.let_go);
    if released
        && let Some(press) = state.press.take()
        && let Some(event) = release(laid, state, press, under, input.pointer)
    {
        return Some(event);
    }
    dragged
}

/// The part that has the focus.
fn focused(laid: &Laid, state: &UiState) -> Option<usize> {
    state.focused_part().and_then(|id| laid.find(id))
}

/// Whether the keys other than Tab are for the parts: always, except in a tree of `ui::frame` where nothing is in front and
/// no part has the focus besides a canvas.
pub(crate) fn takes_keys(laid: &Laid, state: &UiState) -> bool {
    let part = focused(laid, state).is_some() && own_keys(laid, state).is_empty();
    !state.every_frame || part || laid.front.is_some()
}

/// The keys that the canvas with the focus takes (none without one).
pub(crate) fn own_keys<'a>(laid: &'a Laid, state: &UiState) -> &'a [String] {
    focused(laid, state).map_or(&[], |i| laid.parts[i].kind.keys())
}

/// Whether a person writes in the part that has the focus.
#[cfg(feature = "frame")]
pub(crate) fn writes(laid: &Laid, state: &UiState) -> bool {
    focused(laid, state).is_some_and(|i| laid.parts[i].kind.is_text())
}

/// Whether the wheel does something at the point.
#[cfg(feature = "frame")]
pub(crate) fn scrolls_at(laid: &Laid, state: &UiState, at: Point, wheel: f64) -> bool {
    scroll_at(laid, state, at, wheel).is_some()
}

/// Gives the keys to the part that has the focus, and adds the events they make: the first one, or in a tree of `ui::frame`
/// every one until something opens.
fn press_keys(laid: &Laid, state: &mut UiState, input: &UiInput, out: &mut Vec<Event>) {
    let tilt = direction(input.stick);
    let tilted = tilt.filter(|_| tilt != state.tilt);
    state.tilt = tilt;
    let mut keys = input.keys.clone();
    keys.extend(tilted);
    keys.extend(repeated(state, input));
    if !input.preedit.is_empty() {
        // The keys are for the input method
        keys.clear();
    }
    if let Some(at) = focused(laid, state)
        && laid.parts[at].kind.is_text()
    {
        let event = write(laid, state, at, keys, &input.text);
        out.extend(event.and_then(|e| understood(laid, state, e)));
        return;
    }
    if input.preedit.is_empty() {
        out.extend(input.others.iter().filter_map(|k| own_key(laid, state, k)));
    }
    for k in keys {
        if !state.every_frame && !out.is_empty() || laid.is_stale(state) {
            break;
        }
        let event = own_key(laid, state, k.name());
        if event.is_some() {
            out.extend(event);
        } else if takes_keys(laid, state) || matches!(k, UiKey::Next | UiKey::Previous) {
            let raw = key(laid, state, k);
            let ends = raw.is_some() && !state.every_frame;
            out.extend(raw.and_then(|e| understood(laid, state, e)));
            if ends {
                break;
            }
        }
    }
    if !state.every_frame {
        out.truncate(1);
    }
}

/// The event of a key that the canvas with the focus takes.
fn own_key(laid: &Laid, state: &UiState, name: &str) -> Option<Event> {
    let p = &laid.parts[focused(laid, state)?];
    let takes = own_keys(laid, state).iter().any(|k| k == name);
    takes.then(|| Event::Key(p.id.clone().unwrap_or_default(), name.to_string()))
}

/// The key that counts again since it is held down.
fn repeated(state: &mut UiState, input: &UiInput) -> Option<UiKey> {
    let pressed = input.keys.iter().rev().find(|k| k.repeats());
    if let Some(k) = pressed {
        state.repeat = Some((*k, REPEAT_AFTER));
        return None;
    }
    let (key, left) = state
        .repeat
        .take()
        .filter(|(k, _)| input.held.contains(k))?;
    let left = left - input.dt;
    let again = left <= 0.0;
    state.repeat = Some((key, if again { REPEAT_EVERY } else { left }));
    again.then_some(key)
}

/// Closes what is open, leaves the part of a `ui::frame`, or goes back.
fn back(laid: &Laid, state: &mut UiState) -> Option<Event> {
    if state.opened().is_some() {
        state.close();
        return None;
    }
    if state.every_frame && laid.front.is_none() {
        state.focused = None;
        return None;
    }
    Some(Event::Dismissed)
}

/// Whether the point is outside of the popover in front.
fn outside_popover(laid: &Laid, state: &UiState, at: Point) -> bool {
    laid.front.is_some_and(|f| {
        matches!(laid.parts[f].kind, Kind::Popover(_)) && !contains(laid.scrolled(f, state), at)
    })
}

/// Writes in the text of the part `at`. The keys that are not for the text move the focus, unless the text changed.
fn write(
    laid: &Laid,
    state: &mut UiState,
    at: usize,
    keys: Vec<UiKey>,
    typed: &str,
) -> Option<Event> {
    let p = &laid.parts[at];
    let id = p.id.clone()?;
    let (Kind::TextInput(value, _) | Kind::TextArea(value, ..)) = &p.kind else {
        return None;
    };
    let lines = matches!(p.kind, Kind::TextArea(..));
    let caret = state.caret(p, value)?;
    let mut draft = Draft::new(value, caret, lines);
    let mut submitted = false;
    let mut others = Vec::new();
    for k in keys {
        match draft.key(k) {
            Typed::Taken => {}
            Typed::Submitted => submitted = true,
            Typed::Left => others.push(k),
        }
    }
    // A line that ends with Enter comes as text too on some hosts
    let typed = typed.trim_end_matches(['\r', '\n']);
    draft.write(typed);
    if draft.caret != caret || draft.text != *value {
        follow(laid, state, at, &draft);
    }
    state.caret = Some((id.clone(), draft.caret));
    if draft.text != *value {
        return Some(Event::Edited(id, draft.text));
    }
    if submitted {
        return Some(Event::Pressed(id));
    }
    others.into_iter().find_map(|k| key(laid, state, k))
}

/// Scrolls the text so that the line of the caret is in sight.
fn follow(laid: &Laid, state: &mut UiState, at: usize, draft: &Draft) {
    let p = &laid.parts[at];
    let Some(id) =
        p.id.as_deref()
            .filter(|_| matches!(p.kind, Kind::TextArea(..)))
    else {
        return;
    };
    let row = line_of(&draft.text, draft.caret).1 as f64;
    let room = inner(&p.rect, &p.padding).h;
    let (top, bottom) = (row * p.line_height(), (row + 1.0) * p.line_height());
    let now = laid.scroll_of(at, state);
    // Not held to the height of the text, which the next tree has more of
    state.set_scroll(id, now.min(top).max(bottom - room));
}

/// The key of the direction that a stick is tilted in.
fn direction(stick: Point) -> Option<UiKey> {
    let (x, y) = (stick.x, stick.y);
    if x.hypot(y) < STICK_TILT {
        return None;
    }
    Some(match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
        (true, true, _) => UiKey::Right,
        (true, false, _) => UiKey::Left,
        (false, _, true) => UiKey::Down,
        (false, _, false) => UiKey::Up,
    })
}

/// The part that answers the pointer at the point: the topmost one there, unless it is disabled.
fn part_at(laid: &Laid, state: &UiState, at: Point) -> Option<usize> {
    solid_at(laid, state, at).filter(|i| laid.parts[*i].answers())
}

/// The topmost part at the point that keeps the pointer from what is behind it.
fn solid_at(laid: &Laid, state: &UiState, at: Point) -> Option<usize> {
    (0..laid.parts.len()).rev().find(|i| {
        let p = &laid.parts[*i];
        let single = p.kind.is_single() && (p.id.is_some() || !matches!(p.kind, Kind::Canvas(..)));
        let solid = single
            || matches!(
                p.kind,
                Kind::Panel | Kind::Pan(..) | Kind::Dialog | Kind::Popover(_)
            );
        solid && !p.in_button && !p.behind && contains(laid.visible(*i, state), at)
    })
}

impl Laid {
    /// Whether a part keeps the pointer at the point from what is behind the tree (a part to press or change, a panel or a
    /// dialog).
    pub fn covers(&self, state: &UiState, at: Point) -> bool {
        solid_at(self, state, at).is_some()
    }
}

/// The innermost `scroll` or `pan` at the point that can still go in the direction of the wheel, or that the wheel scales.
fn scroll_at(laid: &Laid, state: &UiState, at: Point, wheel: f64) -> Option<usize> {
    (0..laid.parts.len()).rev().find(|i| {
        let p = &laid.parts[*i];
        if p.behind || !contains(laid.visible(*i, state), at) {
            return false;
        }
        let by = Point { x: 0.0, y: -wheel };
        match p.kind {
            Kind::Pan(..) if zoomable(&p.kind) => true,
            Kind::Pan(..) => {
                laid.can_move(*i) && moved(laid, state, *i, by) != laid.center(*i, state)
            }
            _ if !p.scrolls() => false,
            _ if wheel > 0.0 => laid.scroll_of(*i, state) > 0.0,
            _ => laid.scroll_of(*i, state) < laid.max_scroll(*i),
        }
    })
}

/// Whether the wheel changes the scale of the part.
fn zoomable(kind: &Kind) -> bool {
    matches!(kind, Kind::Pan(_, min, max) if min < max)
}

/// The scale that the wheel gives the `pan` under the pointer.
fn zoom(laid: &Laid, state: &mut UiState, input: &UiInput) -> Option<Event> {
    let at = input.pointer.filter(|_| input.wheel != 0.0)?;
    let i = scroll_at(laid, state, at, input.wheel)?;
    let p = &laid.parts[i];
    let Kind::Pan(now, min, max) = p.kind else {
        return None;
    };
    let to = (now * (input.wheel * ZOOM_STEP).exp()).clamp(min, max);
    if min >= max || to == now {
        return None;
    }
    let (at, r) = (laid.to_local(i, state, at), laid.local(i, state));
    let from_middle = Point {
        x: at.x - (r.x + r.w / 2.0),
        y: at.y - (r.y + r.h / 2.0),
    };
    let center = laid.center(i, state);
    let id = p.id.clone()?;
    state.zooming = Some(Zooming {
        id: id.clone(),
        zoom: now,
        point: Point {
            x: center.x + from_middle.x / now,
            y: center.y + from_middle.y / now,
        },
        from_middle,
    });
    Some(Event::Changed(id, to))
}

/// The point in the middle of a `pan` after it goes on by `by`, as far as there is something to see.
fn moved(laid: &Laid, state: &UiState, at: usize, by: Point) -> Point {
    let now = laid.center(at, state);
    let to = Point {
        x: now.x + by.x,
        y: now.y + by.y,
    };
    laid.held(at, Some(to))
}

/// Goes on in a `scroll` or a `pan` by so many pixels of the parts inside it.
fn move_by(laid: &Laid, state: &mut UiState, at: usize, by: Point) {
    if !matches!(laid.parts[at].kind, Kind::Pan(..)) {
        scroll_to(laid, state, at, laid.scroll_of(at, state) + by.y);
    } else if let Some(id) = &laid.parts[at].id {
        let to = moved(laid, state, at, by);
        state.set_center(id, to);
    }
}

fn scroll_to(laid: &Laid, state: &mut UiState, at: usize, position: f64) {
    if let Some(id) = &laid.parts[at].id {
        state.set_scroll(id, position.clamp(0.0, laid.max_scroll(at)));
    }
}

fn contains(r: Rect, p: Point) -> bool {
    p.x >= r.x && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + r.h
}

fn press(laid: &Laid, state: &mut UiState, at: Point, under: Option<usize>, host: &dyn UiHost) {
    let scroll = (0..laid.parts.len()).rev().find(|i| {
        let more = laid.parts[*i].scrolls() && laid.max_scroll(*i) > 0.0;
        (more || laid.can_move(*i))
            && !laid.parts[*i].behind
            && contains(laid.visible(*i, state), at)
    });
    let drags = |i: usize| matches!(laid.parts[i].kind, Kind::Slider(..) | Kind::Canvas(..));
    let scroll = scroll.filter(|_| !under.is_some_and(drags)).and_then(|i| {
        let start = match laid.parts[i].kind {
            Kind::Pan(..) => laid.center(i, state),
            _ => Point {
                x: 0.0,
                y: laid.scroll_of(i, state),
            },
        };
        Some((laid.parts[i].id.clone()?, start))
    });
    let id = under.and_then(|i| laid.parts[i].id.clone());
    if let Some(i) = under
        && (!matches!(laid.parts[i].kind, Kind::Canvas(..))
            || !laid.parts[i].kind.keys().is_empty())
    {
        let p = &laid.parts[i];
        if p.kind.is_text()
            && let Some(id) = &p.id
        {
            let r = inner(&laid.local(i, state), &p.padding);
            let at = laid.to_local(i, state, at);
            let at = Point {
                x: at.x - r.x,
                y: at.y - r.y + laid.scroll_of(i, state),
            };
            state.caret = p.caret_at(state, host, r.w, at).map(|c| (id.clone(), c));
        }
        // A canvas that takes keys keeps the focus while the pointer presses buttons, so that a person can go on walking
        let plays = |i: usize| !laid.parts[i].kind.keys().is_empty();
        if p.kind.is_text()
            || plays(i)
            || !(state.every_frame || focused(laid, state).is_some_and(plays))
        {
            state.focused.clone_from(&id);
        } else if !focused(laid, state).is_some_and(plays) {
            state.focused = None;
        }
    }
    state.press = (id.is_some() || scroll.is_some()).then_some(Press {
        id,
        from: at,
        value: None,
        touched: None,
        let_go: false,
        scroll,
        scrolling: false,
    });
}

fn drag(laid: &Laid, state: &mut UiState, at: Point) -> Option<Event> {
    let mut press = state.press.take()?;
    let mut event = None;
    let part = press.id.as_deref().and_then(|id| laid.find(id));
    match part.map(|i| (i, &laid.parts[i].kind)) {
        Some((i, Kind::Slider(now, min, max, step, live))) => {
            let r = laid.local(i, state);
            let at = laid.to_local(i, state, at);
            let room = r.w - SLIDER_KNOB;
            let share = if room > 0.0 {
                ((at.x - r.x - SLIDER_KNOB / 2.0) / room).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let value = snap(min + (max - min) * share, *min, *max, *step);
            // A `live` slider gives each value once, also when the script does not take it
            if *live && press.value.unwrap_or(*now) != value {
                event = press.id.clone().map(|id| Event::Changed(id, value));
            }
            press.value = Some(value);
        }
        Some((i, Kind::Canvas(..))) => {
            let to = on_canvas(laid.local(i, state), laid.to_local(i, state, at));
            let what = match press.touched {
                None => Some(Touch::Down),
                Some(last) => (last != to).then_some(Touch::Move),
            };
            press.touched = Some(to);
            event = what.and_then(|what| Some(Event::Touched(press.id.clone()?, what, to)));
        }
        _ => {}
    }
    if let Some((id, start)) = &press.scroll {
        let (x, y) = (at.x - press.from.x, at.y - press.from.y);
        let pan = laid.find(id).filter(|i| laid.can_move(*i));
        let far = if pan.is_some() { x.hypot(y) } else { y.abs() };
        press.scrolling |= far > SCROLL_START;
        if press.scrolling
            && let Some(i) = laid.find(id)
        {
            let k = laid.zoom_in(i);
            let to = Point {
                x: start.x - x / k,
                y: start.y - y / k,
            };
            if pan.is_some() {
                state.set_center(id, laid.held(i, Some(to)));
            } else {
                scroll_to(laid, state, i, to.y);
            }
        }
    }
    state.press = Some(press);
    event
}

/// The point from the corner of a canvas, inside it.
fn on_canvas(r: Rect, at: Point) -> Point {
    Point {
        x: (at.x - r.x).clamp(0.0, r.w),
        y: (at.y - r.y).clamp(0.0, r.h),
    }
}

fn release(
    laid: &Laid,
    state: &UiState,
    press: Press,
    under: Option<usize>,
    at: Option<Point>,
) -> Option<Event> {
    if press.scrolling {
        return None;
    }
    let id = press.id?;
    let i = laid.find(&id)?;
    match &laid.parts[i].kind {
        Kind::Slider(value, _, _, _, live) => press
            .value
            .filter(|v| v != value && !live)
            .map(|v| Event::Changed(id, v)),
        Kind::Canvas(..) => {
            let local = |at| on_canvas(laid.local(i, state), laid.to_local(i, state, at));
            let at = at.map(local);
            Some(Event::Touched(id, Touch::Up, at.or(press.touched)?))
        }
        kind if kind.is_text() => None,
        _ if under != Some(i) => None,
        Kind::Picker(options, index) => {
            let r = laid.scrolled(i, state);
            let back = at.is_some_and(|at| at.x < r.x + r.w * PICKER_BACK);
            turned(options, *index, if back { -1 } else { 1 }, id)
        }
        kind => activated(kind, id),
    }
}

fn activated(kind: &Kind, id: String) -> Option<Event> {
    match kind {
        Kind::Check(on, _) => Some(Event::Changed(id, if *on { 0.0 } else { 1.0 })),
        Kind::Picker(options, index) => turned(options, *index, 1, id),
        _ => Some(Event::Pressed(id)),
    }
}

/// The choice of a picker `by` further, around the ends.
fn turned(options: &[String], index: i64, by: i64, id: String) -> Option<Event> {
    let to = (index + by).checked_rem_euclid(options.len() as i64)?;
    (to != index).then_some(Event::Changed(id, to as f64))
}

/// The nearest value that the slider can have.
fn snap(v: f64, min: f64, max: f64, step: f64) -> f64 {
    let v = if step > 0.0 {
        min + ((v - min) / step).round() * step
    } else {
        v
    };
    v.max(min).min(max)
}

fn key(laid: &Laid, state: &mut UiState, key: UiKey) -> Option<Event> {
    if key == UiKey::Cancel {
        return back(laid, state);
    }
    let order = laid.focus_order();
    let now = state
        .focused_part()
        .and_then(|id| laid.find(id))
        .and_then(|i| order.iter().position(|o| *o == i));
    let Some(now) = now else {
        let first = match key {
            UiKey::Accept | UiKey::Space => None,
            UiKey::Previous => order.last(),
            _ => order.first(),
        };
        focus(laid, state, *first?);
        return None;
    };
    let part = &laid.parts[order[now]];
    let id = part.id.clone()?;
    match (key, &part.kind) {
        (UiKey::Left | UiKey::Right, Kind::Slider(value, min, max, step, _)) => {
            let by = if *step > 0.0 {
                *step
            } else {
                (max - min) * KEY_STEP
            };
            let to = if key == UiKey::Left {
                value - by
            } else {
                value + by
            };
            let to = snap(to, *min, *max, *step);
            return (to != *value).then_some(Event::Changed(id, to));
        }
        (UiKey::Left, Kind::Picker(options, index)) => return turned(options, *index, -1, id),
        (UiKey::Right, Kind::Picker(options, index)) => return turned(options, *index, 1, id),
        (UiKey::Accept | UiKey::Space, Kind::Slider(..) | Kind::Canvas(..)) => {}
        (UiKey::Accept | UiKey::Space, kind) => return activated(kind, id),
        (UiKey::Next, _) => focus(laid, state, order[(now + 1) % order.len()]),
        (UiKey::Previous, _) => {
            focus(laid, state, order[(now + order.len() - 1) % order.len()]);
        }
        (UiKey::Backspace | UiKey::Delete | UiKey::Home | UiKey::End, _) => {}
        _ => {
            if let Some(to) = nearest(laid, state, order[now], &order, key) {
                focus(laid, state, to);
            }
        }
    }
    None
}

/// Gives the focus to the part and scrolls to it.
fn focus(laid: &Laid, state: &mut UiState, at: usize) {
    state.focused.clone_from(&laid.parts[at].id);
    let mut around = laid.parts[at].scroll;
    while let Some(s) = around {
        let part = laid.scrolled(at, state);
        let window = laid.scrolled(s, state);
        // How far the start of the part is before that of the window, or else its end after the end
        let out = |part: (f64, f64), window: (f64, f64)| {
            let before = window.0 - part.0;
            let after = (part.0 + part.1) - (window.0 + window.1);
            if before > 0.0 {
                -before
            } else {
                after.min(-before).max(0.0)
            }
        };
        let k = laid.zoom_in(s);
        let by = Point {
            x: out((part.x, part.w), (window.x, window.w)) / k,
            y: out((part.y, part.h), (window.y, window.h)) / k,
        };
        if by != (Point { x: 0.0, y: 0.0 }) {
            move_by(laid, state, s, by);
        }
        around = laid.parts[s].scroll;
    }
}

/// The part to go to in the direction of an arrow: the closest one that way, where a step aside counts twice.
fn nearest(
    laid: &Laid,
    state: &UiState,
    from: usize,
    order: &[usize],
    key: UiKey,
) -> Option<usize> {
    let center = |i| {
        let r = laid.scrolled(i, state);
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    };
    let (x, y) = center(from);
    let distance = |i: usize| {
        let (dx, dy) = (center(i).0 - x, center(i).1 - y);
        let (ahead, aside) = match key {
            UiKey::Up => (-dy, dx),
            UiKey::Down => (dy, dx),
            UiKey::Left => (-dx, dy),
            _ => (dx, dy),
        };
        (ahead > 0.5).then_some(ahead + aside.abs() * 2.0)
    };
    order
        .iter()
        .filter(|i| **i != from)
        .filter_map(|i| Some((distance(*i)?, *i)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i)| i)
}
