//! Running sketches: shapes, colors, frames, errors, and saving at a frame.

use yomi_core::{Input, IntoValue, Registry, Value, Vm, VmConfig, VmError, Yield};
use yomi_sketch::frame::{self, Tick};
use yomi_sketch::gfx::{Cap, Color, Join, Paint, Shape, Stroke};

fn registry() -> Registry {
    let mut r = Registry::new();
    yomi_sketch::register(&mut r).unwrap();
    r
}

/// Runs `body` (the inside of a `fn` returning `list<gfx::Shape>`) and returns the shapes of the first frame.
fn shapes_of(body: &str) -> Result<Vec<Shape>, VmError> {
    shapes_with(body, VmConfig::default())
}

fn shapes_with(body: &str, config: VmConfig) -> Result<Vec<Shape>, VmError> {
    let reg = registry();
    let src = format!(
        "use sketch::gfx\nuse std::color\nuse std::geom\nuse sketch::frame\n\nfn draw() -> list<gfx::Shape> {{\n{body}\n}}\n\nlabel start {{\n  let _t = @frame::next(draw())\n}}\n"
    );
    let program = compile_script(&src, "main", &reg).unwrap_or_else(|d| panic!("{d:?}\n{src}"));
    let mut vm = Vm::new(&program, &reg, config).unwrap();
    let Yield::Stop { args, .. } = vm.run()? else {
        panic!("止まるはず");
    };
    Ok(frame::shapes(&args).unwrap())
}

fn error_code(e: &VmError) -> Option<String> {
    e.kind.command_error().map(|(code, _)| code.to_string())
}

const WHITE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

// @spec: pkg-gfx.draw-order pkg-gfx.fn.float-coordinates
#[test]
fn shapes_are_made_in_list_order_with_integer_literals_as_floats() {
    let shapes = shapes_of(
        "  let w = color::hex(\"#ffffff\")\n  return [gfx::clear(color::rgb255(0, 0, 0)), gfx::circle(10, 20, 5, gfx::fill(w)), gfx::rect(1, 2, 3, 4, gfx::stroke(gfx::pen(w, 2))), gfx::line(0, 0, 10, 10, gfx::pen(w, 1))]",
    )
    .unwrap();
    let fill = Paint {
        fill: Some(WHITE),
        stroke: None,
    };
    let stroke = Paint {
        fill: None,
        stroke: Some(Stroke::new(WHITE, 2.0)),
    };
    assert_eq!(
        shapes,
        [
            Shape::Clear(Color {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0
            }),
            Shape::Circle(10.0, 20.0, 5.0, fill),
            Shape::Rect(1.0, 2.0, 3.0, 4.0, stroke),
            Shape::Line(0.0, 0.0, 10.0, 10.0, Stroke::new(WHITE, 1.0)),
        ]
    );
}

#[test]
fn colors_convert_both_ways() {
    let shapes = shapes_of(
        "  let c = color::rgb(0, 0, 0).lerp(color::rgb(1, 1, 1), 0.5)\n  let h = color::to_hex(color::with_alpha(color::hsv((120.0).to_radians(), 1, 1), 0))\n  let n = color::to_rgba255(c)\n  if h == \"#00ff0000\" && n == [128, 128, 128, 255] {\n    return [gfx::clear(c)]\n  }\n  return []",
    )
    .unwrap();
    assert_eq!(
        shapes,
        [Shape::Clear(Color {
            r: 0.5,
            g: 0.5,
            b: 0.5,
            a: 1.0
        })]
    );
}

// @spec: pkg-gfx.fn.non-negative
#[test]
fn out_of_range_values_are_runtime_errors_with_codes() {
    let cases = [
        (
            "  return [gfx::clear(color::rgb(1.5, 0, 0))]",
            "color.out_of_range",
        ),
        (
            "  return [gfx::clear(color::rgb255(256, 0, 0))]",
            "color.out_of_range",
        ),
        (
            "  return [gfx::clear(color::hex(\"#12345\"))]",
            "color.invalid_hex",
        ),
        (
            "  return [gfx::circle(0, 0, -1, gfx::fill(color::gray(1)))]",
            "gfx.negative_size",
        ),
        (
            "  return [gfx::line(0, 0, 1, 1, gfx::pen(color::gray(1), -1))]",
            "gfx.negative_size",
        ),
    ];
    for (body, code) in cases {
        let e = shapes_of(body).unwrap_err();
        assert_eq!(error_code(&e).as_deref(), Some(code), "{body}");
    }
}

