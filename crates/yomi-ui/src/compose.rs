//! The parts that are laid out as several parts (tabs, a calendar, the list of a dropdown), and what a press of one of those
//! means for the part that they belong to.
//!
//! A part inside has the id of the part around it, `SEP` and a key, which says what it is.

use std::f64::consts::TAU;

use yomi_sketch::gfx::{Color, Paint, Point, Rect, Shape, Stroke, UNSET_COLOR};
use yomi_std::time::Date;

use crate::dates;
use crate::input::UiState;
use crate::node::{Align, Event, Kind, Node, Touch};
use crate::package::icon_button;

/// Not a character that ids have.
const SEP: char = '\u{1f}';
/// The space between the tabs, the tools and so on.
const GAP: f64 = 4.0;
/// The squares of the plane of a color picker, across and down.
const PLANE_STEPS: (i32, i32) = (20, 15);
const PLANE_SIZE: (f64, f64) = (240.0, 180.0);
const SWATCH: f64 = 24.0;
const SWATCH_COLS: i64 = 7;

/// The id of the part that a person of the script knows.
pub(crate) fn outer(id: &str) -> &str {
    id.split(SEP).next().unwrap_or(id)
}

/// What the part is inside the part of `outer`.
pub(crate) fn key(id: &str) -> Option<&str> {
    id.split_once(SEP).map(|(_, key)| key)
}

fn inside(id: &str, key: impl std::fmt::Display) -> Option<String> {
    Some(format!("{id}{SEP}{key}"))
}

/// The name of the look of a part inside a part of `kind`.
pub(crate) fn style_name(kind: &Kind, key: &str) -> Option<&'static str> {
    Some(match (kind, key) {
        (Kind::Radio(..), _) => "radio",
        (Kind::Tabs(..), _) => "tab",
        (Kind::Palette(..), _) => "icon_button",
        (Kind::Dropdown(..), "list") => return None,
        (Kind::Dropdown(..), _) => "option",
        (Kind::Calendar(..) | Kind::DatePicker(..), "<" | ">") => "icon_button",
        (Kind::Calendar(..) | Kind::DatePicker(..), _) => "day",
        (Kind::ColorPicker(..), "plane" | "hue") => return None,
        (Kind::ColorPicker(..), _) => "swatch",
        _ => return None,
    })
}

/// The key of the part inside that gets the focus first.
pub(crate) fn first_key(kind: &Kind) -> Option<String> {
    match kind {
        Kind::Radio(_, i, _) | Kind::Tabs(_, i) | Kind::Palette(_, i, _) | Kind::Dropdown(_, i) => {
            Some(i.to_string())
        }
        Kind::DatePicker(d, ..) | Kind::Calendar(_, Some(d), ..) => Some(dates::text(d)),
        Kind::Calendar(..) => Some("<".into()),
        Kind::ColorPicker(..) => Some("hue".into()),
        _ => None,
    }
}

/// The id of the part inside the part of `id` that gets the focus first.
pub(crate) fn first_id(id: &str, kind: &Kind) -> Option<String> {
    inside(id, first_key(kind)?)
}

fn group(kind: Kind, gap: f64, children: Vec<Node>) -> Node {
    Node {
        gap,
        children,
        ..Node::new(kind)
    }
}

fn text(s: impl Into<String>) -> Node {
    Node::new(Kind::Text(s.into(), 0.0, UNSET_COLOR, Align::Center))
}

fn button(id: Option<String>, chosen: bool, children: Vec<Node>) -> Node {
    Node {
        id,
        selected: chosen,
        ..group(Kind::Button, 0.0, children)
    }
}

