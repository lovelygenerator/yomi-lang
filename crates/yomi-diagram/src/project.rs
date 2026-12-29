//! The project model: what the scripts of a project are made of (modules, labels and their transitions, stop points,
//! module variables and where they are read and written, contracts), as one JSON document, and the charts drawn from it
//! and from the results of exploring the scripts.

use std::collections::{BTreeMap, BTreeSet};

use yomi_core::Program;

use crate::{
    At, Chart, Dir, Edge, Form, Group, Item, Line, Message, Node, Note, Participant, Shape, Side,
    Tone,
};

/// The version of the form of [`Model`] (its `version`).
pub const MODEL_VERSION: u32 = 1;

/// The project model.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Model {
    /// The version of the form ([`MODEL_VERSION`]).
    pub version: u32,
    /// `module::label` of the label the scripts start from, as the caller sets it (`None` if not known).
    #[serde(default)]
    pub start: Option<String>,
    /// The modules of the scripts, in compile order.
    pub modules: Vec<ModelModule>,
    /// The labels, in module order, then declaration order.
    pub labels: Vec<ModelLabel>,
    /// The `jump`s, `call`s and `spawn`s of named labels, in source order.
    pub transitions: Vec<ModelTransition>,
    /// The module variables (`save var` and `persistent var`).
    pub variables: Vec<ModelVariable>,
    /// Where the labels read and write the module variables.
    pub access: Vec<ModelAccess>,
    /// The contracts of the contract files.
    pub contracts: Vec<ModelContract>,
}

/// A module of a [`Model`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelModule {
    /// The name.
    pub name: String,
    /// The file it was read from, as the caller names it (`None` if not known).
    pub file: Option<String>,
}

/// A label of a [`Model`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelLabel {
    /// `module::label`.
    pub name: String,
    /// The module.
    pub module: String,
    /// The parameters, in declared order.
    pub params: Vec<ModelParam>,
    /// The line of its name (from 1).
    pub line: u32,
    /// Its stop points, in source order.
    pub stops: Vec<ModelStop>,
}

/// A parameter of a [`ModelLabel`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelParam {
    /// The name.
    pub name: String,
    /// The type, formatted.
    #[serde(rename = "type")]
    pub ty: String,
}

/// A stop point of a [`ModelLabel`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelStop {
    /// The name the reports use (`module::label#id`, or `module::label:line`).
    pub name: String,
    /// The stable ID.
    pub id: Option<String>,
    /// `command`, `plain`, `quote` or `choice`.
    pub kind: String,
    /// For a stop command, its name (`event::wait`).
    pub command: Option<String>,
    /// The line (from 1).
    pub line: u32,
}

/// A transition of a [`Model`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelTransition {
    /// `module::label` of the label it is written in.
    pub from: String,
    /// `module::label` of the label it enters.
    pub to: String,
    /// `jump`, `call` or `spawn`.
    pub kind: String,
    /// The line (from 1).
    pub line: u32,
}

/// A module variable of a [`Model`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelVariable {
    /// `module::name`.
    pub name: String,
    /// The module declaring it.
    pub module: String,
    /// `save` or `persistent`.
    pub kind: String,
    /// The type, formatted.
    #[serde(rename = "type")]
    pub ty: String,
}

/// A read or a write of a module variable in a label ([`Model::access`]).
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelAccess {
    /// `module::label`.
    pub label: String,
    /// `module::name` of the variable.
    pub variable: String,
    /// `read` or `write`.
    pub mode: String,
    /// The line (from 1).
    pub line: u32,
}

/// A contract of a [`Model`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelContract {
    /// The name of the contract.
    pub name: String,
    /// The contract file, as the caller names it.
    pub file: String,
    /// The module it is on.
    pub module: String,
    /// Its rules, in the order written.
    pub rules: Vec<ModelRule>,
}

