//! The chart as written (what scripts build) and the chart as laid out.

/// The direction in which the ranks of a chart go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Dir {
    /// Top to bottom.
    #[default]
    TB,
    /// Bottom to top.
    BT,
    /// Left to right.
    LR,
    /// Right to left.
    RL,
}

/// The outline of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Shape {
    /// A rectangle.
    #[default]
    Rect,
    /// A rectangle with rounded corners.
    Round,
    /// A rectangle with half circles at its ends.
    Stadium,
    /// A diamond (a decision).
    Diamond,
    /// A circle.
    Circle,
    /// A cylinder (a store of data).
    Cylinder,
    /// A hexagon (a preparation).
    Hexagon,
    /// A parallelogram leaning right (input and output).
    Parallelogram,
    /// A box with a title and sections of lines below it (a class, an entity): see [`Node::sections`].
    Record,
    /// A small filled circle with no text (the start of a state chart).
    Initial,
    /// A small filled circle in a ring, with no text (the end of a state chart).
    Final,
    /// A thick bar across the direction of the chart, with no text (a fork or a join of a state chart).
    Fork,
    /// A note: a box with a folded corner.
    Note,
}

/// How the line of an edge is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Line {
    /// A solid line.
    #[default]
    Solid,
    /// A dashed line.
    Dashed,
    /// A thick solid line.
    Thick,
}

/// Whether a flow's edge ends in an arrowhead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Head {
    /// An arrowhead at `to`.
    #[default]
    Arrow,
    /// No arrowhead.
    Bare,
}

/// The mark at one end of an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum End {
    /// The mark of the edge's [`Kind`] and [`Head`].
    #[default]
    Auto,
    /// No mark.
    Bare,
    /// A filled arrowhead.
    Arrow,
    /// An open arrowhead (two strokes).
    Open,
    /// A hollow triangle (is a).
    Hollow,
    /// A filled diamond (has a, composition).
    Diamond,
    /// A hollow diamond (aggregation).
    HollowDiamond,
    /// Exactly one (two bars).
    One,
    /// Zero or one (a ring and a bar).
    ZeroOrOne,
    /// Zero or more (a ring and a crow's foot).
    ZeroOrMany,
    /// One or more (a bar and a crow's foot).
    OneOrMany,
    /// A cross (a message of a sequence chart that is lost).
    Cross,
}

/// What an edge means. The kind decides how the edge is drawn and how strongly it holds its ends together in the layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Kind {
    /// A flow from `from` to `to` (drawn with its [`Line`] and [`Head`]).
    #[default]
    Flow,
    /// `from` is a kind of `to`: a solid line with a hollow triangle at `to`. `to` is placed above `from`.
    IsA,
    /// `from` has `to`: a solid line with a filled diamond at `from`. `from` is placed above `to`.
    HasA,
    /// `from` uses `to`: a dashed line with an open arrowhead at `to`. `from` is placed above `to`.
    Uses,
}

impl Kind {
    /// How strongly the edge pulls its ends together in the layout: is a and has a more than a flow, uses less.
    pub fn weight(self) -> f64 {
        match self {
            Kind::Flow => 1.0,
            Kind::IsA | Kind::HasA => 2.0,
            Kind::Uses => 0.5,
        }
    }

    /// Whether the layout ranks the edge from `to` to `from` (the super type of an is a above the sub type).
    pub fn upward(self) -> bool {
        self == Kind::IsA
    }
}

/// Semantic visual emphasis for a node or edge, emitted as a CSS class (`tone-start`, `tone-muted`, `tone-error`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Tone {
    /// Default appearance.
    #[default]
    Normal,
    /// Entry / start node.
    Start,
    /// Unreachable or de-emphasized element.
    Muted,
    /// Error or failing path.
    Error,
}

impl Tone {
    pub(crate) fn class_name(self) -> Option<&'static str> {
        match self {
            Tone::Normal => None,
            Tone::Start => Some("tone-start"),
            Tone::Muted => Some("tone-muted"),
            Tone::Error => Some("tone-error"),
        }
    }
}