const BALL: &str = "use sketch::gfx\nuse std::color\nuse sketch::frame\n\nstruct Ball { x: float, vx: float }\n\nfn draw(b: Ball) -> list<gfx::Shape> {\n  return [gfx::circle(b.x, 10, 5, gfx::fill(color::gray(1)))]\n}\n\nlabel start {\n  @frame::size(320, 240)\n  let mut b = Ball { x: 0, vx: 60 }\n  while true {\n    let { dt } = @frame::next(draw(b))\n    b = Ball { x: b.x + b.vx * dt, vx: b.vx }\n  }\n}\n";

fn circle_x(vm: &mut Vm) -> f64 {
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("止まるはず");
    };
    match frame::shapes(&args).unwrap()[..] {
        [Shape::Circle(x, ..)] => x,
        ref other => panic!("{other:?}"),
    }
}

// @spec: pkg-frame.next.no-history pkg-frame.input.dt
#[test]
fn frames_advance_with_the_returned_seconds_and_stay_out_of_the_history() {
    let reg = registry();
    let program = compile_script(BALL, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("frame::size で止まるはず");
    };
    assert_eq!(frame::size(&args), Some((320, 240)));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    for i in 0..100 {
        assert_eq!(circle_x(&mut vm), f64::from(i) * 30.0);
        vm.resume(Input::Return(Tick::idle(0.5).into_value()))
            .unwrap();
    }
    assert_eq!(vm.history().len(), 1);
}

// @spec: pkg-frame.after-load
#[test]
fn a_sketch_saved_at_a_frame_continues_after_loading() {
    let reg = registry();
    let program = compile_script(BALL, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    for _ in 0..3 {
        circle_x(&mut vm);
        vm.resume(Input::Return(Tick::idle(1.0).into_value()))
            .unwrap();
    }
    assert_eq!(circle_x(&mut vm), 180.0);
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&program, &reg, VmConfig::default(), &bytes).unwrap();
    let Some(Yield::Stop { args, .. }) = loaded.current().cloned() else {
        panic!("止まっているはず");
    };
    assert!(matches!(frame::shapes(&args).unwrap()[..], [Shape::Circle(x, ..)] if x == 180.0));
    loaded
        .resume(Input::Return(Tick::idle(1.0).into_value()))
        .unwrap();
    assert_eq!(circle_x(&mut loaded), 240.0);
}

#[test]
fn bad_sizes_and_negative_seconds_are_runtime_errors() {
    let reg = registry();
    let src = "use sketch::frame\n\nlabel start {\n  @frame::size(0, 10)\n}\n";
    let program = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    assert_eq!(
        error_code(&vm.run().unwrap_err()).as_deref(),
        Some("frame.invalid_size")
    );

    let program = compile_script(BALL, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let e = vm
        .resume(Input::Return(Tick::idle(-0.5).into_value()))
        .unwrap_err();
    assert_eq!(error_code(&e).as_deref(), Some("frame.negative_delta"));
}

#[test]
fn test_answers_cover_the_frame_commands() {
    let reg = registry();
    let program = compile_script(BALL, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let y = vm.run().unwrap();
    assert_eq!(yomi_sketch::test_answers(&reg, &y), Some(vec![Value::Unit]));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let y = vm.run().unwrap();
    assert_eq!(
        yomi_sketch::test_answers(&reg, &y),
        Some(vec![
            Tick::idle(yomi_sketch::TOOL_FRAME_SECONDS).into_value()
        ])
    );
    assert_eq!(yomi_sketch::test_answers(&reg, &Yield::End), None);
}

// @spec: pkg-frame.input.keys pkg-frame.input.mouse
#[test]
fn the_input_of_a_frame_reaches_the_script() {
    let reg = registry();
    let src = "use sketch::gfx\nuse std::color\nuse sketch::frame\n\nlabel start {\n  let mut presses = 0\n  let mut last = 0.0\n  while presses < 2 {\n    let { input } = @frame::next([])\n    if input.keys_pressed.contains(\"Space\") {\n      presses += 1\n    }\n    if let Some(p) = input.mouse {\n      last = p.x\n    }\n  }\n  ${presses} ${last}\n}\n";
    let mut reg2 = reg;
    reg2.stop::<(String,), ()>("ui::say").unwrap();
    reg2.bind(yomi_core::Sugar::Plain, "ui::say").unwrap();
    let program = compile_script(src, "main", &reg2).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&program, &reg2, VmConfig::default()).unwrap();
    let press = Tick {
        dt: 0.1,
        input: frame::Input {
            keys_pressed: vec!["Space".into()],
            mouse: Some(yomi_sketch::gfx::Point { x: 12.5, y: 3.0 }),
            ..Default::default()
        },
    };
    for tick in [Tick::idle(0.1), press.clone(), Tick::idle(0.1), press] {
        vm.run().unwrap();
        vm.resume(Input::Return(tick.into_value())).unwrap();
    }
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("本文で止まるはず");
    };
    assert_eq!(args, [Value::Str("2 12.5".into())]);
}

