//! Where the nodes and edges of laid-out charts were, kept between runs so that the next layout starts from them
//! (see [`layout_from`](crate::layout_from)).
//!
//! A [`Placement`] reads and writes with serde (for example as JSON). It carries its format and version: a placement
//! of another format or version is not used ([`Placement::check`]).

use std::string::{String, ToString};
use std::vec::Vec;

use crate::model::{At, Dir, EdgePath, End, Kind, Layout, Line, NodeBox, Pt, Shape, Tone};

/// The format name of a placement.
pub const PLACEMENT_FORMAT: &str = "yomi-diagram-placement";
/// The version of the placement format this crate reads and writes.
pub const PLACEMENT_VERSION: u32 = 1;

/// The placements of the charts of one run, in the order they were shown.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Placement {
    /// Always [`PLACEMENT_FORMAT`].
    pub format: String,
    /// Always [`PLACEMENT_VERSION`].
    pub version: u32,
    /// One for each chart.
    pub charts: Vec<ChartPlacement>,
}

/// Where the nodes and edges of one chart were.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ChartPlacement {
    /// The direction of the ranks.
    pub dir: Dir,
    /// The nodes.
    pub nodes: Vec<PlacedNode>,
    /// The edges, in the order written.
    pub edges: Vec<PlacedEdge>,
}

/// Where a node was.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlacedNode {
    /// The id.
    pub id: String,
    /// The rank.
    pub rank: i64,
    /// The place in the rank.
    pub order: usize,
    /// The center.
    pub x: f64,
    /// The center.
    pub y: f64,
}

/// Where an edge went.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlacedEdge {
    /// From which node.
    pub from: String,
    /// To which node.
    pub to: String,
    /// The kind (it says which way the edge was ranked).
    pub kind: Kind,
    /// The points.
    pub points: Vec<(f64, f64)>,
}

/// Why a placement is not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementError {
    /// It is not a placement of charts.
    Format(String),
    /// It is of another version.
    Version(u32),
}

impl core::fmt::Display for PlacementError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PlacementError::Format(s) => write!(f, "not a placement of charts (format `{s}`)"),
            PlacementError::Version(v) => {
                write!(
                    f,
                    "a placement of version {v} (this one reads version {PLACEMENT_VERSION})"
                )
            }
        }
    }
}

impl Placement {
    /// The placements of `layouts`, in order.
    pub fn of<'a>(layouts: impl IntoIterator<Item = &'a Layout>) -> Self {
        Placement {
            format: PLACEMENT_FORMAT.to_string(),
            version: PLACEMENT_VERSION,
            charts: layouts.into_iter().map(Layout::placement).collect(),
        }
    }

    /// Whether this placement can be used.
    pub fn check(&self) -> Result<(), PlacementError> {
        if self.format != PLACEMENT_FORMAT {
            return Err(PlacementError::Format(self.format.clone()));
        }
        if self.version != PLACEMENT_VERSION {
            return Err(PlacementError::Version(self.version));
        }
        Ok(())
    }

    /// The previous layouts to lay the charts out from, in order.
    pub fn layouts(&self) -> Vec<Layout> {
        self.charts.iter().map(ChartPlacement::layout).collect()
    }
}

impl Layout {
    /// Where this chart's nodes and edges are.
    pub fn placement(&self) -> ChartPlacement {
        ChartPlacement {
            dir: self.dir,
            nodes: self
                .nodes
                .iter()
                .map(|n| PlacedNode {
                    id: n.id.clone(),
                    rank: n.rank,
                    order: n.order,
                    x: n.center.x,
                    y: n.center.y,
                })
                .collect(),
            edges: self
                .edges
                .iter()
                .map(|e| PlacedEdge {
                    from: e.from.clone(),
                    to: e.to.clone(),
                    kind: e.kind,
                    points: e.points.iter().map(|p| (p.x, p.y)).collect(),
                })
                .collect(),
        }
    }
}

impl ChartPlacement {
    /// A layout that holds only the places, to lay the chart out from.
    pub fn layout(&self) -> Layout {
        Layout {
            dir: self.dir,
            width: 0.0,
            height: 0.0,
            title: String::new(),
            desc: String::new(),
            style: crate::Style::default(),
            theme: Default::default(),
            palette: Vec::new(),
            classes: Vec::new(),
            nodes: self
                .nodes
                .iter()
                .map(|n| NodeBox {
                    id: n.id.clone(),
                    label: String::new(),
                    shape: Shape::default(),
                    tone: Tone::default(),
                    classes: Vec::new(),
                    sections: Vec::new(),
                    group_frame: false,
                    center: Pt { x: n.x, y: n.y },
                    w: 0.0,
                    h: 0.0,
                    source: At::default(),
                    rank: n.rank,
                    order: n.order,
                })
                .collect(),
            edges: self
                .edges
                .iter()
                .map(|e| EdgePath {
                    from: e.from.clone(),
                    to: e.to.clone(),
                    label: String::new(),
                    label_at: None,
                    line: Line::default(),
                    kind: e.kind,
                    tone: Tone::default(),
                    classes: Vec::new(),
                    from_mark: End::default(),
                    to_mark: End::default(),
                    end_labels: (String::new(), String::new()),
                    end_labels_at: (None, None),
                    points: e.points.iter().map(|&(x, y)| Pt { x, y }).collect(),
                    source: At::default(),
                })
                .collect(),
            groups: Vec::new(),
            warnings: Vec::new(),
            seq: None,
        }
    }
}
