//! The places of the parts of a tree (`layout`).

use taffy::prelude::{
    AlignContent, AlignItems, AvailableSpace, Display, FlexDirection, FromLength, TaffyAuto,
    TaffyTree, auto, fr, length, line, max_content, minmax,
};
use yomi_sketch::gfx::{Insets, Label, Point, Rect, Size, TextQuery};

use crate::compose;
use crate::dates;
#[cfg(feature = "graph")]
use crate::graph::{self, Graph};
use crate::input::UiState;
use crate::node::{Align, Anchor, Kind, Node};
use crate::style::{PartState, Style, UiHost};
use crate::theme::Theme;

/// The width of the knob of a slider.
pub(crate) const SLIDER_KNOB: f64 = 12.0;
/// The size of the box of a check, and the space between it and the text.
pub(crate) const CHECK_BOX: f64 = 28.0;
pub(crate) const CHECK_GAP: f64 = 8.0;
/// The width of a text input without a size.
const FIELD_WIDTH: f64 = 240.0;
/// The size of the color in a color picker.
const COLOR_SIZE: (f64, f64) = (32.0, 24.0);
/// The space between a part and what is shown next to it.
pub(crate) const NEXT_GAP: f64 = 4.0;
/// Widths that differ less than this come from rounding, and do not wrap the text.
pub(crate) const WRAP_SLACK: f64 = 0.01;

/// A tree with the place of every part, made by [`layout`]. It stays valid until the tree, the size or the styles change, or
/// a list, a calendar or a color picker opens or closes ([`Laid::is_stale`]): the pointer, the focus and the scroll positions
/// are in [`UiState`].
#[derive(Debug, Clone, PartialEq)]
pub struct Laid {
    /// The parts in the order of the tree (a part before the parts inside it).
    pub(crate) parts: Vec<Part>,
    pub(crate) size: Size,
    pub(crate) theme: Theme,
    /// The dialog or the popover in front, which takes the input.
    pub(crate) front: Option<usize>,
    /// What of the state the layout was made with.
    shown: Shown,
}

/// What of the state changes the parts.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Shown {
    /// The part whose list, calendar or color picker is open.
    pub open: Option<String>,
    /// The months that the calendars show, turned from the ones that they were given.
    pub months: std::collections::BTreeMap<String, (yomi_std::time::Date, yomi_std::time::Date)>,
    /// The hues of the color pickers, for colors without one.
    pub hues: std::collections::BTreeMap<String, f64>,
    /// The name of the theme.
    pub theme: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    pub kind: Kind,
    /// The place before scrolling.
    pub rect: Rect,
    /// The index after the last part inside this one.
    pub end: usize,
    pub id: Option<String>,
    pub action: Option<String>,
    pub style: Option<String>,
    pub enabled: bool,
    /// Inside a button, which answers the input for it.
    pub in_button: bool,
    /// Behind a `ui::dialog`, which takes the input.
    pub behind: bool,
    pub selected: bool,
    pub tooltip: Option<String>,
    pub focus_order: i64,
    /// The part that this one was made for (`crate::compose`).
    pub owner: Option<usize>,
    /// The popover around it, or itself.
    pub popup: Option<usize>,
    /// The part that a popover is next to.
    pub next_to: Option<usize>,
    /// The innermost `scroll` or `pan` around this part.
    pub scroll: Option<usize>,
    /// The size of what is inside a `scroll` or a `pan`, with its padding.
    pub content_height: f64,
    pub content_width: f64,
    /// The lines of a `graph`.
    #[cfg(feature = "graph")]
    pub graph: Option<Graph>,
    pub padding: Insets,
    /// The size and the font of the text (of a text).
    pub text_size: f64,
    pub font: Option<String>,
    /// Whether the text is wider than its place and wraps.
    pub wraps: bool,
}

/// How the text of the parts inside a part looks, unless they say otherwise.
#[derive(Clone)]
struct TextLook {
    size: f64,
    font: Option<String>,
}

/// What a leaf measures for the layout.
enum Leaf {
    Text { s: String, look: TextLook },
    Fixed(Size),
}

/// Where the looks come from.
#[derive(Clone, Copy)]
pub(crate) struct Looks<'a> {
    pub host: &'a dyn UiHost,
    pub theme: &'a Theme,
}