// @spec: pkg-gfx.shape.text pkg-gfx.shape.image
#[test]
fn text_and_images_are_shapes_too() {
    use yomi_sketch::gfx::{Anchor, Label, Sprite};
    let shapes = shapes_of(
        "  let w = color::gray(1)\n  return [gfx::text(\"やあ\", 1, 2, 16, w), gfx::text(\"中\", 160, 120, 24, w, gfx::Anchor::Center), gfx::image(\"a.png\", 3, 4), gfx::with_image_alpha(gfx::image_sized(\"b.png\", 0, 0, 32, 16), 0.5)]",
    )
    .unwrap();
    assert_eq!(
        shapes,
        [
            Shape::Text(Label {
                color: WHITE,
                ..Label::new("やあ", 1.0, 2.0, 16.0)
            }),
            Shape::Text(Label {
                color: WHITE,
                anchor: Anchor::Center,
                ..Label::new("中", 160.0, 120.0, 24.0)
            }),
            Shape::Image(Sprite::new("a.png", 3.0, 4.0)),
            Shape::Image(Sprite {
                w: Some(32.0),
                h: Some(16.0),
                alpha: 0.5,
                ..Sprite::new("b.png", 0.0, 0.0)
            }),
        ]
    );
    for (body, code) in [
        (
            "  return [gfx::with_image_alpha(gfx::clear(color::gray(0)), 0.5)]",
            "gfx.not_image",
        ),
        (
            "  return [gfx::text(\"a\", 0, 0, -1, color::gray(0))]",
            "gfx.negative_size",
        ),
        (
            "  return [gfx::image_sized(\"a\", 0, 0, 1, -1)]",
            "gfx.negative_size",
        ),
    ] {
        let e = shapes_of(body).unwrap_err();
        assert_eq!(error_code(&e).as_deref(), Some(code), "{body}");
    }
    assert_eq!(Anchor::TopLeft.offset(), (-0.5, 0.5));
    assert_eq!(Anchor::BottomRight.offset(), (0.5, -0.5));
}

// @spec: pkg-gfx.shape.group
#[test]
fn groups_nest_and_carry_their_transforms() {
    let shapes = shapes_of(
        "  let w = color::gray(1)\n  let dot = gfx::circle(0, 0, 2, gfx::fill(w))\n  let arm = gfx::rotate(1.5, [dot])\n  return [gfx::translate(10, 20, [arm, gfx::scale(2, 3, [dot])])]",
    )
    .unwrap();
    let Shape::Group(inner, t) = &shapes[0] else {
        panic!("{shapes:?}");
    };
    assert_eq!((t.x, t.y, t.rotate, t.scale_x), (10.0, 20.0, 0.0, 1.0));
    let [Shape::Group(_, a), Shape::Group(_, s)] = &inner[..] else {
        panic!("{inner:?}");
    };
    assert_eq!(a.rotate, 1.5);
    assert_eq!((s.scale_x, s.scale_y), (2.0, 3.0));
    let t = shapes_of("  return [gfx::group(gfx::transform(1, 2, 0.5, 2, 2), [])]").unwrap();
    assert!(matches!(&t[0], Shape::Group(v, t) if v.is_empty() && t.rotate == 0.5));
}

#[test]
fn deep_groups_stop_at_the_value_depth_limit() {
    let reg = registry();
    let src = "use sketch::gfx\nuse std::color\n\nlabel start {\n  let mut s = gfx::clear(color::gray(0))\n  let mut i = 0\n  while true {\n    s = gfx::translate(1, 0, [s])\n    i += 1\n  }\n}\n";
    let program = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(e.kind.code(), "value_too_deep");
}

