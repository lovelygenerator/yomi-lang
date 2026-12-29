//! Converts a Yomi label transition graph (`Program::units` + `Program::label_transitions` / `Program.labelGraph()`)
//! into a [`Chart`] ready for layout and SVG rendering.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{At, Chart, Dir, Edge, Group, Item, Line, Node, Shape, Tone};

/// A label transition graph produced by `Program.labelGraph()`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LabelGraph {
    /// Declared labels.
    #[serde(default)]
    pub nodes: Vec<LabelNode>,
    /// Transitions (`jump`, `call`, `spawn`) between labels.
    #[serde(default)]
    pub edges: Vec<LabelEdge>,
}

/// One label node in a [`LabelGraph`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LabelNode {
    /// The module declaring the label.
    pub module: String,
    /// The label name.
    pub name: String,
    /// 1-based line number (0 if unknown).
    #[serde(default)]
    pub line: i64,
    /// 1-based column number (0 if unknown).
    #[serde(default)]
    pub col: i64,
    /// What exploring the scripts reached of the label, to draw it on the chart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage: Option<LabelCoverage>,
}

/// What exploring the scripts reached of a label ([`LabelNode::coverage`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LabelCoverage {
    /// Whether the label was entered.
    pub reached: bool,
    /// The number of its stop points.
    pub stops: u32,
    /// The number of its stop points that were stopped at.
    pub reached_stops: u32,
}

/// One transition edge in a [`LabelGraph`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LabelEdge {
    /// Source module.
    pub module: String,
    /// Source label name.
    pub label: String,
    /// Target module (or package).
    #[serde(rename = "toModule")]
    pub to_module: String,
    /// Target label name.
    #[serde(rename = "toLabel")]
    pub to_label: String,
    /// Transition kind.
    pub kind: LabelEdgeKind,
    /// 1-based line number (0 if unknown).
    #[serde(default)]
    pub line: i64,
    /// 1-based column number (0 if unknown).
    #[serde(default)]
    pub col: i64,
}

/// How a [`LabelEdge`] enters its target label.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum LabelEdgeKind {
    /// `jump`.
    Jump,
    /// `call`.
    Call,
    /// `spawn`.
    Spawn,
}

fn node_id(module: &str, name: &str) -> String {
    format!("{module}::{name}")
}

