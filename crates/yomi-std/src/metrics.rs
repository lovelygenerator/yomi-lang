//! The `metrics` package: values that scripts record to metrics the host declared (counters, histograms and gauges;
//! `spec/packages/metrics.md`).
//!
//! The host declares each metric (name, kind, unit, description and the attributes it keeps) with [`declare`]. Scripts
//! can name only declared metrics: any other name is a compile error. The recorded values are cues, which the host hands
//! to OpenTelemetry or elsewhere.

use crate::prelude::*;

use yomi_core::{
    CommandError, Ctx, Cues, IntoValue, Package, PackageReg, Registry, RegistryError, YomiMap,
    YomiType,
};

/// The most values kept between two `run`/`resume` calls; older ones are dropped beyond this.
pub const MAX_MEASUREMENTS: usize = 1024;

/// The value of an attribute (`metrics::Attr`).
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "metrics")]
#[non_exhaustive]
pub enum Attr {
    /// A string.
    Str(String),
    /// An integer.
    Int(i64),
    /// A decimal.
    Float(f64),
    /// A boolean.
    Bool(bool),
}

/// The kind of a metric.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MetricKind {
    /// A counter (`metrics::counter`): adds non-negative integers.
    Counter,
    /// A histogram (`metrics::histogram`): records the distribution of values.
    Histogram,
    /// A gauge (`metrics::gauge`): sets the current value.
    Gauge,
}

impl MetricKind {
    /// The name of the kind (`counter`, `histogram`, `gauge`).
    pub fn name(self) -> &'static str {
        match self {
            MetricKind::Counter => "counter",
            MetricKind::Histogram => "histogram",
            MetricKind::Gauge => "gauge",
        }
    }

    /// The command that records to metrics of this kind.
    pub fn command(self) -> &'static str {
        match self {
            MetricKind::Counter => "metrics::counter",
            MetricKind::Histogram => "metrics::histogram",
            MetricKind::Gauge => "metrics::gauge",
        }
    }
}

/// A value a script recorded.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Measurement {
    /// The kind of the metric.
    pub kind: MetricKind,
    /// The name of the metric.
    pub name: String,
    /// The value (a counter's integer is held as a decimal too).
    pub value: f64,
    /// The attributes, in the order of the script's `map`.
    pub attrs: Vec<(String, Attr)>,
}

impl Measurement {
    /// A value `value` of the metric `name` of `kind`, with no attributes.
    pub fn new(kind: MetricKind, name: impl Into<String>, value: f64) -> Measurement {
        Measurement {
            kind,
            name: name.into(),
            value,
            attrs: Vec::new(),
        }
    }
}

/// The cues of `metrics`: the values recorded since the last `run`/`resume` (never saved).
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct MetricsCues {
    /// The values, in the order they were recorded.
    pub measurements: Vec<Measurement>,
    /// How many values were dropped because there were more than [`MAX_MEASUREMENTS`].
    pub dropped: u64,
}

impl Cues for MetricsCues {
    fn len(&self) -> usize {
        self.measurements.len()
    }
}

/// A metric the host declares ([`declare`]).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct MetricDecl {
    /// The kind.
    pub kind: MetricKind,
    /// The name (OpenTelemetry instrument name syntax).
    pub name: String,
    /// The unit (UCUM, such as `s` or `{quest}`; empty when not given).
    pub unit: String,
    /// The description (empty when not given).
    pub description: String,
    /// The attributes scripts can write (and the host keeps when sending the values).
    pub attributes: Vec<AttributeDecl>,
}

/// An attribute of a declared metric.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct AttributeDecl {
    /// The name.
    pub name: String,
    /// The description (empty when not given).
    pub description: String,
}

impl MetricDecl {
    fn new(kind: MetricKind, name: &str) -> Self {
        Self {
            kind,
            name: name.to_string(),
            unit: String::new(),
            description: String::new(),
            attributes: Vec::new(),
        }
    }

    /// Declares a counter.
    pub fn counter(name: &str) -> Self {
        Self::new(MetricKind::Counter, name)
    }

    /// Declares a histogram.
    pub fn histogram(name: &str) -> Self {
        Self::new(MetricKind::Histogram, name)
    }

    /// Declares a gauge.
    pub fn gauge(name: &str) -> Self {
        Self::new(MetricKind::Gauge, name)
    }

    /// Sets the unit (UCUM).
    pub fn unit(mut self, unit: &str) -> Self {
        self.unit = unit.to_string();
        self
    }

    /// Sets the description.
    pub fn description(mut self, text: &str) -> Self {
        self.description = text.to_string();
        self
    }

    /// Adds attributes without descriptions.
    pub fn attributes(mut self, names: &[&str]) -> Self {
        self.attributes.extend(names.iter().map(|n| AttributeDecl {
            name: (*n).to_string(),
            description: String::new(),
        }));
        self
    }

    /// Adds an attribute with a description.
    pub fn attribute(mut self, name: &str, description: &str) -> Self {
        self.attributes.push(AttributeDecl {
            name: name.to_string(),
            description: description.to_string(),
        });
        self
    }

    /// The description of the metric shown by tools: the kind and the unit on the first line, then the description.
    pub fn doc(&self) -> String {
        let mut text = format!("`{}`", self.kind.name());
        if !self.unit.is_empty() {
            text.push_str(&format!(" · `{}`", self.unit));
        }
        if !self.description.is_empty() {
            text.push_str("\n\n");
            text.push_str(&self.description);
        }
        text
    }
}

