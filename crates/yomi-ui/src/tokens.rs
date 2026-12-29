//! The roles of a theme as design tokens: JSON of the Design Tokens Community Group (DTCG, 2025.10) to share with design
//! tools, and CSS variables for web pages that look like the game.

use std::fmt;

use serde_json::{Map, Value, json};
use yomi_sketch::gfx::Color;

use crate::theme::Roles;

/// Why a token could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenError {
    /// The path of the token (`"role.surface"`), or an empty text for the whole document.
    pub path: String,
    /// What is wrong.
    pub reason: String,
}

impl fmt::Display for TokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            f.write_str(&self.reason)
        } else {
            write!(f, "{}: {}", self.path, self.reason)
        }
    }
}

impl std::error::Error for TokenError {}

/// A field of the roles, by the type of its token.
enum Slot<'a> {
    Color(&'a mut Color),
    Number(&'a mut f64),
    Pixels(&'a mut f64),
    Font(&'a mut Option<String>),
}

/// The tokens in the order of the fields.
fn slots(r: &mut Roles) -> Vec<(&'static str, Slot<'_>)> {
    vec![
        ("surface", Slot::Color(&mut r.surface)),
        ("surface_raised", Slot::Color(&mut r.surface_raised)),
        ("surface_control", Slot::Color(&mut r.surface_control)),
        ("surface_sunken", Slot::Color(&mut r.surface_sunken)),
        ("on_surface", Slot::Color(&mut r.on_surface)),
        ("on_surface_muted", Slot::Color(&mut r.on_surface_muted)),
        ("outline", Slot::Color(&mut r.outline)),
        ("outline_strong", Slot::Color(&mut r.outline_strong)),
        ("primary", Slot::Color(&mut r.primary)),
        ("on_primary", Slot::Color(&mut r.on_primary)),
        ("primary_soft", Slot::Color(&mut r.primary_soft)),
        ("danger", Slot::Color(&mut r.danger)),
        ("on_danger", Slot::Color(&mut r.on_danger)),
        ("focus", Slot::Color(&mut r.focus)),
        ("scrim", Slot::Color(&mut r.scrim)),
        ("hover", Slot::Number(&mut r.hover)),
        ("pressed", Slot::Number(&mut r.pressed)),
        ("disabled", Slot::Number(&mut r.disabled)),
        ("pad_small", Slot::Pixels(&mut r.pad_small)),
        ("pad", Slot::Pixels(&mut r.pad)),
        ("line", Slot::Pixels(&mut r.line)),
        ("text", Slot::Pixels(&mut r.text)),
        ("text_title", Slot::Pixels(&mut r.text_title)),
        ("text_small", Slot::Pixels(&mut r.text_small)),
        ("font", Slot::Font(&mut r.font)),
    ]
}

/// `#rrggbb`, or `#rrggbbaa` when it is not opaque.
fn hex(c: Color) -> String {
    let code = c.to_hex();
    let code = if c.a >= 1.0 { &code[..7] } else { &code[..] };
    code.to_string()
}

/// The roles as a DTCG document, in the group `role`. The font is left out when it is the host's own.
pub fn to_dtcg(roles: &Roles) -> String {
    let mut roles = roles.clone();
    let mut group = Map::new();
    for (name, slot) in slots(&mut roles) {
        let (kind, value) = match slot {
            Slot::Color(c) => {
                let mut v = json!({
                    "colorSpace": "srgb",
                    "components": [c.r, c.g, c.b],
                    "hex": &c.to_hex()[..7],
                });
                if c.a < 1.0 {
                    v["alpha"] = json!(c.a);
                }
                ("color", v)
            }
            Slot::Number(n) => ("number", json!(*n)),
            Slot::Pixels(n) => ("dimension", json!({ "value": *n, "unit": "px" })),
            Slot::Font(Some(name)) => ("fontFamily", json!(name)),
            Slot::Font(None) => continue,
        };
        group.insert(name.into(), json!({ "$type": kind, "$value": value }));
    }
    let doc = json!({ "role": group });
    serde_json::to_string_pretty(&doc).expect("a tree of JSON values") + "\n"
}

/// The roles of a DTCG document as [`to_dtcg`] writes it. A token can be a reference to another one of the document
/// (`"{base.gray}"`), a color in `srgb` or `oklch`, and a dimension in `px` or `rem`. What the document leaves out stays as in
/// `base`.
pub fn from_dtcg(text: &str, base: &Roles) -> Result<Roles, TokenError> {
    let doc: Value = serde_json::from_str(text).map_err(|e| error("", &e.to_string()))?;
    let mut roles = base.clone();
    for (name, slot) in slots(&mut roles) {
        let path = format!("role.{name}");
        let Some(value) = resolved(&doc, &path)? else {
            continue;
        };
        let number = |v: &Value| {
            v.as_f64()
                .ok_or_else(|| error(&path, "the value is not a number"))
        };
        match slot {
            Slot::Color(c) => *c = color(value, &path)?,
            Slot::Number(n) => *n = number(value)?,
            Slot::Pixels(n) => {
                let unit = match value["unit"].as_str() {
                    Some("px") | None => 1.0,
                    Some("rem") => 16.0,
                    Some(other) => {
                        return Err(error(&path, &format!("the unit {other} is not read")));
                    }
                };
                *n = number(&value["value"])? * unit;
            }
            Slot::Font(f) => {
                let first = value.as_array().and_then(|names| names.first());
                let name = first.unwrap_or(value).as_str();
                let name =
                    name.ok_or_else(|| error(&path, "the value is not the name of a font"))?;
                *f = Some(name.to_string());
            }
        }
    }
    Ok(roles)
}

/// CSS variables (`--yomi-on-surface: #eeeef0;`) in a rule for `selector` (`":root"`).
pub fn to_css(roles: &Roles, selector: &str) -> String {
    let mut roles = roles.clone();
    let mut out = format!("{selector} {{\n");
    for (name, slot) in slots(&mut roles) {
        let value = match slot {
            Slot::Color(c) => hex(*c),
            Slot::Number(n) => n.to_string(),
            Slot::Pixels(n) => format!("{n}px"),
            Slot::Font(Some(name)) => format!("{}, system-ui, sans-serif", json!(name)),
            Slot::Font(None) => "system-ui, sans-serif".into(),
        };
        out.push_str(&format!("  --yomi-{}: {value};\n", name.replace('_', "-")));
    }
    out + "}\n"
}

fn error(path: &str, reason: &str) -> TokenError {
    TokenError {
        path: path.into(),
        reason: reason.into(),
    }
}

/// The value of a token, through its references. `None` for a token that is not in the document.
fn resolved<'a>(doc: &'a Value, path: &str) -> Result<Option<&'a Value>, TokenError> {
    let find = |path: &str| path.split('.').try_fold(doc, |v, name| v.get(name));
    let Some(mut value) = find(path).and_then(|t| t.get("$value")) else {
        return Ok(None);
    };
    let name_of = |v: &'a Value| v.as_str()?.strip_prefix('{')?.strip_suffix('}');
    // Longer than the references of any document that has no circle
    for _ in 0..32 {
        let Some(to) = name_of(value) else {
            return Ok(Some(value));
        };
        value = find(to)
            .and_then(|t| t.get("$value"))
            .ok_or_else(|| error(path, &format!("there is no token {to}")))?;
    }
    Err(error(path, "the references go around in a circle"))
}

fn color(v: &Value, path: &str) -> Result<Color, TokenError> {
    let alpha = v["alpha"].as_f64().unwrap_or(1.0);
    let part = |i: usize| v["components"][i].as_f64();
    let made = match v["colorSpace"].as_str() {
        Some("srgb") | None => match (part(0), part(1), part(2)) {
            (Some(r), Some(g), Some(b)) => Some(Color::rgb(r, g, b)),
            _ => v.as_str().or(v["hex"].as_str()).and_then(Color::from_hex),
        },
        Some("oklch") => match (part(0), part(1)) {
            // A gray has no hue (`"none"`)
            (Some(l), Some(chroma)) => Some(from_oklch(l, chroma, part(2).unwrap_or(0.0))),
            _ => None,
        },
        Some(other) => return Err(error(path, &format!("the color space {other} is not read"))),
    };
    let c = made.ok_or_else(|| error(path, "the value is not a color"))?;
    let unit = |v: f64| v.clamp(0.0, 1.0);
    Ok(Color {
        r: unit(c.r),
        g: unit(c.g),
        b: unit(c.b),
        a: unit(c.a * alpha),
    })
}

/// The hue is in degrees.
fn from_oklch(l: f64, chroma: f64, hue: f64) -> Color {
    let (a, b) = (
        chroma * hue.to_radians().cos(),
        chroma * hue.to_radians().sin(),
    );
    let cube = |v: f64| v * v * v;
    let x = cube(l + 0.3963377774 * a + 0.2158037573 * b);
    let y = cube(l - 0.1055613458 * a - 0.0638541728 * b);
    let z = cube(l - 0.0894841775 * a - 1.291485548 * b);
    let gamma = |v: f64| {
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    Color::rgb(
        gamma(4.0767416621 * x - 3.3077115913 * y + 0.2309699292 * z),
        gamma(-1.2684380046 * x + 2.6097574011 * y - 0.3413193965 * z),
        gamma(-0.0041960863 * x - 0.7034186147 * y + 1.707614701 * z),
    )
}
