//! Layered flowchart layout and SVG rendering for Yomi diagrams and label transition graphs.
//!
//! [`project`] makes the project model of compiled scripts ([`project::Model`]: labels with their stop points,
//! transitions, module variables and where they are read and written, contract rules) and draws charts from it and from
//! the results of exploring the scripts.
//!
//! Lays out a [`Chart`] with [`layout`] (or [`layout_from`] for stable re-layout, from a [`Placement`] kept between
//! runs) and writes SVG with [`svg`], text with [`ascii`].
//! Text is measured with the widths of Noto Sans JP ([`NotoSansJp`]) and the SVG names that font, so the
//! result does not depend on fonts installed on the machine.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

mod ascii;
mod drawing;
mod first;
mod geometry;
mod groups;
pub mod label_graph;
mod layout;
mod level;
mod lines;
mod markup;
mod model;
mod placement;
pub mod project;
pub mod seq;
mod sizes;
pub mod stable;
mod svg;
mod theme;
mod ui_colors;

pub use ascii::{AsciiStyle, ascii};
use geometry::*;
use groups::*;
pub use layout::*;
use level::*;
use markup::*;
pub use model::*;
pub use placement::{
    ChartPlacement, PLACEMENT_FORMAT, PLACEMENT_VERSION, PlacedEdge, PlacedNode, Placement,
    PlacementError,
};
use sizes::*;
pub use svg::*;
pub use theme::{Colors, palette_names, theme_color_of};

/// The widths of letters (re-exported from `yomi-text-metrics`).
pub use yomi_text_metrics as metrics;
pub use yomi_text_metrics::{Estimate, Face, Metrics, NotoSansJp};

/// The sizes used for layout and drawing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// The size of the letters.
    pub font_size: f64,
    /// The width at which a node's label wraps.
    pub wrap_width: f64,
    /// Space around the text inside a node.
    pub padding: f64,
    /// Space between nodes in a rank.
    pub node_sep: f64,
    /// Space between ranks.
    pub rank_sep: f64,
    /// Space around the drawing.
    pub margin: f64,
    /// How edges are drawn between their bends.
    pub curve: Curve,
    /// Whether the nodes of a flowchart have one size.
    pub node_size: NodeSize,
}

impl Style {
    /// The style with the settings that `config` gives in place.
    pub fn with(mut self, config: &Config) -> Style {
        let pick = |v: Option<f64>, d: f64| v.filter(|x| x.is_finite() && *x >= 0.0).unwrap_or(d);
        self.font_size = pick(config.font_size, self.font_size).max(1.0);
        self.wrap_width = pick(config.wrap_width, self.wrap_width);
        self.padding = pick(config.padding, self.padding);
        self.node_sep = pick(config.node_sep, self.node_sep);
        self.rank_sep = pick(config.rank_sep, self.rank_sep);
        self.margin = pick(config.margin, self.margin);
        self.curve = config.curve.unwrap_or(self.curve);
        self.node_size = config.node_size.unwrap_or(self.node_size);
        self
    }
}

impl Default for Style {
    fn default() -> Self {
        Style {
            font_size: 14.0,
            wrap_width: 160.0,
            padding: 10.0,
            node_sep: 40.0,
            rank_sep: 50.0,
            margin: 16.0,
            curve: Curve::Smooth,
            node_size: NodeSize::Fit,
        }
    }
}

/// What text is measured with: the widths of the letters and the font the SVG names ([`NotoSansJp`] by default).
pub type Measure<'a> = &'a dyn Metrics;

/// The distance between lines as a multiple of the size.
pub(crate) const LINE_HEIGHT: f64 = 1.25;

#[cfg(test)]
mod tests;