impl Looks<'_> {
    /// The look of a part: what the host gives for its style, else for the name of the part, else that of the theme.
    pub fn of(&self, name: &str, style: Option<&str>, state: PartState) -> Style {
        let host = |n: &str| self.host.style(n, state);
        let theme = |n: &str| self.theme.style(n, state);
        let own = style.and_then(host);
        own.or_else(|| style.and_then(theme))
            .or_else(|| host(name))
            .or_else(|| theme(name))
            .unwrap_or_default()
    }

    /// The look of a part that may be the chosen one: that of `Selected`, with the outline of `Focused` when it has the focus.
    pub fn of_part(&self, p: &Part, name: &str, state: PartState) -> Style {
        let look = |state| self.of(name, p.style.as_deref(), state);
        match state {
            PartState::Normal | PartState::Hovered if p.selected => look(PartState::Selected),
            PartState::Focused if p.selected => {
                let (selected, focused) = (look(PartState::Selected), look(PartState::Focused));
                Style {
                    stroke: focused.stroke.or(selected.stroke),
                    cursor: focused.cursor,
                    ..selected
                }
            }
            _ => look(state),
        }
    }
}

/// Lays the tree out on a screen of `size`, in the pixels of the design: a host that scales the screen gives the size
/// divided by the scale, and multiplies the shapes by it. The root is put like a child of a `ui::stack` as large as the
/// screen.
pub fn layout(node: &Node, size: Size, state: &UiState, host: &dyn UiHost) -> Laid {
    let theme = host.theme(state.shown.theme.as_deref());
    let mut tree = Builder {
        taffy: TaffyTree::new(),
        parts: Vec::new(),
        ids: Vec::new(),
        fronts: Vec::new(),
        state,
        looks: Looks {
            host,
            theme: &theme,
        },
    };
    tree.taffy.disable_rounding();
    let (text_size, font) = theme.text();
    let look = TextLook {
        size: text_size,
        font,
    };
    let root = tree.add(node, &Kind::Stack, None, &Around::outside(look));
    let mut screen = stack_style();
    screen.size = taffy::Size {
        width: length(size.w as f32),
        height: length(size.h as f32),
    };
    // Every id comes from this tree and the numbers are checked, so taffy has nothing to refuse
    let screen = tree
        .taffy
        .new_with_children(screen, &[&[root], tree.fronts.as_slice()].concat())
        .expect("a new node");
    let space = taffy::Size {
        width: AvailableSpace::Definite(size.w as f32),
        height: AvailableSpace::Definite(size.h as f32),
    };
    compute(&mut tree.taffy, screen, space, host);
    if tree.fit_lists(size) {
        compute(&mut tree.taffy, screen, space, host);
    }
    let (mut parts, taffy, ids) = (tree.parts, tree.taffy, tree.ids);
    place(&mut parts, &taffy, &ids, 0, ORIGIN, host);
    let front = parts
        .iter()
        .rposition(|p| p.kind.is_front() && !p.in_button);
    if let Some(front) = front {
        let end = parts[front].end;
        for (i, p) in parts.iter_mut().enumerate() {
            p.behind = !(front..end).contains(&i);
        }
    }
    let find = |id: &str| parts.iter().position(|p| p.id.as_deref() == Some(id));
    let next_to: Vec<Option<usize>> = parts
        .iter()
        .map(|p| match &p.kind {
            Kind::Popover(id) => find(id),
            _ => None,
        })
        .collect();
    for (p, at) in parts.iter_mut().zip(next_to) {
        p.next_to = at;
    }
    Laid {
        parts,
        size,
        theme,
        front,
        shown: state.shown.clone(),
    }
}

const ORIGIN: Point = Point { x: 0.0, y: 0.0 };

fn compute(
    taffy: &mut TaffyTree<Leaf>,
    root: taffy::NodeId,
    space: taffy::Size<AvailableSpace>,
    host: &dyn UiHost,
) {
    taffy
        .compute_layout_with_measure(root, space, |inputs, _, leaf, style| {
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |known, space| measure(host, leaf.as_deref(), known, space),
            )
        })
        .expect("the nodes are of this tree");
}

struct Builder<'a> {
    taffy: TaffyTree<Leaf>,
    parts: Vec<Part>,
    /// The node of each part, and its `offset`.
    ids: Vec<(taffy::NodeId, Point)>,
    /// The dialogs and the popovers, which are put on the screen instead of in the part around them.
    fronts: Vec<taffy::NodeId>,
    state: &'a UiState,
    looks: Looks<'a>,
}

