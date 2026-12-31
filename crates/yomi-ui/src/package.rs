//! The `ui` package: the types, the commands that make and change parts, `ui::show` and the overlays
//! (`spec/packages/ui.md`).

use serde::{Deserialize, Serialize};
use yomi_core::{CommandError, Ctx, FromValue, IntoValue, Package, PackageReg, Value};
use yomi_sketch::gfx::{Color, Insets, Point, Rect, Shape, UNSET_COLOR};
use yomi_std::time::Date;

#[cfg(feature = "graph")]
use crate::graph::Dir;
use crate::node::{Align, Anchor, Event, Kind, Node, Touch, check_event};

/// The size of the image of `ui::button` and `ui::icon_button`.
const ICON: f64 = 24.0;

/// The `ui` package. It has no persistent slice and no cues.
pub struct Ui;

/// A tree shown without stopping the script (`ui::overlay`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Overlay {
    /// The name given to `ui::overlay`.
    pub id: String,
    /// The parts.
    pub node: Node,
}

/// A short notice (`ui::toast`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Toast {
    /// Another number for each notice, which tells a new one from the one already shown.
    pub serial: i64,
    /// The text.
    pub text: String,
    /// How long it is shown.
    pub seconds: f64,
}

/// The state slice of `ui`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UiSlice {
    /// The overlays, from back to front (in the order they were added).
    pub overlays: Vec<Overlay>,
    /// The last notice.
    #[serde(default)]
    pub toast: Option<Toast>,
    /// The name given to `ui::theme`.
    #[serde(default)]
    pub theme: Option<String>,
}

impl UiSlice {
    /// Whether there is nothing to draw besides the tree of `ui::show`.
    pub fn is_empty(&self) -> bool {
        self.overlays.is_empty() && self.toast.is_none()
    }
}

impl Package for Ui {
    const NAME: &'static str = "ui";
    type State = UiSlice;
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        // Before `Kind`, which holds it
        #[cfg(feature = "graph")]
        reg.ty::<Dir>();
        reg.ty::<Anchor>()
            .ty::<Align>()
            .ty::<Touch>()
            .ty::<Kind>()
            .ty::<Node>()
            .ty::<Event>();
        register_groups(reg);
        register_parts(reg);
        register_infix(reg);
        register_places(reg);
        register_behavior(reg);
        #[cfg(feature = "graph")]
        register_graph(reg);
        reg.stop_validated(
            "ui::show",
            |(node,): &(Node,)| node.check("ui::show"),
            |(node,): &(Node,), event: &Event| check_event(node, event, "ui::show"),
        )
        .param_names(&["node"]);
        #[cfg(feature = "frame")]
        reg.ty::<crate::frame::Tick>()
            .stop_validated(
                "ui::frame",
                |(node,): &(Node,)| node.check("ui::frame"),
                |(node,): &(Node,), tick: &crate::frame::Tick| tick.check(node),
            )
            .param_names(&["node"])
            .no_history();
        reg.stop::<(Event,), ()>("ui::answer")
            .param_names(&["event"])
            .no_history();
        reg.effect(
            "ui::overlay",
            |ctx: &mut Ctx<Ui>, id: String, node: Node| {
                node.check("ui::overlay")?;
                ctx.charge(ctx.state().overlays.len() as u64 / 16)?;
                let overlays = &mut ctx.state_mut().overlays;
                match overlays.iter_mut().find(|o| o.id == id) {
                    Some(o) => o.node = node,
                    None => overlays.push(Overlay { id, node }),
                }
                Ok::<(), CommandError>(())
            },
        )
        .param_names(&["id", "node"]);
        reg.effect("ui::remove", |ctx: &mut Ctx<Ui>, id: String| {
            ctx.charge(ctx.state().overlays.len() as u64 / 16)?;
            ctx.state_mut().overlays.retain(|o| o.id != id);
            Ok::<(), CommandError>(())
        })
        .param_names(&["id"]);
        reg.effect("ui::clear", |ctx: &mut Ctx<Ui>| {
            let state = ctx.state_mut();
            state.overlays.clear();
            state.toast = None;
        });
        reg.effect("ui::toast", |ctx: &mut Ctx<Ui>, s: String, seconds: f64| {
            check_seconds(seconds)?;
            let serial = ctx.state().toast.as_ref().map_or(0, |t| t.serial + 1);
            ctx.state_mut().toast = Some(Toast {
                serial,
                text: s,
                seconds,
            });
            Ok::<(), CommandError>(())
        })
        .param_names(&["s", "seconds"])
        .defaults(&[("seconds", Value::Float(2.0))]);
        reg.effect("ui::theme", |ctx: &mut Ctx<Ui>, name: String| {
            ctx.state_mut().theme = Some(name);
        })
        .param_names(&["name"]);
    }
}

