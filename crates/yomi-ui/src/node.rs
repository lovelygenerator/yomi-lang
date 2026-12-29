//! The tree of parts that scripts build (`ui::Node`), what a part is, and the checks of a tree before it is shown.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use yomi_core::{CommandError, YomiType};
use yomi_sketch::gfx::{Color, Insets, Point, Rect, Shape};
use yomi_std::time::Date;

use crate::dates;
#[cfg(feature = "graph")]
use crate::graph::Dir;

/// One of the nine points of the place that a part is put at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "ui")]
pub enum Anchor {
    /// The top-left corner.
    TopLeft,
    /// The middle of the top edge.
    Top,
    /// The top-right corner.
    TopRight,
    /// The middle of the left edge.
    Left,
    /// The center.
    Center,
    /// The middle of the right edge.
    Right,
    /// The bottom-left corner.
    BottomLeft,
    /// The middle of the bottom edge.
    Bottom,
    /// The bottom-right corner.
    BottomRight,
}

/// How parts (or the lines of a text) are placed across the direction they are lined up in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "ui")]
pub enum Align {
    /// To the left or the top.
    Start,
    /// To the center.
    Center,
    /// To the right or the bottom.
    End,
    /// As long as the place (for the lines of a text, the same as `Start`).
    Stretch,
}

/// What a part is. `Graph` and `Link` are there with the feature `graph`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "ui")]
pub enum Kind {
    /// The children from left to right.
    Row,
    /// The children from top to bottom.
    Column,
    /// The children in columns of the same width: the number of columns.
    Grid(i64),
    /// The children on top of each other.
    Stack,
    /// A column on a background.
    Panel,
    /// A column that scrolls up and down.
    Scroll,
    /// Nothing; takes the length left.
    Spacer,
    /// Text: the text, the size (0: the style's), the color (transparent: the style's), how the lines are aligned.
    Text(String, f64, Color, Align),
    /// An image: the name, the part drawn, the nine-slice borders, the tint, the opacity.
    Image(String, Option<Rect>, Option<Insets>, Color, f64),
    /// A bar: the value, the greatest value.
    Gauge(f64, f64),
    /// A part to press, with the children inside.
    Button,
    /// A box that is on or off, with a text beside it.
    Check(bool, String),
    /// A knob on a bar: the value, the least value, the greatest value, the step (0: none), whether it gives its value while
    /// it is dragged.
    Slider(f64, f64, f64, f64, bool),
    /// A part to press that is not drawn.
    Area,
    /// One of several texts, changed with arrows: the texts, the index of the one chosen.
    Picker(Vec<String>, i64),
    /// The children in the center of the whole screen, in front of the rest of the tree, which does not answer the input.
    Dialog,
    /// The children in a column on a background, next to the part of the id, in front of the rest of the tree.
    Popover(String),
    /// Texts with round marks, of which one is chosen: the texts, the index of the one chosen, the number of columns.
    Radio(Vec<String>, i64, i64),
    /// Texts side by side, of which one is chosen: the texts, the index of the one chosen.
    Tabs(Vec<String>, i64),
    /// One of several texts, chosen from a list that opens: the texts, the index of the one chosen.
    Dropdown(Vec<String>, i64),
    /// Images to press, of which one is chosen: their names and tooltips, the index of the one chosen, the number of columns.
    Palette(Vec<(String, String)>, i64, i64),
    /// A line of text to write: the text, what is shown while it is empty.
    TextInput(String, String),
    /// Lines of text to write: the text, what is shown while it is empty, the number of lines that fit.
    TextArea(String, String, i64),
    /// The days of a month: a day of the month, the day chosen, whether weeks begin on Monday, the names of the days from
    /// Sunday to Saturday.
    Calendar(Date, Option<Date>, bool, Vec<String>),
    /// A date that opens a calendar: the date, whether weeks begin on Monday, the names of the days.
    DatePicker(Date, bool, Vec<String>),
    /// A color that opens a picker: the color, colors to choose from.
    ColorPicker(Color, Vec<Color>),
    /// Shapes of the script, and the keys that it takes while it has the focus.
    Canvas(Vec<Shape>, Vec<String>),
    /// The children on top of each other, moved in both directions and scaled: the scale, and the least and the greatest one
    /// that the wheel gives.
    Pan(f64, f64, f64),
    /// The children in ranks, joined by the lines of the `Link`s among them: the direction of the ranks, the space between
    /// them.
    #[cfg(feature = "graph")]
    Graph(Dir, f64),
    /// A line of a `Graph`: the ids of the children it goes from and to, a text, whether it ends in an arrowhead, whether it
    /// is dashed.
    #[cfg(feature = "graph")]
    Link(String, String, String, bool, bool),
}