/// Where an item was written: the module, and the line and column in its file (from 1; 0 if unknown).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct At {
    /// The module.
    pub module: String,
    /// The line, from 1 (0 if unknown).
    pub line: i64,
    /// The column, from 1 (0 if unknown).
    pub col: i64,
}

/// A node as written.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Node {
    /// The id.
    pub id: String,
    /// The text (empty: the id). The title of a [`Shape::Record`].
    pub label: String,
    /// The outline.
    pub shape: Shape,
    /// Visual emphasis.
    pub tone: Tone,
    /// The names of the classes ([`Class`]) the node takes, in order (a later class wins).
    pub classes: Vec<String>,
    /// The sections of a [`Shape::Record`] under its title, each a list of lines (members of a class, columns of an
    /// entity). Other shapes ignore them.
    pub sections: Vec<Vec<String>>,
    /// Where it was written.
    pub at: At,
}

/// An edge as written.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Edge {
    /// The node (or group) it starts at.
    pub from: String,
    /// The node (or group) it goes to.
    pub to: String,
    /// The label (empty: none).
    pub label: String,
    /// How the line is drawn (a [`Kind::Uses`] is always dashed).
    pub line: Line,
    /// Whether a flow ends in an arrowhead.
    pub head: Head,
    /// What it means.
    pub kind: Kind,
    /// Visual emphasis.
    pub tone: Tone,
    /// The names of the classes ([`Class`]) the edge takes.
    pub classes: Vec<String>,
    /// The mark at `from` ([`End::Auto`]: by the kind).
    pub from_end: End,
    /// The mark at `to` ([`End::Auto`]: by the kind and the head).
    pub to_end: End,
    /// A label next to `from` (a multiplicity: `1`, `0..*`).
    pub from_label: String,
    /// A label next to `to`.
    pub to_label: String,
    /// Where it was written.
    pub at: At,
}

/// A group as written: a frame around the items in it ([`Item::Group`]).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Group {
    /// The id.
    pub id: String,
    /// The label (empty: none).
    pub label: String,
    /// The direction of the ranks inside the group (none: the chart's). Used only when no edge joins a node inside
    /// the group to one outside it.
    pub dir: Option<Dir>,
    /// The names of the classes ([`Class`]) the frame takes.
    pub classes: Vec<String>,
    /// Where it was written.
    pub at: At,
}

/// A class: a look that nodes, edges and groups take by name. A color is `#rgb`, `#rrggbb`, `#rrggbbaa` or the name of
/// a color of the theme ([`palette_names`](crate::palette_names)); an empty string leaves it as it is.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Class {
    /// The name: letters, digits, `_` and `-`, not starting with a digit or `-`.
    pub name: String,
    /// The fill of a node or a group.
    pub fill: String,
    /// The outline of a node or a group, the line of an edge.
    pub stroke: String,
    /// The color of the text.
    pub text: String,
    /// The width of the outline or line (0: as it is).
    pub width: f64,
    /// Whether the outline or line is dashed.
    pub dash: bool,
}

/// An item of a chart.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Item {
    /// A node.
    Node(Node),
    /// An edge.
    Edge(Edge),
    /// A group and the items inside it. A node belongs to the group where it is first named.
    Group(Group, Vec<Item>),
    /// Edges written in one chain. Laid out as if its items were written in its place.
    Chain(Vec<Item>),
    /// A class (it applies to the whole chart, wherever it is written).
    Class(Class),
    /// A participant of a sequence chart (one named only by messages is a participant too).
    Participant(Participant),
    /// A message of a sequence chart.
    Message(Message),
    /// A note of a sequence chart.
    Note(Note),
    /// A frame of a sequence chart (`loop`, `alt`, `opt`, `par`, `critical`, `break`) and what is inside it, with
    /// [`Item::Otherwise`] between its parts.
    Fragment(Fragment, Vec<Item>),
    /// The start of the next part of a frame (`else`, `and`, `option`), with its label.
    Otherwise(String),
    /// A participant becomes active (its bar starts).
    Activate(String),
    /// A participant stops being active (its bar ends).
    Deactivate(String),
    /// The participant is created by the next message to it: its box is drawn there, not at the top.
    Create(String),
    /// The participant is destroyed by the next message to or from it: its lifeline ends there with a cross.
    Destroy(String),
}

