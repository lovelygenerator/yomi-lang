//! Themes as design tokens (feature `tokens`).
#![cfg(feature = "tokens")]

use yomi_sketch::gfx::Color;
use yomi_ui::tokens::{from_dtcg, to_css, to_dtcg};
use yomi_ui::{PartState, Theme};

// @spec: pkg-ui.rust.feature-tokens
#[test]
fn a_document_gives_the_same_roles_back() {
    for theme in [Theme::dark(), Theme::light()] {
        let mut roles = theme.roles().clone();
        roles.font = Some("Noto Sans JP".into());
        let base = Theme::dark().roles().clone();
        assert_eq!(from_dtcg(&to_dtcg(&roles), &base).unwrap(), roles);
    }
}

#[test]
fn a_document_of_a_design_tool_is_read() {
    let base = Theme::dark().roles().clone();
    let doc = r#"{
        "base": {
            "sky": { "$type": "color", "$value": { "colorSpace": "srgb", "components": [0, 0.5, 1] } },
            "main": { "$type": "color", "$value": "{base.sky}" }
        },
        "role": {
            "primary": { "$value": "{base.main}" },
            "danger": { "$value": { "colorSpace": "oklch", "components": [1, 0, 0] } },
            "pad": { "$value": { "value": 1.5, "unit": "rem" } },
            "font": { "$value": ["Noto Sans JP", "sans-serif"] }
        }
    }"#;
    let roles = from_dtcg(doc, &base).unwrap();
    assert_eq!(roles.primary, Color::rgb(0.0, 0.5, 1.0));
    assert!(roles.danger.luminance() > 0.99);
    assert_eq!(roles.pad, 24.0);
    assert_eq!(roles.font.as_deref(), Some("Noto Sans JP"));
    assert_eq!(roles.surface, base.surface);
    let look = Theme::from_roles(roles).style("primary", PartState::Normal);
    assert_eq!(look.unwrap().fill, Some(Color::rgb(0.0, 0.5, 1.0)));
}

#[test]
fn a_mistake_is_told_with_its_token() {
    let base = Theme::dark().roles().clone();
    for (doc, path) in [
        ("nothing", ""),
        (
            r#"{"role": {"pad": {"$value": {"value": "a"}}}}"#,
            "role.pad",
        ),
        (
            r#"{"role": {"primary": {"$value": "{role.none}"}}}"#,
            "role.primary",
        ),
        (
            r#"{"role": {"primary": {"$value": "{role.primary}"}}}"#,
            "role.primary",
        ),
    ] {
        assert_eq!(from_dtcg(doc, &base).unwrap_err().path, path, "{doc}");
    }
}

#[test]
fn css_has_a_variable_for_each_role() {
    let css = to_css(Theme::light().roles(), ":root");
    assert!(css.starts_with(":root {\n  --yomi-surface: #"), "{css}");
    assert!(
        css.contains("--yomi-on-surface: #") && css.contains("px;"),
        "{css}"
    );
}