/// The keys that a canvas cannot take, since they lead out of it.
const RESERVED: [&str; 2] = ["Tab", "Escape"];

/// What a person does on a `ui::canvas`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "ui")]
pub enum Touch {
    /// Pressed it.
    Down,
    /// Moved while it was pressed.
    Move,
    /// Let it go.
    Up,
}

impl Kind {
    /// The name of the style of a part without `.style`: the name of the function that makes the part.
    pub fn style_name(&self) -> &'static str {
        match self {
            Kind::Row => "row",
            Kind::Column => "column",
            Kind::Grid(_) => "grid",
            Kind::Stack => "stack",
            Kind::Panel => "panel",
            Kind::Scroll => "scroll",
            Kind::Spacer => "spacer",
            Kind::Text(..) => "text",
            Kind::Image(..) => "image",
            Kind::Gauge(..) => "gauge",
            Kind::Button => "button",
            Kind::Check(..) => "check",
            Kind::Slider(..) => "slider",
            Kind::Area => "area",
            Kind::Picker(..) => "picker",
            Kind::Dialog => "dialog",
            Kind::Popover(_) => "popover",
            Kind::Radio(..) => "radio",
            Kind::Tabs(..) => "tabs",
            Kind::Dropdown(..) => "dropdown",
            Kind::Palette(..) => "palette",
            Kind::TextInput(..) => "text_input",
            Kind::TextArea(..) => "text_area",
            Kind::Calendar(..) => "calendar",
            Kind::DatePicker(..) => "date_picker",
            Kind::ColorPicker(..) => "color_picker",
            Kind::Canvas(..) => "canvas",
            Kind::Pan(..) => "pan",
            #[cfg(feature = "graph")]
            Kind::Graph(..) => "graph",
            #[cfg(feature = "graph")]
            Kind::Link(..) => "link",
        }
    }

    /// Whether a person can press it or change it (a `Canvas` only with an id).
    pub fn is_operable(&self) -> bool {
        self.is_single() || self.is_group()
    }

    /// Whether it answers the input as one part.
    pub(crate) fn is_single(&self) -> bool {
        matches!(
            self,
            Kind::Button
                | Kind::Check(..)
                | Kind::Slider(..)
                | Kind::Area
                | Kind::Picker(..)
                | Kind::Dropdown(..)
                | Kind::DatePicker(..)
                | Kind::ColorPicker(..)
                | Kind::Canvas(..)
        ) || self.is_text()
    }

    /// Whether it is laid out as several parts that each answer the input (`crate::compose`).
    pub(crate) fn is_group(&self) -> bool {
        matches!(
            self,
            Kind::Radio(..) | Kind::Tabs(..) | Kind::Palette(..) | Kind::Calendar(..)
        )
    }

    /// The keys that a canvas takes.
    pub(crate) fn keys(&self) -> &[String] {
        match self {
            Kind::Canvas(_, keys) => keys,
            _ => &[],
        }
    }

    /// Whether a person writes in it.
    pub(crate) fn is_text(&self) -> bool {
        matches!(self, Kind::TextInput(..) | Kind::TextArea(..))
    }

    /// Whether it goes in front of the rest of the tree, which does not answer the input then.
    pub(crate) fn is_front(&self) -> bool {
        matches!(self, Kind::Dialog | Kind::Popover(_))
    }

    /// The choices of a part of which one is chosen, and the index of that one.
    pub fn choices(&self) -> Option<(Vec<&str>, i64)> {
        match self {
            Kind::Picker(options, i)
            | Kind::Dropdown(options, i)
            | Kind::Tabs(options, i)
            | Kind::Radio(options, i, _) => {
                Some((options.iter().map(String::as_str).collect(), *i))
            }
            Kind::Palette(tools, i, _) => {
                Some((tools.iter().map(|(_, name)| name.as_str()).collect(), *i))
            }
            _ => None,
        }
    }
}

