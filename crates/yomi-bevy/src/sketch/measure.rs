//! Measures text for `gfx::measure` with the fonts of [`SketchPlugin`](super::SketchPlugin), laid out the way Bevy lays
//! out `Text2d`.

use parley::fontique::{Blob, FontInfoOverride};
use parley::style::OverflowWrap;
use parley::{FontContext, FontFamily, FontFamilyName, LayoutContext, LineHeight, StyleProperty};
use std::collections::HashSet;
use std::sync::Mutex;
use yomi_sketch::gfx::{MeasureText, Size, TextQuery};

const DEFAULT_FAMILY: &str = "yomi-sketch:default";

fn family_of(name: &str) -> String {
    format!("yomi-sketch:{name}")
}

/// Measures text with font data: the default font, and fonts by name. A name it does not have is measured with the
/// default font; without a default font, such text is not measured (it is estimated).
pub struct FontMeasure {
    cx: Mutex<(FontContext, LayoutContext<()>)>,
    named: HashSet<String>,
    default: bool,
}

impl FontMeasure {
    /// A measurer with the bytes of the default font and of the named fonts.
    pub fn new<'a>(
        default: Option<Vec<u8>>,
        named: impl IntoIterator<Item = (&'a str, Vec<u8>)>,
    ) -> FontMeasure {
        let mut fcx = FontContext::new();
        let mut register = |family: &str, bytes: Vec<u8>| {
            fcx.collection.register_fonts(
                Blob::from(bytes),
                Some(FontInfoOverride {
                    family_name: Some(family),
                    ..Default::default()
                }),
            );
        };
        let has_default = default.is_some();
        if let Some(bytes) = default {
            register(DEFAULT_FAMILY, bytes);
        }
        let mut names = HashSet::new();
        for (name, bytes) in named {
            register(&family_of(name), bytes);
            names.insert(name.to_string());
        }
        FontMeasure {
            cx: Mutex::new((fcx, LayoutContext::new())),
            named: names,
            default: has_default,
        }
    }
}

impl MeasureText for FontMeasure {
    fn measure(&self, q: &TextQuery<'_>) -> Option<Size> {
        let family = match q.font {
            Some(name) if self.named.contains(name) => family_of(name),
            _ if self.default => DEFAULT_FAMILY.to_string(),
            _ => return None,
        };
        let mut guard = self.cx.lock().ok()?;
        let (fcx, lcx) = &mut *guard;
        let mut builder = lcx.ranged_builder(fcx, q.s, 1.0, true);
        builder.push_default(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
        builder.push_default(StyleProperty::FontFamily(FontFamily::Single(
            FontFamilyName::Named(family.as_str().into()),
        )));
        builder.push_default(StyleProperty::FontSize(q.size as f32));
        builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
            q.line_height as f32,
        )));
        let mut layout = builder.build(q.s);
        layout.break_all_lines(q.max_width.map(|w| w as f32));
        let (w, h) = (layout.full_width(), layout.height());
        if !(w.is_finite() && h.is_finite()) {
            return None;
        }
        Some(Size {
            w: w.ceil() as f64,
            h: h.ceil() as f64,
        })
    }
}
