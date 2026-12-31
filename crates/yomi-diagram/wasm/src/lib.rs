//! WebAssembly renderer for Yomi diagrams and label transition graphs.
//!
//! Keeps the previous [`yomi_diagram::Layout`] across renders so small edits keep existing nodes in place
//! (stable layout). Call `relayout()` to discard it and lay out from scratch.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]

use serde_json::{Value as Json, json};
use wasm_bindgen::prelude::*;
use yomi_diagram::{
    Chart, Dir, ElementKind, Layout, NotoSansJp, Style, elements, label_graph, layout_from, svg,
};

/// Stateful renderer that keeps the previous layout for stable re-layout.
#[wasm_bindgen]
pub struct Renderer {
    prev: Option<Layout>,
    style: Style,
}

#[wasm_bindgen]
impl Renderer {
    /// Creates a new renderer with the default style.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Renderer {
        Renderer {
            prev: None,
            style: Style::default(),
        }
    }

    /// Discards the remembered layout so the next render lays out from scratch.
    pub fn relayout(&mut self) {
        self.prev = None;
    }

    /// Renders a label transition graph (`Program.labelGraph()`) as `{ svg, width, height, elements }`.
    /// `dir` is `"TB"` (default), `"BT"`, `"LR"` or `"RL"`.
    #[wasm_bindgen(js_name = renderLabelGraph)]
    pub fn render_label_graph(
        &mut self,
        graph_json: &str,
        dir: Option<String>,
    ) -> Result<JsValue, JsValue> {
        let graph: label_graph::LabelGraph = serde_json::from_str(graph_json)
            .map_err(|e| JsValue::from_str(&format!("invalid label graph: {e}")))?;
        let dir = parse_dir(dir.as_deref());
        let chart = label_graph::to_chart(&graph, dir);
        Ok(self.render_chart_inner(&chart))
    }

    /// Renders a [`Chart`] given as JSON as `{ svg, width, height, elements }`.
    #[wasm_bindgen(js_name = renderChart)]
    pub fn render_chart(&mut self, chart_json: &str) -> Result<JsValue, JsValue> {
        let chart: Chart = serde_json::from_str(chart_json)
            .map_err(|e| JsValue::from_str(&format!("invalid chart: {e}")))?;
        Ok(self.render_chart_inner(&chart))
    }

    fn render_chart_inner(&mut self, chart: &Chart) -> JsValue {
        let layout = layout_from(chart, &self.style, &NotoSansJp, self.prev.as_ref());
        let svg_text = svg(&layout, &NotoSansJp);
        let elems: Vec<Json> = elements(chart)
            .into_iter()
            .map(|e| {
                let kind = match e.kind {
                    ElementKind::Node => "node",
                    ElementKind::Edge => "edge",
                    ElementKind::Group => "group",
                };
                json!({
                    "kind": kind,
                    "id": e.id,
                    "from": e.from,
                    "to": e.to,
                    "label": e.label,
                    "group": e.group,
                    "at": {
                        "module": e.at.module,
                        "line": e.at.line,
                        "col": e.at.col,
                    }
                })
            })
            .collect();
        let out = json!({
            "svg": svg_text,
            "width": layout.width,
            "height": layout.height,
            "elements": elems,
        });
        self.prev = Some(layout);
        to_js(&out)
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_dir(s: Option<&str>) -> Dir {
    match s {
        Some("BT" | "bt") => Dir::BT,
        Some("LR" | "lr") => Dir::LR,
        Some("RL" | "rl") => Dir::RL,
        _ => Dir::TB,
    }
}

fn to_js(value: &Json) -> JsValue {
    let text = serde_json::to_string(value).unwrap_or_else(|_| "null".to_string());
    js_sys::JSON::parse(&text).unwrap_or(JsValue::NULL)
}