fn check_seconds(seconds: f64) -> Result<(), CommandError> {
    let code = if !seconds.is_finite() {
        "ui.not_finite"
    } else if seconds < 0.0 {
        "ui.negative_size"
    } else {
        return Ok(());
    };
    Err(CommandError::with_code(
        code,
        [
            ("command", "ui::toast".into()),
            ("part", "toast".into()),
            ("arg", "seconds".into()),
            ("value", seconds.to_string().into()),
        ],
    ))
}

/// The parts that hold other parts, which come last so that a block gives them.
fn register_groups(reg: &mut PackageReg<'_, Ui>) {
    let none = || Vec::<Node>::new().into_value();
    type Make = (&'static str, Kind);
    let lines: [Make; 3] = [
        ("ui::row", Kind::Row),
        ("ui::column", Kind::Column),
        ("ui::panel", Kind::Panel),
    ];
    for (name, kind) in lines {
        reg.query(name, move |_: &Ctx<Ui>, gap: f64, children: Vec<Node>| {
            group(kind.clone(), gap, children)
        })
        .param_names(&["gap", "children"])
        .defaults(&[("gap", Value::Float(0.0)), ("children", none())]);
    }
    reg.query(
        "ui::grid",
        |_: &Ctx<Ui>, cols: i64, gap: f64, children: Vec<Node>| {
            group(Kind::Grid(cols), gap, children)
        },
    )
    .param_names(&["cols", "gap", "children"])
    .defaults(&[("gap", Value::Float(0.0)), ("children", none())]);
    reg.query("ui::stack", |_: &Ctx<Ui>, children: Vec<Node>| {
        group(Kind::Stack, 0.0, children)
    })
    .param_names(&["children"])
    .defaults(&[("children", none())]);
    reg.query("ui::dialog", |_: &Ctx<Ui>, children: Vec<Node>| {
        group(Kind::Dialog, 0.0, children)
    })
    .param_names(&["children"])
    .defaults(&[("children", none())]);
    reg.query(
        "ui::scroll",
        |_: &Ctx<Ui>, id: String, gap: f64, children: Vec<Node>| Node {
            id: Some(id),
            ..group(Kind::Scroll, gap, children)
        },
    )
    .param_names(&["id", "gap", "children"])
    .defaults(&[("gap", Value::Float(0.0)), ("children", none())]);
    reg.query(
        "ui::pan",
        |_: &Ctx<Ui>, id: String, zoom: f64, min: f64, max: f64, children: Vec<Node>| Node {
            id: Some(id),
            ..group(Kind::Pan(zoom, min, max), 0.0, children)
        },
    )
    .param_names(&["id", "zoom", "min", "max", "children"])
    .defaults(&[
        ("zoom", Value::Float(1.0)),
        ("min", Value::Float(1.0)),
        ("max", Value::Float(1.0)),
        ("children", none()),
    ]);
    reg.query(
        "ui::popover",
        |_: &Ctx<Ui>, anchor: String, gap: f64, children: Vec<Node>| {
            group(Kind::Popover(anchor), gap, children)
        },
    )
    .param_names(&["anchor", "gap", "children"])
    .defaults(&[("gap", Value::Float(0.0)), ("children", none())]);
    reg.query(
        "ui::button",
        |_: &Ctx<Ui>, id: String, caption: String, icon: String, mut children: Vec<Node>| {
            let face = [
                (!icon.is_empty()).then(|| image(icon)),
                (!caption.is_empty()).then(|| text(caption)),
            ];
            let mut face: Vec<Node> = face.into_iter().flatten().collect();
            if face.len() == 2 {
                face = vec![group(Kind::Row, ICON / 3.0, face)];
            }
            children.splice(0..0, face);
            Node {
                id: Some(id),
                ..group(Kind::Button, 0.0, children)
            }
        },
    )
    .param_names(&["id", "caption", "icon", "children"])
    .defaults(&[
        ("caption", String::new().into_value()),
        ("icon", String::new().into_value()),
        ("children", none()),
    ]);
}

fn group(kind: Kind, gap: f64, children: Vec<Node>) -> Node {
    Node {
        gap,
        children,
        ..Node::new(kind)
    }
}

fn text(s: String) -> Node {
    Node::new(Kind::Text(s, 0.0, UNSET_COLOR, Align::Start))
}

/// The image of a button.
pub(crate) fn image(name: String) -> Node {
    Node {
        width: Some(ICON),
        height: Some(ICON),
        ..Node::new(Kind::Image(name, None, None, Color::WHITE, 1.0))
    }
}

/// A button with only an image, whose name is its tooltip.
pub(crate) fn icon_button(id: String, icon: String, name: String) -> Node {
    Node {
        style: Some("icon_button".into()),
        tooltip: (!name.is_empty()).then_some(name),
        children: vec![image(icon)],
        ..with_id(id, Kind::Button)
    }
}

#[cfg(feature = "graph")]
fn register_graph(reg: &mut PackageReg<'_, Ui>) {
    reg.query(
        "ui::graph",
        |_: &Ctx<Ui>, dir: Dir, gap: f64, rank_gap: f64, children: Vec<Node>| {
            group(Kind::Graph(dir, rank_gap), gap, children)
        },
    )
    .param_names(&["dir", "gap", "rank_gap", "children"])
    .defaults(&[
        ("dir", Dir::Right.into_value()),
        ("gap", Value::Float(24.0)),
        ("rank_gap", Value::Float(48.0)),
        ("children", Vec::<Node>::new().into_value()),
    ]);
    reg.query(
        "ui::link",
        |_: &Ctx<Ui>, from: String, to: String, text: String, arrow: bool, dashed: bool| {
            Node::new(Kind::Link(from, to, text, arrow, dashed))
        },
    )
    .param_names(&["from", "to", "text", "arrow", "dashed"])
    .defaults(&[
        ("text", String::new().into_value()),
        ("arrow", Value::Bool(true)),
        ("dashed", Value::Bool(false)),
    ]);
}

/// The parts without children.
fn register_parts(reg: &mut PackageReg<'_, Ui>) {
    register_choices(reg);
    register_inputs(reg);
    reg.query("ui::title", |_: &Ctx<Ui>, s: String| Node {
        style: Some("title".into()),
        ..text(s)
    })
    .param_names(&["s"]);
    reg.query(
        "ui::icon_button",
        |_: &Ctx<Ui>, id: String, icon: String, name: String| icon_button(id, icon, name),
    )
    .param_names(&["id", "icon", "name"]);
    reg.query(
        "ui::canvas",
        |_: &Ctx<Ui>, id: String, shapes: Vec<Shape>, keys: Vec<String>| Node {
            id: (!id.is_empty()).then_some(id),
            ..Node::new(Kind::Canvas(shapes, keys))
        },
    )
    .param_names(&["id", "shapes", "keys"])
    .defaults(&[
        ("shapes", Vec::<Shape>::new().into_value()),
        ("keys", Vec::<String>::new().into_value()),
    ]);
    reg.query("ui::spacer", |_: &Ctx<Ui>| Node::new(Kind::Spacer));
    reg.query(
        "ui::text",
        |_: &Ctx<Ui>, s: String, size: f64, color: Color, align: Align| {
            Node::new(Kind::Text(s, size, color, align))
        },
    )
    .param_names(&["s", "size", "color", "align"])
    .defaults(&[
        ("size", Value::Float(0.0)),
        ("color", UNSET_COLOR.into_value()),
        ("align", Align::Start.into_value()),
    ]);
    reg.query(
        "ui::image",
        |_: &Ctx<Ui>,
         name: String,
         src: Option<Rect>,
         slice: Option<Insets>,
         tint: Color,
         alpha: f64| Node::new(Kind::Image(name, src, slice, tint, alpha)),
    )
    .param_names(&["name", "src", "slice", "tint", "alpha"])
    .defaults(&[
        ("src", Option::<Rect>::None.into_value()),
        ("slice", Option::<Insets>::None.into_value()),
        ("tint", Color::WHITE.into_value()),
        ("alpha", Value::Float(1.0)),
    ]);
    reg.query("ui::gauge", |_: &Ctx<Ui>, value: f64, max: f64| {
        Node::new(Kind::Gauge(value, max))
    })
    .param_names(&["value", "max"])
    .defaults(&[("max", Value::Float(1.0))]);
    reg.query(
        "ui::check",
        |_: &Ctx<Ui>, id: String, on: bool, caption: String| with_id(id, Kind::Check(on, caption)),
    )
    .param_names(&["id", "on", "caption"])
    .defaults(&[("caption", String::new().into_value())]);
    reg.query(
        "ui::slider",
        |_: &Ctx<Ui>, id: String, value: f64, min: f64, max: f64, step: f64, live: bool| {
            with_id(id, Kind::Slider(value, min, max, step, live))
        },
    )
    .param_names(&["id", "value", "min", "max", "step", "live"])
    .defaults(&[
        ("min", Value::Float(0.0)),
        ("max", Value::Float(1.0)),
        ("step", Value::Float(0.0)),
        ("live", Value::Bool(false)),
    ]);
    reg.query("ui::area", |_: &Ctx<Ui>, id: String| {
        with_id(id, Kind::Area)
    })
    .param_names(&["id"]);
}

/// The parts to choose one of several things.
fn register_choices(reg: &mut PackageReg<'_, Ui>) {
    type Make = (&'static str, fn(Vec<String>, i64) -> Kind);
    let choices: [Make; 3] = [
        ("ui::picker", Kind::Picker),
        ("ui::tabs", Kind::Tabs),
        ("ui::dropdown", Kind::Dropdown),
    ];
    for (name, kind) in choices {
        reg.query(
            name,
            move |_: &Ctx<Ui>, id: String, options: Vec<String>, index: i64| {
                with_id(id, kind(options, index))
            },
        )
        .param_names(&["id", "options", "index"]);
    }
    reg.query(
        "ui::radio",
        |_: &Ctx<Ui>, id: String, options: Vec<String>, index: i64, cols: i64| {
            with_id(id, Kind::Radio(options, index, cols))
        },
    )
    .param_names(&["id", "options", "index", "cols"])
    .defaults(&[("cols", Value::Int(1))]);
    reg.query(
        "ui::palette",
        |_: &Ctx<Ui>, id: String, tools: Vec<(String, String)>, index: i64, cols: i64| {
            with_id(id, Kind::Palette(tools, index, cols))
        },
    )
    .param_names(&["id", "tools", "index", "cols"])
    .defaults(&[("cols", Value::Int(1))]);
}

/// The parts to write a text, and to choose a date or a color.
fn register_inputs(reg: &mut PackageReg<'_, Ui>) {
    let empty = || String::new().into_value();
    reg.query(
        "ui::text_input",
        |_: &Ctx<Ui>, id: String, value: String, placeholder: String| {
            with_id(id, Kind::TextInput(value, placeholder))
        },
    )
    .param_names(&["id", "value", "placeholder"])
    .defaults(&[("placeholder", empty())]);
    reg.query(
        "ui::text_area",
        |_: &Ctx<Ui>, id: String, value: String, placeholder: String, rows: i64| {
            with_id(id, Kind::TextArea(value, placeholder, rows))
        },
    )
    .param_names(&["id", "value", "placeholder", "rows"])
    .defaults(&[("placeholder", empty()), ("rows", Value::Int(4))]);
    let weekdays = || {
        let names = ["日", "月", "火", "水", "木", "金", "土"];
        names.map(String::from).to_vec().into_value()
    };
    reg.query(
        "ui::calendar",
        |_: &Ctx<Ui>,
         id: String,
         month: Date,
         selected: Option<Date>,
         monday_first: bool,
         weekdays: Vec<String>| {
            with_id(id, Kind::Calendar(month, selected, monday_first, weekdays))
        },
    )
    .param_names(&["id", "month", "selected", "monday_first", "weekdays"])
    .defaults(&[
        ("selected", Option::<Date>::None.into_value()),
        ("monday_first", Value::Bool(false)),
        ("weekdays", weekdays()),
    ]);
    reg.query(
        "ui::date_picker",
        |_: &Ctx<Ui>, id: String, value: Date, monday_first: bool, weekdays: Vec<String>| {
            with_id(id, Kind::DatePicker(value, monday_first, weekdays))
        },
    )
    .param_names(&["id", "value", "monday_first", "weekdays"])
    .defaults(&[
        ("monday_first", Value::Bool(false)),
        ("weekdays", weekdays()),
    ]);
    reg.query(
        "ui::color_picker",
        |_: &Ctx<Ui>, id: String, value: Color, swatches: Vec<Color>| {
            with_id(id, Kind::ColorPicker(value, swatches))
        },
    )
    .param_names(&["id", "value", "swatches"])
    .defaults(&[("swatches", Vec::<Color>::new().into_value())]);
}

fn with_id(id: String, kind: Kind) -> Node {
    Node {
        id: Some(id),
        ..Node::new(kind)
    }
}

/// `a beside b` and so on: two parts in a row, a column or a stack.
fn register_infix(reg: &mut PackageReg<'_, Ui>) {
    reg.query("ui::beside", |_: &Ctx<Ui>, a: Node, b: Node| {
        group(Kind::Row, 0.0, vec![a, b])
    })
    .param_names(&["a", "b"])
    .infix();
    reg.query("ui::above", |_: &Ctx<Ui>, a: Node, b: Node| {
        group(Kind::Column, 0.0, vec![a, b])
    })
    .param_names(&["a", "b"])
    .infix();
    reg.query("ui::over", |_: &Ctx<Ui>, a: Node, b: Node| {
        group(Kind::Stack, 0.0, vec![b, a])
    })
    .param_names(&["a", "b"])
    .infix();
}

/// Where a part is put and how large it is (`node.padding(8)`).
fn register_places(reg: &mut PackageReg<'_, Ui>) {
    reg.query("ui::id", |_: &Ctx<Ui>, node: Node, id: String| Node {
        id: Some(id),
        ..node
    })
    .param_names(&["node", "id"]);
    reg.query("ui::anchor", |_: &Ctx<Ui>, node: Node, at: Anchor| Node {
        anchor: Some(at),
        ..node
    })
    .param_names(&["node", "at"]);
    reg.query("ui::align", |_: &Ctx<Ui>, node: Node, how: Align| Node {
        align: Some(how),
        ..node
    })
    .param_names(&["node", "how"]);
    reg.query("ui::offset", |_: &Ctx<Ui>, node: Node, x: f64, y: f64| {
        Node {
            offset: Point { x, y },
            ..node
        }
    })
    .param_names(&["node", "x", "y"]);
    reg.query("ui::margin", |_: &Ctx<Ui>, node: Node, all: f64| Node {
        margin: insets(all, all, all, all),
        ..node
    })
    .param_names(&["node", "all"]);
    reg.query(
        "ui::margin4",
        |_: &Ctx<Ui>, node: Node, left: f64, top: f64, right: f64, bottom: f64| Node {
            margin: insets(left, top, right, bottom),
            ..node
        },
    )
    .param_names(&["node", "left", "top", "right", "bottom"]);
    reg.query("ui::padding", |_: &Ctx<Ui>, node: Node, all: f64| Node {
        padding: Some(insets(all, all, all, all)),
        ..node
    })
    .param_names(&["node", "all"]);
    reg.query(
        "ui::padding4",
        |_: &Ctx<Ui>, node: Node, left: f64, top: f64, right: f64, bottom: f64| Node {
            padding: Some(insets(left, top, right, bottom)),
            ..node
        },
    )
    .param_names(&["node", "left", "top", "right", "bottom"]);
    reg.query("ui::width", |_: &Ctx<Ui>, node: Node, w: f64| Node {
        width: Some(w),
        ..node
    })
    .param_names(&["node", "w"]);
    reg.query("ui::height", |_: &Ctx<Ui>, node: Node, h: f64| Node {
        height: Some(h),
        ..node
    })
    .param_names(&["node", "h"]);
    reg.query("ui::size", |_: &Ctx<Ui>, node: Node, w: f64, h: f64| Node {
        width: Some(w),
        height: Some(h),
        ..node
    })
    .param_names(&["node", "w", "h"]);
    reg.query("ui::min_size", |_: &Ctx<Ui>, node: Node, w: f64, h: f64| {
        Node {
            min_width: Some(w),
            min_height: Some(h),
            ..node
        }
    })
    .param_names(&["node", "w", "h"]);
    reg.query("ui::max_size", |_: &Ctx<Ui>, node: Node, w: f64, h: f64| {
        Node {
            max_width: Some(w),
            max_height: Some(h),
            ..node
        }
    })
    .param_names(&["node", "w", "h"]);
    reg.query("ui::grow", |_: &Ctx<Ui>, node: Node, weight: f64| Node {
        grow: weight,
        ..node
    })
    .param_names(&["node", "weight"]);
}

// Negative numbers are reported by `ui::show`, with the part they are on
fn insets(left: f64, top: f64, right: f64, bottom: f64) -> Insets {
    Insets {
        left,
        top,
        right,
        bottom,
    }
}

/// How a part answers the input, and its look (`node.enabled(false)`).
fn register_behavior(reg: &mut PackageReg<'_, Ui>) {
    reg.query("ui::enabled", |_: &Ctx<Ui>, node: Node, on: bool| Node {
        enabled: on,
        ..node
    })
    .param_names(&["node", "on"]);
    reg.query("ui::focus_order", |_: &Ctx<Ui>, node: Node, order: i64| {
        Node {
            focus_order: order,
            ..node
        }
    })
    .param_names(&["node", "order"]);
    reg.query("ui::action", |_: &Ctx<Ui>, node: Node, name: String| Node {
        action: Some(name),
        ..node
    })
    .param_names(&["node", "name"]);
    reg.query("ui::style", |_: &Ctx<Ui>, node: Node, name: String| Node {
        style: Some(name),
        ..node
    })
    .param_names(&["node", "name"]);
    reg.query("ui::selected", |_: &Ctx<Ui>, node: Node, on: bool| Node {
        selected: on,
        ..node
    })
    .param_names(&["node", "on"]);
    reg.query("ui::tooltip", |_: &Ctx<Ui>, node: Node, s: String| Node {
        tooltip: (!s.is_empty()).then_some(s),
        ..node
    })
    .param_names(&["node", "s"]);
}

/// The tree shown by a `ui::show` stop, from its arguments.
pub fn shown(args: &[Value]) -> Option<Node> {
    Node::from_value(args.first()?)
}
