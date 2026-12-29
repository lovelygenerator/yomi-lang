//! Unit tests of turning the shapes of a sketch into meshes: coordinates, fills, strokes and empty shapes.

use super::*;

const RED: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

fn text(s: &str, x: f64, y: f64) -> Shape {
    Shape::Text(Label::new(s, x, y, 10.0))
}

const FILL: Paint = Paint {
    fill: Some(RED),
    stroke: None,
};

const STROKE: Paint = Paint {
    fill: None,
    stroke: Some(Stroke::new(RED, 2.0)),
};

fn bounds(g: &Geometry) -> [f32; 4] {
    let xs = g.positions.iter().map(|p| p[0]);
    let ys = g.positions.iter().map(|p| p[1]);
    [
        xs.clone().fold(f32::MAX, f32::min),
        ys.clone().fold(f32::MAX, f32::min),
        xs.fold(f32::MIN, f32::max),
        ys.fold(f32::MIN, f32::max),
    ]
}

// @spec: sketch-draw.size
#[test]
fn clear_covers_the_canvas_centered_with_y_up() {
    let g = tessellate(&[Shape::Clear(RED)], 200.0, 100.0);
    assert_eq!(bounds(&g), [-100.0, -50.0, 100.0, 50.0]);
    assert_eq!(g.indices.len(), 6);
    assert!(g.colors.iter().all(|c| *c == [1.0, 0.0, 0.0, 1.0]));
}

// @spec: sketch-draw.unset-paint
#[test]
fn a_paint_that_is_not_specified_fills_white() {
    let shapes = [
        Shape::Rect(0.0, 0.0, 10.0, 20.0, Paint::UNSET),
        Shape::Circle(50.0, 50.0, 5.0, Paint::UNSET),
        Shape::Polygon(
            vec![
                Point { x: 0.0, y: 0.0 },
                Point { x: 9.0, y: 0.0 },
                Point { x: 0.0, y: 9.0 },
            ],
            Paint::UNSET,
        ),
    ];
    for shape in shapes {
        let g = tessellate(&[shape], 200.0, 100.0);
        assert!(!g.indices.is_empty());
        assert!(g.colors.iter().all(|c| *c == [1.0, 1.0, 1.0, 1.0]));
    }
}

// @spec: sketch-draw.unset-paint
#[test]
fn a_line_and_text_color_that_are_not_specified_draw_white() {
    let line = tessellate(
        &[Shape::Line(0.0, 50.0, 100.0, 50.0, Stroke::UNSET)],
        100.0,
        100.0,
    );
    assert!(!line.indices.is_empty());
    assert!(line.colors.iter().all(|c| *c == [1.0, 1.0, 1.0, 1.0]));
    let [_, y0, _, y1] = bounds(&line);
    assert!((y1 - y0 - 1.0).abs() < 1e-3);
}

#[test]
fn a_rect_at_the_top_left_maps_to_the_upper_left_of_the_world() {
    let g = tessellate(&[Shape::Rect(0.0, 0.0, 10.0, 20.0, FILL)], 200.0, 100.0);
    assert_eq!(bounds(&g), [-100.0, 30.0, -90.0, 50.0]);
}

#[test]
fn circles_are_polygons_and_strokes_are_bands_around_the_outline() {
    let r = 10.0;
    let fill = tessellate(&[Shape::Circle(50.0, 50.0, r, FILL)], 100.0, 100.0);
    let n = circle_segments(r) as usize;
    assert_eq!(fill.positions.len(), n + 1);
    assert_eq!(fill.indices.len(), n * 3);
    let ring = tessellate(&[Shape::Circle(50.0, 50.0, r, STROKE)], 100.0, 100.0);
    let [x0, _, x1, _] = bounds(&ring);
    assert!((x1 - x0 - 22.0).abs() < 1e-4, "{x0} {x1}");
    assert_eq!(ring.indices.len(), circle_segments(11.0) as usize * 6);
}

