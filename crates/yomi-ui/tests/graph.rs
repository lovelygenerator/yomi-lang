//! What is moved and scaled (`ui::pan`), and parts joined by lines (`ui::graph`, with the feature `graph`).

use yomi_core::{CompileOptions, Registry, Source, Vm, VmConfig, VmErrorKind, Yield, compile};
use yomi_sketch::gfx::{Color, Insets, Paint, Point, Rect, Shape, Size};
use yomi_ui::{Event, Kind, Laid, Node, PlainHost, UiHost, UiInput, UiKey, UiState, input, layout};

const SCREEN: Size = Size { w: 400.0, h: 300.0 };

fn group(kind: Kind, children: Vec<Node>) -> Node {
    Node {
        children,
        ..Node::new(kind)
    }
}

fn boxed(id: &str, w: f64, h: f64) -> Node {
    Node {
        id: Some(id.into()),
        width: Some(w),
        height: Some(h),
        ..Node::new(Kind::Button)
    }
}

fn pan(zoom: (f64, f64, f64), w: f64, h: f64, children: Vec<Node>) -> Node {
    Node {
        id: Some("pan".into()),
        width: Some(w),
        height: Some(h),
        ..group(Kind::Pan(zoom.0, zoom.1, zoom.2), children)
    }
}

fn laid(node: &Node) -> Laid {
    layout(node, SCREEN, &UiState::default(), &PlainHost)
}

fn place(l: &Laid, id: &str) -> Rect {
    l.place(id, &UiState::default()).unwrap()
}

fn at(x: f64, y: f64) -> UiInput {
    let mut i = UiInput::default();
    i.pointer = Some(Point { x, y });
    i
}

/// Every shape, also inside `Clip`.
fn flat(shapes: &[Shape]) -> Vec<&Shape> {
    let mut out = Vec::new();
    for s in shapes {
        match s {
            Shape::Clip(_, inside) => out.extend(flat(inside)),
            s => out.push(s),
        }
    }
    out
}

fn near(a: Rect, b: (f64, f64, f64, f64)) {
    let d = [a.x - b.0, a.y - b.1, a.w - b.2, a.h - b.3];
    assert!(d.iter().all(|d| d.abs() < 0.01), "{a:?} is not {b:?}");
}

/// Two parts in a pan of 100 × 100 whose inside is 300 × 200.
fn map(zoom: (f64, f64, f64)) -> Node {
    let mut far = boxed("far", 40.0, 40.0);
    far.offset = Point { x: 260.0, y: 160.0 };
    let world = Node {
        width: Some(300.0),
        height: Some(200.0),
        ..group(Kind::Stack, vec![boxed("near", 40.0, 40.0), far])
    };
    pan(zoom, 100.0, 100.0, vec![world])
}

// @spec: pkg-ui.layout.pan pkg-ui.show.pan
#[test]
fn a_pan_shows_the_corner_and_is_dragged_in_both_directions_as_far_as_there_is_something() {
    let l = laid(&map((1.0, 1.0, 1.0)));
    let mut state = UiState::default();
    near(l.place("near", &state).unwrap(), (0.0, 0.0, 40.0, 40.0));
    let mut press = at(20.0, 20.0);
    press.pressed = true;
    assert_eq!(input(&l, &mut state, &press, &PlainHost), None);
    input(&l, &mut state, &at(-10.0, 5.0), &PlainHost);
    near(l.place("near", &state).unwrap(), (-30.0, -15.0, 40.0, 40.0));
    let mut release = at(-1000.0, -1000.0);
    release.released = true;
    assert_eq!(input(&l, &mut state, &release, &PlainHost), None);
    near(l.place("far", &state).unwrap(), (60.0, 60.0, 40.0, 40.0));
}

#[test]
fn a_part_in_a_scaled_pan_is_pressed_where_it_is_seen() {
    let l = laid(&map((2.0, 2.0, 2.0)));
    let mut state = UiState::default();
    near(l.place("near", &state).unwrap(), (0.0, 0.0, 80.0, 80.0));
    let mut click = at(75.0, 75.0);
    (click.pressed, click.released) = (true, true);
    let event = input(&l, &mut state, &click, &PlainHost);
    assert_eq!(event, Some(Event::Pressed("near".into())));
    // The arrow goes to the part out of sight, which comes into sight
    let mut keys = UiInput::default();
    keys.keys = vec![UiKey::Right];
    input(&l, &mut state, &keys, &PlainHost);
    assert_eq!(state.focused(), Some("far"));
    near(l.place("far", &state).unwrap(), (20.0, 20.0, 80.0, 80.0));
}