/// What a part takes from the parts around it.
struct Around {
    look: TextLook,
    enabled: bool,
    in_button: bool,
    owner: Option<usize>,
    popup: Option<usize>,
    scroll: Option<usize>,
}

impl Around {
    fn outside(look: TextLook) -> Around {
        Around {
            look,
            enabled: true,
            in_button: false,
            owner: None,
            popup: None,
            scroll: None,
        }
    }
}

impl Builder<'_> {
    fn add(
        &mut self,
        node: &Node,
        parent: &Kind,
        align: Option<Align>,
        around: &Around,
    ) -> taffy::NodeId {
        let kind = &node.kind;
        let at = self.parts.len();
        let made = compose::group_of(node, self.state);
        // Of a part made of others, the style is for those
        let style = match made {
            Some(_) => Style::default(),
            None => {
                let name = self.name_of(node.id.as_deref(), &node.kind, around.owner);
                let style = node.style.as_deref();
                self.looks.of(name, style, PartState::Normal)
            }
        };
        let node = made.as_ref().unwrap_or(node);
        let look = TextLook {
            size: style.text_size.unwrap_or(around.look.size),
            font: style.font.clone().or_else(|| around.look.font.clone()),
        };
        let padding = node.padding.or(style.padding).unwrap_or(NO_INSETS);
        let text_size = match node.kind {
            Kind::Text(_, size, _, _) if size > 0.0 => size,
            _ => look.size,
        };
        let enabled = around.enabled && node.enabled;
        self.parts.push(Part {
            kind: kind.clone(),
            rect: Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
            end: at + 1,
            id: node.id.clone(),
            action: node.action.clone(),
            style: node.style.clone(),
            enabled,
            in_button: around.in_button,
            behind: false,
            selected: node.selected,
            tooltip: node.tooltip.clone(),
            focus_order: match around.owner {
                Some(owner) => self.parts[owner].focus_order,
                None => node.focus_order,
            },
            owner: around.owner,
            popup: match kind {
                Kind::Popover(_) => Some(at),
                _ => around.popup,
            },
            next_to: None,
            scroll: around.scroll,
            content_height: 0.0,
            content_width: 0.0,
            #[cfg(feature = "graph")]
            graph: None,
            padding,
            text_size,
            font: look.font.clone(),
            wraps: false,
        });
        self.ids.push((taffy::NodeId::new(0), node.offset));

        let mut style = own_style(node, &padding);
        in_parent(&mut style, node, kind, parent, align);
        let inside = Around {
            look,
            enabled,
            in_button: around.in_button || node.kind == Kind::Button,
            owner: if made.is_some() {
                Some(at)
            } else {
                around.owner
            },
            popup: self.parts[at].popup,
            scroll: match node.kind {
                Kind::Scroll | Kind::Pan(..) => Some(at),
                _ => around.scroll,
            },
        };
        let id = match leaf(self.looks.host, node, text_size, &inside.look) {
            Some(leaf) => {
                if let Leaf::Fixed(size) = &leaf
                    && matches!(node.kind, Kind::Image(..))
                    && size.w > 0.0
                    && size.h > 0.0
                    && node.width.is_some() != node.height.is_some()
                {
                    style.aspect_ratio = Some((size.w / size.h) as f32);
                }
                if let Some(popup) = compose::popup_of(node, self.state) {
                    let owner = Some(at);
                    self.add_front(&popup, &Around { owner, ..inside });
                }
                self.taffy.new_leaf_with_context(style, leaf)
            }
            #[cfg(feature = "graph")]
            None if matches!(node.kind, Kind::Graph(..)) => {
                let children = self.add_graph(node, &inside, &padding, &mut style);
                self.taffy.new_with_children(style, &children)
            }
            None => {
                let mut children = Vec::with_capacity(node.children.len());
                for c in &node.children {
                    if c.kind.is_front() {
                        self.add_front(c, &inside);
                    } else {
                        children.push(self.add(c, &node.kind, node.align, &inside));
                    }
                }
                self.taffy.new_with_children(style, &children)
            }
        }
        .expect("the children are of this tree");
        self.ids[at].0 = id;
        self.parts[at].end = self.parts.len();
        id
    }

    /// Adds the children of a graph, the part added last, at the places that their sizes give them.
    #[cfg(feature = "graph")]
    fn add_graph(
        &mut self,
        node: &Node,
        inside: &Around,
        padding: &Insets,
        style: &mut taffy::Style,
    ) -> Vec<taffy::NodeId> {
        let at = self.parts.len() - 1;
        let mut children = Vec::new();
        let mut sizes = Vec::new();
        for c in &node.children {
            if c.kind.is_front() {
                self.add_front(c, inside);
            }
        }
        for c in node.linkable() {
            let id = self.add(c, &node.kind, None, inside);
            let space = taffy::Size {
                width: AvailableSpace::MaxContent,
                height: AvailableSpace::MaxContent,
            };
            compute(&mut self.taffy, id, space, self.looks.host);
            let own = self.taffy.layout(id).expect("a node of this tree").size;
            sizes.push(Size {
                w: f64::from(own.width) + c.margin.left + c.margin.right,
                h: f64::from(own.height) + c.margin.top + c.margin.bottom,
            });
            children.push((id, own));
        }
        let (graph, corners) = graph::arrange(node, &sizes, self.looks);
        for ((id, own), corner) in children.iter().zip(corners) {
            let mut style = self.taffy.style(*id).expect("a node of this tree").clone();
            style.position = taffy::Position::Absolute;
            style.inset = taffy::Rect {
                left: length(corner.x as f32),
                top: length(corner.y as f32),
                right: auto(),
                bottom: auto(),
            };
            style.size = taffy::Size {
                width: length(own.width),
                height: length(own.height),
            };
            self.taffy
                .set_style(*id, style)
                .expect("a node of this tree");
        }
        let whole = (
            graph.size.w + padding.left + padding.right,
            graph.size.h + padding.top + padding.bottom,
        );
        if node.width.is_none() {
            style.size.width = length(whole.0 as f32);
        }
        if node.height.is_none() {
            style.size.height = length(whole.1 as f32);
        }
        style.flex_shrink = 0.0;
        self.parts[at].graph = Some(graph);
        children.into_iter().map(|(id, _)| id).collect()
    }

    /// Adds a dialog or a popover, which nothing around it scrolls or moves.
    fn add_front(&mut self, node: &Node, around: &Around) {
        let (size, font) = self.looks.theme.text();
        let around = Around {
            look: TextLook { size, font },
            enabled: around.enabled,
            in_button: false,
            owner: around.owner,
            popup: None,
            scroll: None,
        };
        let id = self.add(node, &Kind::Stack, None, &around);
        self.fronts.push(id);
    }

    /// The name of the look of a part.
    fn name_of(&self, id: Option<&str>, kind: &Kind, owner: Option<usize>) -> &'static str {
        name_of(&self.parts, id, kind, owner)
    }

    /// Makes the lists that are open as wide as their parts, and short enough to fit above or below them. Whether there are any.
    fn fit_lists(&mut self, size: Size) -> bool {
        let mut found = false;
        for (at, p) in self.parts.iter().enumerate() {
            let owner = p.owner.filter(|_| matches!(p.kind, Kind::Popover(_)));
            let is_list = |i: &usize| matches!(self.parts[*i].kind, Kind::Dropdown(..));
            let Some(owner) = owner.filter(is_list) else {
                continue;
            };
            found = true;
            let id = self.ids[at].0;
            let part = self
                .taffy
                .layout(self.ids[owner].0)
                .expect("a node of this tree")
                .size;
            let mut style = self.taffy.style(id).expect("a node of this tree").clone();
            style.min_size.width = length(part.width);
            // It fits above or below wherever the part is
            let room = (size.h as f32 - part.height) / 2.0 - NEXT_GAP as f32;
            style.max_size.height = length(room.max(0.0));
            self.taffy
                .set_style(id, style)
                .expect("a node of this tree");
        }
        found
    }
}