#[test]
fn rect_strokes_straddle_the_edges() {
    let g = tessellate(&[Shape::Rect(10.0, 10.0, 20.0, 20.0, STROKE)], 100.0, 100.0);
    assert_eq!(bounds(&g), [-41.0, 19.0, -19.0, 41.0]);
    assert_eq!(g.indices.len(), 4 * 6);
}

#[test]
fn lines_have_their_width_and_empty_shapes_draw_nothing() {
    let g = tessellate(
        &[Shape::Line(0.0, 50.0, 100.0, 50.0, Stroke::new(RED, 4.0))],
        100.0,
        100.0,
    );
    assert_eq!(bounds(&g), [-50.0, -2.0, 50.0, 2.0]);
    let none = tessellate(
        &[
            Shape::Line(5.0, 5.0, 5.0, 5.0, Stroke::new(RED, 4.0)),
            Shape::Circle(0.0, 0.0, 0.0, FILL),
            Shape::Rect(0.0, 0.0, 0.0, 5.0, FILL),
        ],
        100.0,
        100.0,
    );
    assert!(none.indices.is_empty());
}

#[test]
fn text_and_images_split_runs_of_other_shapes() {
    let t = text("a", 0.0, 0.0);
    let img = Shape::Image(Sprite::new("i.png", 0.0, 0.0));
    let c = Shape::Clear(RED);
    let shapes = [c.clone(), c.clone(), t, c.clone(), img, img_free()];
    let kinds: Vec<&str> = split_layers(&shapes)
        .iter()
        .map(|l| match l {
            Layer::Mesh(run) if run.len() == 2 => "mesh2",
            Layer::Mesh(_) => "mesh1",
            Layer::Text(..) => "text",
            Layer::Image(..) => "image",
            Layer::Clip(..) => "clip",
        })
        .collect();
    assert_eq!(kinds, ["mesh2", "text", "mesh1", "image", "mesh1"]);
    assert!(split_layers(&[]).is_empty());
    assert!(tessellate(&shapes[2..3], 10.0, 10.0).indices.is_empty());
}

fn img_free() -> Shape {
    Shape::Line(0.0, 0.0, 1.0, 1.0, Stroke::new(RED, 1.0))
}

// @spec: sketch-draw.alpha
#[test]
fn later_shapes_come_later_and_colors_are_clamped() {
    let over = Color {
        r: 2.0,
        g: -1.0,
        b: 0.5,
        a: 1.0,
    };
    let g = tessellate(
        &[
            Shape::Clear(RED),
            Shape::Rect(
                0.0,
                0.0,
                1.0,
                1.0,
                Paint {
                    fill: Some(over),
                    ..FILL
                },
            ),
        ],
        10.0,
        10.0,
    );
    let last = g.indices[g.indices.len() - 1] as usize;
    assert_eq!(g.colors[last], [1.0, 0.0, 0.5, 1.0]);
    assert!(g.indices[..6].iter().all(|&i| i < 4));
}

fn group(shapes: Vec<Shape>, x: f64, y: f64, rotate: f64, sx: f64, sy: f64) -> Shape {
    Shape::Group(
        shapes,
        Transform {
            x,
            y,
            rotate,
            scale_x: sx,
            scale_y: sy,
        },
    )
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-3)
}

#[test]
fn groups_scale_then_rotate_then_move_and_nest() {
    let rect = Shape::Rect(0.0, 0.0, 10.0, 20.0, FILL);
    let moved = tessellate(
        &[group(vec![rect.clone()], 50.0, 50.0, 0.0, 1.0, 1.0)],
        100.0,
        100.0,
    );
    assert!(near(bounds(&moved), [0.0, -20.0, 10.0, 0.0]));
    // A quarter turn clockwise on the screen: x goes down, y goes left
    let turned = tessellate(
        &[group(
            vec![rect.clone()],
            50.0,
            50.0,
            std::f64::consts::FRAC_PI_2,
            2.0,
            1.0,
        )],
        100.0,
        100.0,
    );
    assert!(
        near(bounds(&turned), [-20.0, -20.0, 0.0, 0.0]),
        "{:?}",
        bounds(&turned)
    );
    let nested = group(
        vec![group(vec![rect], 5.0, 0.0, 0.0, 1.0, 1.0)],
        0.0,
        0.0,
        0.0,
        2.0,
        2.0,
    );
    let g = tessellate(&[nested], 100.0, 100.0);
    assert!(
        near(bounds(&g), [-40.0, 10.0, -20.0, 50.0]),
        "{:?}",
        bounds(&g)
    );
    // Clear covers the canvas whatever the group
    let c = tessellate(
        &[group(vec![Shape::Clear(RED)], 9.0, 9.0, 1.0, 0.5, 0.5)],
        20.0,
        10.0,
    );
    assert_eq!(bounds(&c), [-10.0, -5.0, 10.0, 5.0]);
}