/// A rule of a [`ModelContract`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelRule {
    /// The first word of its line (`invariant`, `uses`, `reach`, …; `terminates` and `can` for `terminates within` and
    /// `can always end`).
    pub kind: String,
    /// The line (from 1).
    pub line: u32,
    /// `module::label` of the `label` block it is in.
    pub label: Option<String>,
    /// The line without its first word and comment.
    pub text: String,
    /// The names of the model it points at: labels and stop points (`reach`), variables (`modifies` and the variables
    /// of the expressions) and commands (`uses`, `protocol`, `input`).
    pub targets: Vec<String>,
}

impl ModelContract {
    /// A contract with no rules.
    pub fn new(
        name: impl Into<String>,
        file: impl Into<String>,
        module: impl Into<String>,
    ) -> Self {
        ModelContract {
            name: name.into(),
            file: file.into(),
            module: module.into(),
            rules: Vec::new(),
        }
    }
}

impl ModelRule {
    /// A rule.
    pub fn new(
        kind: impl Into<String>,
        line: u32,
        label: Option<String>,
        text: impl Into<String>,
        targets: Vec<String>,
    ) -> Self {
        ModelRule {
            kind: kind.into(),
            line,
            label,
            text: text.into(),
            targets,
        }
    }
}

fn join(module: &str, name: &str) -> String {
    format!("{module}::{name}")
}

impl Model {
    /// The model of a compiled program, without the start label, files and contracts (the caller adds them).
    pub fn from_program(program: &Program) -> Model {
        use yomi_core::{TransitionKind, UnitKind};
        let modules = program
            .module_names()
            .map(|m| ModelModule {
                name: m.to_string(),
                file: None,
            })
            .collect();
        let mut stops: BTreeMap<String, Vec<ModelStop>> = BTreeMap::new();
        for s in program.stop_points() {
            stops
                .entry(join(&s.module, &s.label))
                .or_default()
                .push(ModelStop {
                    name: s.name,
                    id: s.id,
                    kind: s.kind,
                    command: s.command,
                    line: s.line,
                });
        }
        let labels = program
            .units()
            .into_iter()
            .filter(|u| u.kind == UnitKind::Label)
            .map(|u| {
                let name = join(&u.module, &u.name);
                ModelLabel {
                    stops: stops.remove(&name).unwrap_or_default(),
                    name,
                    module: u.module,
                    params: u
                        .params
                        .into_iter()
                        .map(|p| ModelParam {
                            name: p.name,
                            ty: p.ty,
                        })
                        .collect(),
                    line: u.name_at.line,
                }
            })
            .collect();
        let transitions = program
            .label_transitions()
            .into_iter()
            .map(|t| ModelTransition {
                from: join(&t.module, &t.label),
                to: join(&t.to_module, &t.to_label),
                kind: match t.kind {
                    TransitionKind::Jump => "jump",
                    TransitionKind::Call => "call",
                    _ => "spawn",
                }
                .to_string(),
                line: t.at.line,
            })
            .collect();
        let variables = program
            .module_variables()
            .into_iter()
            .map(|v| ModelVariable {
                name: join(&v.module, &v.name),
                module: v.module,
                kind: if v.persistent { "persistent" } else { "save" }.to_string(),
                ty: v.ty,
            })
            .collect();
        let mut access: Vec<ModelAccess> = Vec::new();
        for (mode, list) in [
            ("read", program.variable_reads()),
            ("write", program.variable_writes()),
        ] {
            access.extend(list.into_iter().map(|a| ModelAccess {
                label: join(&a.module, &a.label),
                variable: join(&a.var_module, &a.var),
                mode: mode.to_string(),
                line: a.line,
            }));
        }
        access.sort_by(|a, b| {
            (&a.label, a.line, &a.mode, &a.variable).cmp(&(&b.label, b.line, &b.mode, &b.variable))
        });
        Model {
            version: MODEL_VERSION,
            start: None,
            modules,
            labels,
            transitions,
            variables,
            access,
            contracts: Vec::new(),
        }
    }

    /// The labels some contract points at, and the variables, by name.
    fn contract_targets(&self) -> BTreeSet<&str> {
        self.contracts
            .iter()
            .flat_map(|c| c.rules.iter())
            .flat_map(|r| {
                r.targets
                    .iter()
                    .map(String::as_str)
                    .chain(r.label.as_deref())
            })
            .collect()
    }
}