/// The name of the look of a part: that of its function, or what it is in the part that it was made for.
pub(crate) fn name_of(
    parts: &[Part],
    id: Option<&str>,
    kind: &Kind,
    owner: Option<usize>,
) -> &'static str {
    let owner = owner.map(|i| &parts[i].kind);
    let own = owner.zip(id.and_then(compose::key));
    own.and_then(|(owner, key)| compose::style_name(owner, key))
        .unwrap_or(kind.style_name())
}

pub(crate) const NO_INSETS: Insets = Insets {
    left: 0.0,
    top: 0.0,
    right: 0.0,
    bottom: 0.0,
};

fn stack_style() -> taffy::Style {
    taffy::Style {
        display: Display::Grid,
        grid_template_columns: vec![fr(1.0)],
        grid_template_rows: vec![fr(1.0)],
        ..Default::default()
    }
}

fn dimension<T: TaffyAuto + FromLength>(v: Option<f64>) -> T {
    v.map_or(auto(), |v| length(v as f32))
}

fn edges<T: FromLength>(i: &Insets) -> taffy::Rect<T> {
    taffy::Rect {
        left: length(i.left as f32),
        top: length(i.top as f32),
        right: length(i.right as f32),
        bottom: length(i.bottom as f32),
    }
}

/// The size of a part and how it lines up its children.
fn own_style(node: &Node, padding: &Insets) -> taffy::Style {
    let mut s = match &node.kind {
        Kind::Stack | Kind::Dialog => stack_style(),
        Kind::Grid(cols) => taffy::Style {
            display: Display::Grid,
            grid_template_columns: vec![
                minmax(length(0.0), fr(1.0));
                (*cols).clamp(1, 1000) as usize
            ],
            ..Default::default()
        },
        // As large as the parts need, however small the pan is
        Kind::Pan(..) => taffy::Style {
            display: Display::Grid,
            grid_template_columns: vec![max_content()],
            grid_template_rows: vec![max_content()],
            overflow: taffy::Point {
                x: taffy::Overflow::Scroll,
                y: taffy::Overflow::Scroll,
            },
            ..Default::default()
        },
        Kind::Row => taffy::Style::default(),
        _ => taffy::Style {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        },
    };
    match node.kind {
        Kind::Button => s.justify_content = AlignContent::CENTER,
        Kind::Scroll => {
            s.overflow = taffy::Point {
                x: taffy::Overflow::Clip,
                y: taffy::Overflow::Scroll,
            };
        }
        _ => {}
    }
    s.gap = taffy::Size {
        width: length(node.gap as f32),
        height: length(node.gap as f32),
    };
    s.size = taffy::Size {
        width: dimension(node.width),
        height: dimension(node.height),
    };
    s.min_size = taffy::Size {
        width: dimension(node.min_width),
        height: dimension(node.min_height),
    };
    if node.min_width.is_none() && holds(node, |k| matches!(k, Kind::Pan(..))) {
        s.min_size.width = length(0.0);
    }
    if node.min_height.is_none() && holds(node, |k| matches!(k, Kind::Scroll | Kind::Pan(..))) {
        // Else the part would be as tall as all that the `scroll` holds, and nothing would scroll
        s.min_size.height = length(0.0);
    }
    s.max_size = taffy::Size {
        width: dimension(node.max_width),
        height: dimension(node.max_height),
    };
    s.margin = edges(&node.margin);
    s.padding = edges(padding);
    s
}