#[test]
fn affine_maps_compose_and_decompose() {
    let t = Transform {
        x: 3.0,
        y: 4.0,
        rotate: 0.5,
        scale_x: 2.0,
        scale_y: -3.0,
    };
    let m = Affine::IDENTITY.then(&Affine::of(&t));
    let (angle, sx, sy) = m.decompose();
    assert!((angle - 0.5).abs() < 1e-12 && (sx - 2.0).abs() < 1e-12 && (sy + 3.0).abs() < 1e-12);
    let (x, y) = m.apply((0.0, 0.0));
    assert_eq!((x, y), (3.0, 4.0));
}

#[test]
fn layers_take_groups_apart_and_keep_their_maps() {
    let t = text("a", 1.0, 2.0);
    let shapes = [
        Shape::Clear(RED),
        group(vec![img_free(), t], 10.0, 0.0, 0.0, 1.0, 1.0),
        img_free(),
    ];
    let layers = split_layers(&shapes);
    assert_eq!(layers.len(), 3);
    let Layer::Mesh(run) = &layers[0] else {
        panic!("{layers:?}");
    };
    assert_eq!(run.len(), 2);
    assert_eq!(run[1].1.e, 10.0);
    let Layer::Text(_, m) = &layers[1] else {
        panic!("{layers:?}");
    };
    assert_eq!(m.apply((1.0, 2.0)), (11.0, 2.0));
    assert_eq!(flatten(&shapes).len(), 4);
}

#[test]
fn polygons_are_cut_into_triangles_even_when_concave() {
    let l = [
        (0.0, 0.0),
        (2.0, 0.0),
        (2.0, 1.0),
        (1.0, 1.0),
        (1.0, 2.0),
        (0.0, 2.0),
    ];
    let tris = triangulate(&l);
    assert_eq!(tris.len(), 4);
    let area: f64 = tris
        .iter()
        .map(|&[a, b, c]| {
            let (a, b, c) = (l[a], l[b], l[c]);
            ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / 2.0
        })
        .sum();
    assert!((area - 3.0).abs() < 1e-12);
    let mut back = l;
    back.reverse();
    assert_eq!(triangulate(&back).len(), 4);
    let points = l
        .iter()
        .map(|&(x, y)| Point {
            x: x * 10.0,
            y: y * 10.0,
        })
        .collect();
    let g = tessellate(&[Shape::Polygon(points, FILL)], 100.0, 100.0);
    assert_eq!(g.indices.len(), 4 * 3);
}

#[test]
fn lines_through_points_have_round_joins() {
    let points: Vec<Point> = [(10.0, 10.0), (50.0, 10.0), (50.0, 50.0)]
        .iter()
        .map(|&(x, y)| Point { x, y })
        .collect();
    let g = tessellate(
        &[Shape::Polyline(points, Stroke::new(RED, 4.0))],
        100.0,
        100.0,
    );
    assert!(
        near(bounds(&g), [-40.0, 0.0, 2.0, 42.0]),
        "{:?}",
        bounds(&g)
    );
}

/// The sum of the areas of the triangles (equal to the area covered only if no triangles overlap).
fn area(g: &Geometry) -> f64 {
    g.indices
        .chunks(3)
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| g.positions[i as usize]);
            f64::from(((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs()) / 2.0
        })
        .sum()
}