/// A part and the parts inside it. Scripts make it with `ui::row`, `ui::button` and so on.
#[derive(Debug, Clone, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "ui")]
pub struct Node {
    /// What the part is.
    pub kind: Kind,
    /// The parts inside it.
    pub children: Vec<Node>,
    /// The name that events carry and that keeps the focus and the scroll position.
    pub id: Option<String>,
    /// The space between the children.
    pub gap: f64,
    /// How the children are placed across the direction they are lined up in (`None`: by what each child is).
    pub align: Option<Align>,
    /// The point of its place where the part is put.
    pub anchor: Option<Anchor>,
    /// Moves the part (and what is inside it) from its place, without moving the other parts.
    pub offset: Point,
    /// The space around the part.
    pub margin: Insets,
    /// The space between the edge of the part and its children (`None`: the style's).
    pub padding: Option<Insets>,
    /// The width, with the padding.
    pub width: Option<f64>,
    /// The height, with the padding.
    pub height: Option<f64>,
    /// The least width.
    pub min_width: Option<f64>,
    /// The least height.
    pub min_height: Option<f64>,
    /// The greatest width.
    pub max_width: Option<f64>,
    /// The greatest height.
    pub max_height: Option<f64>,
    /// The share of the length left in the direction of the parent.
    pub grow: f64,
    /// Whether the part and the parts inside it answer the input.
    pub enabled: bool,
    /// The place in the order of the focus (smaller first; parts of the same number in the order of the tree).
    pub focus_order: i64,
    /// What the host does when the part is pressed in an overlay.
    pub action: Option<String>,
    /// The name of the style, which the host looks up (`None`: the style of its kind).
    pub style: Option<String>,
    /// Whether it is the one chosen (a tab, a line of a list), which only changes its look.
    pub selected: bool,
    /// The text shown next to the part while the pointer is over it or it has the focus.
    pub tooltip: Option<String>,
}

const NO_INSETS: Insets = Insets {
    left: 0.0,
    top: 0.0,
    right: 0.0,
    bottom: 0.0,
};

impl Node {
    /// A part of the kind without children, with nothing else specified.
    pub fn new(kind: Kind) -> Node {
        Node {
            grow: if kind == Kind::Spacer { 1.0 } else { 0.0 },
            kind,
            children: Vec::new(),
            id: None,
            gap: 0.0,
            align: None,
            anchor: None,
            offset: Point { x: 0.0, y: 0.0 },
            margin: NO_INSETS,
            padding: None,
            width: None,
            height: None,
            min_width: None,
            min_height: None,
            max_width: None,
            max_height: None,
            enabled: true,
            focus_order: 0,
            action: None,
            style: None,
            selected: false,
            tooltip: None,
        }
    }

    /// The parts that a person can press or change now, in the order of the tree, for a host that shows a tree without
    /// drawing it. Left out are those that are disabled (themselves or a part around them), inside a button, behind a
    /// `ui::dialog` or a `ui::popover`, or without an id.
    pub fn operable(&self) -> Vec<&Node> {
        let mut out = Vec::new();
        self.each_operable(&mut |_, n| out.push(n));
        out
    }

