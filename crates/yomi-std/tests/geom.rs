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
        g("geom::lerp(v(0.0, 0.0), v(10.0, -10.0), 0.25)"),
        "Vec2 { x: 2.5, y: -2.5 }"
    );
    assert_eq!(
        g("geom::angle(v(0.0, 2.0)) > 1.5707 && geom::angle(v(0.0, 2.0)) < 1.5709"),
        "true"
    );
    assert_eq!(g("geom::angle(v(0.0, 0.0))"), "0.0");
    assert_eq!(g("geom::rotate(v(1.0, 0.0), 3.141592653589793).x"), "-1.0");
}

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