#[test]
fn strokes_through_points_do_not_overlap() {
    let pts = |v: &[(f64, f64)]| -> Vec<Point> { v.iter().map(|&(x, y)| Point { x, y }).collect() };
    let pi = std::f64::consts::PI;
    // Two strips of 40 × 4 that share a 2 × 2 corner, and a quarter circle of radius 2 outside the turn (its sides cut a
    // little off)
    let l = tessellate(
        &[Shape::Polyline(
            pts(&[(10.0, 10.0), (50.0, 10.0), (50.0, 50.0)]),
            Stroke::new(RED, 4.0),
        )],
        100.0,
        100.0,
    );
    let want = 316.0 + pi;
    assert!(
        area(&l) <= want + 1e-3 && area(&l) > want - 0.2,
        "{}",
        area(&l)
    );
    // The outline of a 20 × 20 square, 2 wide, with round outer corners
    let square = pts(&[(10.0, 10.0), (30.0, 10.0), (30.0, 30.0), (10.0, 30.0)]);
    let s = tessellate(&[Shape::Polygon(square.clone(), STROKE)], 100.0, 100.0);
    let want = 156.0 + pi;
    assert!(
        area(&s) <= want + 1e-3 && area(&s) > want - 0.2,
        "{}",
        area(&s)
    );
    let mut back = square;
    back.reverse();
    let r = tessellate(&[Shape::Polygon(back, STROKE)], 100.0, 100.0);
    assert!((area(&r) - area(&s)).abs() < 1e-3);
    // Straight on, and repeated points, add nothing at the joins
    let straight = tessellate(
        &[Shape::Polyline(
            pts(&[(0.0, 5.0), (5.0, 5.0), (5.0, 5.0), (10.0, 5.0)]),
            Stroke::new(RED, 2.0),
        )],
        10.0,
        10.0,
    );
    assert!((area(&straight) - 20.0).abs() < 1e-3);
    // A turn back on short segments falls back to a circle at the corner
    let sharp = tessellate(
        &[Shape::Polyline(
            pts(&[(0.0, 0.0), (1.0, 0.0), (0.0, 0.1)]),
            Stroke::new(RED, 4.0),
        )],
        10.0,
        10.0,
    );
    assert!(!sharp.indices.is_empty());
}

#[test]
fn curves_ellipses_and_arcs_reach_their_ends() {
    let p = |x, y| Point { x, y };
    let g = tessellate(
        &[Shape::Bezier(
            p(0.0, 50.0),
            p(30.0, 0.0),
            p(70.0, 0.0),
            p(100.0, 50.0),
            Stroke::new(RED, 2.0),
        )],
        100.0,
        100.0,
    );
    let [x0, _, x1, y1] = bounds(&g);
    assert!(
        (x0 + 51.0).abs() < 1.0 && (x1 - 51.0).abs() < 1.0,
        "{x0} {x1}"
    );
    assert!(y1 > 20.0 && y1 < 40.0, "{y1}");
    let e = tessellate(
        &[Shape::Ellipse(50.0, 50.0, 20.0, 10.0, FILL)],
        100.0,
        100.0,
    );
    // Sides cut the ellipse, so its box is at most a little smaller
    let b = bounds(&e);
    let ideal = [20.0_f32, 10.0, 20.0, 10.0];
    assert!(
        b.iter()
            .zip(ideal)
            .all(|(v, i)| v.abs() <= i + 1e-3 && v.abs() > i - 0.5),
        "{b:?}"
    );
    // A quarter arc from the right edge down (clockwise on the screen)
    let a = tessellate(
        &[Shape::Arc(
            p(50.0, 50.0),
            10.0,
            0.0,
            std::f64::consts::FRAC_PI_2,
            Stroke::new(RED, 2.0),
        )],
        100.0,
        100.0,
    );
    assert!(
        near(bounds(&a), [0.0, -11.0, 11.0, 0.0]),
        "{:?}",
        bounds(&a)
    );
    let none = tessellate(
        &[Shape::Arc(
            p(0.0, 0.0),
            0.0,
            0.0,
            1.0,
            Stroke::new(RED, 2.0),
        )],
        10.0,
        10.0,
    );
    assert!(none.indices.is_empty());
}

