//! What the host calls: the places of the parts, the shapes and the input.

use yomi_sketch::frame;
use yomi_sketch::gfx::{self, Color, Point, Rect, Shape, Size, TextQuery, UNSET_COLOR};
use yomi_ui::{
    Align, Anchor, Event, Kind, Laid, Node, Overlay, PartState, PlainHost, Style, StyleImage,
    UiCue, UiHost, UiInput, UiKey, UiSlice, UiState, UiView, input, layout,
};

const SCREEN: Size = Size {
    w: 1000.0,
    h: 600.0,
};

fn group(kind: Kind, children: Vec<Node>) -> Node {
    Node {
        children,
        ..Node::new(kind)
    }
}

fn text(s: &str) -> Node {
    Node::new(Kind::Text(s.into(), 0.0, UNSET_COLOR, Align::Start))
}

fn with_id(id: &str, node: Node) -> Node {
    Node {
        id: Some(id.into()),
        ..node
    }
}

/// An area of the size, which has a place and no look.
fn area(id: &str, w: f64, h: f64) -> Node {
    Node {
        width: Some(w),
        height: Some(h),
        ..with_id(id, Node::new(Kind::Area))
    }
}

fn button(id: &str, caption: &str) -> Node {
    with_id(id, group(Kind::Button, vec![text(caption)]))
}

fn laid(node: &Node) -> Laid {
    layout(node, SCREEN, &UiState::default(), &PlainHost)
}

fn place(l: &Laid, id: &str) -> (f64, f64, f64, f64) {
    let r = l.place(id, &UiState::default()).expect(id);
    let round = |v: f64| (v * 10.0).round() / 10.0;
    (round(r.x), round(r.y), round(r.w), round(r.h))
}

// @spec: pkg-ui.layout.main-axis pkg-ui.layout.containers
#[test]
fn rows_and_columns_leave_gaps_and_share_the_length_left() {
    let mut row = group(
        Kind::Row,
        vec![
            area("a", 100.0, 40.0),
            Node::new(Kind::Spacer),
            area("b", 50.0, 20.0),
            Node {
                grow: 3.0,
                ..Node::new(Kind::Spacer)
            },
            area("c", 50.0, 20.0),
        ],
    );
    row.gap = 10.0;
    let mut column = group(Kind::Column, vec![area("top", 30.0, 30.0), row]);
    column.gap = 5.0;
    column.padding = Some(gfx::Insets {
        left: 20.0,
        top: 10.0,
        right: 20.0,
        bottom: 10.0,
    });
    let l = laid(&column);
    assert_eq!(place(&l, "top"), (20.0, 10.0, 30.0, 30.0));
    assert_eq!(place(&l, "a"), (20.0, 45.0, 100.0, 40.0));
    // 960 - 200 of the parts - 40 of the gaps = 720, a quarter before `b`; the lower parts are in the middle of the row
    assert_eq!(place(&l, "b"), (320.0, 55.0, 50.0, 20.0));
    assert_eq!(place(&l, "c"), (930.0, 55.0, 50.0, 20.0));
}

#[test]
fn a_part_is_put_at_nine_points_of_a_stack() {
    use Anchor::*;
    let all = [
        (TopLeft, 0.0, 0.0),
        (Top, 450.0, 0.0),
        (TopRight, 900.0, 0.0),
        (Left, 0.0, 280.0),
        (Center, 450.0, 280.0),
        (Right, 900.0, 280.0),
        (BottomLeft, 0.0, 560.0),
        (Bottom, 450.0, 560.0),
        (BottomRight, 900.0, 560.0),
    ];
    let children = all.iter().enumerate().map(|(i, (at, ..))| Node {
        anchor: Some(*at),
        ..area(&i.to_string(), 100.0, 40.0)
    });
    let l = laid(&group(Kind::Stack, children.collect()));
    for (i, (at, x, y)) in all.iter().enumerate() {
        assert_eq!(place(&l, &i.to_string()), (*x, *y, 100.0, 40.0), "{at:?}");
    }
    // The root is put on the screen in the same way
    let root = Node {
        anchor: Some(BottomRight),
        offset: Point { x: -10.0, y: -20.0 },
        ..area("a", 100.0, 40.0)
    };
    assert_eq!(place(&laid(&root), "a"), (890.0, 540.0, 100.0, 40.0));
}

// @spec: pkg-ui.layout.size
#[test]
fn margins_offsets_and_limits() {
    let mut a = area("a", 100.0, 40.0);
    a.margin = gfx::Insets {
        left: 5.0,
        top: 6.0,
        right: 7.0,
        bottom: 8.0,
    };
    let mut b = area("b", 100.0, 40.0);
    b.offset = Point { x: 3.0, y: 4.0 };
    b.max_width = Some(60.0);
    b.min_height = Some(50.0);
    let l = laid(&group(Kind::Column, vec![a, b, area("c", 1.0, 1.0)]));
    assert_eq!(place(&l, "a"), (5.0, 6.0, 100.0, 40.0));
    assert_eq!(place(&l, "b"), (3.0, 58.0, 60.0, 50.0));
    // An offset does not move the other parts
    assert_eq!(place(&l, "c"), (0.0, 104.0, 1.0, 1.0));
}