    fn each_operable<'a>(&'a self, f: &mut impl FnMut(&'a str, &'a Node)) {
        match self.front_dialog(true) {
            Some((dialog, true)) => dialog.each_operable_in(f),
            Some((_, false)) => {}
            None => self.each_operable_in(f),
        }
    }

    /// The last `ui::dialog` or `ui::popover` of the tree, which is in front, and whether the parts around it are enabled.
    fn front_dialog(&self, enabled: bool) -> Option<(&Node, bool)> {
        if self.kind == Kind::Button {
            return None;
        }
        let inside = self
            .children
            .iter()
            .rev()
            .find_map(|c| c.front_dialog(enabled && self.enabled));
        inside.or_else(|| self.kind.is_front().then_some((self, enabled)))
    }

    fn each_operable_in<'a>(&'a self, f: &mut impl FnMut(&'a str, &'a Node)) {
        if !self.enabled {
            return;
        }
        if self.kind.is_operable()
            && let Some(id) = &self.id
        {
            f(id, self);
        }
        if self.kind != Kind::Button {
            for c in &self.children {
                c.each_operable_in(f);
            }
        }
    }

    /// Whether the wheel can give the scale to the `Pan` of the id. It is not among the parts to try, since it only changes
    /// how large the parts are.
    fn zooms(&self, id: &str, zoom: f64) -> bool {
        let pan =
            matches!(self.kind, Kind::Pan(_, min, max) if min < max && (min..=max).contains(&zoom));
        (pan && self.id.as_deref() == Some(id)) || self.children.iter().any(|c| c.zooms(id, zoom))
    }

    /// Checks what `ui::show` and `ui::overlay` need of a tree. `command` is the command that got it.
    pub(crate) fn check(&self, command: &str) -> Result<(), CommandError> {
        let mut ids = HashSet::new();
        self.check_in(command, &mut ids)?;
        self.check_anchors(command, &ids)?;
        #[cfg(feature = "graph")]
        self.check_graphs(command)?;
        Ok(())
    }

    fn check_anchors(&self, command: &str, ids: &HashSet<&str>) -> Result<(), CommandError> {
        if let Kind::Popover(id) = &self.kind
            && !ids.contains(id.as_str())
        {
            return Err(CommandError::with_code(
                "ui.unknown_anchor",
                [("command", command.into()), ("id", id.clone().into())],
            ));
        }
        self.children
            .iter()
            .try_for_each(|c| c.check_anchors(command, ids))
    }

    fn check_in<'a>(
        &'a self,
        command: &str,
        ids: &mut HashSet<&'a str>,
    ) -> Result<(), CommandError> {
        if let Some(id) = &self.id
            && !ids.insert(id)
        {
            return Err(CommandError::with_code(
                "ui.duplicate_id",
                [("command", command.into()), ("id", id.clone().into())],
            ));
        }
        if let Some(key) = self.kind.keys().iter().find(|k| RESERVED.contains(&&***k)) {
            return Err(CommandError::with_code(
                "ui.reserved_key",
                [("command", command.into()), ("key", key.clone().into())],
            ));
        }
        self.check_numbers(command)?;
        self.children
            .iter()
            .try_for_each(|c| c.check_in(command, ids))
    }

    fn check_numbers(&self, command: &str) -> Result<(), CommandError> {
        let part = self.kind.style_name();
        let fail = |code: &'static str, arg: &str, value: f64| {
            Err(CommandError::with_code(
                code,
                [
                    ("command", command.into()),
                    ("part", part.into()),
                    ("arg", arg.into()),
                    ("value", value.to_string().into()),
                ],
            ))
        };
        let p = self.padding.unwrap_or(NO_INSETS);
        let m = self.margin;
        let mut sizes = vec![("gap", self.gap), ("grow", self.grow)];
        sizes.extend([p.left, p.top, p.right, p.bottom].map(|v| ("padding", v)));
        sizes.extend([m.left, m.top, m.right, m.bottom].map(|v| ("margin", v)));
        sizes.extend(
            [
                ("width", self.width),
                ("height", self.height),
                ("min_size", self.min_width),
                ("min_size", self.min_height),
                ("max_size", self.max_width),
                ("max_size", self.max_height),
            ]
            .into_iter()
            .filter_map(|(n, v)| Some((n, v?))),
        );
        let mut numbers = vec![("offset", self.offset.x), ("offset", self.offset.y)];
        if let Some((options, index)) = self.kind.choices()
            && usize::try_from(index).map_or(true, |i| i >= options.len())
        {
            return fail("ui.invalid_index", "index", index as f64);
        }
        match &self.kind {
            Kind::Grid(cols) | Kind::Radio(_, _, cols) | Kind::Palette(_, _, cols) if *cols < 1 => {
                return fail("ui.invalid_columns", "cols", *cols as f64);
            }
            Kind::TextArea(_, _, rows) if *rows < 1 => {
                return fail("ui.invalid_columns", "rows", *rows as f64);
            }
            Kind::Calendar(month, selected, _, weekdays) => {
                let dates = [("month", Some(month)), ("selected", selected.as_ref())];
                check_dates(command, part, &dates)?;
                if weekdays.len() != 7 {
                    return fail("ui.invalid_weekdays", "weekdays", weekdays.len() as f64);
                }
            }
            Kind::DatePicker(value, _, weekdays) => {
                check_dates(command, part, &[("value", Some(value))])?;
                if weekdays.len() != 7 {
                    return fail("ui.invalid_weekdays", "weekdays", weekdays.len() as f64);
                }
            }
            Kind::Text(_, size, _, _) => sizes.push(("size", *size)),
            Kind::Image(_, src, slice, _, alpha) => {
                sizes.extend(src.iter().flat_map(|r| [("src", r.w), ("src", r.h)]));
                sizes.extend(
                    slice
                        .iter()
                        .flat_map(|i| [i.left, i.top, i.right, i.bottom])
                        .map(|v| ("slice", v)),
                );
                if !(0.0..=1.0).contains(alpha) {
                    return fail("ui.out_of_unit_range", "alpha", *alpha);
                }
            }
            Kind::Gauge(value, max) => {
                numbers.push(("value", *value));
                sizes.push(("max", *max));
            }
            Kind::Slider(value, min, max, step, _) => {
                numbers.extend([("value", *value), ("min", *min), ("max", *max)]);
                sizes.push(("step", *step));
                if min > max {
                    return fail("ui.range_reversed", "min", *min);
                }
            }
            Kind::Pan(zoom, min, max) => {
                numbers.push(("max", *max));
                for (arg, v) in [("zoom", *zoom), ("min", *min)] {
                    if !v.is_finite() {
                        return fail("ui.not_finite", arg, v);
                    }
                    if v <= 0.0 {
                        return fail("ui.invalid_zoom", arg, v);
                    }
                }
                if min > max {
                    return fail("ui.range_reversed", "min", *min);
                }
            }
            #[cfg(feature = "graph")]
            Kind::Graph(_, rank_gap) => sizes.push(("rank_gap", *rank_gap)),
            _ => {}
        }
        for (arg, v) in numbers {
            if !v.is_finite() {
                return fail("ui.not_finite", arg, v);
            }
        }
        for (arg, v) in sizes {
            if !v.is_finite() {
                return fail("ui.not_finite", arg, v);
            }
            if v < 0.0 {
                return fail("ui.negative_size", arg, v);
            }
        }
        Ok(())
    }
}