/// The parts that a group (`Kind::is_group`) is laid out as: the same node with the parts inside it.
pub(crate) fn group_of(node: &Node, state: &UiState) -> Option<Node> {
    let id = node.id.as_deref()?;
    let (kind, children) = match &node.kind {
        Kind::Radio(options, index, cols) => {
            let items = (0i64..).zip(options).map(|(i, s)| {
                let mark = text(if i == *index { "●" } else { "○" });
                let face = group(Kind::Row, GAP * 2.0, vec![mark, text(s)]);
                Node {
                    align: Some(Align::Start),
                    ..button(inside(id, i), i == *index, vec![face])
                }
            });
            (Kind::Grid(*cols), items.collect())
        }
        Kind::Tabs(options, index) => {
            let items = (0i64..).zip(options);
            let items = items.map(|(i, s)| button(inside(id, i), i == *index, vec![text(s)]));
            (Kind::Row, items.collect())
        }
        Kind::Palette(tools, index, cols) => {
            let items = (0i64..).zip(tools).map(|(i, (icon, name))| Node {
                id: inside(id, i),
                selected: i == *index,
                style: None,
                ..icon_button(String::new(), icon.clone(), name.clone())
            });
            (Kind::Grid(*cols), items.collect())
        }
        Kind::Calendar(month, selected, monday_first, weekdays) => {
            let shown = state.month(id, month);
            let days = calendar(id, &shown, *selected, *monday_first, weekdays);
            (Kind::Column, days)
        }
        _ => return None,
    };
    let mut made = Node {
        kind,
        children,
        gap: if node.gap > 0.0 { node.gap } else { GAP },
        ..node.clone()
    };
    if let Some(style) = made.style.take() {
        restyle(&mut made.children, &style);
    }
    Some(made)
}

/// Gives the style to the parts that answer the input.
fn restyle(children: &mut [Node], style: &str) {
    for c in children {
        if c.id.is_some() {
            c.style = Some(style.to_string());
        }
        restyle(&mut c.children, style);
    }
}

/// What opens at a part when it is pressed.
pub(crate) fn popup_of(node: &Node, state: &UiState) -> Option<Node> {
    let id = node.id.as_deref()?;
    if state.opened() != Some(id) {
        return None;
    }
    let children = match &node.kind {
        Kind::Dropdown(options, index) => {
            let items = (0i64..).zip(options).map(|(i, s)| Node {
                align: Some(Align::Start),
                ..button(inside(id, i), i == *index, vec![text(s)])
            });
            vec![Node {
                id: inside(id, "list"),
                align: Some(Align::Stretch),
                ..group(Kind::Scroll, 0.0, items.collect())
            }]
        }
        Kind::DatePicker(value, monday_first, weekdays) => {
            let shown = state.month(id, value);
            calendar(id, &shown, Some(*value), *monday_first, weekdays)
        }
        Kind::ColorPicker(value, swatches) => {
            color_picker(id, *value, state.hue(id, *value), swatches)
        }
        _ => return None,
    };
    Some(group(Kind::Popover(id.to_string()), GAP, children))
}

fn calendar(
    id: &str,
    month: &Date,
    selected: Option<Date>,
    monday_first: bool,
    weekdays: &[String],
) -> Vec<Node> {
    let first = i64::from(monday_first);
    let names = (0..7).map(|i| weekdays.get((i + first as usize) % 7));
    let mut cells: Vec<Node> = names
        .map(|s| Node {
            anchor: Some(crate::Anchor::Center),
            ..text(s.map_or("", String::as_str))
        })
        .collect();
    let before = (dates::first_weekday(month) - first).rem_euclid(7);
    cells.extend((0..before).map(|_| Node::new(Kind::Spacer)));
    cells.extend((1..=dates::days_in_month(month)).map(|day| {
        let d = Date { day, ..*month };
        let chosen = selected == Some(d);
        button(
            inside(id, dates::text(&d)),
            chosen,
            vec![text(day.to_string())],
        )
    }));
    let turn = |key: &str, mark: &str| button(inside(id, key), false, vec![text(mark)]);
    let title = Node {
        grow: 1.0,
        ..text(format!("{} / {}", month.year, month.month))
    };
    vec![
        group(Kind::Row, GAP, vec![turn("<", "‹"), title, turn(">", "›")]),
        group(Kind::Grid(7), 0.0, cells),
    ]
}

fn color_picker(id: &str, value: Color, hue: f64, swatches: &[Color]) -> Vec<Node> {
    let (_, s, v) = value.to_hsv();
    let plane = Node {
        id: inside(id, "plane"),
        width: Some(PLANE_SIZE.0),
        height: Some(PLANE_SIZE.1),
        ..Node::new(Kind::Canvas(plane(hue, s, v), Vec::new()))
    };
    let hue = Node {
        id: inside(id, "hue"),
        ..Node::new(Kind::Slider(hue, 0.0, TAU, 0.0, true))
    };
    let mut out = vec![plane, hue, sample(value, PLANE_SIZE.0)];
    if !swatches.is_empty() {
        let items = swatches.iter().enumerate();
        let items =
            items.map(|(i, c)| button(inside(id, i), *c == value, vec![sample(*c, SWATCH)]));
        out.push(group(Kind::Grid(SWATCH_COLS), 0.0, items.collect()));
    }
    out
}