/// What a chart is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Form {
    /// Nodes in ranks with edges between them (also state, class and entity charts).
    #[default]
    Flow,
    /// Participants side by side and the messages between them, from top to bottom.
    Sequence,
}

/// A participant of a sequence chart.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Participant {
    /// The id.
    pub id: String,
    /// The text drawn (empty: the id).
    pub label: String,
    /// Whether it is drawn as a person.
    pub actor: bool,
    /// Where it was written.
    pub at: At,
}

/// A message of a sequence chart.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Message {
    /// Who sends it.
    pub from: String,
    /// Who gets it (the sender itself for a message to itself).
    pub to: String,
    /// The text over the line.
    pub text: String,
    /// The line: solid (a call) or dashed (a reply).
    pub line: Line,
    /// The mark at the receiver: an arrow, an open arrow (asynchronous), a cross, or none.
    pub end: End,
    /// Whether the receiver becomes active with it.
    pub activate: bool,
    /// Whether the sender stops being active with it.
    pub deactivate: bool,
    /// Where it was written.
    pub at: At,
}

/// Where a note of a sequence chart is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Side {
    /// Left of its participant.
    Left,
    /// Right of its participant.
    #[default]
    Right,
    /// Over its participants.
    Over,
}

/// A note of a sequence chart.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Note {
    /// The participants it is beside or over (over the first to the last).
    pub ids: Vec<String>,
    /// Where it is.
    pub side: Side,
    /// The text.
    pub text: String,
    /// Where it was written.
    pub at: At,
}

/// A frame of a sequence chart.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Fragment {
    /// The kind written in its corner: `loop`, `alt`, `opt`, `par`, `critical`, `break` (any word).
    pub kind: String,
    /// The label of its first part.
    pub label: String,
    /// The background (empty: the theme's): `#rgb`, `#rrggbb`, `#rrggbbaa` or a theme color's name. A `rect` frame
    /// is only a background behind its items; a `box` frame holds participants and is drawn behind their columns.
    pub color: String,
    /// Where it was written.
    pub at: At,
}

/// How edges are drawn between their bends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Curve {
    /// A smooth curve through the bends.
    #[default]
    Smooth,
    /// Straight lines between the bends.
    Straight,
}

/// Whether the nodes of a flowchart have one size. Only nodes with the same outline are made equal, in all groups of the
/// chart; the small marks (`Initial`, `Final` and `Fork`) keep their size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum NodeSize {
    /// Each node has the size of its own text.
    #[default]
    Fit,
    /// All are as wide as the widest one.
    SameWidth,
    /// All are as wide as the widest one and as high as the highest one.
    Same,
}

/// The settings a chart gives itself. A setting left out is the host's ([`Style`](crate::Style)).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Config {
    /// The size of the letters.
    pub font_size: Option<f64>,
    /// The width at which a node's label wraps.
    pub wrap_width: Option<f64>,
    /// Space around the text inside a node.
    pub padding: Option<f64>,
    /// Space between nodes in a rank.
    pub node_sep: Option<f64>,
    /// Space between ranks.
    pub rank_sep: Option<f64>,
    /// Space around the drawing.
    pub margin: Option<f64>,
    /// How edges are drawn.
    pub curve: Option<Curve>,
    /// Whether the nodes have one size.
    pub node_size: Option<NodeSize>,
}