fn check_dates(
    command: &str,
    part: &str,
    dates: &[(&str, Option<&Date>)],
) -> Result<(), CommandError> {
    for (arg, date) in dates {
        if let Some(d) = date
            && Date::new(d.year, d.month, d.day).is_none()
        {
            return Err(CommandError::with_code(
                "ui.invalid_date",
                [
                    ("command", command.into()),
                    ("part", part.into()),
                    ("arg", (*arg).into()),
                    ("value", dates::text(d).into()),
                ],
            ));
        }
    }
    Ok(())
}

/// What a person did on a shown tree (the value that `ui::show` returns).
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "ui")]
pub enum Event {
    /// Pressed the button or the area of the id, or Enter in the line of text of the id.
    Pressed(String),
    /// Changed the check (0 or 1), the slider, the scale of the pan or the choice (the index) of the id to the value.
    Changed(String, f64),
    /// Wrote in the text of the id, which is this now.
    Edited(String, String),
    /// Chose the date in the calendar or the date picker of the id.
    Dated(String, Date),
    /// Chose the color in the color picker of the id.
    Colored(String, Color),
    /// Pressed the canvas of the id, moved on it or let it go, at the point from its top-left corner.
    Touched(String, Touch, Point),
    /// Pressed the key of the name (that of `frame::Input`) while the canvas of the id had the focus.
    Key(String, String),
    /// Went back (Escape, the back button), or pressed outside of a popover.
    Dismissed,
}