// @spec: pkg-gfx.shape.polygon pkg-gfx.shape.polyline-bezier
#[test]
fn curves_and_polygons_check_their_points() {
    let shapes = shapes_of(
        "  let c = color::gray(1)\n  let p = [gfx::pt(0, 0), gfx::pt(10, 0), gfx::pt(0, 10)]\n  return [gfx::polygon(gfx::fill(c), p), gfx::polyline(gfx::pen(c, 2), p), gfx::bezier(gfx::pt(0, 0), gfx::pt(1, 1), gfx::pt(2, 1), gfx::pt(3, 0), gfx::pen(c, 1)), gfx::ellipse(5, 5, 4, 2, gfx::stroke(gfx::pen(c, 1))), gfx::arc(gfx::pt(5, 5), 3, 0, 3.14, gfx::pen(c, 1))]",
    )
    .unwrap();
    assert_eq!(shapes.len(), 5);
    assert!(matches!(&shapes[0], Shape::Polygon(p, _) if p.len() == 3));
    let e = shapes_of(
        "  return [gfx::polygon(gfx::fill(color::gray(1)), [gfx::pt(0, 0), gfx::pt(1, 1)])]",
    )
    .unwrap_err();
    assert_eq!(error_code(&e).as_deref(), Some("gfx.too_few_points"));
    let e = shapes_of("  return [gfx::polyline(gfx::pen(color::gray(1), 1), [gfx::pt(0, 0)])]")
        .unwrap_err();
    assert_eq!(error_code(&e).as_deref(), Some("gfx.too_few_points"));
    let e = shapes_of("  return [gfx::arc(gfx::pt(0, 0), -1, 0, 1, gfx::pen(color::gray(1), 1))]")
        .unwrap_err();
    assert_eq!(error_code(&e).as_deref(), Some("gfx.negative_size"));
}

// @spec: pkg-gfx.shape.path pkg-gfx.shape.fill-rule
#[test]
fn paths_are_segments_with_a_fill_rule() {
    let shapes = shapes_of(
        "  let c = color::gray(1)\n  let s = [gfx::move_to(gfx::pt(0, 0)), gfx::line_to(gfx::pt(10, 0)), gfx::quad_to(gfx::pt(15, 5), gfx::pt(10, 10)), gfx::cubic_to(gfx::pt(8, 12), gfx::pt(2, 12), gfx::pt(0, 10)), gfx::close()]\n  return [gfx::path(gfx::fill(c), segs: s), gfx::path(gfx::stroke(gfx::pen(c, 1)), gfx::FillRule::EvenOdd, s), gfx::path(gfx::fill(c), segs: [])]",
    )
    .unwrap();
    use yomi_sketch::gfx::{FillRule, Seg};
    let Shape::Path(segs, _, FillRule::NonZero) = &shapes[0] else {
        panic!("{shapes:?}");
    };
    assert_eq!(segs.len(), 5);
    assert!(matches!(segs[4], Seg::Close));
    assert!(matches!(&shapes[1], Shape::Path(_, _, FillRule::EvenOdd)));
    let e = shapes_of(
        "  return [gfx::path(gfx::fill(color::gray(1)), segs: [gfx::line_to(gfx::pt(1, 1))])]",
    )
    .unwrap_err();
    assert_eq!(error_code(&e).as_deref(), Some("gfx.path_without_start"));
}