#[test]
fn a_grid_has_columns_of_the_same_width() {
    let mut grid = group(
        Kind::Grid(3),
        (0..5).map(|i| button(&i.to_string(), "x")).collect(),
    );
    grid.gap = 20.0;
    grid.width = Some(340.0);
    grid.anchor = Some(Anchor::TopLeft);
    let l = laid(&grid);
    let (_, _, w, h) = place(&l, "0");
    assert_eq!(w, 100.0);
    assert_eq!(place(&l, "2").0, 240.0);
    assert_eq!(place(&l, "4"), (120.0, h + 20.0, 100.0, h));
}

// @spec: pkg-ui.layout.cross-axis
#[test]
fn align_puts_every_child_across_the_line() {
    let at = |align| {
        let mut row = group(Kind::Row, vec![area("a", 10.0, 20.0)]);
        row.height = Some(100.0);
        row.align = Some(align);
        place(&laid(&row), "a").1
    };
    assert_eq!(at(Align::Start), 0.0);
    assert_eq!(at(Align::Center), 40.0);
    assert_eq!(at(Align::End), 80.0);
}

// @spec: pkg-ui.layout.row-shrink
#[test]
fn text_wraps_only_where_it_does_not_fit() {
    // 24 for each wide letter, 28.8 for a line
    let labels = |node: &Node| -> Vec<gfx::Label> {
        let shapes = laid(node).shapes(&UiState::default(), &PlainHost);
        let labels = shapes.into_iter().filter_map(|s| match s {
            Shape::Text(l) => Some(l),
            _ => None,
        });
        labels.collect()
    };
    let short = labels(&text("あいう"));
    assert_eq!(short[0].max_width, None);
    let mut column = group(Kind::Column, vec![text("あいうえおかきくけこ"), text("下")]);
    column.width = Some(120.0);
    column.anchor = Some(Anchor::TopLeft);
    let long = labels(&column);
    assert_eq!(long[0].max_width, Some(120.0));
    assert!((long[1].y - 57.6).abs() < 0.01, "{}", long[1].y);
    // In a row, a text gives way to the parts of a fixed size
    let row = group(
        Kind::Row,
        vec![text(&"あ".repeat(60)), area("a", 500.0, 10.0)],
    );
    let l = laid(&row);
    assert_eq!(place(&l, "a").2, 500.0);
    assert!(place(&l, "a").0 <= 500.0);
}

#[test]
fn text_is_aligned_in_its_width() {
    let shape = |align| {
        let mut t = Node::new(Kind::Text("ab".into(), 20.0, Color::WHITE, align));
        t.width = Some(200.0);
        let shapes = laid(&t).shapes(&UiState::default(), &PlainHost);
        let [Shape::Text(l)] = &shapes[..] else {
            panic!("{shapes:?}")
        };
        (l.x, l.anchor)
    };
    assert_eq!(shape(Align::Start), (0.0, gfx::Anchor::TopLeft));
    assert_eq!(shape(Align::Center), (100.0, gfx::Anchor::Top));
    assert_eq!(shape(Align::End), (200.0, gfx::Anchor::TopRight));
}

/// Images of 200 × 100, a font for buttons, and a frame for the style `window`.
struct Host;

impl UiHost for Host {
    fn measure(&self, query: &TextQuery<'_>) -> Size {
        assert_eq!(query.font, Some("title"));
        Size { w: 77.0, h: 33.0 }
    }

    fn image_size(&self, name: &str) -> Option<Size> {
        (name == "photo").then_some(Size { w: 200.0, h: 100.0 })
    }

    fn style(&self, name: &str, state: PartState) -> Option<Style> {
        let mut s = Style::default();
        match name {
            "button" => {
                s.font = Some("title".into());
                s.text_color = Some(match state {
                    PartState::Focused => Color::WHITE,
                    _ => Color::BLACK,
                });
            }
            "window" => {
                s.image = Some(StyleImage {
                    name: "frame".into(),
                    slice: None,
                    tint: Color::WHITE,
                });
            }
            _ => return None,
        }
        Some(s)
    }
}