/// Converts a [`LabelGraph`] into a [`Chart`].
///
/// - Multiple modules are grouped with [`Item::Group`]; a single module is drawn without a group frame.
/// - The entry label (`main::start`, or the first `start`, or the first label) is highlighted with [`Tone::Start`]
///   and [`Shape::Round`]; labels unreachable from it are drawn with [`Tone::Muted`].
/// - With [`LabelNode::coverage`], the box has the count of the stop points reached, and a label never entered is drawn
///   with [`Tone::Error`] (as in [`crate::project::labels_chart`]).
/// - Duplicate edges with the same `(from, to, kind)` are collapsed into one, keeping the first source location.
pub fn to_chart(graph: &LabelGraph, dir: Dir) -> Chart {
    let mut modules: Vec<String> = Vec::new();
    let mut by_module: BTreeMap<String, Vec<&LabelNode>> = BTreeMap::new();
    let mut declared: BTreeSet<String> = BTreeSet::new();
    for n in &graph.nodes {
        let id = node_id(&n.module, &n.name);
        if declared.insert(id) {
            if !by_module.contains_key(&n.module) {
                modules.push(n.module.clone());
            }
            by_module.entry(n.module.clone()).or_default().push(n);
        }
    }

    // Determine entry node and reachability via BFS.
    let start_id: Option<String> = graph
        .nodes
        .iter()
        .find(|n| n.module == "main" && n.name == "start")
        .or_else(|| graph.nodes.iter().find(|n| n.name == "start"))
        .or_else(|| graph.nodes.first())
        .map(|n| node_id(&n.module, &n.name));

    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in &graph.edges {
        let from = node_id(&e.module, &e.label);
        let to = node_id(&e.to_module, &e.to_label);
        adj.entry(from).or_default().push(to);
    }
    let mut reachable: BTreeSet<String> = BTreeSet::new();
    if let Some(ref s) = start_id {
        let mut q = VecDeque::new();
        reachable.insert(s.clone());
        q.push_back(s.clone());
        while let Some(cur) = q.pop_front() {
            if let Some(nexts) = adj.get(&cur) {
                for nxt in nexts {
                    if reachable.insert(nxt.clone()) {
                        q.push_back(nxt.clone());
                    }
                }
            }
        }
    }

    let make_node = |n: &LabelNode| {
        let id = node_id(&n.module, &n.name);
        let is_start = start_id.as_deref() == Some(id.as_str());
        let stops: Vec<String> = n
            .coverage
            .filter(|c| c.stops > 0)
            .map(|c| format!("stops {}/{}", c.reached_stops, c.stops))
            .into_iter()
            .collect();
        let shape = if !stops.is_empty() {
            Shape::Record
        } else if is_start {
            Shape::Stadium
        } else {
            Shape::Rect
        };
        let tone = if n.coverage.is_some_and(|c| !c.reached) {
            Tone::Error
        } else if is_start {
            Tone::Start
        } else if start_id.is_some() && !reachable.contains(&id) {
            Tone::Muted
        } else {
            Tone::Normal
        };
        Item::Node(Node {
            label: n.name.clone(),
            shape,
            sections: if stops.is_empty() {
                Vec::new()
            } else {
                vec![stops]
            },
            tone,
            at: At {
                module: n.module.clone(),
                line: n.line,
                col: n.col,
            },
            ..Node::new(id)
        })
    };

    let mut items: Vec<Item> = Vec::new();
    let multi_module = modules.len() > 1;
    for m in &modules {
        let nodes: Vec<Item> = by_module
            .get(m)
            .into_iter()
            .flatten()
            .map(|n| make_node(n))
            .collect();
        if multi_module {
            items.push(Item::Group(
                Group {
                    id: format!("mod::{m}"),
                    label: m.clone(),
                    at: At {
                        module: m.clone(),
                        line: 1,
                        col: 1,
                    },
                    ..Group::default()
                },
                nodes,
            ));
        } else {
            items.extend(nodes);
        }
    }

    // Add external target nodes (e.g. labels declared in packages) if referenced by edges.
    let mut external_added: BTreeSet<String> = BTreeSet::new();
    for e in &graph.edges {
        let to = node_id(&e.to_module, &e.to_label);
        if !declared.contains(&to) && external_added.insert(to.clone()) {
            let label = format!("{}::{}", e.to_module, e.to_label);
            let tone = if start_id.is_some() && !reachable.contains(&to) {
                Tone::Muted
            } else {
                Tone::Normal
            };
            items.push(Item::Node(Node {
                label,
                tone,
                ..Node::new(to)
            }));
        }
    }

    // Deduplicate edges by (from, to, kind), keeping the first source location.
    let mut seen_edges: BTreeSet<(String, String, LabelEdgeKind)> = BTreeSet::new();
    for e in &graph.edges {
        let from = node_id(&e.module, &e.label);
        let to = node_id(&e.to_module, &e.to_label);
        if !seen_edges.insert((from.clone(), to.clone(), e.kind)) {
            continue;
        }
        let (label, line) = match e.kind {
            LabelEdgeKind::Jump => (String::new(), Line::Solid),
            LabelEdgeKind::Call => ("call".to_string(), Line::Dashed),
            LabelEdgeKind::Spawn => ("spawn".to_string(), Line::Dashed),
        };
        let tone = if start_id.is_some() && !reachable.contains(&from) {
            Tone::Muted
        } else {
            Tone::Normal
        };
        items.push(Item::Edge(Edge {
            label,
            line,
            tone,
            at: At {
                module: e.module.clone(),
                line: e.line,
                col: e.col,
            },
            ..Edge::new(from, to)
        }));
    }

    Chart {
        dir,
        items,
        ..Chart::default()
    }
}
