//! The colors of a drawing: the names a chart's palette and classes use, the light and dark themes (made from the
//! roles of [`crate::ui_colors`]), and the CSS that the SVG carries.

use std::fmt::Write as _;

use crate::model::{Class, Theme, Warning};
use crate::ui_colors;

/// A color of the drawing: its name in palettes and classes, the CSS variable a page can set (`--diagram-…`), the
/// role it follows (`--yomi-…`), and the colors of the light and the dark theme when it follows no role.
struct Slot {
    name: &'static str,
    role: Option<&'static str>,
    light: &'static str,
    dark: &'static str,
}

const fn slot(name: &'static str, role: &'static str) -> Slot {
    Slot {
        name,
        role: Some(role),
        light: "",
        dark: "",
    }
}

const fn fixed(name: &'static str, light: &'static str, dark: &'static str) -> Slot {
    Slot {
        name,
        role: None,
        light,
        dark,
    }
}

/// The colors, in the order of [`palette_names`].
const SLOTS: [Slot; 19] = [
    slot("bg", "surface"),
    slot("text", "on_surface"),
    slot("text_muted", "on_surface_muted"),
    slot("node", "surface_raised"),
    slot("node_stroke", "outline_strong"),
    slot("edge", "on_surface_muted"),
    slot("group_0", "surface_sunken"),
    slot("group_1", "surface"),
    slot("group_2", "surface_control"),
    slot("group_stroke", "outline"),
    slot("group_text", "on_surface_muted"),
    slot("start", "primary_soft"),
    slot("start_stroke", "primary"),
    slot("muted", "surface"),
    slot("muted_stroke", "outline"),
    fixed("error", "#fce8e6", "#3d1414"),
    slot("error_stroke", "danger"),
    slot("accent", "primary"),
    fixed("mark", "#ffe680", "#6b5800"),
];

/// The names of the colors that a chart's palette (`Chart::palette`) and its classes (`Class::fill` and the others)
/// can name: `bg` (the background), `text`, `text_muted`, `node` and `node_stroke` (a node's fill and outline),
/// `edge`, `group_0` to `group_2` (the fills of groups by depth), `group_stroke`, `group_text`, `start` and
/// `start_stroke` (a start node), `muted` and `muted_stroke`, `error` and `error_stroke`, `accent` and `mark` (the
/// highlight of `==marked==` text).
pub fn palette_names() -> impl Iterator<Item = &'static str> {
    SLOTS.iter().map(|s| s.name)
}

/// The color `slot` has in the theme (light or dark), without the CSS variables.
fn theme_color(slot: &Slot, dark: bool) -> &'static str {
    match slot.role {
        Some(role) => {
            let table = if dark {
                &ui_colors::DARK
            } else {
                &ui_colors::LIGHT
            };
            table
                .iter()
                .find(|(n, _)| *n == role)
                .map_or("#000000", |(_, c)| c)
        }
        None if dark => slot.dark,
        None => slot.light,
    }
}

/// The color of the theme named `name` (one of [`palette_names`]) in the light or the dark theme.
pub fn theme_color_of(name: &str, dark: bool) -> Option<&'static str> {
    SLOTS
        .iter()
        .find(|s| s.name == name)
        .map(|s| theme_color(s, dark))
}