fn square(x: f64, y: f64, size: f64, turn_back: bool) -> Vec<Seg> {
    let p = |x, y| Point { x, y };
    let mut corners = [
        p(x, y),
        p(x + size, y),
        p(x + size, y + size),
        p(x, y + size),
    ];
    if turn_back {
        corners.reverse();
    }
    let mut segs = vec![Seg::MoveTo(corners[0])];
    segs.extend(corners[1..].iter().map(|&c| Seg::LineTo(c)));
    segs.push(Seg::Close);
    segs
}

#[test]
fn paths_fill_by_their_rule_and_outlines_drawn_back_cut_holes() {
    let fill =
        |segs: Vec<Seg>, rule| area(&tessellate(&[Shape::Path(segs, FILL, rule)], 200.0, 200.0));
    let both = |back| {
        let mut s = square(0.0, 0.0, 100.0, false);
        s.extend(square(30.0, 30.0, 40.0, back));
        s
    };
    assert!((fill(both(true), FillRule::NonZero) - 8400.0).abs() < 1e-2);
    assert!((fill(both(false), FillRule::NonZero) - 10000.0).abs() < 1e-2);
    assert!((fill(both(false), FillRule::EvenOdd) - 8400.0).abs() < 1e-2);
    // A five-pointed star crosses itself: the even-odd rule leaves its middle empty
    let star: Vec<Seg> = (0..5)
        .map(|k| {
            let a = TAU * f64::from(k * 2) / 5.0;
            let p = Point {
                x: 100.0 + 80.0 * a.sin(),
                y: 100.0 - 80.0 * a.cos(),
            };
            if k == 0 {
                Seg::MoveTo(p)
            } else {
                Seg::LineTo(p)
            }
        })
        .chain([Seg::Close])
        .collect();
    assert!(fill(star.clone(), FillRule::EvenOdd) < fill(star, FillRule::NonZero) - 1000.0);
}

#[test]
fn paths_curve_stroke_and_follow_their_groups() {
    let p = |x, y| Point { x, y };
    // A curve that bulges up to y = 25 (halfway to its control point), stroked 2 wide
    let arch = vec![
        Seg::MoveTo(p(0.0, 50.0)),
        Seg::QuadTo(p(50.0, 0.0), p(100.0, 50.0)),
    ];
    let g = tessellate(
        &[Shape::Path(arch.clone(), STROKE, FillRule::NonZero)],
        100.0,
        100.0,
    );
    let [_, _, _, top] = bounds(&g);
    assert!((top - 26.0).abs() < 0.3, "{top}");
    // A segment after `Close` starts again from the start of the closed outline: two halves of a 10 × 10 square
    let after = vec![
        Seg::MoveTo(p(0.0, 0.0)),
        Seg::LineTo(p(10.0, 0.0)),
        Seg::LineTo(p(10.0, 10.0)),
        Seg::Close,
        Seg::LineTo(p(0.0, 10.0)),
        Seg::LineTo(p(10.0, 10.0)),
    ];
    let g = tessellate(&[Shape::Path(after, FILL, FillRule::NonZero)], 100.0, 100.0);
    assert!((area(&g) - 100.0).abs() < 1e-3, "{}", area(&g));
    let moved = Shape::Group(
        vec![Shape::Path(
            square(0.0, 0.0, 10.0, false),
            FILL,
            FillRule::NonZero,
        )],
        Transform {
            x: 50.0,
            y: 50.0,
            rotate: 0.0,
            scale_x: 2.0,
            scale_y: 2.0,
        },
    );
    let g = tessellate(&[moved], 100.0, 100.0);
    assert!(
        near(bounds(&g), [0.0, -20.0, 20.0, 0.0]),
        "{:?}",
        bounds(&g)
    );
    assert!(
        tessellate(
            &[Shape::Path(Vec::new(), FILL, FillRule::NonZero)],
            10.0,
            10.0
        )
        .indices
        .is_empty()
    );
}

