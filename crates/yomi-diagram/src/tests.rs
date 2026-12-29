//! Unit tests of drawing the graph of labels: tones, groups, what was reached, and a label that calls itself.

use super::*;
use crate::label_graph::{LabelEdge, LabelEdgeKind, LabelGraph, LabelNode, to_chart};

#[test]
fn label_graph_renders_tones_and_groups() {
    let g = LabelGraph {
        nodes: vec![
            LabelNode {
                module: "main".into(),
                name: "start".into(),
                line: 1,
                col: 7,
                coverage: None,
            },
            LabelNode {
                module: "sub".into(),
                name: "work".into(),
                line: 1,
                col: 7,
                coverage: None,
            },
            LabelNode {
                module: "sub".into(),
                name: "orphan".into(),
                line: 5,
                col: 7,
                coverage: None,
            },
        ],
        edges: vec![LabelEdge {
            module: "main".into(),
            label: "start".into(),
            to_module: "sub".into(),
            to_label: "work".into(),
            kind: LabelEdgeKind::Call,
            line: 2,
            col: 5,
        }],
    };
    let chart = to_chart(&g, Dir::LR);
    let laid = layout(&chart, &Style::default(), &NotoSansJp);
    assert_eq!(laid.groups.len(), 2);
    let out = svg(&laid, &NotoSansJp);
    assert!(out.contains(r#"class="node tone-start""#));
    assert!(out.contains(r#"class="node tone-muted""#));
    assert!(out.contains(r#"data-module="main" data-line="1" data-col="7""#));
    assert!(out.contains("call"));
}

#[test]
fn label_graph_shows_what_was_reached() {
    let graph = r#"{ "nodes": [
        { "module": "main", "name": "start", "coverage": { "reached": true, "stops": 3, "reachedStops": 2 } },
        { "module": "main", "name": "lost", "coverage": { "reached": false, "stops": 0, "reachedStops": 0 } }
    ] }"#;
    let graph: LabelGraph = serde_json::from_str(graph).unwrap();
    let laid = layout(&to_chart(&graph, Dir::TB), &Style::default(), &NotoSansJp);
    let out = svg(&laid, &NotoSansJp);
    assert!(out.contains("stops 2/3"));
    assert!(out.contains(r#"class="node tone-start" data-kind="node" data-id="main::start""#));
    assert!(out.contains(r#"class="node tone-error" data-kind="node" data-id="main::lost""#));
}

#[test]
fn self_loop_renders_finite_path() {
    let g = LabelGraph {
        nodes: vec![LabelNode {
            module: "main".into(),
            name: "retry".into(),
            line: 1,
            col: 7,
            coverage: None,
        }],
        edges: vec![LabelEdge {
            module: "main".into(),
            label: "retry".into(),
            to_module: "main".into(),
            to_label: "retry".into(),
            kind: LabelEdgeKind::Jump,
            line: 2,
            col: 5,
        }],
    };
    let chart = to_chart(&g, Dir::TB);
    let laid = layout(&chart, &Style::default(), &NotoSansJp);
    assert_eq!(laid.edges.len(), 1);
    assert!(laid.width.is_finite() && laid.width > 0.0);
    assert!(laid.height.is_finite() && laid.height > 0.0);
    assert!(
        laid.edges[0]
            .points
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite())
    );
    let out = svg(&laid, &NotoSansJp);
    assert!(out.contains(r#"data-from="main::retry" data-to="main::retry""#));
    assert!(!out.contains("NaN"));
}

// @spec: diagram-api.deterministic
#[test]
fn the_same_chart_is_drawn_the_same_way_twice() {
    let node = |module: &str, name: &str| LabelNode {
        module: module.into(),
        name: name.into(),
        line: 1,
        col: 7,
        coverage: None,
    };
    let edge = |from: &str, to: &str| LabelEdge {
        module: "main".into(),
        label: from.into(),
        to_module: "main".into(),
        to_label: to.into(),
        kind: LabelEdgeKind::Jump,
        line: 2,
        col: 5,
    };
    let draw = || {
        let g = LabelGraph {
            nodes: vec![
                node("main", "start"),
                node("main", "shop"),
                node("main", "inn"),
                node("main", "road"),
            ],
            edges: vec![
                edge("start", "shop"),
                edge("start", "inn"),
                edge("shop", "road"),
                edge("inn", "road"),
                edge("road", "start"),
            ],
        };
        let laid = layout(&to_chart(&g, Dir::TB), &Style::default(), &NotoSansJp);
        svg(&laid, &NotoSansJp)
    };
    assert_eq!(draw(), draw());
}

// @spec: diagram-api.config
#[test]
fn the_config_of_a_chart_overrides_the_style_and_evens_the_boxes() {
    let node = |name: &str| LabelNode {
        module: "main".into(),
        name: name.into(),
        line: 1,
        col: 7,
        coverage: None,
    };
    let sizes = |config: Config| -> Vec<(f64, f64)> {
        let g = LabelGraph {
            nodes: vec![
                node("start"),
                node("a"),
                node("the_longest_label_of_the_chart"),
            ],
            edges: Vec::new(),
        };
        let mut chart = to_chart(&g, Dir::TB);
        chart.config = config;
        let laid = layout(&chart, &Style::default(), &NotoSansJp);
        // The start label has a shape of its own; the other two share one
        laid.nodes.iter().skip(1).map(|n| (n.w, n.h)).collect()
    };
    let with = |node_size| Config {
        node_size: Some(node_size),
        ..Config::default()
    };
    let fit = sizes(Config::default());
    assert_eq!(fit, sizes(with(NodeSize::Fit)));
    assert!(fit[0].0 < fit[1].0, "{fit:?}");
    let same_width = sizes(with(NodeSize::SameWidth));
    assert_eq!(same_width[0].0, same_width[1].0);
    assert_eq!(same_width[1].0, fit[1].0);
    let same = sizes(with(NodeSize::Same));
    assert_eq!(same[0], same[1]);
    // An item left out is that of the style; one given wins over it
    let large = sizes(Config {
        font_size: Some(Style::default().font_size * 2.0),
        ..Config::default()
    });
    assert!(
        large[0].0 > fit[0].0 && large[1].1 > fit[1].1,
        "{large:?} {fit:?}"
    );
}