/// Why [`declare`] failed.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclareError {
    /// The name does not follow the OpenTelemetry instrument name syntax.
    InvalidName(String),
    /// The name is declared twice (with any kind).
    DuplicateName(String),
    /// An attribute name is empty (the metric's name).
    EmptyAttribute(String),
    /// The registry refused (such as `UnknownCommand` when `metrics` is not registered).
    Registry(RegistryError),
}

impl core::fmt::Display for DeclareError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DeclareError::InvalidName(n) => write!(f, "invalid metric name: {n}"),
            DeclareError::DuplicateName(n) => write!(f, "metric declared twice: {n}"),
            DeclareError::EmptyAttribute(n) => write!(f, "empty attribute name in metric: {n}"),
            DeclareError::Registry(e) => write!(f, "{e}"),
        }
    }
}

impl core::error::Error for DeclareError {}

impl From<RegistryError> for DeclareError {
    fn from(e: RegistryError) -> Self {
        DeclareError::Registry(e)
    }
}

/// Whether `name` follows the OpenTelemetry instrument name syntax: an ASCII letter, then up to 254 ASCII letters,
/// digits, `_`, `.`, `-` and `/`.
pub fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.len() <= 255
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '/'))
}

/// Declares metrics that scripts can record to: adds each name to the allowed values of the `name` parameter of its
/// kind's command ([`Registry::allow_values`]) and its attributes to the keys `attrs` allows for it
/// ([`Registry::allow_keys`]), with the descriptions ([`MetricDecl::doc`] and the attributes' descriptions) for tools. Register `metrics` first. On error, the registry is unchanged.
pub fn declare(reg: &mut Registry, decls: &[MetricDecl]) -> Result<(), DeclareError> {
    let mut taken: Vec<String> = reg
        .commands()
        .into_iter()
        .filter(|c| c.name.starts_with("metrics::"))
        .flat_map(|c| {
            c.allowed
                .into_iter()
                .flatten()
                .flat_map(|values| values.into_keys())
        })
        .collect();
    for d in decls {
        if !is_valid_name(&d.name) {
            return Err(DeclareError::InvalidName(d.name.clone()));
        }
        if d.attributes.iter().any(|a| a.name.is_empty()) {
            return Err(DeclareError::EmptyAttribute(d.name.clone()));
        }
        if taken.contains(&d.name) {
            return Err(DeclareError::DuplicateName(d.name.clone()));
        }
        taken.push(d.name.clone());
    }
    for kind in [
        MetricKind::Counter,
        MetricKind::Histogram,
        MetricKind::Gauge,
    ] {
        if reg.commands().iter().all(|c| c.name != kind.command()) {
            return Err(RegistryError::UnknownCommand(kind.command().to_string()).into());
        }
    }
    for d in decls {
        reg.allow_values(d.kind.command(), "name", &[d.name.as_str()])?;
        let command = d.kind.command();
        reg.value_doc(command, "name", &d.name, &d.doc())?;
        let attributes: Vec<&str> = d.attributes.iter().map(|a| a.name.as_str()).collect();
        reg.allow_keys(command, "attrs", &d.name, &attributes)?;
        for a in d.attributes.iter().filter(|a| !a.description.is_empty()) {
            reg.key_doc(command, "attrs", &d.name, &a.name, &a.description)?;
        }
    }
    Ok(())
}

/// The `metrics` package. It has no state.
pub struct Metrics;

impl Package for Metrics {
    const NAME: &'static str = "metrics";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = MetricsCues;

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Attr>();
        let no_attrs = || ("attrs", YomiMap::<String, Attr>(Vec::new()).into_value());
        reg.effect(
            "metrics::counter",
            |ctx: &mut Ctx<Metrics>, name: String, value: i64, attrs: YomiMap<String, Attr>| {
                if value < 0 {
                    return Err(CommandError::with_code(
                        "metrics.negative",
                        [("name", name.into()), ("value", value.into())],
                    ));
                }
                record(ctx, MetricKind::Counter, name, value as f64, attrs)
            },
        )
        .param_names(&["name", "value", "attrs"])
        .defaults(&[("value", 1i64.into_value()), no_attrs()])
        .allowed_values("name")
        .allowed_keys("attrs", "name");
        for kind in [(MetricKind::Histogram), (MetricKind::Gauge)] {
            reg.effect(
                kind.command(),
                move |ctx: &mut Ctx<Metrics>,
                      name: String,
                      value: f64,
                      attrs: YomiMap<String, Attr>| {
                    if !value.is_finite() {
                        return Err(CommandError::with_code(
                            "metrics.not_finite",
                            [("name", name.into())],
                        ));
                    }
                    record(ctx, kind, name, value, attrs)
                },
            )
            .param_names(&["name", "value", "attrs"])
            .defaults(&[no_attrs()])
            .allowed_values("name")
            .allowed_keys("attrs", "name");
        }
    }
}

fn record(
    ctx: &mut Ctx<Metrics>,
    kind: MetricKind,
    name: String,
    value: f64,
    attrs: YomiMap<String, Attr>,
) -> Result<(), CommandError> {
    if attrs.0.iter().any(|(k, _)| k.is_empty()) {
        return Err(CommandError::with_code(
            "metrics.empty_key",
            [("command", kind.command().into())],
        ));
    }
    let cues = ctx.cues_mut();
    if cues.measurements.len() == MAX_MEASUREMENTS {
        cues.measurements.remove(0);
        cues.dropped += 1;
    }
    cues.measurements.push(Measurement {
        kind,
        name,
        value,
        attrs: attrs.0,
    });
    Ok(())
}