/// A box of the color.
fn sample(c: Color, w: f64) -> Node {
    Node {
        width: Some(w),
        height: Some(SWATCH),
        ..Node::new(Kind::Canvas(
            vec![square(0.0, 0.0, w, SWATCH, c)],
            Vec::new(),
        ))
    }
}

fn square(x: f64, y: f64, w: f64, h: f64, color: Color) -> Shape {
    let paint = Paint {
        fill: Some(color),
        stroke: None,
    };
    Shape::Rect(x, y, w, h, paint)
}

/// The saturation (across) and the value (down) of a hue, with a mark at the color.
fn plane(hue: f64, s: f64, v: f64) -> Vec<Shape> {
    let (cols, rows) = PLANE_STEPS;
    let (w, h) = (
        PLANE_SIZE.0 / f64::from(cols),
        PLANE_SIZE.1 / f64::from(rows),
    );
    let mut out = Vec::new();
    for j in 0..rows {
        for i in 0..cols {
            let (x, y) = (f64::from(i), f64::from(j));
            let saturation = (x + 0.5) / f64::from(cols);
            let c = Color::from_hsv(hue, saturation, 1.0 - (y + 0.5) / f64::from(rows));
            out.push(square(x * w, y * h, w, h, c));
        }
    }
    let at = Point {
        x: s * PLANE_SIZE.0,
        y: (1.0 - v) * PLANE_SIZE.1,
    };
    for (r, color) in [(5.0, Color::BLACK), (4.0, Color::WHITE)] {
        let paint = Paint {
            fill: None,
            stroke: Some(Stroke::new(color, 1.0)),
        };
        out.push(Shape::Rect(at.x - r, at.y - r, r * 2.0, r * 2.0, paint));
    }
    out
}

/// What the event of a part inside means for the part of the id `id` around it: the event that the script gets, if there is
/// one, and the change of the state. `place` is the place of the part inside.
pub(crate) fn meaning(
    id: &str,
    kind: &Kind,
    event: Event,
    place: Rect,
    state: &mut UiState,
) -> Option<Event> {
    let inner = event.id().and_then(key)?.to_string();
    let id = || id.to_string();
    match (kind, event) {
        (Kind::Radio(_, index, _) | Kind::Tabs(_, index) | Kind::Palette(_, index, _), _) => {
            let i: i64 = inner.parse().ok()?;
            (i != *index).then(|| Event::Changed(id(), i as f64))
        }
        (Kind::Dropdown(_, index), _) => {
            state.close();
            let i: i64 = inner.parse().ok()?;
            (i != *index).then(|| Event::Changed(id(), i as f64))
        }
        (Kind::Calendar(month, ..) | Kind::DatePicker(month, ..), _)
            if inner == "<" || inner == ">" =>
        {
            state.turn_month(&id(), month, if inner == "<" { -1 } else { 1 });
            None
        }
        (Kind::Calendar(_, selected, ..), _) => {
            let d = date_of(&inner)?;
            (Some(d) != *selected).then(|| Event::Dated(id(), d))
        }
        (Kind::DatePicker(value, ..), _) => {
            state.close();
            let d = date_of(&inner)?;
            (d != *value).then(|| Event::Dated(id(), d))
        }
        (Kind::ColorPicker(value, swatches), event) => {
            let (_, s, v) = value.to_hsv();
            let c = match event {
                Event::Touched(_, Touch::Up, _) => return None,
                Event::Touched(_, _, at) => {
                    let share = |v: f64, whole: f64| (v / whole).clamp(0.0, 1.0);
                    let hue = state.hue(&id(), *value);
                    // Black and gray have no hue, so the one in the picker is kept for the next color
                    state.set_hue(&id(), hue);
                    Color::from_hsv(hue, share(at.x, place.w), 1.0 - share(at.y, place.h))
                }
                Event::Changed(_, hue) => {
                    state.set_hue(&id(), hue);
                    Color::from_hsv(hue, s, v)
                }
                _ => *swatches.get(inner.parse::<usize>().ok()?)?,
            };
            let c = if inner == "plane" || inner == "hue" {
                Color { a: value.a, ..c }
            } else {
                c
            };
            (c != *value).then(|| Event::Colored(id(), c))
        }
        _ => None,
    }
}

fn date_of(key: &str) -> Option<Date> {
    let mut parts = key.rsplitn(3, '-').map(|s| s.parse().ok());
    let (day, month, year) = (parts.next()??, parts.next()??, parts.next()??);
    Date::new(year, month, day)
}