/// The colors a chart is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub enum Theme {
    /// Dark text on a light background.
    #[default]
    Light,
    /// Light text on a dark background.
    Dark,
    /// Light, or dark when the viewer prefers a dark scheme (`prefers-color-scheme`).
    Auto,
}

/// A flowchart (also a state, class or entity chart): the direction, the title and settings, and the items in the
/// order written.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "yomi-type", derive(yomi_core::YomiType))]
#[cfg_attr(feature = "yomi-type", yomi(namespace = "flow"))]
pub struct Chart {
    /// What the chart is (a flowchart, or a sequence chart).
    #[serde(default)]
    pub form: Form,
    /// Whether the messages of a sequence chart are numbered.
    #[serde(default)]
    pub autonumber: bool,
    /// The direction of the ranks.
    #[serde(default)]
    pub dir: Dir,
    /// The title, drawn above the chart and given to readers of the SVG (empty: none).
    #[serde(default)]
    pub title: String,
    /// A description for readers of the SVG (`<desc>`; empty: none).
    #[serde(default)]
    pub desc: String,
    /// Settings that replace the host's.
    #[serde(default)]
    pub config: Config,
    /// The colors.
    #[serde(default)]
    pub theme: Theme,
    /// Colors that replace the theme's: pairs of a name of [`palette_names`](crate::palette_names) (`bg`, `text`,
    /// `node`, …) and a color (`#rgb`, `#rrggbb` or `#rrggbbaa`).
    #[serde(default)]
    pub palette: Vec<(String, String)>,
    /// Nodes and edges.
    #[serde(default)]
    pub items: Vec<Item>,
}

impl Node {
    /// A node with the id `id` and the other fields empty or by default.
    pub fn new(id: impl Into<String>) -> Self {
        Node {
            id: id.into(),
            ..Default::default()
        }
    }
}

impl Edge {
    /// A flow from `from` to `to` with the other fields empty or by default.
    pub fn new(from: impl Into<String>, to: impl Into<String>) -> Self {
        Edge {
            from: from.into(),
            to: to.into(),
            ..Default::default()
        }
    }

    /// The mark drawn at `from`.
    pub fn from_mark(&self) -> End {
        match (self.from_end, self.kind) {
            (End::Auto, Kind::HasA) => End::Diamond,
            (End::Auto, _) => End::Bare,
            (e, _) => e,
        }
    }

    /// The mark drawn at `to`.
    pub fn to_mark(&self) -> End {
        match (self.to_end, self.kind) {
            (End::Auto, Kind::Flow) if self.head == Head::Arrow => End::Arrow,
            (End::Auto, Kind::IsA) => End::Hollow,
            (End::Auto, Kind::Uses) => End::Open,
            (End::Auto, _) => End::Bare,
            (e, _) => e,
        }
    }

    /// How the line is drawn: a uses is dashed.
    pub fn stroke(&self) -> Line {
        if self.kind == Kind::Uses {
            Line::Dashed
        } else {
            self.line
        }
    }
}

/// A point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pt {
    /// x.
    pub x: f64,
    /// y.
    pub y: f64,
}

/// A laid-out node.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeBox {
    /// The id.
    pub id: String,
    /// The text drawn (the title of a record).
    pub label: String,
    /// The outline.
    pub shape: Shape,
    /// Visual emphasis.
    pub tone: Tone,
    /// The classes, in order.
    pub classes: Vec<String>,
    /// The sections of a record.
    pub sections: Vec<Vec<String>>,
    /// Whether the box stands for a group that has a direction of its own: the group's frame is drawn in its place
    /// (see [`Layout::groups`]), not a node.
    pub group_frame: bool,
    /// The center.
    pub center: Pt,
    /// Width and height.
    pub w: f64,
    /// Height.
    pub h: f64,
    /// Where the node was first declared with `node` (or, if never, first named by an edge).
    pub source: At,
    /// The rank, from 0 in the direction of the chart. [`layout_from`](crate::layout_from) keeps it.
    pub rank: i64,
    /// The place among the nodes of its rank, from 0 across the ranks (left to right, or top to bottom).
    /// [`layout_from`](crate::layout_from) keeps it.
    pub order: usize,
}