// @spec: pkg-gfx.shape.arc pkg-gfx.shape.stroke-cap
#[test]
fn arcs_in_paths_and_the_shape_of_lines() {
    use yomi_sketch::gfx::Seg;
    let shapes = shapes_of(
        "  let c = color::gray(1)\n  let pen = gfx::with_join(gfx::with_cap(gfx::pen(c, 2), gfx::Cap::Round), gfx::Join::Miter)\n  return [gfx::path(gfx::stroke(pen), segs: [gfx::move_to(gfx::pt(50, 50)), gfx::arc_to(gfx::pt(50, 50), 20, 0, 1.5), gfx::close()]), gfx::line(0, 0, 1, 1, pen), gfx::polyline(pen, [gfx::pt(0, 0), gfx::pt(1, 1)])]",
    )
    .unwrap();
    let Shape::Path(segs, paint, _) = &shapes[0] else {
        panic!("{shapes:?}");
    };
    assert!(matches!(segs[1], Seg::ArcTo(_, 20.0, 0.0, 1.5)));
    let pen = paint.stroke.unwrap();
    assert_eq!((pen.cap, pen.join), (Cap::Round, Join::Miter));
    assert!(matches!(&shapes[1], Shape::Line(.., s) if *s == pen));
    assert!(matches!(&shapes[2], Shape::Polyline(_, s) if *s == pen));
    let plain = shapes_of("  return [gfx::line(0, 0, 1, 1, gfx::pen(color::gray(1), 1))]").unwrap();
    let Shape::Line(.., s) = &plain[0] else {
        panic!();
    };
    assert_eq!((s.cap, s.join), (Cap::Butt, Join::Round));
    let e = shapes_of("  return [gfx::path(gfx::fill(color::gray(1)), segs: [gfx::move_to(gfx::pt(0, 0)), gfx::arc_to(gfx::pt(0, 0), -1, 0, 1)])]")
        .unwrap_err();
    assert_eq!(error_code(&e).as_deref(), Some("gfx.negative_size"));
}

// @spec: pkg-gfx.fn.defaults pkg-gfx.fn.last-list-arg pkg-gfx.shape.unset-paint
#[test]
fn block_arguments_defaults_place_style_and_scene() {
    let shapes = shapes_of(
        "  return gfx::scene() {\n    clear(color::gray(0))\n    place(10, 20, angle: 0.5, scale: 2) {\n      rect(0, 0, 4, 4)\n      style(fill(color::rgb(1, 0, 0))) {\n        circle(1, 1, 1)\n        polygon() { pt(0, 0); pt(1, 0); pt(0, 1) }\n        rect(0, 0, 1, 1, fill(color::gray(1)))\n        style(fill(color::rgb(0, 0, 1))) {\n          circle(2, 2, 1)\n        }\n      }\n      line(0, 0, 1, 1)\n      text(\"a\", 0, 0, 10, anchor: gfx::Anchor::Center)\n    }\n  }",
    )
    .unwrap();
    let red = Paint {
        fill: Some(Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        }),
        stroke: None,
    };
    let blue = Paint {
        fill: Some(Color {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 1.0,
        }),
        stroke: None,
    };
    let white = Paint {
        fill: Some(WHITE),
        stroke: None,
    };
    let pt = |x: f64, y: f64| yomi_sketch::gfx::Point { x, y };
    let none = yomi_sketch::gfx::Transform::IDENTITY;
    let Shape::Group(inner, t) = &shapes[1] else {
        panic!("{shapes:?}");
    };
    assert_eq!(
        (t.x, t.y, t.rotate, t.scale_x, t.scale_y),
        (10.0, 20.0, 0.5, 2.0, 2.0)
    );
    assert_eq!(
        inner,
        &[
            Shape::Rect(0.0, 0.0, 4.0, 4.0, Paint::UNSET),
            Shape::Group(
                vec![
                    Shape::Circle(1.0, 1.0, 1.0, red),
                    Shape::Polygon(vec![pt(0.0, 0.0), pt(1.0, 0.0), pt(0.0, 1.0)], red),
                    Shape::Rect(0.0, 0.0, 1.0, 1.0, white),
                    Shape::Group(vec![Shape::Circle(2.0, 2.0, 1.0, blue)], none),
                ],
                none
            ),
            Shape::Line(0.0, 0.0, 1.0, 1.0, Stroke::UNSET),
            Shape::Text(yomi_sketch::gfx::Label {
                anchor: yomi_sketch::gfx::Anchor::Center,
                ..yomi_sketch::gfx::Label::new("a", 0.0, 0.0, 10.0)
            }),
        ]
    );
    assert_eq!(Paint::UNSET.resolved(), white);
    assert_eq!(Stroke::UNSET.resolved(), Stroke::new(WHITE, 1.0));
    assert_eq!(
        yomi_sketch::gfx::resolved_color(yomi_sketch::gfx::UNSET_COLOR),
        WHITE
    );
    let e = shapes_of("  return [gfx::place(scale: -1)]").unwrap_err();
    assert_eq!(error_code(&e).as_deref(), Some("gfx.negative_size"));
}