#[test]
fn arcs_in_paths_make_pies_and_circles() {
    let p = |x, y| Point { x, y };
    let fill = |segs: Vec<Seg>| {
        area(&tessellate(
            &[Shape::Path(segs, FILL, FillRule::NonZero)],
            200.0,
            200.0,
        ))
    };
    // Curves are cut into straight pieces, so areas come out a little small
    let pi = std::f64::consts::PI;
    let pie = vec![
        Seg::MoveTo(p(100.0, 100.0)),
        Seg::ArcTo(p(100.0, 100.0), 50.0, 0.0, pi / 2.0),
        Seg::Close,
    ];
    let a = fill(pie);
    assert!((a / (pi * 2500.0 / 4.0) - 1.0).abs() < 0.01, "{a}");
    let circle = vec![
        Seg::MoveTo(p(150.0, 100.0)),
        Seg::ArcTo(p(100.0, 100.0), 50.0, 0.0, TAU),
    ];
    assert!((fill(circle) / (pi * 2500.0) - 1.0).abs() < 0.01);
    // Backwards: the same quarter, drawn the other way round
    let back = vec![
        Seg::MoveTo(p(100.0, 100.0)),
        Seg::ArcTo(p(100.0, 100.0), 50.0, pi / 2.0, 0.0),
        Seg::Close,
    ];
    assert!((fill(back) / (pi * 2500.0 / 4.0) - 1.0).abs() < 0.01);
}

#[test]
fn caps_and_joins_follow_the_paint() {
    let p = |x, y| Point { x, y };
    let with = |cap, join| Paint {
        stroke: Some(Stroke {
            cap,
            join,
            ..Stroke::new(RED, 2.0)
        }),
        ..STROKE
    };
    let line = vec![Seg::MoveTo(p(10.0, 50.0)), Seg::LineTo(p(90.0, 50.0))];
    let width = |cap| {
        let g = tessellate(
            &[Shape::Path(
                line.clone(),
                with(cap, Join::Round),
                FillRule::NonZero,
            )],
            100.0,
            100.0,
        );
        let [x0, _, x1, _] = bounds(&g);
        x1 - x0
    };
    assert!((width(Cap::Butt) - 80.0).abs() < 1e-3);
    assert!((width(Cap::Round) - 82.0).abs() < 1e-2);
    assert!((width(Cap::Square) - 82.0).abs() < 1e-3);
    let square = vec![p(10.0, 10.0), p(30.0, 10.0), p(30.0, 30.0), p(10.0, 30.0)];
    let outline = |join| {
        area(&tessellate(
            &[Shape::Polygon(square.clone(), with(Cap::Butt, join))],
            100.0,
            100.0,
        ))
    };
    assert!(
        (outline(Join::Miter) - 160.0).abs() < 1e-2,
        "{}",
        outline(Join::Miter)
    );
    assert!(
        (outline(Join::Bevel) - 158.0).abs() < 1e-2,
        "{}",
        outline(Join::Bevel)
    );
    assert!(outline(Join::Round) > 158.0 && outline(Join::Round) < 160.0);
}