/// A laid-out edge.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePath {
    /// From which node (or group).
    pub from: String,
    /// To which node (or group).
    pub to: String,
    /// The label (empty: none).
    pub label: String,
    /// The center of the label.
    pub label_at: Option<Pt>,
    /// How the line is drawn.
    pub line: Line,
    /// The kind.
    pub kind: Kind,
    /// Visual emphasis.
    pub tone: Tone,
    /// The classes, in order.
    pub classes: Vec<String>,
    /// The mark at `from`.
    pub from_mark: End,
    /// The mark at `to`.
    pub to_mark: End,
    /// The labels next to `from` and `to`.
    pub end_labels: (String, String),
    /// The centers of the labels next to `from` and `to`.
    pub end_labels_at: (Option<Pt>, Option<Pt>),
    /// The points of the line, from `from` to `to`.
    pub points: Vec<Pt>,
    /// Where the edge was written.
    pub source: At,
}

impl EdgePath {
    /// The ends in the order the layout ranks them (the upper end first; `to` first for an is a).
    pub(crate) fn ranked(&self) -> (&str, &str) {
        if self.kind.upward() {
            (&self.to, &self.from)
        } else {
            (&self.from, &self.to)
        }
    }
}

/// A laid-out group.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupBox {
    /// The id.
    pub id: String,
    /// The label (empty: none).
    pub label: String,
    /// The group it is in, if any.
    pub parent: Option<String>,
    /// The classes, in order.
    pub classes: Vec<String>,
    /// The top left corner of the frame.
    pub at: Pt,
    /// Width of the frame.
    pub w: f64,
    /// Height of the frame.
    pub h: f64,
    /// Where the group was first written.
    pub source: At,
}

/// Something in a chart that is drawn other than as written, or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// An id that only edges name, when the chart also declares nodes (often a typo).
    Undeclared(String),
    /// A group's direction, not used because an edge joins a node inside the group to one outside it (the group, the
    /// edge's ends).
    GroupDirIgnored(String, String, String),
    /// An edge between a group and a node inside it (not drawn): the edge's ends.
    EdgeIntoOwnGroup(String, String),
    /// An edge to a group with no node in it (not drawn): the edge's ends.
    EdgeToEmptyGroup(String, String),
    /// A class with a name that cannot be used (the name).
    BadClassName(String),
    /// A color that is neither `#…` nor the name of a theme color (the class or palette entry, the color).
    BadColor(String, String),
    /// A class that is used but not written (the name).
    UnknownClass(String),
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Warning::Undeclared(id) => write!(f, "`{id}` is only named by edges (no `node`)"),
            Warning::GroupDirIgnored(g, a, b) => write!(
                f,
                "the direction of group `{g}` is not used: the edge `{a}` -> `{b}` leaves the group"
            ),
            Warning::EdgeIntoOwnGroup(a, b) => {
                write!(
                    f,
                    "the edge `{a}` -> `{b}` joins a group and a node inside it (not drawn)"
                )
            }
            Warning::EdgeToEmptyGroup(a, b) => {
                write!(
                    f,
                    "the edge `{a}` -> `{b}` goes to a group without nodes (not drawn)"
                )
            }
            Warning::BadClassName(n) => write!(f, "`{n}` cannot be the name of a class"),
            Warning::BadColor(n, c) => write!(f, "`{c}` (in `{n}`) is not a color"),
            Warning::UnknownClass(n) => write!(f, "the class `{n}` is not written"),
        }
    }
}