/// Whether the part is such a part or has one inside.
fn holds(node: &Node, is: fn(&Kind) -> bool) -> bool {
    let mut inside = node.children.iter().filter(|c| !c.kind.is_front());
    is(&node.kind) || inside.any(|c| holds(c, is))
}

/// How a part takes its place in the part around it, whose children are aligned by `align`.
fn in_parent(s: &mut taffy::Style, node: &Node, kind: &Kind, parent: &Kind, align: Option<Align>) {
    let holds_parts = matches!(
        kind,
        Kind::Row
            | Kind::Column
            | Kind::Grid(_)
            | Kind::Stack
            | Kind::Panel
            | Kind::Scroll
            | Kind::Pan(..)
            | Kind::Dialog
    );
    let bar = kind.is_text() || matches!(kind, Kind::Gauge(..) | Kind::Slider(..) | Kind::Spacer);
    let point = node.anchor.map(point_of);
    let across = |given: Option<AlignItems>, unspecified: AlignItems| {
        Some(given.or(align.map(align_of)).unwrap_or(unspecified))
    };
    let stretch_if = |on: bool, other: AlignItems| if on { AlignItems::STRETCH } else { other };
    match parent {
        Kind::Row => {
            s.align_self = across(
                point.map(|p| p.1),
                stretch_if(holds_parts, AlignItems::CENTER),
            );
            s.flex_grow = node.grow as f32;
            s.flex_shrink = if node.width.is_some() || matches!(node.kind, Kind::Image(..)) {
                0.0
            } else {
                1.0
            };
        }
        Kind::Dialog => {
            s.grid_row = line(1);
            s.grid_column = line(1);
            s.justify_self = across(point.map(|p| p.0), AlignItems::CENTER);
            s.align_self = across(point.map(|p| p.1), AlignItems::CENTER);
        }
        Kind::Stack | Kind::Pan(..) | Kind::Grid(_) => {
            let one_place = !matches!(parent, Kind::Grid(_));
            if one_place {
                s.grid_row = line(1);
                s.grid_column = line(1);
            }
            let fills = holds_parts || (!one_place && node.kind == Kind::Button);
            let horizontal = stretch_if(fills || bar, AlignItems::START);
            s.justify_self = across(point.map(|p| p.0), horizontal);
            s.align_self = across(point.map(|p| p.1), stretch_if(fills, AlignItems::START));
        }
        _ => {
            let unspecified = match parent {
                Kind::Button => AlignItems::CENTER,
                _ => stretch_if(holds_parts || bar, AlignItems::START),
            };
            s.align_self = across(point.map(|p| p.0), unspecified);
            s.flex_grow = node.grow as f32;
            let keeps = node.height.is_some() || !holds_parts || *parent == Kind::Scroll;
            s.flex_shrink = if keeps { 0.0 } else { 1.0 };
        }
    }
}