// @spec: pkg-ui.host.measure pkg-ui.look.inherited-text
#[test]
fn the_host_gives_the_sizes_and_the_looks() {
    let image = |w, h| Node {
        width: w,
        height: h,
        ..with_id(
            "i",
            Node::new(Kind::Image("photo".into(), None, None, Color::WHITE, 1.0)),
        )
    };
    let size = |n: &Node| {
        let l = layout(n, SCREEN, &UiState::default(), &Host);
        let p = place(&l, "i");
        (p.2, p.3)
    };
    assert_eq!(size(&image(None, None)), (200.0, 100.0));
    // The other side follows
    assert_eq!(size(&image(Some(50.0), None)), (50.0, 25.0));
    assert_eq!(size(&image(Some(50.0), Some(50.0))), (50.0, 50.0));

    let b = Node {
        anchor: Some(Anchor::TopLeft),
        ..button("b", "OK")
    };
    let l = layout(&b, SCREEN, &UiState::default(), &Host);
    assert_eq!(place(&l, "b"), (0.0, 0.0, 77.0, 33.0));
    let color = |state: &UiState| {
        let shapes = l.shapes(state, &Host);
        let [Shape::Text(t)] = &shapes[..] else {
            panic!("{shapes:?}")
        };
        assert_eq!(t.font.as_deref(), Some("title"));
        t.color
    };
    // The text in a button follows the state of the button, without laying out again
    let mut state = UiState::default();
    assert_eq!(color(&state), Color::BLACK);
    state.focus(Some("b"));
    assert_eq!(color(&state), Color::WHITE);

    let mut panel = group(Kind::Panel, vec![]);
    panel.style = Some("window".into());
    let shapes = layout(&panel, SCREEN, &UiState::default(), &Host).shapes(&state, &Host);
    assert!(matches!(&shapes[..], [Shape::Image(s)] if s.name == "frame" && s.w == Some(1000.0)));
}

fn click(at: (f64, f64), l: &Laid, state: &mut UiState) -> Option<Event> {
    let mut i = UiInput::default();
    i.pointer = Some(Point { x: at.0, y: at.1 });
    i.pressed = true;
    assert_eq!(input(l, state, &i, &PlainHost), None);
    i.pressed = false;
    i.released = true;
    input(l, state, &i, &PlainHost)
}

fn move_to(at: (f64, f64)) -> UiInput {
    let mut i = UiInput::default();
    i.pointer = Some(Point { x: at.0, y: at.1 });
    i
}

fn press_key(k: UiKey, l: &Laid, state: &mut UiState) -> Option<Event> {
    let mut i = UiInput::default();
    i.keys = vec![k];
    input(l, state, &i, &PlainHost)
}

#[test]
fn a_click_is_a_press_and_a_release_on_the_same_part() {
    let l = laid(&group(
        Kind::Column,
        vec![
            area("a", 100.0, 40.0),
            area("b", 100.0, 40.0),
            Node {
                enabled: false,
                ..area("off", 100.0, 40.0)
            },
        ],
    ));
    let mut s = UiState::default();
    assert_eq!(
        click((10.0, 50.0), &l, &mut s),
        Some(Event::Pressed("b".into()))
    );
    assert_eq!(s.focused(), Some("b"));
    assert_eq!(click((10.0, 90.0), &l, &mut s), None);
    assert_eq!(click((500.0, 50.0), &l, &mut s), None);
    // Pressed on `a`, let go on `b`
    let mut i = move_to((10.0, 10.0));
    i.pressed = true;
    assert_eq!(input(&l, &mut s, &i, &PlainHost), None);
    let mut i = move_to((10.0, 50.0));
    i.released = true;
    assert_eq!(input(&l, &mut s, &i, &PlainHost), None);
    assert_eq!(s.hovered(), Some("b"));
    // Both in one call
    let mut i = move_to((10.0, 10.0));
    (i.pressed, i.released) = (true, true);
    assert_eq!(
        input(&l, &mut s, &i, &PlainHost),
        Some(Event::Pressed("a".into()))
    );
}

#[test]
fn a_panel_and_a_disabled_part_cover_what_is_behind() {
    let front = |node| group(Kind::Stack, vec![area("back", 100.0, 100.0), node]);
    for node in [
        Node {
            width: Some(100.0),
            height: Some(100.0),
            ..group(Kind::Panel, vec![])
        },
        Node {
            enabled: false,
            ..area("off", 100.0, 100.0)
        },
    ] {
        let l = laid(&front(node));
        assert_eq!(click((50.0, 50.0), &l, &mut UiState::default()), None);
    }
}

#[test]
fn a_check_gives_its_other_state() {
    for on in [false, true] {
        let l = laid(&with_id("c", Node::new(Kind::Check(on, String::new()))));
        let want = Some(Event::Changed("c".into(), if on { 0.0 } else { 1.0 }));
        assert_eq!(click((5.0, 5.0), &l, &mut UiState::default()), want);
    }
}

fn slider(value: f64, step: f64) -> Node {
    Node {
        width: Some(112.0),
        ..with_id("s", Node::new(Kind::Slider(value, 0.0, 10.0, step, false)))
    }
}