#[test]
fn lines_take_their_ends_and_corners_from_the_stroke() {
    let p = |x, y| Point { x, y };
    let pen = |cap, join| Stroke {
        cap,
        join,
        ..Stroke::new(RED, 2.0)
    };
    let span = |shape: Shape| {
        let [x0, _, x1, _] = bounds(&tessellate(&[shape], 100.0, 100.0));
        x1 - x0
    };
    let line = |s| Shape::Line(10.0, 50.0, 90.0, 50.0, s);
    assert!((span(line(pen(Cap::Butt, Join::Round))) - 80.0).abs() < 1e-3);
    assert!((span(line(pen(Cap::Round, Join::Round))) - 82.0).abs() < 1e-2);
    assert!((span(line(pen(Cap::Square, Join::Round))) - 82.0).abs() < 1e-3);
    let arc = |s| Shape::Arc(p(50.0, 50.0), 20.0, 0.0, std::f64::consts::PI, s);
    let [_, _, _, y0] = bounds(&tessellate(
        &[arc(pen(Cap::Butt, Join::Round))],
        100.0,
        100.0,
    ));
    let [_, _, _, y1] = bounds(&tessellate(
        &[arc(pen(Cap::Round, Join::Round))],
        100.0,
        100.0,
    ));
    // Both ends point up on the screen, so round ends reach one half width higher
    assert!((y1 - y0 - 1.0).abs() < 0.05, "{y0} {y1}");
    // A right-angle corner: sharp with Miter, cut with Bevel
    let corner = vec![p(10.0, 10.0), p(50.0, 10.0), p(50.0, 50.0)];
    let size = |join| {
        area(&tessellate(
            &[Shape::Polyline(corner.clone(), pen(Cap::Butt, join))],
            100.0,
            100.0,
        ))
    };
    assert!(
        (size(Join::Miter) - (80.0 + 80.0 - 1.0 + 1.0)).abs() < 1e-2,
        "{}",
        size(Join::Miter)
    );
    assert!(
        (size(Join::Bevel) - (80.0 + 80.0 - 1.0 + 0.5)).abs() < 1e-2,
        "{}",
        size(Join::Bevel)
    );
    let curve = Shape::Bezier(
        p(0.0, 50.0),
        p(30.0, 0.0),
        p(70.0, 0.0),
        p(100.0, 50.0),
        pen(Cap::Round, Join::Round),
    );
    assert!(!tessellate(&[curve], 100.0, 100.0).indices.is_empty());
}

#[test]
fn clips_hold_their_layers_and_nested_clips_are_cut_by_the_outer_one() {
    let r = |x, y, w, h| Rect { x, y, w, h };
    let rect = Shape::Rect(0.0, 0.0, 5.0, 5.0, FILL);
    let inner = Shape::Clip(
        r(5.0, 5.0, 100.0, 100.0),
        vec![rect.clone(), text("b", 0.0, 0.0)],
    );
    let shapes = [
        rect.clone(),
        Shape::Clip(r(0.0, 0.0, 20.0, 10.0), vec![rect.clone(), inner]),
        rect.clone(),
    ];
    let layers = split_layers(&shapes);
    assert_eq!(layers.len(), 3);
    let Layer::Clip(outer, inside) = &layers[1] else {
        panic!("{layers:?}");
    };
    assert_eq!(*outer, r(0.0, 0.0, 20.0, 10.0));
    assert!(matches!(inside[0], Layer::Mesh(ref run) if run.len() == 1));
    let Layer::Clip(cut, deeper) = &inside[1] else {
        panic!("{inside:?}");
    };
    assert_eq!(*cut, r(5.0, 5.0, 15.0, 5.0));
    assert!(matches!(deeper[..], [Layer::Mesh(_), Layer::Text(..)]));
}

// @spec: sketch-draw.clear-in-clip
#[test]
fn a_clip_takes_the_box_of_its_mapped_corners_and_a_clear_inside_fills_the_canvas() {
    let clip = Shape::Clip(
        Rect {
            x: 0.0,
            y: 0.0,
            w: 2.0,
            h: 2.0,
        },
        vec![text("a", 0.0, 0.0), Shape::Clear(RED), text("b", 0.0, 0.0)],
    );
    let shapes = [group(
        vec![clip],
        10.0,
        0.0,
        std::f64::consts::FRAC_PI_4,
        1.0,
        1.0,
    )];
    let layers = split_layers(&shapes);
    let kinds: Vec<&str> = layers
        .iter()
        .map(|l| match l {
            Layer::Clip(..) => "clip",
            Layer::Mesh(..) => "mesh",
            _ => "other",
        })
        .collect();
    assert_eq!(kinds, ["clip", "mesh", "clip"]);
    let Layer::Clip(range, _) = &layers[0] else {
        panic!("{layers:?}");
    };
    let d = 2.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert!((range.x - (10.0 - d)).abs() < 1e-9 && range.y.abs() < 1e-9);
    assert!((range.w - 2.0 * d).abs() < 1e-9 && (range.h - 2.0 * d).abs() < 1e-9);
    assert!(matches!(&layers[2], Layer::Clip(again, _) if again == range));
}