fn align_of(a: Align) -> AlignItems {
    match a {
        Align::Start => AlignItems::START,
        Align::Center => AlignItems::CENTER,
        Align::End => AlignItems::END,
        Align::Stretch => AlignItems::STRETCH,
    }
}

/// The horizontal and the vertical side of a point.
fn point_of(a: Anchor) -> (AlignItems, AlignItems) {
    let (start, center, end) = (AlignItems::START, AlignItems::CENTER, AlignItems::END);
    match a {
        Anchor::TopLeft => (start, start),
        Anchor::Top => (center, start),
        Anchor::TopRight => (end, start),
        Anchor::Left => (start, center),
        Anchor::Center => (center, center),
        Anchor::Right => (end, center),
        Anchor::BottomLeft => (start, end),
        Anchor::Bottom => (center, end),
        Anchor::BottomRight => (end, end),
    }
}

/// What a part without children measures, or `None` for a part that takes the size of its children.
fn leaf(host: &dyn UiHost, node: &Node, text_size: f64, look: &TextLook) -> Option<Leaf> {
    let fixed = |w, h| Some(Leaf::Fixed(Size { w, h }));
    let line = |s: &str| measure_text(host, s, text_size, look.font.as_deref(), None);
    match &node.kind {
        Kind::Text(s, ..) => Some(Leaf::Text {
            s: s.clone(),
            look: TextLook {
                size: text_size,
                font: look.font.clone(),
            },
        }),
        Kind::Image(name, src, ..) => {
            let size = match src {
                Some(r) => Some(Size { w: r.w, h: r.h }),
                None => host.image_size(name),
            };
            size.map_or_else(|| fixed(0.0, 0.0), |s| fixed(s.w, s.h))
        }
        Kind::Gauge(..) => fixed(160.0, 16.0),
        Kind::Slider(..) => fixed(160.0, 24.0),
        Kind::Check(_, caption) if caption.is_empty() => fixed(CHECK_BOX, CHECK_BOX),
        Kind::Check(_, caption) => {
            let text = line(caption);
            fixed(CHECK_BOX + CHECK_GAP + text.w, text.h.max(CHECK_BOX))
        }
        Kind::Dropdown(options, _) => {
            let sizes = options.iter().map(|s| line(s));
            let (w, h) = sizes.fold((0.0f64, 0.0f64), |(w, h), s| (w.max(s.w), h.max(s.h)));
            fixed(w + text_size * 1.5, h)
        }
        Kind::DatePicker(value, ..) => {
            let text = line(&dates::text(value));
            fixed(text.w + text_size * 1.5, text.h)
        }
        Kind::ColorPicker(..) => fixed(COLOR_SIZE.0, COLOR_SIZE.1),
        Kind::TextInput(..) => fixed(FIELD_WIDTH, text_size * Label::LINE_HEIGHT),
        Kind::TextArea(_, _, rows) => {
            fixed(FIELD_WIDTH, text_size * Label::LINE_HEIGHT * *rows as f64)
        }
        Kind::Picker(options, _) => {
            let sizes = options.iter().map(|s| line(s));
            let (w, h) = sizes.fold((0.0f64, 0.0f64), |(w, h), s| (w.max(s.w), h.max(s.h)));
            fixed(w + text_size * 2.0, h)
        }
        Kind::Spacer | Kind::Area | Kind::Canvas(..) => fixed(0.0, 0.0),
        _ => None,
    }
}