/// What exploring the scripts reached, by the names of the model ([`labels_chart`]).
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Coverage {
    /// The labels never entered (`module::label`).
    pub unreached_labels: BTreeSet<String>,
    /// The stop points never stopped at (their names).
    pub unreached_stops: BTreeSet<String>,
}

impl Coverage {
    /// The coverage with these labels and stop points not reached.
    pub fn new(
        unreached_labels: impl IntoIterator<Item = String>,
        unreached_stops: impl IntoIterator<Item = String>,
    ) -> Self {
        Coverage {
            unreached_labels: unreached_labels.into_iter().collect(),
            unreached_stops: unreached_stops.into_iter().collect(),
        }
    }
}

/// The class of labels that a contract points at.
const CONTRACT_CLASS: &str = "contract";

fn contract_class() -> Item {
    Item::Class(crate::Class {
        name: CONTRACT_CLASS.into(),
        stroke: "accent".into(),
        width: 2.5,
        ..Default::default()
    })
}

/// The flowchart of the labels: one box per label, with the number of its stop points and the module variables it
/// writes, and an arrow per transition (`call` and `spawn` dashed). The entry is [`Model::start`], or without it the first `start` label; the labels
/// that cannot be reached from it are muted. Labels that a contract points at have a thick outline. With `coverage`,
/// the labels (and the boxes' counts of the stop points) are drawn by whether exploring reached them: a label never
/// entered is an error.
pub fn labels_chart(model: &Model, coverage: Option<&Coverage>) -> Chart {
    let targets = model.contract_targets();
    let mut writes: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for a in model.access.iter().filter(|a| a.mode == "write") {
        writes
            .entry(a.label.as_str())
            .or_default()
            .insert(short(&a.variable, &a.label));
    }
    let start = model.start.as_deref().or_else(|| {
        model
            .labels
            .iter()
            .find(|l| l.name.ends_with("::start"))
            .or(model.labels.first())
            .map(|l| l.name.as_str())
    });
    let reachable = reachable_from(
        start,
        model
            .transitions
            .iter()
            .map(|t| (t.from.as_str(), t.to.as_str())),
    );
    let node_of = |l: &ModelLabel| {
        let mut lines = Vec::new();
        if !l.stops.is_empty() {
            match coverage {
                Some(c) => {
                    let missed = l
                        .stops
                        .iter()
                        .filter(|s| c.unreached_stops.contains(&s.name))
                        .count();
                    lines.push(format!(
                        "stops {}/{}",
                        l.stops.len() - missed,
                        l.stops.len()
                    ));
                }
                None => lines.push(format!("stops {}", l.stops.len())),
            }
        }
        if let Some(w) = writes.get(l.name.as_str()) {
            lines.push(format!(
                "writes {}",
                w.iter().copied().collect::<Vec<_>>().join(", ")
            ));
        }
        let is_start = Some(l.name.as_str()) == start;
        let tone = match coverage {
            Some(c) if c.unreached_labels.contains(&l.name) => Tone::Error,
            _ if is_start => Tone::Start,
            _ if !reachable.contains(l.name.as_str()) => Tone::Muted,
            _ => Tone::Normal,
        };
        let short_name = l.name.rsplit("::").next().unwrap_or(&l.name).to_string();
        Item::Node(Node {
            label: short_name,
            shape: if lines.is_empty() {
                Shape::Rect
            } else {
                Shape::Record
            },
            sections: if lines.is_empty() {
                Vec::new()
            } else {
                vec![lines]
            },
            tone,
            classes: if targets.contains(l.name.as_str()) {
                vec![CONTRACT_CLASS.into()]
            } else {
                Vec::new()
            },
            at: At {
                module: l.module.clone(),
                line: i64::from(l.line),
                col: 0,
            },
            ..Node::new(l.name.clone())
        })
    };
    let mut items = vec![contract_class()];
    items.extend(grouped(
        model,
        model.labels.iter().map(|l| (l.module.as_str(), node_of(l))),
    ));
    let declared: BTreeSet<&str> = model.labels.iter().map(|l| l.name.as_str()).collect();
    let mut seen = BTreeSet::new();
    for t in &model.transitions {
        if !declared.contains(t.to.as_str()) && seen.insert(t.to.clone()) {
            items.push(Item::Node(Node {
                label: t.to.clone(),
                tone: Tone::Muted,
                ..Node::new(t.to.clone())
            }));
        }
    }
    let mut edges = BTreeSet::new();
    for t in &model.transitions {
        if !edges.insert((t.from.as_str(), t.to.as_str(), t.kind.as_str())) {
            continue;
        }
        let dashed = t.kind != "jump";
        items.push(Item::Edge(Edge {
            label: if dashed {
                t.kind.clone()
            } else {
                String::new()
            },
            line: if dashed { Line::Dashed } else { Line::Solid },
            tone: if reachable.contains(t.from.as_str()) {
                Tone::Normal
            } else {
                Tone::Muted
            },
            at: At {
                module: t.from.split("::").next().unwrap_or("").to_string(),
                line: i64::from(t.line),
                col: 0,
            },
            ..Edge::new(t.from.clone(), t.to.clone())
        }));
    }
    Chart {
        dir: Dir::TB,
        title: if coverage.is_some() {
            "coverage".into()
        } else {
            "labels".into()
        },
        items,
        ..Chart::default()
    }
}