// @spec: pkg-gfx.shape.unset-stroke
#[test]
fn style_gives_lines_and_text_its_pen_and_color() {
    let shapes = shapes_of(
        "  return gfx::scene() {\n    style(pen: pen(color::rgb(1, 0, 0), 3), color: color::rgb(0, 0, 1)) {\n      line(0, 0, 1, 1)\n      polyline() { pt(0, 0); pt(1, 1) }\n      line(0, 0, 1, 1, pen(color::gray(1), 2))\n      text(\"a\", 0, 0, 10)\n      style(color: color::rgb(0, 1, 0)) {\n        text(\"b\", 0, 0, 10)\n        arc(pt(0, 0), 1, 0, 1)\n      }\n    }\n  }",
    )
    .unwrap();
    let red = Stroke::new(
        Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        },
        3.0,
    );
    let blue = Color {
        r: 0.0,
        g: 0.0,
        b: 1.0,
        a: 1.0,
    };
    let green = Color {
        r: 0.0,
        g: 1.0,
        b: 0.0,
        a: 1.0,
    };
    let Shape::Group(inner, _) = &shapes[0] else {
        panic!("{shapes:?}");
    };
    assert!(matches!(&inner[0], Shape::Line(.., s) if *s == red));
    assert!(matches!(&inner[1], Shape::Polyline(_, s) if *s == red));
    assert!(matches!(&inner[2], Shape::Line(.., s) if s.width == 2.0));
    assert!(matches!(&inner[3], Shape::Text(l) if l.color == blue));
    let Shape::Group(nested, _) = &inner[4] else {
        panic!("{inner:?}");
    };
    assert!(matches!(&nested[0], Shape::Text(l) if l.color == green));
    assert!(matches!(&nested[1], Shape::Arc(.., s) if *s == red));
}

/// Test helper: compiles one script module, with the warnings.
fn compile_script_with_warnings(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<(yomi_core::Program, Vec<yomi_core::Diagnostic>), Vec<yomi_core::Diagnostic>> {
    yomi_core::compile(
        &[yomi_core::Source::script(module, source)],
        registry,
        &yomi_core::CompileOptions::default(),
    )
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}

// @spec: pkg-gfx.fn.image-alpha
#[test]
fn images_take_a_part_nine_slices_a_tint_and_an_alpha() {
    use yomi_sketch::gfx::{Insets, Rect, Sprite};
    let shapes = shapes_of(
        "  return [gfx::image(\"ui\", 1, 2, w: Some(100), h: Some(40), src: Some(geom::Rect { x: 0.0, y: 0.0, w: 24.0, h: 24.0 }), slice: Some(gfx::insets(8)), tint: color::rgb(1, 0, 0), alpha: 0.5), gfx::image(\"b\", 0, 0, slice: Some(gfx::insets4(1, 2, 3, 4)))]",
    );
    let shapes = match shapes {
        Ok(s) => s,
        Err(e) => panic!("{e:?}"),
    };
    assert_eq!(
        shapes[0],
        Shape::Image(Sprite {
            w: Some(100.0),
            h: Some(40.0),
            src: Some(Rect {
                x: 0.0,
                y: 0.0,
                w: 24.0,
                h: 24.0
            }),
            slice: Some(Insets {
                left: 8.0,
                top: 8.0,
                right: 8.0,
                bottom: 8.0
            }),
            tint: Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0
            },
            alpha: 0.5,
            ..Sprite::new("ui", 1.0, 2.0)
        })
    );
    let Shape::Image(b) = &shapes[1] else {
        panic!("{shapes:?}");
    };
    assert_eq!(
        b.slice,
        Some(Insets {
            left: 1.0,
            top: 2.0,
            right: 3.0,
            bottom: 4.0
        })
    );
    for body in [
        "  return [gfx::image(\"a\", 0, 0, alpha: 2)]",
        "  return [gfx::image(\"a\", 0, 0, slice: Some(gfx::insets4(0, -1, 0, 0)))]",
        "  return [gfx::text(\"a\", 0, 0, 10, max_width: Some(-1))]",
    ] {
        assert!(shapes_of(body).is_err(), "{body}");
    }
}

#[test]
fn text_takes_a_font_a_width_and_an_alignment() {
    use yomi_sketch::gfx::{Align, Label};
    let shapes = shapes_of(
        "  return [gfx::text(\"a b\", 0, 0, 10, font: Some(\"title\"), max_width: Some(40), align: gfx::Align::Center)]",
    )
    .unwrap();
    assert_eq!(
        shapes[0],
        Shape::Text(Label {
            font: Some("title".into()),
            max_width: Some(40.0),
            align: Align::Center,
            ..Label::new("a b", 0.0, 0.0, 10.0)
        })
    );
}

