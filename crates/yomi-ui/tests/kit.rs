//! The parts for forms and menus: choices, texts to write, dates, colors, popovers, canvases, notices and themes.

use yomi_sketch::gfx::{self, Color, Point, Shape, Size};
use yomi_std::time::Date;
use yomi_ui::{
    Anchor, Event, Kind, Node, PartState, PlainHost, Style, Theme, Touch, UiCue, UiFrame, UiHost,
    UiInput, UiKey, UiSlice, UiView,
};

const SCREEN: Size = Size {
    w: 1000.0,
    h: 600.0,
};
/// Makes the input of a frame.
struct Make;
const MAKE: Make = Make;

impl Make {
    fn at(&self, x: f64, y: f64) -> UiInput {
        let mut i = UiInput::default();
        i.pointer = Some(Point { x, y });
        i
    }

    fn click(&self, x: f64, y: f64) -> UiInput {
        let mut i = self.at(x, y);
        (i.pressed, i.released) = (true, true);
        i
    }

    fn keys(&self, keys: &[UiKey]) -> UiInput {
        let mut i = UiInput::default();
        i.keys = keys.to_vec();
        i
    }

    fn text(&self, s: &str) -> UiInput {
        let mut i = UiInput::default();
        i.text = s.into();
        i
    }
}

fn part(id: &str, kind: Kind) -> Node {
    Node {
        id: Some(id.into()),
        anchor: Some(Anchor::TopLeft),
        ..Node::new(kind)
    }
}

fn group(kind: Kind, children: Vec<Node>) -> Node {
    Node {
        children,
        ..Node::new(kind)
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| s.to_string()).collect()
}

fn date(year: i64, month: i64, day: i64) -> Date {
    Date::new(year, month, day).unwrap()
}

/// A person at a screen that always shows the same tree.
struct Person {
    node: Node,
    view: UiView,
    last: UiFrame,
}

impl Person {
    fn new(node: Node) -> Person {
        let mut p = Person {
            node,
            view: UiView::default(),
            last: UiFrame::default(),
        };
        p.gives(&UiInput::default());
        p
    }

    fn gives(&mut self, i: &UiInput) -> Option<Event> {
        let slice = UiSlice::default();
        self.last = self
            .view
            .frame(Some(&self.node), &slice, SCREEN, &PlainHost, i);
        self.last.event.clone()
    }

    fn keys(&mut self, keys: &[UiKey]) -> Option<Event> {
        self.gives(&MAKE.keys(keys))
    }