/// The left edge of the knob (the last shape).
fn knob(l: &Laid, s: &UiState) -> f64 {
    match l.shapes(s, &PlainHost).last() {
        Some(Shape::Rect(x, ..)) => *x,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_slider_moves_while_dragged_and_changes_once_when_let_go() {
    let l = laid(&slider(2.0, 1.0));
    let mut s = UiState::default();
    assert_eq!(knob(&l, &s), 20.0);
    let mut i = move_to((26.0, 5.0));
    i.pressed = true;
    assert_eq!(input(&l, &mut s, &i, &PlainHost), None);
    for x in [50.0, 79.0, 300.0, 78.0] {
        assert_eq!(input(&l, &mut s, &move_to((x, 200.0)), &PlainHost), None);
    }
    assert_eq!(knob(&l, &s), 70.0);
    let mut i = move_to((78.0, 200.0));
    i.released = true;
    assert_eq!(
        input(&l, &mut s, &i, &PlainHost),
        Some(Event::Changed("s".into(), 7.0))
    );
    // Without a change, there is no event
    assert_eq!(click((26.0, 5.0), &l, &mut UiState::default()), None);
}

#[test]
fn arrow_keys_step_a_slider() {
    let run = |value, step, key| {
        let l = laid(&slider(value, step));
        let mut s = UiState::default();
        s.focus(Some("s"));
        press_key(key, &l, &mut s)
    };
    let changed = |v| Some(Event::Changed("s".into(), v));
    assert_eq!(run(2.0, 1.0, UiKey::Right), changed(3.0));
    assert_eq!(run(2.0, 0.0, UiKey::Left), changed(1.5));
    assert_eq!(run(10.0, 1.0, UiKey::Right), None);
}

// @spec: pkg-ui.keys.returned
#[test]
fn keys_move_the_focus_in_order_and_by_direction() {
    let row = |a: &str, b: &str| group(Kind::Row, vec![area(a, 100.0, 40.0), area(b, 100.0, 40.0)]);
    let mut tree = group(Kind::Column, vec![row("a", "b"), row("c", "d")]);
    tree.children[1].children[1].focus_order = -1;
    let l = laid(&tree);
    assert_eq!(l.focusable(), ["d", "a", "b", "c"]);
    let mut s = UiState::default();
    let mut go = |k| {
        assert_eq!(press_key(k, &l, &mut s), None);
        s.focused().unwrap().to_string()
    };
    assert_eq!(go(UiKey::Next), "d");
    assert_eq!(go(UiKey::Next), "a");
    assert_eq!(go(UiKey::Previous), "d");
    assert_eq!(go(UiKey::Previous), "c");
    assert_eq!(go(UiKey::Up), "a");
    assert_eq!(go(UiKey::Right), "b");
    assert_eq!(go(UiKey::Right), "b");
    assert_eq!(go(UiKey::Down), "d");
    assert_eq!(go(UiKey::Left), "c");
    assert_eq!(
        press_key(UiKey::Accept, &l, &mut s),
        Some(Event::Pressed("c".into()))
    );
    assert_eq!(press_key(UiKey::Cancel, &l, &mut s), Some(Event::Dismissed));
    // The part with the focus is gone from the next tree
    let l = laid(&row("a", "b"));
    assert_eq!(input(&l, &mut s, &UiInput::default(), &PlainHost), None);
    assert_eq!(s.focused(), None);
}

fn list() -> Node {
    let items = (0..10).map(|i| area(&i.to_string(), 100.0, 40.0)).collect();
    Node {
        width: Some(100.0),
        height: Some(100.0),
        anchor: Some(Anchor::TopLeft),
        ..with_id("list", group(Kind::Scroll, items))
    }
}

#[test]
fn a_scroll_follows_the_wheel_and_the_focus_and_cuts_off_the_rest() {
    let l = laid(&list());
    let mut s = UiState::default();
    // Cut off: nothing answers below the window
    assert_eq!(click((50.0, 130.0), &l, &mut s), None);
    let mut i = move_to((50.0, 50.0));
    i.wheel = -60.0;
    input(&l, &mut s, &i, &PlainHost);
    assert_eq!(s.scroll("list"), 60.0);
    assert_eq!(s.hovered(), Some("2"));
    i.wheel = -1000.0;
    input(&l, &mut s, &i, &PlainHost);
    assert_eq!(s.scroll("list"), 300.0);
    s.focus(Some("9"));
    press_key(UiKey::Next, &l, &mut s);
    assert_eq!((s.focused(), s.scroll("list")), (Some("0"), 0.0));
    for _ in 0..3 {
        press_key(UiKey::Down, &l, &mut s);
    }
    assert_eq!((s.focused(), s.scroll("list")), (Some("3"), 60.0));

    let mut tree = list();
    tree.children[0] = text("a");
    let shapes = laid(&tree).shapes(&s, &PlainHost);
    let [Shape::Clip(r, inside)] = &shapes[..] else {
        panic!("{shapes:?}")
    };
    assert_eq!((r.w, r.h), (100.0, 100.0));
    assert!(matches!(&inside[0], Shape::Text(t) if t.y == -60.0));
}

// @spec: pkg-ui.layout.row-shrink
#[test]
fn a_scroll_inside_other_parts_takes_the_height_left() {
    let items = (0..50).map(|i| area(&i.to_string(), 100.0, 40.0)).collect();
    let list = with_id("list", group(Kind::Scroll, items));
    let row = with_id(
        "row",
        group(Kind::Row, vec![list, area("side", 50.0, 50.0)]),
    );
    let mut screen = group(
        Kind::Column,
        vec![
            area("title", 100.0, 60.0),
            Node { grow: 1.0, ..row },
            area("foot", 100.0, 40.0),
        ],
    );
    screen.padding = Some(gfx::Insets {
        left: 10.0,
        top: 10.0,
        right: 10.0,
        bottom: 10.0,
    });
    let l = laid(&screen);
    assert_eq!(place(&l, "row"), (10.0, 70.0, 980.0, 480.0));
    assert_eq!(place(&l, "list").3, 480.0);
    assert_eq!(place(&l, "foot").1, 550.0);
}

#[test]
fn dragging_a_list_scrolls_it_and_presses_nothing() {
    let l = laid(&list());
    let mut s = UiState::default();
    let mut i = move_to((50.0, 90.0));
    i.pressed = true;
    input(&l, &mut s, &i, &PlainHost);
    input(&l, &mut s, &move_to((50.0, 60.0)), &PlainHost);
    let mut i = move_to((50.0, 40.0));
    i.released = true;
    assert_eq!(input(&l, &mut s, &i, &PlainHost), None);
    assert_eq!(s.scroll("list"), 50.0);
    // A small move is still a press
    let mut i = move_to((50.0, 20.0));
    i.pressed = true;
    input(&l, &mut s, &i, &PlainHost);
    let mut i = move_to((50.0, 23.0));
    i.released = true;
    assert_eq!(
        input(&l, &mut s, &i, &PlainHost),
        Some(Event::Pressed("1".into()))
    );
}

#[test]
fn a_gauge_fills_by_its_share() {
    let width = |value, max| {
        let g = Node {
            width: Some(200.0),
            ..Node::new(Kind::Gauge(value, max))
        };
        let shapes = laid(&g).shapes(&UiState::default(), &PlainHost);
        match &shapes[..] {
            [_] => 0.0,
            [_, Shape::Rect(_, _, w, ..)] => *w,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(width(25.0, 100.0), 50.0);
    assert_eq!(width(300.0, 100.0), 200.0);
    assert_eq!(width(-1.0, 100.0), 0.0);
    assert_eq!(width(1.0, 0.0), 0.0);
}

#[test]
fn the_action_of_a_part_is_read_by_its_id() {
    let mut b = button("menu", "メニュー");
    b.action = Some("open_menu".into());
    let l = laid(&b);
    assert_eq!(l.action("menu"), Some("open_menu"));
    assert_eq!(l.action("other"), None);
}

#[test]
fn the_input_of_a_frame_becomes_the_input_of_a_tree() {
    let f = frame::Input {
        mouse: Some(Point { x: 1.0, y: 2.0 }),
        mouse_pressed: vec!["right".into()],
        mouse_released: vec!["left".into()],
        keys_down: vec!["ShiftLeft".into()],
        keys_pressed: vec!["Tab".into(), "KeyA".into(), "Space".into()],
        pads_pressed: vec!["DPadUp".into(), "East".into()],
        wheel: 3.0,
        ..frame::Input::default()
    };
    let i = UiInput::from(&f);
    assert!(!i.pressed && i.released);
    assert_eq!((i.pointer, i.wheel), (f.mouse, 3.0));
    let keys = [UiKey::Previous, UiKey::Space, UiKey::Up, UiKey::Cancel];
    assert_eq!(i.keys, keys);
}

// @spec: pkg-ui.rust.unknown-id
#[test]
fn a_tree_that_scripts_did_not_check_does_not_panic() {
    let bad = Node {
        width: Some(f64::NAN),
        height: Some(-1.0),
        gap: f64::INFINITY,
        grow: -2.0,
        ..group(
            Kind::Grid(-3),
            vec![with_id(
                "s",
                Node::new(Kind::Slider(0.0, 5.0, 1.0, -1.0, false)),
            )],
        )
    };
    let l = laid(&bad);
    let mut s = UiState::default();
    l.shapes(&s, &PlainHost);
    click((0.0, 0.0), &l, &mut s);
    let empty = Rect {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
    };
    assert_ne!(l.place("s", &s).map(|r| r.x), Some(empty.x - 1.0));
}

// @spec: pkg-ui.rust.ui-view pkg-ui.rust.frame
#[test]
fn a_view_puts_the_shown_tree_in_front_of_the_overlays() {
    let overlay = |id: &str, node: Node| Overlay {
        id: id.into(),
        node,
    };
    let menu = Node {
        action: Some("open_menu".into()),
        ..area("menu", 100.0, 100.0)
    };
    let overlays = [overlay("hud", text("HP")), overlay("menu", menu)];
    let mut slice = UiSlice::default();
    slice.overlays = overlays.to_vec();
    let shown = area("ok", 50.0, 50.0);
    let mut view = UiView::default();
    let mut press = |shown: Option<&Node>, x: f64| {
        let mut i = move_to((x, 10.0));
        (i.pressed, i.released) = (true, true);
        let f = view.frame(shown, &slice, SCREEN, &PlainHost, &i);
        (f.event, f.action)
    };
    let menu = Some("open_menu".to_string());
    assert_eq!(press(None, 10.0), (None, menu.clone()));
    let ok = Event::Pressed("ok".into());
    assert_eq!(press(Some(&shown), 10.0), (Some(ok), None));
    assert_eq!(press(Some(&shown), 80.0), (None, menu));

    let mut keys = UiInput::default();
    keys.keys = vec![UiKey::Cancel];
    let f = view.frame(None, &slice, SCREEN, &PlainHost, &keys);
    assert_eq!((f.event, f.action), (None, None));
    assert!(matches!(&f.shapes[0], Shape::Text(t) if t.s == "HP"));
}

fn picker(index: i64) -> Node {
    let options = vec!["Low".into(), "Middle".into(), "High".into()];
    with_id("quality", Node::new(Kind::Picker(options, index)))
}

// @spec: pkg-ui.show.picker
#[test]
fn a_picker_goes_around_its_choices_by_the_arrows_and_the_pointer() {
    let l = laid(&picker(0));
    let mut s = UiState::default();
    let changed = |to: f64| Some(Event::Changed("quality".into(), to));
    press_key(UiKey::Next, &l, &mut s);
    assert_eq!(press_key(UiKey::Right, &l, &mut s), changed(1.0));
    assert_eq!(press_key(UiKey::Left, &l, &mut s), changed(2.0));
    assert_eq!(press_key(UiKey::Accept, &l, &mut s), changed(1.0));
    let (x, y, w, h) = place(&l, "quality");
    assert_eq!(click((x + 5.0, y + h / 2.0), &l, &mut s), changed(2.0));
    assert_eq!(click((x + w / 2.0, y + h / 2.0), &l, &mut s), changed(1.0));
    // It is as wide as its widest choice, so that it does not change its size
    assert_eq!((w, h), {
        let (_, _, w, h) = place(&laid(&picker(1)), "quality");
        (w, h)
    });
    let texts: Vec<_> = l
        .shapes(&UiState::default(), &PlainHost)
        .into_iter()
        .filter_map(|s| match s {
            Shape::Text(t) => Some(t.s),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["‹", "Low", "›"]);

    let one = with_id("quality", Node::new(Kind::Picker(vec!["Low".into()], 0)));
    let l = laid(&one);
    press_key(UiKey::Next, &l, &mut s);
    assert_eq!(press_key(UiKey::Right, &l, &mut s), None);
}

/// A list of buttons, with a dialog written inside the list when it is open.
fn asking(open: bool) -> Node {
    let mut list = vec![button("a", "A"), button("b", "B")];
    if open {
        let ask = group(Kind::Panel, vec![button("yes", "Yes"), button("no", "No")]);
        list.insert(1, group(Kind::Dialog, vec![ask]));
    }
    with_id("list", group(Kind::Scroll, list))
}

// @spec: pkg-ui.part.dialog pkg-ui.look.dialog-focus
#[test]
fn a_dialog_covers_the_screen_and_takes_the_input_until_it_is_gone() {
    let (closed, open) = (laid(&asking(false)), laid(&asking(true)));
    let mut s = UiState::default();
    press_key(UiKey::Next, &closed, &mut s);
    press_key(UiKey::Next, &closed, &mut s);
    assert_eq!(s.focused(), Some("b"));

    // The dialog takes no room in the list, and what it holds is in the center of the screen
    assert_eq!(place(&open, "b"), place(&closed, "b"));
    assert_eq!(open.focusable(), ["yes", "no"]);
    let (x, _, w, _) = place(&open, "yes");
    assert!((x + w / 2.0 - SCREEN.w / 2.0).abs() < 20.0);
    let (x, y, ..) = place(&open, "a");
    assert_eq!(click((x + 5.0, y + 5.0), &open, &mut s), None);
    assert_eq!(s.focused(), None);
    assert!(open.covers(&s, Point { x: 990.0, y: 590.0 }));
    let shapes = open.shapes(&s, &PlainHost);
    let full = shapes.iter().position(
        |s| matches!(s, Shape::Rect(x, y, w, h, _) if (*x, *y, *w, *h) == (0.0, 0.0, SCREEN.w, SCREEN.h)),
    );
    let list = shapes.iter().position(|s| matches!(s, Shape::Clip(..)));
    assert!(full > list, "{full:?} {list:?}");

    press_key(UiKey::Next, &open, &mut s);
    let yes = press_key(UiKey::Accept, &open, &mut s);
    assert_eq!(yes, Some(Event::Pressed("yes".into())));
    // The part that had the focus before the dialog has it again
    input(&closed, &mut s, &UiInput::default(), &PlainHost);
    assert_eq!(s.focused(), Some("b"));

    let ids: Vec<_> = asking(true)
        .operable()
        .into_iter()
        .filter_map(|n| n.id.clone())
        .collect();
    assert_eq!(ids, ["yes", "no"]);
}

// @spec: pkg-ui.look.selected pkg-ui.keys.focus-outline
#[test]
fn a_chosen_part_keeps_its_look_and_adds_the_outline_of_the_focus() {
    let node = Node {
        selected: true,
        ..button("a", "A")
    };
    let l = laid(&node);
    let mut s = UiState::default();
    let paint = |s: &UiState| match &l.shapes(s, &PlainHost)[0] {
        Shape::Rect(.., paint) => *paint,
        other => panic!("{other:?}"),
    };
    let chosen = yomi_ui::Theme::dark()
        .style("button", PartState::Selected)
        .unwrap();
    assert_eq!(paint(&s).fill, chosen.fill);
    assert_eq!(paint(&s).stroke, None);
    press_key(UiKey::Next, &l, &mut s);
    assert_eq!(paint(&s).fill, chosen.fill);
    assert!(paint(&s).stroke.is_some());
}

// @spec: pkg-ui.look.tooltip
#[test]
fn a_tooltip_is_shown_next_to_the_part_and_stays_on_the_screen() {
    let tip = |anchor| Node {
        tooltip: Some("Saves the game".into()),
        anchor: Some(anchor),
        ..button("save", "Save")
    };
    let shown = |l: &Laid, s: &UiState| {
        l.shapes(s, &PlainHost).into_iter().find_map(|s| match s {
            Shape::Text(t) if t.s == "Saves the game" => Some((t.x, t.y)),
            _ => None,
        })
    };
    let l = laid(&tip(Anchor::TopLeft));
    let mut s = UiState::default();
    assert_eq!(shown(&l, &s), None);
    input(&l, &mut s, &move_to((5.0, 5.0)), &PlainHost);
    let (_, y, _, h) = place(&l, "save");
    assert!(shown(&l, &s).unwrap().1 > y + h);

    let l = laid(&tip(Anchor::BottomRight));
    let mut s = UiState::default();
    press_key(UiKey::Next, &l, &mut s);
    let (x, y) = shown(&l, &s).unwrap();
    assert!(y < place(&l, "save").1);
    assert!(x + 14.0 * 8.0 <= SCREEN.w, "{x}");
}

// @spec: pkg-ui.rust.cue
#[test]
fn a_tilted_stick_moves_once_and_a_view_tells_the_cues() {
    let node = group(Kind::Column, vec![button("a", "A"), button("b", "B")]);
    let mut view = UiView::default();
    let mut step = |given: &UiInput| {
        let f = view.frame(Some(&node), &UiSlice::default(), SCREEN, &PlainHost, given);
        (view.state().focused().map(str::to_string), f.cues)
    };
    let mut down = UiInput::default();
    down.stick = Point { x: 0.1, y: 0.9 };
    let still = UiInput::default();
    assert_eq!(step(&down), (Some("a".into()), vec![UiCue::Focus]));
    assert_eq!(step(&down), (Some("a".into()), vec![]));
    assert_eq!(step(&still), (Some("a".into()), vec![]));
    assert_eq!(step(&down), (Some("b".into()), vec![UiCue::Focus]));
    let mut accept = UiInput::default();
    accept.keys = vec![UiKey::Accept];
    assert_eq!(step(&accept).1, [UiCue::Press]);
    assert_eq!(step(&move_to((5.0, 5.0))).1, [UiCue::Hover]);
    accept.keys = vec![UiKey::Cancel];
    assert_eq!(step(&accept).1, [UiCue::Back]);
}

// @spec: pkg-ui.layout.root pkg-ui.shapes.coordinates
#[test]
fn the_root_is_put_on_the_screen_and_shapes_are_in_pixels_from_its_top_left() {
    let root = Node {
        anchor: Some(Anchor::BottomRight),
        ..area("r", 100.0, 40.0)
    };
    assert_eq!(place(&laid(&root), "r"), (900.0, 560.0, 100.0, 40.0));
    let mut bar = Node::new(Kind::Gauge(1.0, 1.0));
    (bar.width, bar.height) = (Some(1200.0), Some(40.0));
    bar.anchor = Some(Anchor::BottomLeft);
    let shapes = laid(&bar).shapes(&UiState::default(), &PlainHost);
    let widest = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Rect(x, y, w, h, _) => Some((*x, *y, *w, *h)),
            _ => None,
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .unwrap_or_else(|| panic!("{shapes:?}"));
    // Wider than the screen: the shape goes out of it
    assert_eq!(widest, (0.0, 560.0, 1200.0, 40.0));
}

// @spec: pkg-ui.types.align-stretch
#[test]
fn stretch_aligns_the_lines_of_a_text_as_start_does() {
    let shape = |align| {
        let mut t = Node::new(Kind::Text("ab".into(), 20.0, Color::WHITE, align));
        t.width = Some(200.0);
        let shapes = laid(&t).shapes(&UiState::default(), &PlainHost);
        let [Shape::Text(l)] = &shapes[..] else {
            panic!("{shapes:?}")
        };
        (l.x, l.anchor)
    };
    assert_eq!(shape(Align::Stretch), shape(Align::Start));
}

// @spec: pkg-ui.part.inside-button
#[test]
fn the_parts_inside_a_button_do_not_answer() {
    let inner = Node {
        width: Some(60.0),
        height: Some(30.0),
        ..button("inner", "in")
    };
    let outer = Node {
        anchor: Some(Anchor::TopLeft),
        ..with_id("outer", group(Kind::Button, vec![inner]))
    };
    let l = laid(&outer);
    assert_eq!(l.focusable(), ["outer"]);
    let (x, y, ..) = place(&l, "inner");
    let mut s = UiState::default();
    assert_eq!(
        click((x + 5.0, y + 5.0), &l, &mut s),
        Some(Event::Pressed("outer".into()))
    );
}

// @spec: pkg-ui.keys.overlay
#[test]
fn keys_do_not_reach_the_overlays() {
    let menu = Node {
        action: Some("open_menu".into()),
        anchor: Some(Anchor::TopLeft),
        ..button("menu", "Menu")
    };
    let mut slice = UiSlice::default();
    slice.overlays = vec![Overlay {
        id: "hud".into(),
        node: menu,
    }];
    let mut view = UiView::default();
    for key in [UiKey::Next, UiKey::Accept, UiKey::Down, UiKey::Accept] {
        let mut keys = UiInput::default();
        keys.keys = vec![key];
        let f = view.frame(None, &slice, SCREEN, &PlainHost, &keys);
        assert_eq!((f.event, f.action), (None, None), "{key:?}");
        assert_eq!(view.state().focused(), None, "{key:?}");
    }
    // The pointer does
    let mut i = move_to((5.0, 5.0));
    (i.pressed, i.released) = (true, true);
    let f = view.frame(None, &slice, SCREEN, &PlainHost, &i);
    assert_eq!(f.action.as_deref(), Some("open_menu"));
}

/// A look named `fancy` whose texts are of another color.
struct Fancy;

const FANCY: Color = Color {
    r: 1.0,
    g: 0.0,
    b: 1.0,
    a: 1.0,
};

impl UiHost for Fancy {
    fn style(&self, name: &str, _state: PartState) -> Option<Style> {
        let mut s = Style::default();
        s.text_color = Some(FANCY);
        (name == "fancy").then_some(s)
    }
}

// @spec: pkg-ui.part.style
#[test]
fn the_style_of_a_part_of_choices_is_the_look_of_its_items_and_its_tooltip_is_on_them() {
    let options: Vec<String> = ["one", "two"].iter().map(|s| s.to_string()).collect();
    for kind in [Kind::Radio(options.clone(), 0, 1), Kind::Tabs(options, 0)] {
        let node = Node {
            style: Some("fancy".into()),
            tooltip: Some("Pick one".into()),
            anchor: Some(Anchor::TopLeft),
            ..with_id("c", Node::new(kind.clone()))
        };
        let l = layout(&node, SCREEN, &UiState::default(), &Fancy);
        let texts = |s: &UiState| -> Vec<(String, Color, f64, f64)> {
            let shapes = l.shapes(s, &Fancy);
            let texts = shapes.into_iter().filter_map(|s| match s {
                Shape::Text(t) => Some((t.s, t.color, t.x, t.y)),
                _ => None,
            });
            texts.collect()
        };
        let mut s = UiState::default();
        let items = texts(&s);
        assert!(items.iter().all(|t| t.1 == FANCY), "{kind:?}: {items:?}");
        // Over the second item, the tooltip is shown
        let (_, _, x, y) = items.iter().find(|t| t.0 == "two").unwrap().clone();
        input(&l, &mut s, &move_to((x + 2.0, y + 5.0)), &Fancy);
        assert!(texts(&s).iter().any(|t| t.0 == "Pick one"), "{kind:?}");
    }
}