/// The chart of the module variables: one box per variable (its kind and type) and one per label that reads or writes
/// one, with an arrow from a label to a variable it writes and from a variable to a label that reads it.
pub fn variables_chart(model: &Model) -> Chart {
    let targets = model.contract_targets();
    let mut items = vec![contract_class()];
    let used: BTreeSet<&str> = model.access.iter().map(|a| a.label.as_str()).collect();
    items.extend(grouped(
        model,
        model.variables.iter().map(|v| {
            let node = Item::Node(Node {
                label: v.name.rsplit("::").next().unwrap_or(&v.name).to_string(),
                shape: Shape::Record,
                sections: vec![vec![format!("{} {}", v.kind, v.ty)]],
                classes: if targets.contains(v.name.as_str()) {
                    vec![CONTRACT_CLASS.into()]
                } else {
                    Vec::new()
                },
                ..Node::new(format!("var:{}", v.name))
            });
            (v.module.as_str(), node)
        }),
    ));
    items.extend(
        model
            .labels
            .iter()
            .filter(|l| used.contains(l.name.as_str()))
            .map(|l| {
                Item::Node(Node {
                    label: l.name.clone(),
                    shape: Shape::Round,
                    ..Node::new(l.name.clone())
                })
            }),
    );
    let mut seen = BTreeSet::new();
    for a in &model.access {
        if !seen.insert((a.label.as_str(), a.variable.as_str(), a.mode.as_str())) {
            continue;
        }
        let var = format!("var:{}", a.variable);
        let edge = if a.mode == "write" {
            Edge::new(a.label.clone(), var)
        } else {
            Edge {
                line: Line::Dashed,
                ..Edge::new(var, a.label.clone())
            }
        };
        items.push(Item::Edge(Edge {
            label: a.mode.clone(),
            ..edge
        }));
    }
    Chart {
        dir: Dir::LR,
        title: "variables".into(),
        items,
        ..Chart::default()
    }
}

/// One step of a path through the scripts ([`path_chart`]).
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PathStep {
    /// The name of the stop point (or of a label, or empty for the end).
    pub at: String,
    /// The answer given there (`None` for the last place).
    pub answer: Option<String>,
}

impl PathStep {
    /// A step.
    pub fn new(at: impl Into<String>, answer: Option<String>) -> Self {
        PathStep {
            at: at.into(),
            answer,
        }
    }
}