#[test]
fn the_wheel_asks_for_a_scale_and_keeps_the_point_under_the_pointer() {
    let before = laid(&map((1.0, 0.5, 4.0)));
    let mut state = UiState::default();
    state.set_center("pan", Point { x: 150.0, y: 100.0 });
    let mut wheel = at(80.0, 30.0);
    wheel.wheel = 500.0;
    let Some(Event::Changed(id, zoom)) = input(&before, &mut state, &wheel, &PlainHost) else {
        panic!()
    };
    assert_eq!(id, "pan");
    assert!((zoom - 1.0f64.exp()).abs() < 1e-9, "{zoom}");
    let seen = |l: &Laid, state: &UiState| {
        let r = l.place("near", state).unwrap();
        ((80.0 - r.x) / r.w, (30.0 - r.y) / r.h)
    };
    let was = seen(&before, &state);
    let after = laid(&map((zoom, 0.5, 4.0)));
    input(&after, &mut state, &at(80.0, 30.0), &PlainHost);
    let now = seen(&after, &state);
    assert!(
        (was.0 - now.0).abs() < 0.001 && (was.1 - now.1).abs() < 0.001,
        "{was:?} {now:?}"
    );
    // It stops at the greatest scale, and then nothing changes
    wheel.wheel = 9000.0;
    let event = input(&after, &mut state, &wheel, &PlainHost);
    assert_eq!(event, Some(Event::Changed("pan".into(), 4.0)));
    let greatest = laid(&map((4.0, 0.5, 4.0)));
    assert_eq!(input(&greatest, &mut state, &wheel, &PlainHost), None);
}

#[test]
fn the_wheel_moves_a_pan_without_a_range_and_what_fits_is_in_the_middle() {
    let l = laid(&map((1.0, 1.0, 1.0)));
    let mut state = UiState::default();
    let mut wheel = at(50.0, 50.0);
    wheel.wheel = -30.0;
    assert_eq!(input(&l, &mut state, &wheel, &PlainHost), None);
    near(l.place("near", &state).unwrap(), (0.0, -30.0, 40.0, 40.0));
    let small = laid(&map((0.25, 0.25, 0.25)));
    near(place(&small, "near"), (12.5, 25.0, 10.0, 10.0));
}

struct Images;
impl UiHost for Images {
    fn image_size(&self, _: &str) -> Option<Size> {
        Some(Size { w: 30.0, h: 30.0 })
    }
}

#[test]
fn everything_in_a_pan_is_scaled_without_a_group() {
    let ten = Insets {
        left: 10.0,
        top: 10.0,
        right: 10.0,
        bottom: 10.0,
    };
    let mut frame = Node::new(Kind::Image(
        "frame".into(),
        None,
        Some(ten),
        Color::WHITE,
        1.0,
    ));
    (frame.width, frame.height) = (Some(60.0), Some(60.0));
    let text = Node::new(Kind::Text(
        "港".into(),
        10.0,
        Color::WHITE,
        yomi_ui::Align::Start,
    ));
    let row = |children| {
        pan(
            (2.0, 2.0, 2.0),
            400.0,
            300.0,
            vec![group(Kind::Row, children)],
        )
    };
    let node = row(vec![frame, text]);
    let state = UiState::default();
    let shapes = layout(&node, SCREEN, &state, &Images).shapes(&state, &Images);
    let shapes = flat(&shapes);
    assert!(!shapes.iter().any(|s| matches!(s, Shape::Group(..))));
    let images: Vec<_> = (shapes.iter())
        .filter_map(|s| match s {
            Shape::Image(s) => Some((s.w.unwrap(), s.slice)),
            _ => None,
        })
        .collect();
    // The corners grow too, which a host cannot do with `slice`
    assert_eq!(images.len(), 9);
    assert_eq!(images[0], (20.0, None));
    assert!(
        shapes
            .iter()
            .any(|s| matches!(s, Shape::Text(l) if l.size == 20.0))
    );

    let paint = Paint {
        fill: Some(Color::WHITE),
        stroke: None,
    };
    let mut canvas = Node::new(Kind::Canvas(
        vec![Shape::Circle(5.0, 5.0, 5.0, paint)],
        Vec::new(),
    ));
    (canvas.width, canvas.height) = (Some(300.0), Some(200.0));
    let shapes = laid(&row(vec![canvas])).shapes(&state, &PlainHost);
    let shapes = flat(&shapes);
    assert!(matches!(shapes[..], [Shape::Group(_, t)] if (t.scale_x, t.x) == (2.0, 0.0)));
}