fn measure(
    host: &dyn UiHost,
    leaf: Option<&Leaf>,
    known: taffy::Size<Option<f32>>,
    space: taffy::Size<AvailableSpace>,
) -> taffy::Size<f32> {
    let size = match leaf {
        None => Size { w: 0.0, h: 0.0 },
        Some(Leaf::Fixed(size)) => *size,
        Some(Leaf::Text { s, look }) => {
            let max_width = match (known.width, space.width) {
                (Some(w), _) | (None, AvailableSpace::Definite(w)) => Some(f64::from(w)),
                // As narrow as it gets: one letter on a line, or the longest word that a host does not break
                (None, AvailableSpace::MinContent) => Some(look.size),
                (None, AvailableSpace::MaxContent) => None,
            };
            measure_text(host, s, look.size, look.font.as_deref(), max_width)
        }
    };
    taffy::Size {
        width: known.width.unwrap_or(size.w as f32),
        height: known.height.unwrap_or(size.h as f32),
    }
}

/// The box of a text, which wraps only when it is wider than `max_width`.
pub(crate) fn measure_text(
    host: &dyn UiHost,
    s: &str,
    size: f64,
    font: Option<&str>,
    max_width: Option<f64>,
) -> Size {
    let query = TextQuery {
        s,
        size,
        font,
        max_width: None,
        line_height: Label::LINE_HEIGHT,
    };
    let natural = host.measure(&query);
    match max_width {
        Some(w) if natural.w > w + WRAP_SLACK => host.measure(&TextQuery {
            max_width: Some(w),
            ..query
        }),
        _ => natural,
    }
}

/// Fills in the places, from the layout of taffy (relative to the parent). Returns the bottom of the part.
fn place(
    parts: &mut [Part],
    taffy: &TaffyTree<Leaf>,
    ids: &[(taffy::NodeId, Point)],
    at: usize,
    origin: Point,
    host: &dyn UiHost,
) -> f64 {
    let (id, offset) = ids[at];
    let l = taffy.layout(id).expect("the node is of this tree");
    let rect = Rect {
        x: origin.x + f64::from(l.location.x) + offset.x,
        y: origin.y + f64::from(l.location.y) + offset.y,
        w: f64::from(l.size.width),
        h: f64::from(l.size.height),
    };
    parts[at].rect = rect;
    let p = &mut parts[at];
    if let Kind::Text(s, ..) = &p.kind {
        let natural = measure_text(host, s, p.text_size, p.font.as_deref(), None);
        p.wraps = natural.w > inner(&rect, &p.padding).w + WRAP_SLACK;
    }
    let (end, padding) = (p.end, p.padding);
    let mut bottom = rect.y + padding.top;
    let mut right = rect.x + padding.left;
    let corner = Point {
        x: rect.x,
        y: rect.y,
    };
    #[cfg(feature = "graph")]
    let corner = if let Some(graph) = &mut p.graph {
        let size = Size {
            w: rect.w,
            h: rect.h,
        };
        graph.center_in(size, &padding);
        Point {
            x: corner.x + graph.corner.x,
            y: corner.y + graph.corner.y,
        }
    } else {
        corner
    };
    let mut child = at + 1;
    while child < end {
        if parts[child].kind.is_front() {
            place(parts, taffy, ids, child, ORIGIN, host);
        } else {
            bottom = bottom.max(place(parts, taffy, ids, child, corner, host));
            right = right.max(parts[child].rect.x + parts[child].rect.w);
        }
        child = parts[child].end;
    }
    if let Kind::TextArea(text, ..) = &parts[at].kind {
        let lines = text.split('\n').count() as f64;
        bottom += lines * parts[at].text_size * Label::LINE_HEIGHT;
    }
    parts[at].content_height = bottom + padding.bottom - rect.y;
    parts[at].content_width = right + padding.right - rect.x;
    rect.y + rect.h
}

pub(crate) fn inner(r: &Rect, p: &Insets) -> Rect {
    Rect {
        x: r.x + p.left,
        y: r.y + p.top,
        w: (r.w - p.left - p.right).max(0.0),
        h: (r.h - p.top - p.bottom).max(0.0),
    }
}

fn overlap(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect {
        x,
        y,
        w: ((a.x + a.w).min(b.x + b.w) - x).max(0.0),
        h: ((a.y + a.h).min(b.y + b.h) - y).max(0.0),
    }
}

