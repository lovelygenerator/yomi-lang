//! Tests of `color` through scripts and from Rust.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};
use yomi_std::color::{Color, Gradient, Matrix, Palette, Space};

fn shown(expr: &str) -> Result<String, VmErrorKind> {
    let src = format!("use std::color\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n");
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().map_err(|e| e.kind)? {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => Ok(s.to_string()),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn c(expr: &str) -> String {
    shown(expr).unwrap()
}

fn code(expr: &str) -> String {
    match shown(expr) {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-color.srgb pkg-color.out-of-range
#[test]
fn colors_are_made_and_converted() {
    assert_eq!(c("color::hex(\"#FF8000\").to_hex()"), "#ff8000ff");
    assert_eq!(
        c("color::rgb255(0, 128, 255).to_rgba255()"),
        "[0, 128, 255, 255]"
    );
    assert_eq!(c("color::WHITE.with_alpha(0.5).to_hex()"), "#ffffff80");
    assert_eq!(c("color::hsv(2.0, 1.0, 1.0).to_hex()").len(), 9);
    assert_eq!(code("color::rgb(1.5, 0.0, 0.0)"), "color.out_of_range");
    assert_eq!(code("color::hex(\"#12\")"), "color.invalid_hex");
}

// @spec: pkg-color.lerp pkg-color.space
#[test]
fn colors_lerp_and_mix_in_spaces() {
    assert_eq!(
        c("color::BLACK.lerp(color::WHITE, 0.5).to_hex()"),
        "#808080ff"
    );
    assert_eq!(
        c("color::BLACK.lerp(color::WHITE, 2.0).to_hex()"),
        "#ffffffff"
    );
    assert_eq!(
        c("color::mix(color::BLACK, color::WHITE, 0.5, space: color::Space::LinearSrgb).to_hex()"),
        "#bcbcbcff"
    );
}

// @spec: pkg-color.matrix-mul
#[test]
fn matrices_compose_and_apply() {
    assert_eq!(
        c("color::grayscale().apply(color::rgb(1.0, 0.0, 0.0)).to_hex()"),
        "#363636ff"
    );
    assert_eq!(
        c("color::invert().apply(color::rgb(1.0, 0.25, 0.0)).to_hex()"),
        "#00bfffff"
    );
    assert_eq!(
        c("(color::invert() * color::invert()).apply(color::rgb(0.2, 0.4, 0.6)).to_hex()"),
        color_hex(0.2, 0.4, 0.6)
    );
    assert_eq!(
        c("color::identity().lerp(color::brightness(0.0), 0.5).apply(color::WHITE).to_hex()"),
        "#808080ff"
    );
    assert_eq!(code("color::sepia(amount: 2.0)"), "color.out_of_range");
}

fn color_hex(r: f64, g: f64, b: f64) -> String {
    Color::rgb(r, g, b).to_hex()
}

#[test]
fn palettes_gradients_and_schemes() {
    let pal = "color::palette([(\"hero\", color::rgb(1.0, 0.0, 0.0)), (\"sea\", color::rgb(0.0, 0.0, 1.0))])";
    assert_eq!(
        c(&format!("{pal}.get(\"sea\").map(|x| x.to_hex())")),
        "Some(#0000ffff)"
    );
    assert_eq!(
        c(&format!("{pal}.nearest(color::rgb(0.9, 0.2, 0.1))")),
        "Some(0)"
    );
    assert_eq!(c(&format!("{pal}.len()")), "2");
    assert_eq!(
        code("color::palette([(\"a\", color::WHITE), (\"a\", color::BLACK)])"),
        "color.duplicate_name"
    );
    let grad = "color::gradient([(0.0, color::BLACK), (1.0, color::WHITE)])";
    assert_eq!(c(&format!("{grad}.sample(0.5).to_hex()")), "#808080ff");
    assert_eq!(c(&format!("{grad}.sample(-1.0).to_hex()")), "#000000ff");
    assert_eq!(c(&format!("{grad}.ramp(3).len()")), "3");
    assert_eq!(
        code("color::gradient([(1.0, color::BLACK), (0.0, color::WHITE)])"),
        "color.unordered_stops"
    );
    assert_eq!(
        c("color::complementary(color::rgb(1.0, 0.0, 0.0)).map(|x| x.to_hex())"),
        "[#ff0000ff, #00ffffff]"
    );
    assert_eq!(c("color::triadic(color::rgb(1.0, 0.0, 0.0)).len()"), "3");
    assert_eq!(
        c("color::shades(color::WHITE, 2).map(|x| x.to_hex())")
            .matches('#')
            .count(),
        2
    );
    assert_eq!(code("color::tints(color::WHITE, 0)"), "color.bad_count");
    for n in ["1048577", "9223372036854775807"] {
        for call in [
            format!("color::tints(color::WHITE, {n})"),
            format!("color::shades(color::WHITE, {n})"),
            format!(
                "color::ramp(color::gradient([(0.0, color::BLACK), (1.0, color::WHITE)]), {n})"
            ),
        ] {
            assert_eq!(code(&call), "color.bad_count", "{call}");
        }
    }
}

// @spec: pkg-color.rust.types pkg-color.rust.opaque
#[test]
fn rust_values_work_without_a_vm_and_round_trip_through_serde() {
    let g = Gradient::new(vec![(0.0, Color::BLACK), (1.0, Color::WHITE)], Space::Oklab).unwrap();
    let json = serde_json::to_string(&g).unwrap();
    assert_eq!(serde_json::from_str::<Gradient>(&json).unwrap(), g);
    let mid = g.sample(0.5);
    assert!(mid.r > 0.35 && mid.r < 0.4, "{mid:?}");
    let m = Matrix::sepia(1.0) * Matrix::IDENTITY;
    assert_eq!(m, Matrix::sepia(1.0));
    let p = Palette::new(vec![("a".into(), Color::BLACK), ("b".into(), Color::WHITE)]).unwrap();
    assert_eq!(p.get("a"), Some(Color::BLACK));
    assert_eq!(p["b"], Color::WHITE);
    assert_eq!(p[0], Color::BLACK);
    assert!(Palette::new(vec![("a".into(), Color::BLACK), ("a".into(), Color::WHITE)]).is_err());
    assert!(
        serde_json::from_str::<Palette>(
            r#"[["a",{"r":0,"g":0,"b":0,"a":1}],["a",{"r":0,"g":0,"b":0,"a":1}]]"#
        )
        .is_err()
    );
    assert!(serde_json::from_str::<Gradient>(r#"{"stops":[],"space":"Srgb"}"#).is_err());
    let names: Vec<String> = p.into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["a", "b"]);
}

// @spec: pkg-color.private-fields
#[test]
fn palettes_and_gradients_hide_their_contents_and_iterate() {
    let p = "color::palette([(\"赤\", color::rgb(1.0, 0.0, 0.0)), (\"青\", color::rgb(0.0, 0.0, 1.0))])";
    assert_eq!(c(&format!("{p}.iter().map(|e| e.0).collect()")), "[赤, 青]");
    assert_eq!(c(p), "Palette { .. }");
    let g = "color::gradient([(0.0, color::BLACK), (1.0, color::WHITE)], color::Space::Oklab)";
    assert_eq!(c(&format!("{g}.iter().count()")), "2");
    assert_eq!(c(&format!("{g}.space()")), "Space::Oklab");
}

// @spec: pkg-color.matrix-out-of-range
#[test]
fn rgba255_hsv_matrices_and_harmony_functions() {
    assert_eq!(
        c("color::to_hex(color::rgba255(255, 0, 128, 64))"),
        "#ff008040"
    );
    assert_eq!(code("color::rgba255(256, 0, 0, 255)"), "color.out_of_range");
    assert_eq!(
        c("color::to_hsv(color::rgb(1.0, 0.0, 0.0))"),
        "(0.0, 1.0, 1.0)"
    );
    assert_eq!(
        c("color::to_hex(color::saturate(0.0).apply(color::rgb(1.0, 0.0, 0.0)))"),
        c("color::to_hex(color::grayscale().apply(color::rgb(1.0, 0.0, 0.0)))")
    );
    assert_eq!(code("color::saturate(-0.1)"), "color.out_of_range");
    assert_eq!(code("color::contrast(-1.0)"), "color.out_of_range");
    assert_eq!(
        c("color::to_hex(color::contrast(1.0).apply(color::rgb(0.2, 0.4, 0.6)))"),
        c("color::to_hex(color::rgb(0.2, 0.4, 0.6))")
    );
    assert_eq!(
        c("color::to_hex(color::hue_rotate(0.0).apply(color::rgb(1.0, 0.0, 0.0)))"),
        "#ff0000ff"
    );
    assert_eq!(
        c("color::to_hex(color::rotate_hue(color::rgb(1.0, 0.0, 0.0), 0.0))"),
        "#ff0000ff"
    );
    assert_eq!(
        c("color::analogous(color::rgb(1.0, 0.0, 0.0), 0.5).len()"),
        "3"
    );
    assert_eq!(
        c("color::split_complementary(color::rgb(1.0, 0.0, 0.0), 0.5).len()"),
        "3"
    );
    assert_eq!(c("color::tetradic(color::rgb(1.0, 0.0, 0.0)).len()"), "4");
}

// @spec: pkg-color.radians pkg-color.constants
#[test]
fn hues_are_radians_and_the_constants_are_white_black_and_transparent() {
    assert_eq!(
        c("color::hsv(2.0943951023931953, 1.0, 1.0).to_hex()"),
        "#00ff00ff"
    );
    assert_eq!(
        c("color::hsv(3.141592653589793, 1.0, 1.0).to_hex()"),
        "#00ffffff"
    );
    assert_eq!(c("color::WHITE == color::rgb(1.0, 1.0, 1.0)"), "true");
    assert_eq!(c("color::BLACK == color::rgb(0.0, 0.0, 0.0)"), "true");
    assert_eq!(
        c("color::TRANSPARENT == color::rgba(0.0, 0.0, 0.0, 0.0)"),
        "true"
    );
}

// @spec: pkg-color.matrix-values
#[test]
fn the_filters_have_the_values_of_the_w3c_filters() {
    let red = |m: &str| {
        c(&format!(
            "color::{m}.apply(color::rgb(1.0, 0.0, 0.0)).to_hex()"
        ))
    };
    let white = |m: &str| c(&format!("color::{m}.apply(color::WHITE).to_hex()"));
    assert_eq!(red("grayscale(1.0)"), "#363636ff");
    assert_eq!(red("sepia(1.0)"), "#645945ff");
    assert_eq!(white("sepia(1.0)"), "#ffffefff");
    assert_eq!(red("saturate(0.0)"), "#363636ff");
    assert_eq!(red("hue_rotate(3.141592653589793)"), "#006d6dff");
    assert_eq!(red("invert(1.0)"), "#00ffffff");
    assert_eq!(white("brightness(0.5)"), "#808080ff");
    assert_eq!(red("contrast(0.0)"), "#808080ff");
    assert_eq!(white("opacity(0.5)"), "#ffffff80");
}

// @spec: pkg-color.deterministic
#[test]
fn float_results_of_the_color_spaces_are_pinned() {
    assert_eq!(
        c(
            "color::mix(color::rgb(0.9, 0.2, 0.1), color::rgb(0.1, 0.3, 0.8), 0.3, space: color::Space::Oklab)"
        ),
        "Color { r: 0.6938960927874477, g: 0.3235605140404047, b: 0.4040092393066146, a: 1.0 }"
    );
    assert_eq!(
        c(
            "color::mix(color::rgb(0.9, 0.2, 0.1), color::rgb(0.1, 0.3, 0.8), 0.3, space: color::Space::LinearSrgb)"
        ),
        "Color { r: 0.7699836812529305, g: 0.23518385364801092, b: 0.4709884276643505, a: 1.0 }"
    );
}

// @spec: pkg-color.rust.lerp
#[test]
fn rust_colors_and_matrices_are_lerped_like_the_scripts() {
    use yomi_std::tween::Lerp;
    assert_eq!(Color::BLACK.lerp(&Color::WHITE, 0.5).to_hex(), "#808080ff");
    let half = Matrix::IDENTITY.lerp(&Matrix::brightness(0.0), 0.5);
    assert_eq!(half.apply(Color::WHITE).to_hex(), "#808080ff");
}