#[test]
fn a_slider_a_text_and_a_canvas_in_a_scaled_pan_take_the_point_that_is_seen() {
    let part = |id: &str, kind| Node {
        id: Some(id.into()),
        width: Some(120.0),
        height: Some(30.0),
        ..Node::new(kind)
    };
    let parts = vec![
        part("slider", Kind::Slider(0.0, 0.0, 1.0, 0.0, false)),
        part("text", Kind::TextInput("ab".into(), String::new())),
        part("canvas", Kind::Canvas(Vec::new(), Vec::new())),
    ];
    let node = pan(
        (2.0, 2.0, 2.0),
        400.0,
        300.0,
        vec![group(Kind::Column, parts)],
    );
    let l = laid(&node);
    let mut state = UiState::default();
    let mut on = |id: &str, share: f64| {
        let r = l.place(id, &state).unwrap();
        let mut i = at(r.x + r.w * share, r.y + r.h / 2.0);
        (i.pressed, i.released) = (true, true);
        input(&l, &mut state, &i, &PlainHost)
    };
    assert_eq!(
        on("slider", 0.5),
        Some(Event::Changed("slider".into(), 0.5))
    );
    let Some(Event::Touched(_, _, p)) = on("canvas", 0.25) else {
        panic!()
    };
    assert_eq!((p.x, p.y), (30.0, 15.0));
    on("text", 0.99);
    let ime = l.ime(&state, &PlainHost).unwrap();
    let r = l.place("text", &state).unwrap();
    assert!(
        ime.x > r.x + 40.0 && ime.x < r.x + r.w && ime.y > r.y && ime.y <= r.y + r.h,
        "{ime:?} in {r:?}"
    );
}

#[test]
fn a_pan_shrinks_with_the_screen_and_not_with_its_scale() {
    let mut p = map((3.0, 3.0, 3.0));
    (p.width, p.height) = (None, None);
    let title = Node {
        height: Some(50.0),
        ..Node::new(Kind::Stack)
    };
    let l = laid(&group(Kind::Column, vec![title, p.clone()]));
    let r = place(&l, "pan");
    near(r, (0.0, 50.0, 400.0, 200.0));
    let mut large = p;
    large.children[0].width = Some(3000.0);
    large.children[0].height = Some(3000.0);
    let l = laid(&group(Kind::Column, vec![large]));
    near(place(&l, "pan"), (0.0, 0.0, 400.0, 300.0));
}