// @spec: pkg-gfx.shape.clip
#[test]
fn clip_holds_its_shapes_and_style_reaches_inside() {
    use yomi_sketch::gfx::Rect;
    let shapes = shapes_of(
        "  return gfx::scene {\n    style(color: color::rgb(0, 0, 1)) {\n      clip(1, 2, 30, 40) {\n        text(\"a\", 0, 0, 10)\n      }\n    }\n  }",
    )
    .unwrap();
    let Shape::Group(inner, _) = &shapes[0] else {
        panic!("{shapes:?}");
    };
    let Shape::Clip(r, clipped) = &inner[0] else {
        panic!("{inner:?}");
    };
    assert_eq!(
        *r,
        Rect {
            x: 1.0,
            y: 2.0,
            w: 30.0,
            h: 40.0
        }
    );
    assert!(matches!(&clipped[0], Shape::Text(l) if l.color.b == 1.0));
    assert!(shapes_of("  return [gfx::clip(0, 0, -1, 1)]").is_err());
}

// @spec: pkg-gfx.fn.measure
#[test]
fn measure_estimates_without_a_host_and_asks_the_host_when_lent() {
    use std::sync::Arc;
    use yomi_sketch::gfx::{MeasureText, Size, TextMeasurer, TextQuery};
    // Half the size for narrow clusters, the size for wide ones; lines times size * line_height
    // Lines fold with the rules of text::wrap: not before 、 or after 「, and leading spaces count
    let body = "  let a = gfx::measure(\"ab\", 10)\n  let b = gfx::measure(\"あい\\nc\", 10, line_height: 1.0)\n  let c = gfx::measure(\"aa bb cc\", 10, max_width: Some(25))\n  let d = gfx::measure(\"あいう、えお\", 10, max_width: Some(30), line_height: 1.0)\n  let e = gfx::measure(\"「あいう」\", 10, max_width: Some(40), line_height: 1.0)\n  let f = gfx::measure(\"  ab\", 10)\n  return [gfx::rect(0, 0, a.w, a.h), gfx::rect(0, 0, b.w, b.h), gfx::rect(0, 0, c.w, c.h), gfx::rect(0, 0, d.w, d.h), gfx::rect(0, 0, e.w, e.h), gfx::rect(0, 0, f.w, f.h)]";
    let sizes = |shapes: Vec<Shape>| -> Vec<(f64, f64)> {
        shapes
            .into_iter()
            .map(|s| match s {
                Shape::Rect(_, _, w, h, _) => (w, h),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(
        sizes(shapes_of(body).unwrap()),
        [
            (10.0, 12.0),
            (20.0, 20.0),
            (25.0, 24.0),
            (30.0, 30.0),
            (30.0, 20.0),
            (20.0, 12.0)
        ]
    );
    struct Fixed;
    impl MeasureText for Fixed {
        fn measure(&self, q: &TextQuery<'_>) -> Option<Size> {
            (q.font == Some("big")).then_some(Size { w: 99.0, h: 9.0 })
        }
    }
    let config = VmConfig::default().host_data(Arc::new(TextMeasurer::new(Fixed)));
    let body = "  let a = gfx::measure(\"ab\", 10, font: Some(\"big\"))\n  let b = gfx::measure(\"ab\", 10)\n  return [gfx::rect(0, 0, a.w, a.h), gfx::rect(0, 0, b.w, b.h)]";
    assert_eq!(
        sizes(shapes_with(body, config).unwrap()),
        [(99.0, 9.0), (10.0, 12.0)]
    );
}

// @spec: pkg-gfx.shape.ime
#[test]
fn ime_is_not_drawn_and_its_point_follows_the_enclosing_groups() {
    use yomi_sketch::gfx::{Point, ime_point};
    let shapes = shapes_of(
        "  return gfx::scene {\n    clear(color::rgb(0, 0, 0))\n    clip(0, 0, 100, 100) {\n      translate(5, 7) {\n        ime(10, 20)\n      }\n    }\n  }",
    )
    .unwrap();
    assert_eq!(ime_point(&shapes), Some(Point { x: 15.0, y: 27.0 }));
    assert_eq!(ime_point(&shapes[..1]), None);
}

#[test]
fn fill_stroke_sets_both_and_direct_gfx_ime_returns_ime_shape() {
    use yomi_sketch::gfx::{Point, ime_point};
    let shapes = shapes_of(
        "  let w = color::rgb(1, 1, 1)\n  let b = color::rgb(0, 0, 0)\n  return [gfx::rect(1, 2, 30, 40, gfx::fill_stroke(w, gfx::pen(b, 3))), gfx::ime(12, 34)]",
    )
    .unwrap();
    assert_eq!(
        shapes[0],
        Shape::Rect(
            1.0,
            2.0,
            30.0,
            40.0,
            Paint {
                fill: Some(WHITE),
                stroke: Some(Stroke::new(
                    Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 1.0
                    },
                    3.0
                )),
            }
        )
    );
    assert_eq!(ime_point(&shapes), Some(Point { x: 12.0, y: 34.0 }));
}

#[test]
fn nine_slices_are_images_that_only_stretch() {
    use yomi_sketch::gfx::{Insets, Rect, Size, Sprite};
    let rect = |x, y, w, h| Rect { x, y, w, h };
    let sprite = |w: f64, h: f64| Sprite {
        w: Some(w),
        h: Some(h),
        src: Some(rect(10.0, 20.0, 30.0, 40.0)),
        slice: Some(Insets {
            left: 4.0,
            top: 6.0,
            right: 8.0,
            bottom: 0.0,
        }),
        ..Sprite::new("a.png", 100.0, 200.0)
    };
    let size = Size { w: 64.0, h: 64.0 };
    let pieces = |s: &Sprite| -> Vec<(Rect, Rect)> {
        let of = |p: Sprite| {
            assert!(p.slice.is_none() && p.name == "a.png");
            let to = rect(p.x, p.y, p.w.unwrap(), p.h.unwrap());
            (to, p.src.unwrap())
        };
        s.pieces(size).into_iter().map(of).collect()
    };
    // No bottom border: two rows of three. The corners keep their size, also where the sprite is smaller than the image
    let all = pieces(&sprite(20.0, 100.0));
    assert_eq!(all.len(), 6);
    assert_eq!(
        all[0],
        (rect(100.0, 200.0, 4.0, 6.0), rect(10.0, 20.0, 4.0, 6.0))
    );
    assert_eq!(
        all[4],
        (rect(104.0, 206.0, 8.0, 94.0), rect(14.0, 26.0, 18.0, 34.0))
    );
    // Half of the room for the corners: both sides shrink, and nothing is left between
    let all = pieces(&sprite(6.0, 100.0));
    let to: Vec<Rect> = all.iter().map(|(to, _)| *to).collect();
    assert_eq!(
        to,
        [
            rect(100.0, 200.0, 2.0, 3.0),
            rect(102.0, 200.0, 4.0, 3.0),
            rect(100.0, 203.0, 2.0, 97.0),
            rect(102.0, 203.0, 4.0, 97.0),
        ]
    );
    // Without borders, or with borders wider than the part: one image
    let whole = Sprite::new("a.png", 0.0, 0.0);
    assert_eq!(
        pieces(&whole),
        [(rect(0.0, 0.0, 64.0, 64.0), rect(0.0, 0.0, 64.0, 64.0))]
    );
    let mut wide = sprite(50.0, 50.0);
    wide.src = Some(rect(0.0, 0.0, 10.0, 40.0));
    assert_eq!(pieces(&wide).len(), 1);
}

// @spec: pkg-frame.cost-per-frame
#[test]
fn the_cost_limit_is_counted_again_for_every_frame() {
    let reg = registry();
    let src = "use sketch::frame\n\nlabel start {\n  loop {\n    let mut n = 0\n    for i in 0..200 {\n      n += i\n    }\n    let { dt } = @frame::next([])\n  }\n}\n";
    let program = compile_script(src, "main", &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let frames = |limit: u64| {
        let config = VmConfig::default().max_cost_per_run(Some(limit));
        let mut vm = Vm::new(&program, &reg, config).unwrap();
        for frame in 0..30 {
            if vm.run().is_err() {
                return frame;
            }
            vm.resume(Input::Return(Tick::idle(0.1).into_value()))
                .unwrap();
        }
        30
    };
    assert_eq!(frames(100), 0);
    // one frame fits in the limit, thirty frames together would not
    let mut limit = 100;
    while frames(limit) == 0 {
        limit += 100;
    }
    assert_eq!(frames(limit), 30);
}