impl Event {
    /// The id of the part.
    pub fn id(&self) -> Option<&str> {
        match self {
            Event::Pressed(id)
            | Event::Changed(id, _)
            | Event::Edited(id, _)
            | Event::Dated(id, _)
            | Event::Colored(id, _)
            | Event::Touched(id, ..)
            | Event::Key(id, _) => Some(id),
            Event::Dismissed => None,
        }
    }
}

/// The answers to try for a shown tree: every press, the other state of each check, both ends of each slider, the other
/// choices, an empty text and `a`, the first and the last day of the month, the swatches, a touch of the corner and the keys
/// of each canvas, and going back.
pub(crate) fn answers(root: &Node) -> Vec<Event> {
    let mut out = Vec::new();
    root.each_operable(&mut |id, n| {
        if let Some((options, index)) = n.kind.choices() {
            let others = (0..options.len() as i64).filter(|i| *i != index);
            out.extend(others.map(|i| Event::Changed(id.into(), i as f64)));
            return;
        }
        let days = |month: &Date, chosen: Option<Date>| {
            [1, dates::days_in_month(month)]
                .map(|day| Date { day, ..*month })
                .into_iter()
                .filter(move |d| Some(*d) != chosen)
                .map(|d| Event::Dated(id.into(), d))
                .collect::<Vec<_>>()
        };
        match &n.kind {
            Kind::Check(on, _) => out.push(Event::Changed(id.into(), if *on { 0.0 } else { 1.0 })),
            Kind::Slider(_, min, max, ..) => {
                out.push(Event::Changed(id.into(), *min));
                if min < max {
                    out.push(Event::Changed(id.into(), *max));
                }
            }
            Kind::TextInput(value, _) | Kind::TextArea(value, ..) => {
                let texts = ["", "a"].into_iter().filter(|s| s != value);
                out.extend(texts.map(|s| Event::Edited(id.into(), s.into())));
                if matches!(n.kind, Kind::TextInput(..)) {
                    out.push(Event::Pressed(id.into()));
                }
            }
            Kind::Calendar(month, selected, ..) => out.extend(days(month, *selected)),
            Kind::DatePicker(value, ..) => out.extend(days(value, Some(*value))),
            Kind::ColorPicker(value, swatches) => {
                let others = swatches.iter().filter(|c| *c != value);
                out.extend(others.map(|c| Event::Colored(id.into(), *c)));
            }
            Kind::Canvas(_, keys) => {
                let corner = Point { x: 0.0, y: 0.0 };
                out.push(Event::Touched(id.into(), Touch::Down, corner));
                out.extend(keys.iter().map(|k| Event::Key(id.into(), k.clone())));
            }
            _ => out.push(Event::Pressed(id.into())),
        }
    });
    out.push(Event::Dismissed);
    out
}

/// Whether a part of the kind makes such events.
fn makes(kind: &Kind, event: &Event) -> bool {
    match event {
        Event::Pressed(_) => matches!(kind, Kind::Button | Kind::Area | Kind::TextInput(..)),
        Event::Changed(..) => {
            matches!(kind, Kind::Check(..) | Kind::Slider(..)) || kind.choices().is_some()
        }
        Event::Edited(..) => kind.is_text(),
        Event::Dated(..) => matches!(kind, Kind::Calendar(..) | Kind::DatePicker(..)),
        Event::Colored(..) => matches!(kind, Kind::ColorPicker(..)),
        Event::Touched(..) => matches!(kind, Kind::Canvas(..)),
        Event::Key(_, key) => kind.keys().contains(key),
        Event::Dismissed => true,
    }
}

/// Whether the event can come from the shown tree.
pub(crate) fn check_event(root: &Node, event: &Event, command: &str) -> Result<(), CommandError> {
    let Some(want) = event.id() else {
        return Ok(());
    };
    let mut found = false;
    root.each_operable(&mut |id, n| found |= id == want && makes(&n.kind, event));
    if let Event::Changed(_, zoom) = event {
        found |= root.zooms(want, *zoom);
    }
    if found {
        Ok(())
    } else {
        Err(CommandError::with_code(
            "ui.unknown_id",
            [("command", command.into()), ("id", want.into())],
        ))
    }
}