fn show(node: &str) -> Result<Vec<yomi_core::Value>, VmErrorKind> {
    let mut reg = Registry::new();
    yomi_ui::register(&mut reg).unwrap();
    let src = format!("use ui\n\nlabel start {{\n  @ui::show({node})\n}}\n");
    let (program, _) = compile(
        &[Source::core("main", &src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    match vm.run() {
        Ok(Yield::Stop { args, .. }) => Ok(args.to_vec()),
        Ok(y) => panic!("{y:?}"),
        Err(e) => Err(e.kind),
    }
}

fn code(node: &str) -> String {
    match show(node) {
        Err(VmErrorKind::CommandFailed { code, .. }) => code.to_string(),
        r => panic!("{node}: {r:?}"),
    }
}

// @spec: pkg-ui.show.pan-min-max
#[test]
fn a_pan_with_a_wrong_scale_is_not_shown() {
    assert_eq!(code("ui::pan(\"p\", zoom: 0.0)"), "ui.invalid_zoom");
    assert_eq!(code("ui::pan(\"p\", min: 2.0)"), "ui.range_reversed");
}

#[cfg(not(feature = "graph"))]
// @spec: pkg-ui.part.graph-feature pkg-ui.rust.feature-graph
#[test]
fn without_the_feature_a_script_with_a_graph_does_not_compile() {
    let mut reg = Registry::new();
    yomi_ui::register(&mut reg).unwrap();
    for (call, code) in [
        ("ui::graph()", "unknown_command"),
        ("ui::link(\"a\", \"b\")", "unknown_command"),
        ("ui::Dir::Right", "path_after_value"),
    ] {
        let src = format!("use ui\n\nlabel start {{\n  let _x = {call}\n}}\n");
        let sources = [Source::core("main", &src)];
        let errors = compile(&sources, &reg, &CompileOptions::default()).unwrap_err();
        assert_eq!(errors[0].code.as_str(), code, "{call}");
    }
}

#[cfg(feature = "graph")]
mod graph {
    use super::*;
    use yomi_ui::Dir;

    fn link(from: &str, to: &str) -> Node {
        Node::new(Kind::Link(
            from.into(),
            to.into(),
            String::new(),
            true,
            false,
        ))
    }

    fn graph(dir: Dir, children: Vec<Node>) -> Node {
        Node {
            gap: 20.0,
            ..group(Kind::Graph(dir, 40.0), children)
        }
    }

    fn tree(dir: Dir) -> Node {
        let mut c = vec![
            boxed("a", 60.0, 30.0),
            boxed("b", 80.0, 30.0),
            boxed("c", 50.0, 40.0),
        ];
        c.extend([link("a", "b"), link("a", "c")]);
        graph(dir, c)
    }

    // @spec: pkg-ui.layout.graph
    #[test]
    fn ranks_go_in_the_direction_and_parts_do_not_overlap() {
        for dir in [Dir::Right, Dir::Left, Dir::Down, Dir::Up] {
            let l = laid(&tree(dir));
            let [a, b, c] = ["a", "b", "c"].map(|id| place(&l, id));
            assert_eq!((b.w, b.h), (80.0, 30.0));
            for r in [b, c] {
                let space = match dir {
                    Dir::Right => r.x - (a.x + a.w),
                    Dir::Left => a.x - (r.x + r.w),
                    Dir::Down => r.y - (a.y + a.h),
                    Dir::Up => a.y - (r.y + r.h),
                };
                assert!(space >= 39.9, "{dir:?}: {space}");
            }
            let apart = match dir {
                Dir::Right | Dir::Left => (b.y - c.y).abs() - 40.0,
                _ => (b.x - c.x).abs() - 80.0,
            };
            assert!(apart >= 9.9, "{dir:?}: {apart}");
        }
    }

    // @spec: pkg-ui.part.graph-children
    #[test]
    fn a_line_goes_from_edge_to_edge_behind_the_parts_and_ends_in_an_arrowhead() {
        let node = graph(
            Dir::Right,
            vec![
                boxed("a", 60.0, 30.0),
                link("a", "b"),
                boxed("b", 60.0, 30.0),
            ],
        );
        let l = laid(&node);
        let shapes = l.shapes(&UiState::default(), &PlainHost);
        let (a, b) = (place(&l, "a"), place(&l, "b"));
        let [Shape::Polyline(line, _), Shape::Polygon(head, paint), ..] = &shapes[..] else {
            panic!("{shapes:?}")
        };
        let (first, last) = (line[0], line[line.len() - 1]);
        assert!((first.x - (a.x + a.w)).abs() < 0.01 && (first.y - (a.y + 15.0)).abs() < 0.01);
        assert!((head[0].x - b.x).abs() < 0.01, "{head:?}");
        assert!(last.x < head[0].x && last.x > first.x);
        assert!(paint.fill.is_some() && paint.stroke.is_none());
        assert!(matches!(shapes[2], Shape::Rect(..)));
    }

    #[test]
    fn a_dashed_line_is_short_lines_and_a_chosen_one_looks_different() {
        let mut chosen = link("a", "b");
        chosen.kind = Kind::Link("a".into(), "b".into(), "近道".into(), false, true);
        let draw = |selected| {
            let l = Node {
                selected,
                ..chosen.clone()
            };
            let node = graph(
                Dir::Right,
                vec![boxed("a", 60.0, 30.0), boxed("b", 60.0, 30.0), l],
            );
            laid(&node).shapes(&UiState::default(), &PlainHost)
        };
        let shapes = draw(false);
        let count = |f: fn(&Shape) -> bool| shapes.iter().filter(|s| f(s)).count();
        assert!(count(|s| matches!(s, Shape::Polyline(..))) > 3);
        assert_eq!(count(|s| matches!(s, Shape::Polygon(..))), 0);
        assert_eq!(count(|s| matches!(s, Shape::Text(l) if l.s == "近道")), 1);
        let color = |shapes: &[Shape]| match &shapes[0] {
            Shape::Polyline(_, s) => s.color,
            s => panic!("{s:?}"),
        };
        assert_ne!(color(&shapes), color(&draw(true)));
    }

    #[test]
    fn a_graph_is_as_large_as_its_drawing_and_in_the_middle_of_a_larger_place() {
        let own = laid(&Node {
            id: Some("g".into()),
            ..tree(Dir::Right)
        });
        let g = place(&own, "g");
        let mut wide = tree(Dir::Right);
        (wide.width, wide.height) = (Some(g.w + 100.0), Some(g.h + 50.0));
        let l = laid(&wide);
        let (a, b) = (place(&own, "a"), place(&l, "a"));
        near(b, (a.x + 50.0, a.y + 25.0, a.w, a.h));
    }

    #[test]
    fn the_same_tree_is_always_laid_out_the_same_and_loops_are_fine() {
        let mut node = tree(Dir::Right);
        node.children
            .extend([link("c", "a"), link("b", "b"), link("a", "b")]);
        assert_eq!(laid(&node), laid(&node));
        let empty = graph(Dir::Right, Vec::new());
        assert!(
            laid(&empty)
                .shapes(&UiState::default(), &PlainHost)
                .is_empty()
        );
    }

    // @spec: pkg-ui.part.graph-children
    #[test]
    fn parts_of_a_graph_are_pressed_and_take_the_focus() {
        let node = tree(Dir::Right);
        let l = laid(&node);
        let b = place(&l, "b");
        let mut state = UiState::default();
        let mut click = at(b.x + 5.0, b.y + 5.0);
        (click.pressed, click.released) = (true, true);
        let event = input(&l, &mut state, &click, &PlainHost);
        assert_eq!(event, Some(Event::Pressed("b".into())));
        let mut keys = UiInput::default();
        keys.keys = vec![UiKey::Left];
        input(&l, &mut state, &keys, &PlainHost);
        assert_eq!(state.focused(), Some("a"));
    }

    // @spec: pkg-ui.part.graph-invalid
    #[test]
    fn a_tree_with_a_wrong_link_is_not_shown() {
        let two = "text(\"a\").id(\"a\"); button(\"b\", \"B\")";
        assert_eq!(code("ui::link(\"a\", \"b\")"), "ui.misplaced_link");
        assert_eq!(
            code(&format!("ui::row() {{ {two}; link(\"a\", \"b\") }}")),
            "ui.misplaced_link"
        );
        assert_eq!(
            code(&format!("ui::graph() {{ {two}; link(\"a\", \"c\") }}")),
            "ui.unknown_link"
        );
        let nested = format!("ui::graph() {{ column() {{ {two} }}; link(\"a\", \"b\") }}");
        assert_eq!(code(&nested), "ui.unknown_link");
        assert_eq!(code("ui::graph(rank_gap: -1.0)"), "ui.negative_size");
        let args = show(&format!("ui::graph() {{ {two}; link(\"a\", \"b\") }}")).unwrap();
        let node = yomi_ui::shown(&args).unwrap();
        assert_eq!(node.children[0].id.as_deref(), Some("a"));
    }

    #[test]
    fn the_lines_in_a_pan_are_scaled() {
        let lines = |zoom| {
            let l = laid(&pan(
                (zoom, zoom, zoom),
                400.0,
                300.0,
                vec![tree(Dir::Right)],
            ));
            let shapes = l.shapes(&UiState::default(), &PlainHost);
            (flat(&shapes).into_iter())
                .filter_map(|s| match s {
                    Shape::Polyline(ps, s) => Some((ps[ps.len() - 1].x - ps[0].x, s.width)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let (one, two) = (lines(1.0), lines(2.0));
        assert_eq!((one.len(), two.len()), (2, 2));
        for (a, b) in one.iter().zip(&two) {
            assert!((b.0 - a.0 * 2.0).abs() < 0.01 && (b.1 - a.1 * 2.0).abs() < 0.01);
        }
    }
}