/// Whether `c` is a color written as `#rgb`, `#rrggbb` or `#rrggbbaa`.
fn is_hex(c: &str) -> bool {
    c.strip_prefix('#')
        .is_some_and(|h| matches!(h.len(), 3 | 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The CSS color names that can be written (with `transparent`).
pub(crate) const CSS_COLORS: [(&str, &str); 27] = [
    ("black", "#000000"),
    ("silver", "#c0c0c0"),
    ("gray", "#808080"),
    ("grey", "#808080"),
    ("white", "#ffffff"),
    ("maroon", "#800000"),
    ("red", "#ff0000"),
    ("purple", "#800080"),
    ("fuchsia", "#ff00ff"),
    ("green", "#008000"),
    ("lime", "#00ff00"),
    ("olive", "#808000"),
    ("yellow", "#ffff00"),
    ("navy", "#000080"),
    ("blue", "#0000ff"),
    ("teal", "#008080"),
    ("aqua", "#00ffff"),
    ("orange", "#ffa500"),
    ("pink", "#ffc0cb"),
    ("lightblue", "#add8e6"),
    ("lightgreen", "#90ee90"),
    ("lightgray", "#d3d3d3"),
    ("lightgrey", "#d3d3d3"),
    ("lightyellow", "#ffffe0"),
    ("aliceblue", "#f0f8ff"),
    ("beige", "#f5f5dc"),
    ("lavender", "#e6e6fa"),
];

/// A color written as CSS (`rgb(r, g, b)`, `rgba(r, g, b, a)`, a name of [`CSS_COLORS`] or `transparent`) as
/// `#rrggbb` or `#rrggbbaa`.
pub(crate) fn css_color(c: &str) -> Option<String> {
    let c = c.trim();
    let lower = c.to_ascii_lowercase();
    if lower == "transparent" {
        return Some("#00000000".to_string());
    }
    if let Some((_, hex)) = CSS_COLORS.iter().find(|(n, _)| *n == lower) {
        return Some((*hex).to_string());
    }
    let (args, alpha) = if let Some(r) = lower.strip_prefix("rgba(") {
        (r.strip_suffix(')')?, true)
    } else {
        (lower.strip_prefix("rgb(")?.strip_suffix(')')?, false)
    };
    let parts: Vec<&str> = args.split(',').map(str::trim).collect();
    if parts.len() != if alpha { 4 } else { 3 } {
        return None;
    }
    let mut out = String::from("#");
    for p in &parts[..3] {
        let v: u8 = p.parse().ok()?;
        out.push_str(&format!("{v:02x}"));
    }
    if alpha {
        let a: f64 = parts[3].parse().ok()?;
        if !(0.0..=1.0).contains(&a) {
            return None;
        }
        out.push_str(&format!("{:02x}", (a * 255.0).round() as u8));
    }
    Some(out)
}

/// Whether `c` can be a color: written as `#…`, as CSS ([`css_color`]) or a theme color's name.
pub(crate) fn good_color(c: &str) -> bool {
    is_hex(c) || css_color(c).is_some() || SLOTS.iter().any(|s| s.name == c)
}

/// Whether `name` can be a class's name: letters, digits, `_` and `-`, not starting with a digit or `-`.
pub(crate) fn good_class_name(name: &str) -> bool {
    let mut cs = name.chars();
    cs.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && cs.all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

/// The palette with the entries that cannot be used left out (and reported).
pub(crate) fn checked_palette(
    palette: &[(String, String)],
    warnings: &mut Vec<Warning>,
) -> Vec<(String, String)> {
    palette
        .iter()
        .filter(|(name, color)| {
            let ok = SLOTS.iter().any(|s| s.name == name) && is_hex(color);
            if !ok {
                warnings.push(Warning::BadColor(name.clone(), color.clone()));
            }
            ok
        })
        .cloned()
        .collect()
}

/// A class with the colors that cannot be used emptied (and reported); `None` for a name that cannot be used.
pub(crate) fn checked_class(c: &Class, warnings: &mut Vec<Warning>) -> Option<Class> {
    if !good_class_name(&c.name) {
        warnings.push(Warning::BadClassName(c.name.clone()));
        return None;
    }
    let mut c = c.clone();
    for color in [&mut c.fill, &mut c.stroke, &mut c.text] {
        if !color.is_empty() && !good_color(color) {
            warnings.push(Warning::BadColor(c.name.clone(), color.clone()));
            color.clear();
        }
    }
    if !(c.width >= 0.0 && c.width.is_finite()) {
        c.width = 0.0;
    }
    Some(c)
}

/// How the SVG gives its colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Colors {
    /// CSS variables that a page can set: a color `x` is `var(--diagram-x, var(--yomi-role, #theme))`, so a drawing in
    /// a page that has the CSS of a theme of the package `ui` (`yomi_ui::tokens::to_css`) takes its roles.
    #[default]
    Vars,
    /// The colors themselves (for renderers without CSS variables, such as the PNG renderer). [`Theme::Auto`] is the
    /// light theme.
    Plain,
}

/// The CSS value of the color named `name` in `theme` (a palette entry wins), as `mode` gives colors.
pub(crate) fn color_value(
    name: &str,
    dark: bool,
    palette: &[(String, String)],
    mode: Colors,
) -> String {
    let Some(slot) = SLOTS.iter().find(|s| s.name == name) else {
        return name.to_string();
    };
    if let Some((_, c)) = palette.iter().find(|(n, _)| n == name) {
        return c.clone();
    }
    match mode {
        Colors::Plain => theme_color(slot, dark).to_string(),
        Colors::Vars => format!("var(--d-{})", name.replace('_', "-")),
    }
}

/// A class's color as CSS: a theme color by name, or the color written.
pub(crate) fn class_color(
    c: &str,
    dark: bool,
    palette: &[(String, String)],
    mode: Colors,
) -> String {
    if is_hex(c) {
        c.to_string()
    } else if let Some(hex) = css_color(c) {
        hex
    } else {
        color_value(c, dark, palette, mode)
    }
}

/// The declarations of the variables `--d-…` that the rules read, for one theme: each is the page's `--diagram-…`,
/// else the role's `--yomi-…`, else the theme's color.
fn var_decls(dark: bool) -> String {
    let mut s = String::new();
    for slot in &SLOTS {
        let css = slot.name.replace('_', "-");
        let color = theme_color(slot, dark);
        let fallback = match slot.role {
            Some(role) => format!("var(--yomi-{}, {color})", role.replace('_', "-")),
            None => color.to_string(),
        };
        let _ = write!(s, "--d-{css}: var(--diagram-{css}, {fallback}); ");
    }
    s.trim_end().to_string()
}

/// The CSS rules that give the themes their variables (`svg.theme-light`, `svg.theme-dark`, `svg.theme-auto` with a
/// media query), for [`Colors::Vars`].
pub(crate) fn theme_rules(theme: Theme) -> String {
    match theme {
        Theme::Light => format!(".yomi-diagram.theme-light {{ {} }}\n", var_decls(false)),
        Theme::Dark => format!(".yomi-diagram.theme-dark {{ {} }}\n", var_decls(true)),
        Theme::Auto => format!(
            ".yomi-diagram.theme-auto {{ {} }}\n@media (prefers-color-scheme: dark) {{ .yomi-diagram.theme-auto {{ {} }} }}\n",
            var_decls(false),
            var_decls(true)
        ),
    }
}

/// The class of the theme on the root of the SVG.
pub(crate) fn theme_class(theme: Theme) -> &'static str {
    match theme {
        Theme::Light => "theme-light",
        Theme::Dark => "theme-dark",
        Theme::Auto => "theme-auto",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_colors_become_hex() {
        assert_eq!(css_color("rgb(255, 240, 200)").as_deref(), Some("#fff0c8"));
        assert_eq!(css_color("rgba(0,0,0,0.5)").as_deref(), Some("#00000080"));
        assert_eq!(css_color("LightBlue").as_deref(), Some("#add8e6"));
        assert_eq!(css_color("transparent").as_deref(), Some("#00000000"));
        for bad in ["rgb(256,0,0)", "rgb(1,2)", "rgba(1,2,3,2)", "nocolor"] {
            assert_eq!(css_color(bad), None, "{bad}");
        }
        assert!(good_color("accent") && good_color("#abc") && !good_color("rgb(x)"));
    }

    #[test]
    fn colors_follow_the_roles_of_yomi_ui() {
        assert_eq!(theme_color_of("bg", false), Some("#f8f8f9"));
        assert_eq!(theme_color_of("bg", true), Some("#14161a"));
        assert_eq!(theme_color_of("mark", false), Some("#ffe680"));
        assert_eq!(theme_color_of("nothing", false), None);
        let rules = theme_rules(Theme::Auto);
        assert!(rules.contains("--d-bg: var(--diagram-bg, var(--yomi-surface, #f8f8f9));"));
        assert!(rules.contains("@media (prefers-color-scheme: dark)"));
        assert!(rules.contains("--d-bg: var(--diagram-bg, var(--yomi-surface, #14161a));"));
    }

    #[test]
    fn names_and_colors_are_checked() {
        assert!(good_class_name("warn"));
        assert!(good_class_name("注意_1"));
        assert!(!good_class_name("1st"));
        assert!(!good_class_name("a b"));
        assert!(!good_class_name("x;}"));
        let mut w = Vec::new();
        let c = checked_class(
            &Class {
                name: "warn".into(),
                fill: "#f96".into(),
                stroke: "accent".into(),
                text: "red; }".into(),
                width: 2.0,
                dash: false,
            },
            &mut w,
        )
        .unwrap();
        assert_eq!(
            (c.fill.as_str(), c.stroke.as_str(), c.text.as_str()),
            ("#f96", "accent", "")
        );
        assert_eq!(w, vec![Warning::BadColor("warn".into(), "red; }".into())]);
        let p = checked_palette(
            &[("bg".into(), "#000".into()), ("bg".into(), "url(x)".into())],
            &mut w,
        );
        assert_eq!(p.len(), 1);
    }
}