    /// The texts on the screen, with their places.
    fn texts(&self) -> Vec<(String, f64, f64)> {
        fn into(shapes: &[Shape], out: &mut Vec<(String, f64, f64)>) {
            for s in shapes {
                match s {
                    Shape::Text(l) => out.push((l.s.clone(), l.x, l.y)),
                    Shape::Clip(_, inside) => into(inside, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        into(&self.last.shapes, &mut out);
        out
    }

    /// Presses the last text on the screen that is this.
    fn presses(&mut self, s: &str) -> Option<Event> {
        let texts = self.texts();
        let Some((_, x, y)) = texts.iter().rev().find(|(t, ..)| t == s) else {
            panic!("no {s} in {texts:?}")
        };
        self.gives(&MAKE.click(x + 1.0, y + 5.0))
    }

    fn sees(&self, s: &str) -> bool {
        self.texts().iter().any(|(t, ..)| t == s)
    }
}

fn changed(id: &str, v: f64) -> Option<Event> {
    Some(Event::Changed(id.into(), v))
}

#[test]
fn one_of_the_choices_is_pressed() {
    let options = names(&["one", "two", "three"]);
    for kind in [
        Kind::Tabs(options.clone(), 0),
        Kind::Radio(options.clone(), 0, 1),
    ] {
        let mut p = Person::new(part("c", kind));
        assert_eq!(p.presses("three"), changed("c", 2.0));
        assert_eq!(p.presses("one"), None);
        // The script gives the focus to the part, and it goes to the one chosen
        p.view.state_mut().focus(Some("c"));
        assert_eq!(p.keys(&[UiKey::Next, UiKey::Accept]), changed("c", 1.0));
        assert_eq!(p.view.state().focused(), Some("c"));
    }
    let tools = vec![
        ("a.png".into(), "Pen".into()),
        ("b.png".into(), "Fill".into()),
    ];
    let mut p = Person::new(part("tool", Kind::Palette(tools, 0, 2)));
    assert_eq!(
        p.keys(&[UiKey::Next, UiKey::Right, UiKey::Space]),
        changed("tool", 1.0)
    );
    assert!(p.sees("Fill"), "the tooltip");
}

fn dropdown(count: usize, index: i64) -> Node {
    let options = (0..count).map(|i| format!("choice {i}")).collect();
    part("d", Kind::Dropdown(options, index))
}

// @spec: pkg-ui.show.dropdown pkg-ui.part.open-lists
#[test]
fn a_dropdown_opens_a_list_and_closes_it_when_one_is_chosen() {
    let mut p = Person::new(group(
        Kind::Column,
        vec![dropdown(3, 1), part("back", Kind::Area)],
    ));
    assert!(!p.sees("choice 2"));
    assert_eq!(p.presses("choice 1"), None);
    assert_eq!(p.last.cues, [UiCue::Hover, UiCue::Open]);
    assert!(p.sees("choice 0") && p.sees("choice 2"));
    // The list is below the part
    assert!(p.texts()[1].2 > p.texts()[0].2);
    assert_eq!(p.presses("choice 2"), changed("d", 2.0));
    assert!(!p.sees("choice 2"));
    assert_eq!(p.view.state().focused(), Some("d"));

    // With the keys, from the one chosen; Escape only closes
    assert_eq!(p.keys(&[UiKey::Accept]), None);
    assert_eq!(p.keys(&[UiKey::Up]), None);
    assert_eq!(p.keys(&[UiKey::Accept]), changed("d", 0.0));
    p.keys(&[UiKey::Accept]);
    assert_eq!(p.keys(&[UiKey::Cancel]), None);
    assert_eq!(p.last.cues, [UiCue::Back]);
    assert_eq!(p.keys(&[UiKey::Cancel]), Some(Event::Dismissed));
    // So does a press outside, which presses nothing there
    p.keys(&[UiKey::Accept]);
    assert_eq!(p.gives(&MAKE.click(900.0, 500.0)), None);
    assert!(!p.sees("choice 0"));
}

#[test]
fn a_long_list_fits_on_the_screen_and_shows_the_one_chosen() {
    let mut node = dropdown(60, 50);
    node.anchor = Some(Anchor::Bottom);
    let mut p = Person::new(node);
    p.keys(&[UiKey::Next, UiKey::Accept]);
    let list = p.last.shapes.iter().rev().find_map(|s| match s {
        Shape::Clip(r, _) => Some(*r),
        _ => None,
    });
    let r = list.unwrap();
    assert!(r.y > 0.0 && r.y + r.h < SCREEN.h, "{r:?}");
    let chosen = p
        .texts()
        .into_iter()
        .rev()
        .find(|(s, ..)| s == "choice 50")
        .unwrap();
    assert!(
        chosen.2 >= r.y && chosen.2 < r.y + r.h,
        "{chosen:?} in {r:?}"
    );
}

#[test]
fn a_part_that_opened_closes_when_the_tree_changes() {
    let mut p = Person::new(dropdown(3, 0));
    p.keys(&[UiKey::Next, UiKey::Accept]);
    assert_eq!(p.view.state().opened(), Some("d"));
    let before = std::mem::replace(&mut p.node, part("other", Kind::Area));
    p.gives(&UiInput::default());
    assert_eq!(p.view.state().opened(), None);
    p.node = before;
    p.gives(&UiInput::default());
    assert!(!p.sees("choice 1"));
}

fn input(value: &str) -> Node {
    part("t", Kind::TextInput(value.into(), "Name".into()))
}

fn edited(s: &str) -> Option<Event> {
    Some(Event::Edited("t".into(), s.into()))
}

// @spec: pkg-ui.show.text-input
#[test]
fn a_text_is_written_at_the_caret() {
    let mut p = Person::new(input(""));
    assert!(p.sees("Name"));
    assert_eq!(p.last.ime, None);
    p.keys(&[UiKey::Next]);
    assert!(p.last.ime.is_some());
    // The script takes what it likes
    for (typed, now) in [("a", "a"), ("森 ", "a森 "), ("c", "a森 c")] {
        assert_eq!(p.gives(&MAKE.text(typed)), edited(now));
        p.node = input(now);
    }
    assert_eq!(
        p.keys(&[UiKey::Left, UiKey::Left, UiKey::Backspace]),
        edited("a c")
    );
    p.node = input("a c");
    let mut space = MAKE.keys(&[UiKey::Space]);
    space.text = " ".into();
    assert_eq!(p.gives(&space), edited("a  c"));
    // It did not take that one, so the text is as before
    assert!({
        p.gives(&UiInput::default());
        p.sees("a c")
    });
    assert_eq!(p.keys(&[UiKey::Accept]), Some(Event::Pressed("t".into())));
    // A click puts the caret between two letters
    let (_, x, y) = p.texts()[0].clone();
    p.gives(&MAKE.click(x + 1.0, y + 5.0));
    assert_eq!(p.gives(&MAKE.text("x")), edited("xa c"));
}

#[test]
fn text_being_composed_is_shown_and_keeps_the_keys() {
    let mut p = Person::new(input("ab"));
    p.keys(&[UiKey::Next]);
    p.keys(&[UiKey::Left]);
    let mut i = MAKE.keys(&[UiKey::Backspace, UiKey::Cancel]);
    i.preedit = "もり".into();
    assert_eq!(p.gives(&i), None);
    assert!(p.sees("aもりb"));
    assert_eq!(p.gives(&MAKE.text("森")), edited("a森b"));
}

#[test]
fn a_long_line_moves_to_keep_the_caret_in_sight() {
    let long = "w".repeat(100);
    let mut p = Person::new(input(&long));
    let start = p.texts()[0].1;
    p.keys(&[UiKey::Next]);
    assert!(p.texts()[0].1 < start - 100.0);
    assert!(p.last.ime.unwrap().x < 260.0);
    p.keys(&[UiKey::Home]);
    assert_eq!(p.texts()[0].1, start);
}

#[test]
fn a_text_of_many_lines_scrolls_to_the_caret() {
    let area = |s: &str| part("t", Kind::TextArea(s.into(), String::new(), 2));
    let mut p = Person::new(area("one\ntwo\nthree\nfour"));
    assert!(p.sees("one") && !p.sees("four"));
    p.keys(&[UiKey::Next]);
    p.keys(&[UiKey::Left]);
    assert!(!p.sees("one") && p.sees("four"));
    assert_eq!(p.keys(&[UiKey::Accept]), edited("one\ntwo\nthree\nfou\nr"));
    p.keys(&[UiKey::Up, UiKey::Up, UiKey::Up, UiKey::Up]);
    assert!(p.sees("one"));
    // The wheel moves it without the caret
    let mut i = MAKE.at(20.0, 20.0);
    i.wheel = -40.0;
    p.gives(&i);
    assert!(p.sees("three"));
}

#[test]
fn a_key_held_down_counts_again() {
    let mut p = Person::new(input("abcdefgh"));
    p.keys(&[UiKey::Next]);
    let mut i = MAKE.keys(&[UiKey::Backspace]);
    i.held = vec![UiKey::Backspace];
    assert_eq!(p.gives(&i), edited("abcdefg"));
    i.keys.clear();
    i.dt = 0.125;
    let events = (0..6).filter(|_| p.gives(&i).is_some()).count();
    assert_eq!(events, 3, "after 0.4 seconds, at each frame");
    i.held.clear();
    assert_eq!(p.gives(&i), None);
}

fn weekdays() -> Vec<String> {
    names(&["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"])
}

#[test]
fn a_calendar_turns_its_months_and_gives_dates() {
    let kind = Kind::Calendar(
        date(2026, 12, 24),
        Some(date(2026, 12, 24)),
        true,
        weekdays(),
    );
    let mut p = Person::new(part("day", kind));
    assert!(p.sees("2026 / 12") && p.sees("31"));
    // Mondays come first
    let x = |p: &Person, s: &str| p.texts().iter().find(|(t, ..)| t == s).unwrap().1;
    assert!(x(&p, "Mo") < x(&p, "Su"));
    // 2026-12-24 is a Thursday
    assert!((x(&p, "24") - x(&p, "Th")).abs() < 10.0);
    assert_eq!(p.presses("24"), None);
    assert_eq!(p.presses("›"), None);
    assert!(p.sees("2027 / 1"));
    let want = Some(Event::Dated("day".into(), date(2027, 1, 31)));
    assert_eq!(p.presses("31"), want);
}

// @spec: pkg-ui.show.date-color
#[test]
fn a_date_picker_opens_a_calendar() {
    let kind = Kind::DatePicker(date(2026, 4, 1), false, weekdays());
    let mut p = Person::new(part("day", kind));
    assert!(p.sees("2026-04-01") && !p.sees("30"));
    p.presses("2026-04-01");
    p.presses("‹");
    assert!(p.sees("2026 / 3"));
    let want = Some(Event::Dated("day".into(), date(2026, 3, 9)));
    assert_eq!(p.presses("9"), want);
    assert!(!p.sees("2026 / 3"));
    // It opens at the month of the date again
    p.keys(&[UiKey::Accept]);
    assert!(p.sees("2026 / 4"));
}

#[test]
fn a_calendar_without_room_below_or_above_covers_its_part() {
    let kind = Kind::DatePicker(date(2026, 4, 1), false, weekdays());
    let screen = Size { w: 400.0, h: 400.0 };
    let node = Node {
        offset: Point { x: 300.0, y: 180.0 },
        ..part("day", kind)
    };
    let mut view = UiView::default();
    let slice = UiSlice::default();
    let mut frame = |i: &UiInput| view.frame(Some(&node), &slice, screen, &PlainHost, i);
    frame(&MAKE.keys(&[UiKey::Next]));
    let shapes = frame(&MAKE.keys(&[UiKey::Accept])).shapes;
    let days = shapes.iter().filter_map(|s| match s {
        Shape::Text(l) => l.s.parse::<i64>().ok().map(|_| (l.x, l.y + l.size)),
        _ => None,
    });
    let days: Vec<(f64, f64)> = days.collect();
    assert_eq!(days.len(), 30);
    let inside = |(x, y): &(f64, f64)| *x >= 0.0 && *x < screen.w && *y < screen.h;
    assert!(days.iter().all(inside), "{days:?}");
}

#[test]
fn a_color_picker_gives_colors_and_keeps_the_hue_of_gray() {
    let blue = Color::rgb(0.0, 0.0, 1.0);
    let picker = |c| part("c", Kind::ColorPicker(c, vec![blue]));
    let mut p = Person::new(picker(Color::rgb(1.0, 0.0, 0.0)));
    p.gives(&MAKE.click(10.0, 10.0));
    let plane = p.last.shapes.iter().find_map(|s| match s {
        Shape::Clip(r, _) if r.w == 240.0 => Some(*r),
        _ => None,
    });
    let plane = plane.unwrap();
    let color = |e: Option<Event>| match e {
        Some(Event::Colored(id, c)) if id == "c" => c,
        other => panic!("{other:?}"),
    };
    let gray = color(p.gives(&MAKE.click(plane.x, plane.y + plane.h / 2.0)));
    assert!(
        (gray.r - 0.5).abs() < 0.01 && (gray.r - gray.b).abs() < 0.01,
        "{gray:?}"
    );
    p.node = picker(gray);
    p.gives(&UiInput::default());
    let red = color(p.gives(&MAKE.click(plane.x + plane.w - 0.1, plane.y)));
    assert!(red.r > 0.99 && red.g < 0.01 && red.b < 0.01, "{red:?}");
    // Tab goes from the hue to the swatch
    p.gives(&UiInput::default());
    p.view.state_mut().focus(None);
    assert_eq!(color(p.keys(&[UiKey::Previous, UiKey::Accept])), blue);
    assert_eq!(p.view.state().opened(), Some("c"));
}

// @spec: pkg-ui.part.popover
#[test]
fn a_popover_is_next_to_its_part_and_takes_the_input() {
    let more = Node {
        children: vec![part("rename", Kind::Area)],
        width: Some(100.0),
        height: Some(80.0),
        ..Node::new(Kind::Popover("menu".into()))
    };
    let menu = |anchor| Node {
        width: Some(50.0),
        height: Some(30.0),
        anchor: Some(anchor),
        ..part("menu", Kind::Area)
    };
    let place = |anchor| {
        let mut p = Person::new(group(Kind::Stack, vec![menu(anchor), more.clone()]));
        // The shadow comes first
        let shape = p.last.shapes.iter().rev().find_map(|s| match s {
            Shape::Rect(x, y, w, h, _) if (*w, *h) == (100.0, 80.0) => Some((*x, *y)),
            _ => None,
        });
        assert_eq!(p.gives(&MAKE.click(500.0, 300.0)), Some(Event::Dismissed));
        shape.unwrap()
    };
    assert_eq!(place(Anchor::TopLeft), (0.0, 34.0));
    // Above it at the bottom, and within the screen at the right
    assert_eq!(place(Anchor::BottomRight), (900.0, 486.0));
    let mut p = Person::new(group(Kind::Stack, vec![menu(Anchor::TopLeft), more]));
    assert_eq!(p.gives(&MAKE.click(10.0, 10.0)), Some(Event::Dismissed));
    p.gives(&MAKE.click(20.0, 60.0));
    assert_eq!(p.last.event, None);
}

// @spec: pkg-ui.shapes.kinds
#[test]
fn a_canvas_draws_the_shapes_and_gives_the_points() {
    let circle = Shape::Circle(
        40.0,
        40.0,
        30.0,
        gfx::Paint {
            fill: None,
            stroke: None,
        },
    );
    let canvas = Node {
        width: Some(80.0),
        height: Some(80.0),
        offset: Point { x: 100.0, y: 50.0 },
        ..part("map", Kind::Canvas(vec![circle.clone()], Vec::new()))
    };
    let mut p = Person::new(canvas);
    let [Shape::Clip(r, inside)] = &p.last.shapes[..] else {
        panic!("{:?}", p.last.shapes)
    };
    assert_eq!((r.x, r.y, r.w), (100.0, 50.0, 80.0));
    let [Shape::Group(shapes, to)] = &inside[..] else {
        panic!("{inside:?}")
    };
    assert_eq!((shapes, to.x, to.y), (&vec![circle], 100.0, 50.0));

    let touched = |what, x, y| Some(Event::Touched("map".into(), what, Point { x, y }));
    let mut down = MAKE.at(110.0, 60.0);
    down.pressed = true;
    assert_eq!(p.gives(&down), touched(Touch::Down, 10.0, 10.0));
    assert_eq!(p.gives(&MAKE.at(110.0, 60.0)), None);
    // Outside, it stays at the edge
    assert_eq!(
        p.gives(&MAKE.at(500.0, 70.0)),
        touched(Touch::Move, 80.0, 20.0)
    );
    let mut up = MAKE.at(500.0, 70.0);
    up.released = true;
    assert_eq!(p.gives(&up), touched(Touch::Up, 80.0, 20.0));
    // A press as short as a frame has both
    assert_eq!(
        p.gives(&MAKE.click(110.0, 60.0)),
        touched(Touch::Down, 10.0, 10.0)
    );
    assert_eq!(
        p.gives(&MAKE.at(110.0, 60.0)),
        touched(Touch::Up, 10.0, 10.0)
    );
}

// @spec: pkg-ui.show.slider
#[test]
fn a_live_slider_gives_its_values_while_it_is_dragged() {
    let slider = |v| Node {
        width: Some(112.0),
        ..part("s", Kind::Slider(v, 0.0, 10.0, 1.0, true))
    };
    let mut p = Person::new(slider(0.0));
    let mut i = MAKE.at(26.0, 5.0);
    i.pressed = true;
    assert_eq!(p.gives(&i), changed("s", 2.0));
    p.node = slider(2.0);
    assert_eq!(p.gives(&MAKE.at(27.0, 5.0)), None);
    let mut i = MAKE.at(56.0, 5.0);
    i.released = true;
    assert_eq!(p.gives(&i), changed("s", 5.0));
}

#[test]
fn a_check_with_a_caption_is_pressed_on_the_text() {
    let mut p = Person::new(part("c", Kind::Check(false, "Voice".into())));
    assert_eq!(p.presses("Voice"), changed("c", 1.0));
}

/// Red buttons that turn blue under the pointer.
struct Fading;

impl UiHost for Fading {
    fn style(&self, name: &str, state: PartState) -> Option<Style> {
        let mut s = Style::default();
        s.fill = Some(match state {
            PartState::Hovered => Color::rgb(0.0, 0.0, 1.0),
            _ => Color::rgb(1.0, 0.0, 0.0),
        });
        (name == "area").then_some(s)
    }
}

// @spec: pkg-ui.look.transition
#[test]
fn looks_change_over_a_short_time() {
    let node = Node {
        width: Some(10.0),
        height: Some(10.0),
        ..part("a", Kind::Area)
    };
    let mut view = UiView::default();
    let mut blue = |i: &UiInput| {
        let slice = UiSlice::default();
        match &view.frame(Some(&node), &slice, SCREEN, &Fading, i).shapes[..] {
            [Shape::Rect(.., paint)] => (paint.fill.unwrap().b * 100.0).round(),
            other => panic!("{other:?}"),
        }
    };
    let (mut over, mut out) = (MAKE.at(5.0, 5.0), MAKE.at(500.0, 5.0));
    (over.dt, out.dt) = (0.03, 0.03);
    assert_eq!(blue(&out), 0.0);
    assert_eq!(blue(&over), 25.0);
    assert_eq!(blue(&over), 50.0);
    // Back from where it is
    assert_eq!(blue(&out), 25.0);
    assert_eq!(blue(&out), 0.0);
    // Without time, at once
    over.dt = 0.0;
    assert_eq!(blue(&over), 100.0);
}

#[test]
fn a_notice_goes_away_after_its_seconds() {
    let mut slice = UiSlice::default();
    let notice = |serial, text: &str| {
        let toast = serde_json::json!({ "serial": serial, "text": text, "seconds": 1.0 });
        serde_json::from_value(toast).unwrap()
    };
    let mut view = UiView::default();
    let mut shown = |slice: &UiSlice| {
        let mut i = UiInput::default();
        i.dt = 0.4;
        let shapes = view.frame(None, slice, SCREEN, &PlainHost, &i).shapes;
        shapes.iter().any(|s| matches!(s, Shape::Text(_)))
    };
    assert!(!shown(&slice));
    slice.toast = Some(notice(0, "Saved"));
    assert_eq!(
        [shown(&slice), shown(&slice), shown(&slice), shown(&slice)],
        [true, true, true, false]
    );
    // The same text again is another notice
    slice.toast = Some(notice(1, "Saved"));
    assert!(shown(&slice));
}

// @spec: pkg-ui.look.theme
#[test]
fn a_theme_changes_the_looks_and_frames_have_a_mark() {
    let node = part("b", Kind::Button);
    let node = Node {
        children: vec![Node::new(Kind::Text(
            "OK".into(),
            0.0,
            gfx::UNSET_COLOR,
            yomi_ui::Align::Start,
        ))],
        ..node
    };
    let mut view = UiView::default();
    let mut shapes = |theme: Option<&str>| {
        let mut slice = UiSlice::default();
        slice.theme = theme.map(String::from);
        let i = MAKE.keys(&[UiKey::Next]);
        view.frame(Some(&node), &slice, SCREEN, &PlainHost, &i)
            .shapes
    };
    let fill = |shapes: &[Shape]| match &shapes[0] {
        Shape::Rect(.., paint) => paint.fill.unwrap().luminance(),
        other => panic!("{other:?}"),
    };
    let dark = shapes(None);
    assert!(fill(&dark) < 0.2);
    assert_eq!(shapes(Some("dark")), dark);
    assert!(fill(&shapes(Some("light"))) > 0.5);
    assert_eq!(shapes(Some("nobody knows")), dark);
    let framed = shapes(Some("framed"));
    assert!(
        framed
            .iter()
            .any(|s| matches!(s, Shape::Text(l) if l.s == "▶"))
    );
}

// @spec: pkg-ui.look.default-names
#[test]
fn the_themes_can_be_read_and_every_part_has_a_look() {
    use yomi_ui::{Contrast, KeyColors, Mode, Roles, Scheme};
    for scheme in [Scheme::Dark, Scheme::Light] {
        for contrast in [Contrast::Normal, Contrast::High] {
            let mut mode = Mode::default();
            (mode.scheme, mode.contrast) = (scheme, contrast);
            let roles = Roles::new(&KeyColors::default(), mode);
            assert_eq!(roles.issues(), [], "{mode:?}");
        }
    }
    let t = Theme::dark();
    for name in [
        "button",
        "text_input",
        "dropdown",
        "option",
        "day",
        "toast",
        "danger",
    ] {
        assert!(t.style(name, PartState::Normal).is_some(), "{name}");
    }
    assert_eq!(t.style("nothing", PartState::Normal), None);
    let slice = gfx::Insets {
        left: 8.0,
        top: 8.0,
        right: 8.0,
        bottom: 8.0,
    };
    let images = t.with_images("ui/", slice);
    let look = images.style("button", PartState::Hovered).unwrap();
    assert_eq!(look.image.unwrap().name, "ui/button_hovered.png");
    assert_eq!(look.fill, None);
}