/// A path through the scripts as a sequence chart: the script and the host side by side, each stop point a message from
/// the script to the host (the command or the stop point) and each answer a message back. `notes` are drawn at the end
/// (the broken rule and the module variables there, one line each).
pub fn path_chart(title: &str, steps: &[PathStep], notes: &[String]) -> Chart {
    let mut items = vec![
        Item::Participant(Participant {
            id: "script".into(),
            label: "script".into(),
            ..Default::default()
        }),
        Item::Participant(Participant {
            id: "host".into(),
            label: "host".into(),
            actor: true,
            ..Default::default()
        }),
    ];
    for s in steps {
        let at = if s.at.is_empty() {
            "end".to_string()
        } else {
            s.at.clone()
        };
        items.push(Item::Message(Message {
            text: at,
            ..message("script", "host")
        }));
        if let Some(a) = &s.answer {
            items.push(Item::Message(Message {
                text: a.clone(),
                line: Line::Dashed,
                ..message("host", "script")
            }));
        }
    }
    if !notes.is_empty() {
        items.push(Item::Note(Note {
            ids: vec!["script".into()],
            side: Side::Right,
            text: notes.join("<br>"),
            ..Default::default()
        }));
    }
    Chart {
        form: Form::Sequence,
        autonumber: true,
        title: title.to_string(),
        items,
        ..Chart::default()
    }
}

fn message(from: &str, to: &str) -> Message {
    Message {
        from: from.into(),
        to: to.into(),
        ..Default::default()
    }
}

/// A graph of states to draw with [`states_chart`].
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct States {
    /// The states: where the VM was (`None` for the end) and whether an answer from it broke a rule or failed. The first
    /// one is the end, the second one the start.
    pub states: Vec<(Option<String>, bool)>,
    /// The answers: from, to and the answer's text.
    pub edges: Vec<(usize, usize, String)>,
}

impl States {
    /// A graph of states.
    pub fn new(states: Vec<(Option<String>, bool)>, edges: Vec<(usize, usize, String)>) -> Self {
        States { states, edges }
    }
}

/// The graph of states: a box per state (named by where the VM was), an arrow per answer. The start is the entry, the end
/// is a final state, and a state from which an answer broke a rule or failed is an error. Answers that lead to the same
/// state from the same state are drawn as one arrow with their texts joined.
pub fn states_chart(title: &str, graph: &States) -> Chart {
    let mut items = Vec::new();
    for (i, (at, broken)) in graph.states.iter().enumerate() {
        let node = match (i, at) {
            (0, _) => Node {
                label: "end".into(),
                shape: Shape::Final,
                ..Node::new("s0")
            },
            (_, at) => Node {
                label: at.clone().unwrap_or_else(|| "…".into()),
                shape: if i == 1 { Shape::Stadium } else { Shape::Round },
                tone: if *broken {
                    Tone::Error
                } else if i == 1 {
                    Tone::Start
                } else {
                    Tone::Normal
                },
                ..Node::new(format!("s{i}"))
            },
        };
        if i == 0 && !graph.edges.iter().any(|e| e.1 == 0) {
            continue;
        }
        items.push(Item::Node(node));
    }
    let mut joined: BTreeMap<(usize, usize), Vec<&str>> = BTreeMap::new();
    let mut order = Vec::new();
    for (from, to, text) in &graph.edges {
        let e = joined.entry((*from, *to)).or_default();
        if e.is_empty() {
            order.push((*from, *to));
        }
        e.push(text);
    }
    for key in order {
        items.push(Item::Edge(Edge {
            label: joined[&key].join(" / "),
            ..Edge::new(format!("s{}", key.0), format!("s{}", key.1))
        }));
    }
    Chart {
        dir: Dir::TB,
        title: title.to_string(),
        items,
        ..Chart::default()
    }
}

/// The name of a variable without its module when it is the label's module.
fn short<'a>(variable: &'a str, label: &str) -> &'a str {
    let module = label.rsplit_once("::").map_or("", |(m, _)| m);
    variable
        .strip_prefix(module)
        .and_then(|v| v.strip_prefix("::"))
        .unwrap_or(variable)
}