/// A laid-out chart.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// The direction of the ranks.
    pub dir: Dir,
    /// Width of the drawing.
    pub width: f64,
    /// Height of the drawing.
    pub height: f64,
    /// The title (drawn above the chart) and the description.
    pub title: String,
    /// The description.
    pub desc: String,
    /// The sizes the chart was laid out with: the host's, with the chart's settings in place.
    pub style: crate::Style,
    /// The colors.
    pub theme: Theme,
    /// Colors that replace the theme's (checked).
    pub palette: Vec<(String, String)>,
    /// The classes (checked), in the order written.
    pub classes: Vec<Class>,
    /// Nodes in the order they were first written.
    pub nodes: Vec<NodeBox>,
    /// Edges in the order written.
    pub edges: Vec<EdgePath>,
    /// Groups, outer groups before the groups inside them.
    pub groups: Vec<GroupBox>,
    /// What is not drawn as written.
    pub warnings: Vec<Warning>,
    /// The drawing of a sequence chart (its `nodes`, `edges` and `groups` are empty).
    pub seq: Option<crate::seq::SeqLayout>,
}

impl Layout {
    /// Ids that only edges name, when the chart also declares nodes.
    pub fn undeclared(&self) -> impl Iterator<Item = &str> {
        self.warnings.iter().filter_map(|w| match w {
            Warning::Undeclared(id) => Some(id.as_str()),
            _ => None,
        })
    }
}

/// What an [`Element`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementKind {
    /// A node.
    Node,
    /// An edge.
    Edge,
    /// A group.
    Group,
}

/// An element of a chart as written, with where it was written ([`elements`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Element {
    /// What it is.
    pub kind: ElementKind,
    /// The id of a node or a group (empty for an edge).
    pub id: String,
    /// The ends of an edge (empty for a node or a group).
    pub from: String,
    /// The end of an edge the arrow points to.
    pub to: String,
    /// The label as written (empty: none).
    pub label: String,
    /// The group it is written in, if any.
    pub group: Option<String>,
    /// Where it was written.
    pub at: At,
}

/// The nodes, edges and groups of `chart` in the order written (the items of a chain in their place, a node written
/// twice twice), with where each was written. The drawing from [`svg`](crate::svg) marks its elements with the same
/// places.
pub fn elements(chart: &Chart) -> Vec<Element> {
    fn walk(items: &[Item], group: Option<&str>, out: &mut Vec<Element>) {
        for item in items {
            let mut e = Element {
                kind: ElementKind::Node,
                id: String::new(),
                from: String::new(),
                to: String::new(),
                label: String::new(),
                group: group.map(str::to_string),
                at: At::default(),
            };
            match item {
                Item::Node(n) => {
                    e.id.clone_from(&n.id);
                    e.label.clone_from(&n.label);
                    e.at = n.at.clone();
                    out.push(e);
                }
                Item::Edge(x) => {
                    e.kind = ElementKind::Edge;
                    e.from.clone_from(&x.from);
                    e.to.clone_from(&x.to);
                    e.label.clone_from(&x.label);
                    e.at = x.at.clone();
                    out.push(e);
                }
                Item::Group(g, inner) => {
                    e.kind = ElementKind::Group;
                    e.id.clone_from(&g.id);
                    e.label.clone_from(&g.label);
                    e.at = g.at.clone();
                    out.push(e);
                    walk(inner, Some(&g.id), out);
                }
                Item::Chain(inner) => walk(inner, group, out),
                Item::Participant(p) => {
                    e.id.clone_from(&p.id);
                    e.label.clone_from(&p.label);
                    e.at = p.at.clone();
                    out.push(e);
                }
                Item::Message(m) => {
                    e.kind = ElementKind::Edge;
                    e.from.clone_from(&m.from);
                    e.to.clone_from(&m.to);
                    e.label.clone_from(&m.text);
                    e.at = m.at.clone();
                    out.push(e);
                }
                Item::Fragment(f, inner) => {
                    e.kind = ElementKind::Group;
                    e.id.clone_from(&f.kind);
                    e.label.clone_from(&f.label);
                    e.at = f.at.clone();
                    out.push(e);
                    walk(inner, group, out);
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&chart.items, None, &mut out);
    out
}