impl Laid {
    pub(crate) fn find(&self, id: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.id.as_deref() == Some(id))
    }

    /// The place of the part of the id on the screen, scrolled as in `state`, also where a `scroll` cuts it off.
    pub fn place(&self, id: &str, state: &UiState) -> Option<Rect> {
        Some(self.scrolled(self.find(id)?, state))
    }

    /// What `.action` gave the part of the id.
    pub fn action(&self, id: &str) -> Option<&str> {
        self.parts[self.find(id)?].action.as_deref()
    }

    /// The ids of the parts that can have the focus, in its order (tabs, a calendar and so on once).
    pub fn focusable(&self) -> Vec<&str> {
        let ids = self.focus_order().into_iter();
        let mut ids: Vec<&str> = ids
            .filter_map(|i| self.parts[i].id.as_deref().map(compose::outer))
            .collect();
        ids.dedup();
        ids
    }

    pub(crate) fn focus_order(&self) -> Vec<usize> {
        let mut out: Vec<usize> = (0..self.parts.len())
            .filter(|i| self.parts[*i].answers())
            .filter(|i| match &self.parts[*i].kind {
                Kind::Canvas(_, keys) => !keys.is_empty(),
                _ => true,
            })
            .collect();
        out.sort_by_key(|i| self.parts[*i].focus_order);
        out
    }

    /// The scroll position of a `scroll`, within what it can scroll.
    pub(crate) fn scroll_of(&self, at: usize, state: &UiState) -> f64 {
        let p = &self.parts[at];
        let wanted = p.id.as_deref().map_or(0.0, |id| state.scroll(id));
        wanted.clamp(0.0, self.max_scroll(at))
    }

    pub(crate) fn max_scroll(&self, at: usize) -> f64 {
        let p = &self.parts[at];
        (p.content_height - p.rect.h).max(0.0)
    }

    /// The place of a part on the screen.
    pub(crate) fn scrolled(&self, at: usize, state: &UiState) -> Rect {
        self.moved(at, state, false)
    }

    /// The place of a part as if the innermost `pan` around it showed everything where the layout has it.
    pub(crate) fn local(&self, at: usize, state: &UiState) -> Rect {
        self.moved(at, state, true)
    }

    fn moved(&self, at: usize, state: &UiState, in_pan: bool) -> Rect {
        let mut rect = self.parts[at].rect;
        let mut around = self.parts[at].scroll;
        while let Some(s) = around {
            if matches!(self.parts[s].kind, Kind::Pan(..)) {
                if in_pan {
                    return rect;
                }
                rect = self.view(s, state).rect(rect);
            } else {
                rect.y -= self.scroll_of(s, state);
            }
            around = self.parts[s].scroll;
        }
        if let Some(popup) = self.parts[at].popup {
            let by = self.popup_shift(popup, state);
            (rect.x, rect.y) = (rect.x + by.x, rect.y + by.y);
        }
        rect
    }

    /// How far a popover is from the corner of the screen: below the part that it is next to, or above it where there is no
    /// room. Where it fits neither way, it covers the part.
    fn popup_shift(&self, at: usize, state: &UiState) -> Point {
        let r = self.parts[at].rect;
        let part = match self.parts[at].next_to {
            Some(i) => self.visible(i, state),
            None => Rect {
                w: 0.0,
                h: 0.0,
                ..r
            },
        };
        // The popover was laid out at the corner of the screen, moved by its own offset
        self.next_to(part, Size { w: r.w, h: r.h })
    }

    /// Where a box of `size` goes to be next to a part.
    pub(crate) fn next_to(&self, part: Rect, size: Size) -> Point {
        let below = part.y + part.h + NEXT_GAP;
        let above = part.y - NEXT_GAP - size.h;
        let last = self.size.h - size.h;
        Point {
            x: part.x.min(self.size.w - size.w).max(0.0),
            y: if below > last && above >= 0.0 {
                above
            } else {
                below.min(last).max(0.0)
            },
        }
    }

    /// Whether the tree has to be laid out again since a list, a calendar or a color picker changed, or the theme.
    pub fn is_stale(&self, state: &UiState) -> bool {
        self.shown != state.shown
    }

    /// The part of the place of a part that no `scroll` or `pan` cuts off.
    pub(crate) fn visible(&self, at: usize, state: &UiState) -> Rect {
        let mut rect = self.scrolled(at, state);
        let mut around = self.parts[at].scroll;
        while let Some(s) = around {
            rect = overlap(rect, self.scrolled(s, state));
            around = self.parts[s].scroll;
        }
        rect
    }
}