fn reachable_from<'a>(
    start: Option<&'a str>,
    edges: impl Iterator<Item = (&'a str, &'a str)>,
) -> BTreeSet<&'a str> {
    let mut adj: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (a, b) in edges {
        adj.entry(a).or_default().push(b);
    }
    let mut out = BTreeSet::new();
    let mut todo: Vec<&str> = start.into_iter().collect();
    while let Some(n) = todo.pop() {
        if out.insert(n) {
            todo.extend(adj.get(n).into_iter().flatten().copied());
        }
    }
    out
}

/// The items in a group per module when there are several modules.
fn grouped<'a>(model: &Model, items: impl Iterator<Item = (&'a str, Item)>) -> Vec<Item> {
    let mut by: BTreeMap<&str, Vec<Item>> = BTreeMap::new();
    let mut order = Vec::new();
    for (m, item) in items {
        if !by.contains_key(m) {
            order.push(m);
        }
        by.entry(m).or_default().push(item);
    }
    if model.modules.len() <= 1 {
        return order
            .into_iter()
            .flat_map(|m| by.remove(m).unwrap_or_default())
            .collect();
    }
    order
        .into_iter()
        .map(|m| {
            Item::Group(
                Group {
                    id: format!("mod:{m}"),
                    label: m.to_string(),
                    ..Group::default()
                },
                by.remove(m).unwrap_or_default(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ElementKind, elements};

    fn label(name: &str) -> ModelLabel {
        ModelLabel {
            name: format!("main::{name}"),
            module: "main".into(),
            ..ModelLabel::default()
        }
    }

    fn model() -> Model {
        Model {
            version: MODEL_VERSION,
            start: None,
            modules: vec![ModelModule {
                name: "main".into(),
                file: None,
            }],
            labels: vec![label("start"), label("shop"), label("lost")],
            transitions: vec![ModelTransition {
                from: "main::start".into(),
                to: "main::shop".into(),
                kind: "call".into(),
                line: 2,
            }],
            variables: vec![ModelVariable {
                name: "main::gold".into(),
                module: "main".into(),
                kind: "save".into(),
                ty: "int".into(),
            }],
            access: vec![ModelAccess {
                label: "main::shop".into(),
                variable: "main::gold".into(),
                mode: "write".into(),
                line: 5,
            }],
            contracts: Vec::new(),
        }
    }

    // @spec: diagram-api.labels-chart
    #[test]
    fn the_labels_chart_has_a_node_per_label_and_an_edge_per_transition() {
        let chart = labels_chart(&model(), None);
        let all = elements(&chart);
        let nodes = all.iter().filter(|e| e.kind == ElementKind::Node).count();
        let edges: Vec<_> = all.iter().filter(|e| e.kind == ElementKind::Edge).collect();
        assert_eq!(nodes, 3);
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].label, "call");
    }

    #[test]
    fn the_labels_chart_starts_from_the_start_label_of_the_model() {
        let tone_of = |chart: &Chart, id: &str| {
            chart
                .items
                .iter()
                .find_map(|i| match i {
                    Item::Node(n) if n.id == id => Some(n.tone),
                    _ => None,
                })
                .unwrap()
        };
        let mut m = model();
        assert_eq!(tone_of(&labels_chart(&m, None), "main::start"), Tone::Start);
        m.start = Some("main::lost".into());
        let chart = labels_chart(&m, None);
        assert_eq!(tone_of(&chart, "main::lost"), Tone::Start);
        assert_eq!(tone_of(&chart, "main::start"), Tone::Muted);
    }

    // @spec: diagram-api.variables-chart
    #[test]
    fn the_variables_chart_joins_a_variable_to_the_labels_that_use_it() {
        let chart = variables_chart(&model());
        let all = elements(&chart);
        assert_eq!(
            all.iter().filter(|e| e.kind == ElementKind::Edge).count(),
            1
        );
    }

    // @spec: diagram-api.model-types
    #[test]
    fn the_model_reads_back_from_its_json() {
        let m = model();
        let text = serde_json::to_string(&m).unwrap();
        assert!(text.contains("\"type\":\"int\""), "{text}");
        assert_eq!(serde_json::from_str::<Model>(&text).unwrap(), m);
    }
}
