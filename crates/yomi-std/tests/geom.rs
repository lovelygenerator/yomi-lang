//! Tests of `geom` and the rectangles of `spatial` through scripts.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};

fn shown(uses: &str, expr: &str) -> Result<String, VmErrorKind> {
    let src = format!(
        "{uses}\nfn v(x: float, y: float) -> geom::Vec2 {{\n    return geom::Vec2 {{ x: x, y: y }}\n}}\nfn r(x: float, y: float, w: float, h: float) -> geom::Rect {{\n    return geom::Rect {{ x: x, y: y, w: w, h: h }}\n}}\nlabel start {{\n    @ui::show({expr})\n}}\n"
    );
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

fn g(expr: &str) -> String {
    shown("use std::geom", &format!("\"${{{expr}}}\"")).unwrap()
}

fn s(expr: &str) -> Result<String, VmErrorKind> {
    shown(
        "use std::geom\nuse std::spatial",
        &format!("\"${{{expr}}}\""),
    )
}

fn code(r: Result<String, VmErrorKind>) -> String {
    match r {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-geom.vec2-lerp
#[test]
fn vectors() {
    assert_eq!(
        g("(v(1.0, 2.0) + v(3.0, 4.0) - v(1.0, 1.0)) * 2"),
        "Vec2 { x: 6.0, y: 10.0 }"
    );
    assert_eq!(g("-(0.5 * v(2.0, -4.0)) / 2"), "Vec2 { x: -0.5, y: 1.0 }");
    assert_eq!(
        shown("use std::geom", "\"${v(1.0, 1.0) / 0.0}\""),
        Err(VmErrorKind::DivisionByZero)
    );
    assert_eq!(g("geom::dot(v(1.0, 2.0), v(3.0, 4.0))"), "11.0");
    assert_eq!(g("geom::cross(v(1.0, 0.0), v(0.0, 1.0))"), "1.0");
    assert_eq!(g("geom::len(v(3.0, 4.0))"), "5.0");
    assert_eq!(g("geom::dist(v(1.0, 1.0), v(4.0, 5.0))"), "5.0");
    assert_eq!(g("v(0.0, 5.0).normalize()"), "Vec2 { x: 0.0, y: 1.0 }");
    assert_eq!(g("v(0.0, 0.0).normalize()"), "Vec2 { x: 0.0, y: 0.0 }");
    assert_eq!(
        g("v(-1.6e308, 1.2e308).normalize()"),
        "Vec2 { x: -0.7999999999999999, y: 0.6 }"
    );
    assert_eq!(
        g("v(0.0, 0.0).move_towards(v(1.6e308, 1.2e308), 10.0)"),
        "Vec2 { x: 7.999999999999999, y: 6.0 }"
    );
    assert_eq!(
        g("v(0.0, 0.0).lerp(v(10.0, -10.0), 0.25)"),
        "Vec2 { x: 2.5, y: -2.5 }"
    );
    assert_eq!(
        g("geom::angle(v(0.0, 2.0)) > 1.5707 && geom::angle(v(0.0, 2.0)) < 1.5709"),
        "true"
    );
    assert_eq!(g("geom::angle(v(0.0, 0.0))"), "0.0");
    assert_eq!(g("geom::rotate(v(1.0, 0.0), 3.141592653589793).x"), "-1.0");
}

// @spec: pkg-geom.rect
#[test]
fn rectangles() {
    assert_eq!(g("r(0.0, 0.0, 10.0, 10.0).contains(v(0.0, 9.5))"), "true");
    assert_eq!(g("r(0.0, 0.0, 10.0, 10.0).contains(v(10.0, 5.0))"), "false");
    assert_eq!(
        g("geom::intersects(r(0.0, 0.0, 10.0, 10.0), r(10.0, 0.0, 5.0, 5.0))"),
        "false"
    );
    assert_eq!(
        g("geom::intersects(r(0.0, 0.0, 10.0, 10.0), r(5.0, 5.0, 0.0, 5.0))"),
        "false"
    );
    assert_eq!(
        g("geom::intersection(r(0.0, 0.0, 10.0, 10.0), r(5.0, -5.0, 10.0, 10.0))"),
        "Some(Rect { x: 5.0, y: 0.0, w: 5.0, h: 5.0 })"
    );
    assert_eq!(
        g("geom::intersection(r(0.0, 0.0, 1.0, 1.0), r(2.0, 2.0, 1.0, 1.0))"),
        "None"
    );
    assert_eq!(
        g("geom::union(r(0.0, 0.0, 1.0, 1.0), r(4.0, 5.0, 0.0, 0.0))"),
        "Rect { x: 0.0, y: 0.0, w: 4.0, h: 5.0 }"
    );
    assert_eq!(
        g("r(2.0, 4.0, 6.0, 2.0).center()"),
        "Vec2 { x: 5.0, y: 5.0 }"
    );
    assert_eq!(
        code(s("r(0.0, 0.0, -1.0, 1.0).center()")),
        "geom.negative_size"
    );
}

// @spec: pkg-spatial.rect
#[test]
fn spatial_rectangles() {
    assert_eq!(
        s("spatial::in_rect([0, 5, 10, 9], [0, 5, 5, 10], 0, 0, 10, 10)").unwrap(),
        "[0, 1]"
    );
    assert_eq!(
        s("spatial::rect_overlaps([0, 5, 10, 20, 3], [0, 5, 0, 20, 3], [10, 10, 5, 5, 0], [10, 10, 5, 5, 4])").unwrap(),
        "[Pair { a: 0, b: 1 }]"
    );
    assert_eq!(
        code(s("spatial::in_rect([0], [0], 0, 0, -1, 1)")),
        "spatial.negative_size"
    );
    assert_eq!(
        code(s("spatial::rect_overlaps([0], [0], [1, 2], [1])")),
        "spatial.length_mismatch"
    );
}

// @spec: pkg-geom.lerp
#[test]
fn rects_lerp_and_angles_wrap() {
    assert_eq!(
        g("r(0.0, 0.0, 10.0, 10.0).lerp(r(10.0, 20.0, 30.0, 40.0), 0.5)"),
        "Rect { x: 5.0, y: 10.0, w: 20.0, h: 25.0 }"
    );
    assert_eq!(g("geom::wrap_angle(3.0 * float::PI)"), "3.141592653589793");
    assert_eq!(g("geom::wrap_angle(-float::PI)"), "3.141592653589793");
    // From 170° to -170° the short way passes 180°
    assert_eq!(
        g("geom::lerp_angle(170.0.to_radians(), (-170.0).to_radians(), 0.5).to_degrees().round()"),
        "180"
    );
}

// @spec: pkg-geom.affine-mul
#[test]
fn affine_transforms() {
    let m = "(geom::translation(v(10.0, 0.0)) * geom::scaling(v(2.0, 3.0)))";
    assert_eq!(
        g(&format!("{m}.apply(v(1.0, 1.0))")),
        "Vec2 { x: 12.0, y: 3.0 }"
    );
    assert_eq!(
        g(&format!("{m}.apply_vector(v(1.0, 1.0))")),
        "Vec2 { x: 2.0, y: 3.0 }"
    );
    assert_eq!(
        g(&format!("{m}.invert().map(|i| i.apply(v(12.0, 3.0)))")),
        "Some(Vec2 { x: 1.0, y: 1.0 })"
    );
    assert_eq!(g("geom::scaling(v(0.0, 1.0)).invert()"), "None");
    assert_eq!(g(&format!("{m}.determinant()")), "6.0");
    assert_eq!(
        g("geom::rotation(float::PI / 2.0).apply(v(1.0, 0.0)).y"),
        "1.0"
    );
    assert_eq!(
        g("geom::around(geom::scaling(v(2.0, 2.0)), v(1.0, 1.0)).apply(v(2.0, 2.0))"),
        "Vec2 { x: 3.0, y: 3.0 }"
    );
    assert_eq!(
        g("geom::identity().apply_rect(r(1.0, 2.0, 3.0, 4.0))"),
        "Rect { x: 1.0, y: 2.0, w: 3.0, h: 4.0 }"
    );
    assert_eq!(
        g("geom::scaling(v(-1.0, 1.0)).apply_rect(r(1.0, 2.0, 3.0, 4.0))"),
        "Rect { x: -4.0, y: 2.0, w: 3.0, h: 4.0 }"
    );
}

// @spec: pkg-geom.spline.parameter
#[test]
fn curves() {
    let (a, b, c, d) = (
        "v(0.0, 0.0)",
        "v(0.0, 10.0)",
        "v(10.0, 10.0)",
        "v(10.0, 0.0)",
    );
    assert_eq!(
        g(&format!("geom::bezier_at({a}, {b}, {c}, {d}, 0.5)")),
        "Vec2 { x: 5.0, y: 7.5 }"
    );
    assert_eq!(
        g(&format!("geom::bezier_tangent({a}, {b}, {c}, {d}, 0.5)")),
        "Vec2 { x: 15.0, y: 0.0 }"
    );
    let pts = format!("[{a}, {b}, {c}, {d}]");
    assert_eq!(
        g(&format!("geom::spline_at({pts}, 1.0)")),
        "Vec2 { x: 0.0, y: 10.0 }"
    );
    assert_eq!(
        g(&format!("geom::spline_at({pts}, 9.0)")),
        "Vec2 { x: 10.0, y: 0.0 }"
    );
    assert_eq!(
        g(&format!("geom::spline_at({pts}, 1.5)")),
        "Vec2 { x: 5.0, y: 11.25 }"
    );
    assert_eq!(
        g(&format!("geom::spline_tangent({pts}, 1.0)")),
        "Vec2 { x: 5.0, y: 5.0 }"
    );
    assert_eq!(
        code(shown(
            "use std::geom",
            &format!("\"${{geom::spline_at([{a}], 0.0)}}\"")
        )),
        "geom.too_few_points"
    );
}

fn fx(expr: &str) -> Result<String, VmErrorKind> {
    shown(
        "use std::geom\nfn fv(x: fixed, y: fixed) -> geom::FxVec2 {\n    return geom::FxVec2 { x: x, y: y }\n}\nfn fr(x: fixed, y: fixed, w: fixed, h: fixed) -> geom::FxRect {\n    return geom::FxRect { x: x, y: y, w: w, h: h }\n}\nfn deg(d: fixed) -> geom::Angle {\n    return geom::Angle::from_deg(d)\n}\nfn mid<T: Lerp<fixed>>(a: T, b: T) -> T {\n    return a.lerp(b, 0.5fx)\n}\nconst SPRING: geom::FxSpring = geom::FxSpring { stiffness: 0.25, damping: 0.5 }",
        &format!("\"${{{expr}}}\""),
    )
}

fn f(expr: &str) -> String {
    fx(expr).unwrap_or_else(|e| panic!("{expr}: {e:?}"))
}

// @spec: pkg-geom.fixed.deterministic pkg-geom.fixed.rounding determinism.across-versions
#[test]
fn fixed_vectors_are_exact() {
    assert_eq!(
        f("(fv(1.5, 2.0) + fv(3.0, 4.25) - fv(1.0, 1.0)) * 2.0"),
        "FxVec2 { x: 7.0, y: 10.5 }"
    );
    assert_eq!(
        f("-(0.5 * fv(2.0, -4.0)) / 2.0"),
        "FxVec2 { x: -0.5, y: 1.0 }"
    );
    assert_eq!(fx("fv(1.0, 1.0) / 0.0"), Err(VmErrorKind::DivisionByZero));
    assert_eq!(f("fv(1.5, 2.0).dot(fv(3.0, 4.0))"), "12.5");
    assert_eq!(f("fv(1.0, 0.0).cross(fv(0.0, 1.0))"), "1.0");
    assert_eq!(f("fv(3.0, 4.0).len()"), "5.0");
    assert_eq!(f("fv(3.0, 4.0).len_sq()"), "25.0");
    assert_eq!(f("fv(1.0, 1.0).dist(fv(4.0, 5.0))"), "5.0");
    assert_eq!(f("fv(1.0, 1.0).dist_sq(fv(4.0, 5.0))"), "25.0");
    // the length rounded down, then each component rounded toward zero
    assert_eq!(
        f("fv(1.0, 1.0).normalize()"),
        "FxVec2 { x: 0.7071075439453125, y: 0.7071075439453125 }"
    );
    assert_eq!(f("fv(0.0, 0.0).normalize()"), "FxVec2 { x: 0.0, y: 0.0 }");
    assert_eq!(
        f("fv(0.0, 0.0).move_towards(fv(3.0, 4.0), 2.5)"),
        "FxVec2 { x: 1.5, y: 2.0 }"
    );
    assert_eq!(
        f("fv(0.0, 0.0).move_towards(fv(3.0, 4.0), 9.0)"),
        "FxVec2 { x: 3.0, y: 4.0 }"
    );
    assert_eq!(
        f("fv(0.0, 0.0).move_towards(fv(3.0, 4.0), -1.0)"),
        "FxVec2 { x: 0.0, y: 0.0 }"
    );
    assert_eq!(f("fv(1.5, -2.0).to_float()"), "Vec2 { x: 1.5, y: -2.0 }");
    assert_eq!(
        f("geom::FxVec2::from_float(geom::Vec2 { x: 0.1, y: 2.0 })"),
        "FxVec2 { x: 0.100006103515625, y: 2.0 }"
    );
    assert_eq!(f("geom::FxVec2::ZERO == fv(0.0, 0.0)"), "true");
    assert_eq!(
        f("fv(0.0, 0.0).lerp(fv(2.0, 4.0), 0.25)"),
        "FxVec2 { x: 0.5, y: 1.0 }"
    );
    assert_eq!(
        fx("fv(fixed::MAX, 0.0) + fv(1.0, 0.0)"),
        Err(VmErrorKind::FixedOverflow)
    );
    assert_eq!(
        fx("fv(fixed::MAX, fixed::MAX).len()"),
        Err(VmErrorKind::FixedOverflow)
    );
}

// @spec: pkg-geom.fixed.rect pkg-geom.fixed.rect-edges
#[test]
fn fixed_rects_are_half_open() {
    assert_eq!(f("fr(0.0, 0.0, 2.0, 2.0).contains(fv(0.0, 1.5))"), "true");
    assert_eq!(f("fr(0.0, 0.0, 2.0, 2.0).contains(fv(2.0, 1.0))"), "false");
    assert_eq!(
        f("fr(0.0, 0.0, 2.0, 2.0).intersects(fr(2.0, 0.0, 1.0, 1.0))"),
        "false"
    );
    assert_eq!(
        f("fr(0.0, 0.0, 2.0, 2.0).intersection(fr(1.0, 1.5, 4.0, 4.0))"),
        "Some(FxRect { x: 1.0, y: 1.5, w: 1.0, h: 0.5 })"
    );
    assert_eq!(
        f("fr(0.0, 0.0, 1.0, 1.0).intersection(fr(3.0, 3.0, 1.0, 1.0))"),
        "None"
    );
    assert_eq!(
        f("fr(0.0, 0.0, 1.0, 1.0).union(fr(3.0, -1.0, 1.0, 1.0))"),
        "FxRect { x: 0.0, y: -1.0, w: 4.0, h: 2.0 }"
    );
    assert_eq!(
        f("fr(1.0, 1.0, 3.0, 2.0).center()"),
        "FxVec2 { x: 2.5, y: 2.0 }"
    );
    assert_eq!(
        f("fr(1.0, 1.0, 3.0, 2.0).to_float()"),
        "Rect { x: 1.0, y: 1.0, w: 3.0, h: 2.0 }"
    );
    assert_eq!(
        code(fx("fr(0.0, 0.0, -1.0, 1.0).center()")),
        "geom.negative_size"
    );
    assert_eq!(
        code(fx(
            "geom::FxRect::from_float(geom::Rect { x: 0.0, y: 0.0, w: 1.0, h: -1.0 })"
        )),
        "geom.negative_size"
    );
}

#[test]
fn angles_wrap_around_the_turn() {
    assert_eq!(f("(deg(90.0) + deg(315.0)).to_deg()"), "45.0");
    // 30° is not a whole number of steps: the nearest step
    assert_eq!(f("deg(30.0).steps()"), "5461");
    assert_eq!(f("deg(30.0).to_deg()"), "29.9981689453125");
    assert_eq!(f("(deg(45.0) - deg(90.0)).to_deg()"), "315.0");
    assert_eq!(f("(-deg(90.0)).steps()"), "49152");
    assert_eq!(f("geom::Angle::from_steps(-1).steps()"), "65535");
    assert_eq!(
        f("geom::Angle::from_steps(5461).sin()"),
        "0.499969482421875"
    );
    assert_eq!(f("deg(45.0).cos()"), "0.7071075439453125");
    assert_eq!(f("deg(270.0).sin()"), "-1.0");
    assert_eq!(f("deg(45.0).diff(deg(315.0))"), "-90.0");
    assert_eq!(f("deg(315.0).diff(deg(45.0))"), "90.0");
    assert_eq!(f("deg(0.0).diff(deg(180.0))"), "180.0");
    assert_eq!(f("geom::Angle::from_rad(fixed::PI).steps()"), "32768");
    assert_eq!(f("deg(180.0).to_rad()"), "3.1415863037109375");
    assert_eq!(f("geom::Angle::of(fv(0.0, -3.0)).to_deg()"), "270.0");
    assert_eq!(
        f("fv(1.0, 0.0).rotate(deg(90.0))"),
        "FxVec2 { x: 0.0, y: 1.0 }"
    );
    assert_eq!(
        f("geom::FxVec2::from_angle(deg(180.0))"),
        "FxVec2 { x: -1.0, y: 0.0 }"
    );
    assert_eq!(f("fv(2.0, 2.0).angle().to_deg()"), "45.0");
    assert_eq!(f("geom::Angle::random().steps() < 65536"), "true");
}

#[test]
fn angles_lerp_the_short_way_and_scale() {
    assert_eq!(f("deg(350.0).lerp(deg(10.0), 0.5fx).to_deg()"), "0.0");
    assert_eq!(f("deg(45.0).lerp(deg(315.0), 0.25fx).to_deg()"), "22.5");
    assert_eq!(f("deg(0.0).lerp(deg(180.0), 0.5).to_deg()"), "90.0");
    assert_eq!(f("(deg(90.0) * 3).to_deg()"), "270.0");
    assert_eq!(f("(5 * deg(90.0)).to_deg()"), "90.0");
    assert_eq!(f("(deg(90.0) * -1).to_deg()"), "270.0");
    assert_eq!(f("(deg(90.0) * 0.5).to_deg()"), "45.0");
    assert_eq!(f("(2.5 * deg(90.0)).to_deg()"), "225.0");
    // 3 steps times 0.5 is 1.5 steps: toward zero
    assert_eq!(f("(geom::Angle::from_steps(3) * 0.5).steps()"), "1");
}

// @spec: pkg-geom.fixed.lerp
#[test]
fn fixed_values_lerp_by_a_fixed_ratio() {
    assert_eq!(
        f("fv(0.0, 0.0).lerp(fv(4.0, 2.0), 0.25fx)"),
        "FxVec2 { x: 1.0, y: 0.5 }"
    );
    assert_eq!(
        f("fr(0.0, 0.0, 1.0, 1.0).lerp(fr(2.0, 2.0, 3.0, 3.0), 0.5fx)"),
        "FxRect { x: 1.0, y: 1.0, w: 2.0, h: 2.0 }"
    );
    assert_eq!(f("deg(350.0).lerp(deg(10.0), 0.5fx).to_deg()"), "0.0");
    assert_eq!(f("deg(45.0).lerp(deg(315.0), 0.25fx).to_deg()"), "22.5");
    assert_eq!(
        f("deg(10.0).lerp(deg(80.0), 0.3fx).steps() == deg(10.0).lerp(deg(80.0), 0.3).steps()"),
        "true"
    );
}

#[test]
fn fixed_geometry_types_implement_lerp_fixed() {
    assert_eq!(
        f("mid(fv(0.0, 0.0), fv(4.0, 2.0))"),
        "FxVec2 { x: 2.0, y: 1.0 }"
    );
    assert_eq!(
        f("mid(fr(0.0, 0.0, 1.0, 1.0), fr(2.0, 2.0, 3.0, 3.0))"),
        "FxRect { x: 1.0, y: 1.0, w: 2.0, h: 2.0 }"
    );
    assert_eq!(f("mid(deg(350.0), deg(10.0)).to_deg()"), "0.0");
}

// @spec: pkg-geom.fixed.spring-stiffness
#[test]
fn a_fixed_spring_steps_one_frame_by_the_formula() {
    // vel' = (0 + (8 - 0) * 0.25) * 0.5 = 1, pos' = 1; then vel' = (1 + 7 * 0.25) * 0.5 = 1.375
    assert_eq!(f("SPRING.step(0.0, 0.0, 8.0)"), "(1.0, 1.0)");
    assert_eq!(f("SPRING.step(1.0, 1.0, 8.0)"), "(2.375, 1.375)");
    assert_eq!(
        f("SPRING.step_vec(fv(0.0, 0.0), fv(0.0, 0.0), fv(8.0, -4.0))"),
        "(FxVec2 { x: 1.0, y: -0.5 }, FxVec2 { x: 1.0, y: -0.5 })"
    );
    assert_eq!(
        fx(
            "geom::FxSpring { stiffness: 100000000000.0, damping: 0.0 }.step(0.0, 0.0, 100000000000.0)"
        ),
        Err(VmErrorKind::FixedOverflow)
    );
}

// @spec: pkg-geom.fixed.affine-mul
#[test]
fn fixed_affine_transforms() {
    let rot = "geom::FxAffine::rotation(deg(90.0))";
    let tr = "geom::FxAffine::translation(fv(2.0, 0.0))";
    assert_eq!(
        f(&format!("({rot} * {tr}).apply(fv(1.0, 0.0))")),
        "FxVec2 { x: 0.0, y: 3.0 }"
    );
    assert_eq!(
        f(&format!("({rot} * {tr}).apply_vector(fv(1.0, 0.0))")),
        "FxVec2 { x: 0.0, y: 1.0 }"
    );
    assert_eq!(
        f(&format!(
            "({rot} * {tr}).invert() == Some({tr}.invert().unwrap_or(geom::FxAffine::IDENTITY) * geom::FxAffine::rotation(deg(270.0)))"
        )),
        "true"
    );
    assert_eq!(
        f("geom::FxAffine::scaling(fv(2.0, 3.0)).around(fv(1.0, 1.0)).apply(fv(2.0, 2.0))"),
        "FxVec2 { x: 3.0, y: 4.0 }"
    );
    assert_eq!(
        f("geom::FxAffine::scaling(fv(-2.0, 3.0)).apply_rect(fr(1.0, 1.0, 1.0, 2.0))"),
        "FxRect { x: -4.0, y: 3.0, w: 2.0, h: 6.0 }"
    );
    assert_eq!(
        f("geom::FxAffine::scaling(fv(2.0, 3.0)).determinant()"),
        "6.0"
    );
    assert_eq!(
        f("geom::FxAffine::scaling(fv(4.0, 0.5)).invert()"),
        "Some(FxAffine { a: 0.25, b: 0.0, c: 0.0, d: 2.0, tx: 0.0, ty: 0.0 })"
    );
    assert_eq!(f("geom::FxAffine::scaling(fv(1.0, 0.0)).invert()"), "None");
    // 1/3 rounded toward zero
    assert_eq!(
        f("geom::FxAffine::scaling(fv(3.0, 1.0)).invert().unwrap_or(geom::FxAffine::IDENTITY).a"),
        "0.3333282470703125"
    );
    assert_eq!(
        f("geom::FxAffine::IDENTITY.to_float() == geom::identity()"),
        "true"
    );
    assert_eq!(
        f(
            "geom::FxAffine::from_float(geom::translation(geom::Vec2 { x: 0.5, y: 1.0 })) == geom::FxAffine::translation(fv(0.5, 1.0))"
        ),
        "true"
    );
    assert_eq!(
        fx("geom::FxAffine::scaling(fv(fixed::MAX, 1.0)).apply(fv(2.0, 0.0))"),
        Err(VmErrorKind::FixedOverflow)
    );
    assert_eq!(
        code(fx(
            "geom::FxAffine::IDENTITY.apply_rect(fr(0.0, 0.0, -1.0, 1.0))"
        )),
        "geom.negative_size"
    );
}

#[test]
fn float_vectors_have_squared_lengths_and_move_towards() {
    assert_eq!(g("v(3.0, 4.0).len_sq()"), "25.0");
    assert_eq!(g("v(1.0, 1.0).dist_sq(v(4.0, 5.0))"), "25.0");
    assert_eq!(
        g("v(0.0, 0.0).move_towards(v(3.0, 4.0), 2.5)"),
        "Vec2 { x: 1.5, y: 2.0 }"
    );
    assert_eq!(
        g("v(0.0, 0.0).move_towards(v(3.0, 4.0), 9.0)"),
        "Vec2 { x: 3.0, y: 4.0 }"
    );
    assert_eq!(
        g("v(1.0, 1.0).move_towards(v(3.0, 4.0), 0.0)"),
        "Vec2 { x: 1.0, y: 1.0 }"
    );
}

// @spec: pkg-geom.number-methods pkg-geom.radians
#[test]
fn angles_are_radians_and_follow_the_methods_of_numbers() {
    for a in ["0.3", "-2.5", "1.5707963267948966", "100.0"] {
        assert_eq!(
            g(&format!(
                "geom::rotate(v(2.0, 0.0), {a}) == v(2.0 * ({a}).cos(), 2.0 * ({a}).sin())"
            )),
            "true",
            "{a}"
        );
    }
    assert_eq!(g("geom::angle(v(-3.0, 2.0)) == 2.0.atan2(-3.0)"), "true");
    assert_eq!(g("geom::len(v(1.0, 2.5)) == 1.0.hypot(2.5)"), "true");
    // a quarter turn takes the x axis to the y axis: clockwise on a screen whose y grows downward
    assert_eq!(g("geom::rotate(v(1.0, 0.0), 1.5707963267948966).y"), "1.0");
    assert_eq!(
        g("geom::rotation(1.5707963267948966).apply(v(1.0, 0.0)).y"),
        "1.0"
    );
}

// @spec: pkg-geom.non-finite
#[test]
fn a_result_that_is_not_finite_is_a_runtime_error() {
    assert_eq!(s("v(1e308, 0.0) * 10.0"), Err(VmErrorKind::NonFiniteFloat));
    assert_eq!(
        s("geom::dot(v(1e200, 0.0), v(1e200, 0.0))"),
        Err(VmErrorKind::NonFiniteFloat)
    );
}

// @spec: pkg-geom.affine-no-lerp
#[test]
fn an_affine_cannot_be_lerped() {
    let src = "use std::geom\nlabel start {\n    let m = geom::identity().lerp(geom::rotation(1.0), 0.5)\n}\n";
    let mut reg = yomi_core::Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    let sources = [yomi_core::Source::core("main", src)];
    let errors = yomi_core::compile(&sources, &reg, &Default::default()).unwrap_err();
    let codes: Vec<&str> = errors.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["unknown_method"]);
}

// @spec: pkg-geom.fixed.overflow
#[test]
fn fixed_results_out_of_range_fail_and_steps_between_do_not() {
    assert_eq!(
        fx("fv(100000000000000.0, 0.0) + fv(100000000000000.0, 0.0)"),
        Err(VmErrorKind::FixedOverflow)
    );
    assert_eq!(
        fx("fv(100000000000000.0, 0.0).dot(fv(2.0, 0.0))"),
        Err(VmErrorKind::FixedOverflow)
    );
    // the squares do not fit, the length does
    assert_eq!(
        f("fv(30000000000000.0, 40000000000000.0).len()"),
        "50000000000000.0"
    );
    assert_eq!(f("fv(1.0, 1.0).len()"), "1.4141998291015625");
}

const HUGE: &str = "100000000000000.0";

// @spec: pkg-geom.fixed.overflow
#[test]
fn a_length_out_of_range_does_not_spoil_a_result_in_range() {
    let max = "FxVec2 { x: 140737488355327.9999847412109375, y: 0.0 }";
    for (expr, want) in [
        (
            "fv(H, H).normalize()",
            "FxVec2 { x: 0.70709228515625, y: 0.70709228515625 }",
        ),
        (
            "fv(fixed::MIN, fixed::MIN).normalize()",
            "FxVec2 { x: -0.70709228515625, y: -0.70709228515625 }",
        ),
        // The difference of the points is out of range too
        (
            "fv(-H, 0.0).move_towards(fv(H, 0.0), 0.0)",
            "FxVec2 { x: -100000000000000.0, y: 0.0 }",
        ),
        (
            "fv(-H, 0.0).move_towards(fv(H, 0.0), -1.0)",
            "FxVec2 { x: -100000000000000.0, y: 0.0 }",
        ),
        (
            "fv(-H, 0.0).move_towards(fv(H, 0.0), H)",
            "FxVec2 { x: 0.0, y: 0.0 }",
        ),
        (
            "fv(fixed::MIN, fixed::MIN).move_towards(fv(fixed::MAX, fixed::MAX), 1.0)",
            "FxVec2 { x: -140737488355327.29290771484375",
        ),
        (
            "fv(fixed::MIN, 0.0).move_towards(fv(fixed::MAX, 0.0), fixed::MAX)",
            "FxVec2 { x: -0.0000152587890625, y: 0.0 }",
        ),
        ("fv(fixed::MAX, 0.0)", max),
    ] {
        let got = f(&expr.replace('H', HUGE));
        assert!(got.starts_with(want), "{expr}: {got}");
    }
    assert_eq!(
        fx(&"fv(-H, 0.0).dist(fv(H, 0.0))".replace('H', HUGE)),
        Err(VmErrorKind::FixedOverflow)
    );
}

// @spec: pkg-geom.fixed.overflow
#[test]
fn the_inverse_of_huge_parts_is_exact() {
    let m = |a: &str, b: &str, c: &str, d: &str, tx: &str, ty: &str| {
        let expr = format!(
            "geom::FxAffine {{ a: {a}, b: {b}, c: {c}, d: {d}, tx: {tx}, ty: {ty} }}.invert()"
        );
        fx(&expr)
    };
    assert_eq!(
        m(HUGE, "0.0", "0.0", HUGE, "50000000000000.0", HUGE),
        Ok("Some(FxAffine { a: 0.0, b: 0.0, c: 0.0, d: 0.0, tx: -0.5, ty: -1.0 })".into())
    );
    assert_eq!(
        m("2.0", "0.0", "0.0", "4.0", HUGE, HUGE),
        Ok("Some(FxAffine { a: 0.5, b: 0.0, c: 0.0, d: 0.25, tx: -50000000000000.0, ty: -25000000000000.0 })".into())
    );
    assert_eq!(
        m(
            "fixed::MIN",
            "0.0",
            "0.0",
            "fixed::MIN",
            "fixed::MIN",
            "fixed::MIN"
        ),
        Ok("Some(FxAffine { a: 0.0, b: 0.0, c: 0.0, d: 0.0, tx: -1.0, ty: -1.0 })".into())
    );
    assert_eq!(
        m("0.5", "0.0", "0.0", "0.5", HUGE, "0.0"),
        Err(VmErrorKind::FixedOverflow)
    );
}

// @spec: pkg-geom.compound-assign
#[test]
fn compound_assignment_works_on_vectors_and_transforms() {
    let uses = "use std::geom\nfn moved() -> geom::Vec2 {\n    let mut a = geom::Vec2 { x: 1.0, y: 2.0 }\n    a += geom::Vec2 { x: 3.0, y: 4.0 }\n    a -= geom::Vec2 { x: 1.0, y: 1.0 }\n    a *= 4.0\n    a /= 2.0\n    return a\n}\nfn turned() -> geom::Vec2 {\n    let mut m = geom::translation(geom::Vec2 { x: 10.0, y: 0.0 })\n    m *= geom::scaling(geom::Vec2 { x: 2.0, y: 2.0 })\n    return m.apply(geom::Vec2 { x: 1.0, y: 1.0 })\n}";
    assert_eq!(
        shown(uses, "\"${moved()} ${turned()}\"").unwrap(),
        "Vec2 { x: 6.0, y: 10.0 } Vec2 { x: 12.0, y: 2.0 }"
    );
}

// @spec: pkg-spatial.coord-trait
#[test]
fn a_type_of_the_script_can_be_a_coordinate_of_spatial() {
    let uses = "use std::geom\nuse std::spatial\nstruct Tile { n: int }\nfn ns(xs: list<Tile>) -> list<int> {\n    return xs.map(|t| t.n)\n}\nfn tiles(xs: list<int>) -> list<Tile> {\n    return xs.map(|n| Tile { n: n })\n}\nimpl spatial::Coord for Tile {\n    fn pairs_within(xs: list<Tile>, ys: list<Tile>, r: Tile) -> list<spatial::Pair> {\n        return spatial::pairs_within(ns(xs), ns(ys), r.n)\n    }\n    fn overlaps(xs: list<Tile>, ys: list<Tile>, rs: list<Tile>) -> list<spatial::Pair> {\n        return spatial::overlaps(ns(xs), ns(ys), ns(rs))\n    }\n    fn within(xs: list<Tile>, ys: list<Tile>, x: Tile, y: Tile, r: Tile) -> list<int> {\n        return spatial::within(ns(xs), ns(ys), x.n, y.n, r.n)\n    }\n    fn in_rect(xs: list<Tile>, ys: list<Tile>, x: Tile, y: Tile, w: Tile, h: Tile) -> list<int> {\n        return spatial::in_rect(ns(xs), ns(ys), x.n, y.n, w.n, h.n)\n    }\n    fn rect_overlaps(xs: list<Tile>, ys: list<Tile>, ws: list<Tile>, hs: list<Tile>) -> list<spatial::Pair> {\n        return spatial::rect_overlaps(ns(xs), ns(ys), ns(ws), ns(hs))\n    }\n    fn nearest(xs: list<Tile>, ys: list<Tile>, x: Tile, y: Tile, r: Tile) -> Option<int> {\n        return spatial::nearest(ns(xs), ns(ys), x.n, y.n, r.n)\n    }\n}";
    assert_eq!(
        shown(
            uses,
            "\"${spatial::within(tiles([0, 5, 9]), tiles([0, 0, 0]), Tile { n: 4 }, Tile { n: 0 }, Tile { n: 4 })} ${spatial::nearest(tiles([0, 5, 9]), tiles([0, 0, 0]), Tile { n: 8 }, Tile { n: 0 }, Tile { n: 3 })}\""
        )
        .unwrap(),
        "[0, 1] Some(2)"
    );
}
