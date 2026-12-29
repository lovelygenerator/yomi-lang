//! `ui::frame`, the keys of a `ui::canvas`, and the tests of screens with [`UiPlayer`].
#![cfg(feature = "frame")]

use yomi_core::{
    CompileOptions, FromValue, Input as Answer, IntoValue, Program, Registry, Source, Vm, VmConfig,
    VmError, VmErrorKind, Yield, compile,
};
use yomi_sketch::frame::{Input, Tick as FrameTick};
use yomi_sketch::gfx::{Point, Size};
use yomi_sketch::play::{TestOptions, run_test};
use yomi_ui::{Event, PlainHost, Tick, UiFrame, UiInput, UiPlayer, UiView};

const SCREEN: Size = Size { w: 400.0, h: 300.0 };

fn registry() -> Registry {
    let mut r = Registry::new();
    yomi_std::register_all(&mut r).unwrap();
    yomi_sketch::register(&mut r).unwrap();
    yomi_ui::register(&mut r).unwrap();
    r
}

fn program(src: &str, reg: &Registry) -> Program {
    match compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    ) {
        Ok((p, _)) => p,
        Err(e) => panic!("{e:#?}"),
    }
}

fn code_of(e: &VmError) -> String {
    match &e.kind {
        VmErrorKind::CommandFailed { code, .. } => code.clone(),
        k => k.code().to_string(),
    }
}

/// Shows the tree of `src` for ever, and gives it frames.
struct Played<'a> {
    vm: Vm<'a>,
    reg: &'a Registry,
    view: UiView,
}

impl<'a> Played<'a> {
    fn new(p: &'a Program, reg: &'a Registry) -> Self {
        let mut vm = Vm::new(p, reg, VmConfig::default()).unwrap();
        assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
        Self {
            vm,
            reg,
            view: UiView::default(),
        }
    }

    fn draw(&mut self, input: Input) -> UiFrame {
        let tick = FrameTick { dt: 0.1, input };
        let given = UiInput::from(&tick);
        let frame = self
            .view
            .advance(&self.vm, self.reg, SCREEN, &PlainHost, Some(&tick), &given);
        frame.expect("something is shown")
    }

    fn tick(&mut self, input: Input) -> Tick {
        let (fiber, value) = self.draw(input).answer.expect("an answer every frame");
        let tick = Tick::from_value(&value).expect("a tick");
        self.vm.resume_fiber(fiber, Answer::Return(value)).unwrap();
        self.vm.run().unwrap();
        tick
    }

    fn focused(&self) -> Option<&str> {
        self.view.state().focused()
    }
}

fn names(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| k.to_string()).collect()
}

fn press(keys: &[&str]) -> Input {
    Input {
        keys_pressed: names(keys),
        keys_down: names(keys),
        ..Default::default()
    }
}

fn hold(keys: &[&str]) -> Input {
    Input {
        keys_down: names(keys),
        ..Default::default()
    }
}

fn mouse(x: f64, y: f64, pressed: bool, down: bool) -> Input {
    let left = |on: bool| if on { names(&["left"]) } else { Vec::new() };
    Input {
        mouse: Some(Point { x, y }),
        mouse_pressed: left(pressed),
        mouse_down: left(down),
        mouse_released: left(!pressed && !down),
        ..Default::default()
    }
}

fn showing(tree: &str) -> String {
    format!(
        "use ui\nuse sketch::gfx\n\nlabel start {{\n    loop {{\n        @ui::frame({tree})\n    }}\n}}\n"
    )
}

const BUTTONS: &str = r#"ui::column() {
            ui::button("a", "A").size(100, 50)
            ui::button("b", "B").size(100, 50)
            ui::text_input("name", "").size(100, 50)
        }.anchor(ui::Anchor::TopLeft)"#;

// @spec: pkg-ui.frame.tick pkg-ui.frame.keys pkg-ui.frame.consumed-keys pkg-ui.rust.feature-frame
#[test]
fn every_frame_answers_with_the_time_and_the_keys_no_part_took() {
    let reg = registry();
    let p = program(&showing(BUTTONS), &reg);
    let mut g = Played::new(&p, &reg);
    let t = g.tick(press(&["ArrowLeft", "KeyA", "Escape", "Tab"]));
    assert_eq!((t.dt, t.events), (0.1, vec![]));
    // Tab moved the focus, and is not for the script
    assert_eq!(
        t.input.keys_pressed,
        names(&["ArrowLeft", "KeyA", "Escape"])
    );
    assert_eq!(g.focused(), Some("a"));

    // A part with the focus takes the keys that move and press, and no others
    let t = g.tick(press(&["ArrowDown", "KeyA"]));
    assert_eq!(t.input.keys_pressed, names(&["KeyA"]));
    assert_eq!(t.input.keys_down, names(&["KeyA"]));
    assert_eq!(g.focused(), Some("b"));
    let t = g.tick(press(&["Enter"]));
    assert_eq!(t.events, vec![Event::Pressed("b".into())]);
    assert!(t.input.keys_pressed.is_empty());

    // Escape gives the keys back, and is not an event; it stays taken until it is let go
    let t = g.tick(press(&["Escape"]));
    assert_eq!((t.events, t.input.keys_pressed), (vec![], vec![]));
    assert_eq!(g.focused(), None);
    assert!(g.tick(hold(&["Escape"])).input.keys_down.is_empty());
    g.tick(Input::default());
    let t = g.tick(press(&["Escape"]));
    assert_eq!(t.input.keys_pressed, names(&["Escape"]));
}

#[test]
fn a_text_with_the_focus_takes_every_key_and_the_text() {
    let reg = registry();
    let p = program(&showing(BUTTONS), &reg);
    let mut g = Played::new(&p, &reg);
    g.tick(mouse(50.0, 125.0, true, true));
    assert_eq!(g.focused(), Some("name"));
    let t = g.tick(Input {
        text: "a".into(),
        ..press(&["KeyA"])
    });
    assert_eq!(t.events, vec![Event::Edited("name".into(), "a".into())]);
    assert_eq!(t.input, Input::default());
}

// @spec: pkg-ui.frame.pointer-focus
#[test]
fn the_pointer_goes_to_the_parts_without_taking_the_keys() {
    let reg = registry();
    let p = program(&showing(BUTTONS), &reg);
    let mut g = Played::new(&p, &reg);
    let t = g.tick(mouse(50.0, 25.0, true, true));
    assert!(t.input.mouse_pressed.is_empty() && t.input.mouse_down.is_empty());
    assert_eq!(t.input.mouse, Some(Point { x: 50.0, y: 25.0 }));
    // Held outside of the part, it is still the part's
    assert!(
        g.tick(mouse(300.0, 200.0, false, true))
            .input
            .mouse_down
            .is_empty()
    );
    let t = g.tick(mouse(50.0, 25.0, false, false));
    assert_eq!(t.events, vec![Event::Pressed("a".into())]);
    assert_eq!(g.focused(), None);

    let t = g.tick(mouse(300.0, 200.0, true, true));
    assert_eq!(t.input.mouse_pressed, names(&["left"]));
    assert_eq!(t.input.mouse_down, names(&["left"]));
}

// @spec: pkg-ui.frame.escape
#[test]
fn a_dialog_takes_the_keys_and_escape_dismisses_it() {
    let reg = registry();
    let tree = r#"ui::dialog() { ui::button("ok", "OK") }"#;
    let p = program(&showing(tree), &reg);
    let mut g = Played::new(&p, &reg);
    g.tick(Input::default());
    let t = g.tick(press(&["ArrowUp", "Escape"]));
    assert_eq!(t.events, vec![Event::Dismissed]);
    assert!(t.input.keys_pressed.is_empty());
}

const ROOM: &str = r#"ui::column() {
            ui::canvas("room", keys: ["ArrowLeft", "ArrowRight", "KeyZ", "Enter"]).size(200, 100)
            ui::button("undo", "Undo").size(100, 50)
            ui::dropdown("map", ["a", "b"], 0).size(100, 50)
        }.anchor(ui::Anchor::TopLeft)"#;

// @spec: pkg-ui.frame.canvas-keys pkg-ui.keys.canvas-focus pkg-ui.keys.pointer-focus
#[test]
fn a_canvas_with_keys_has_the_focus_and_gives_every_key() {
    let reg = registry();
    let p = program(&showing(ROOM), &reg);
    let mut g = Played::new(&p, &reg);
    let t = g.tick(press(&["KeyZ", "ArrowLeft", "KeyX"]));
    let key = |k: &str| Event::Key("room".into(), k.into());
    assert_eq!(t.events, vec![key("KeyZ"), key("ArrowLeft")]);
    // The input has them too
    assert_eq!(t.input.keys_pressed, names(&["KeyZ", "ArrowLeft", "KeyX"]));

    // Pressing a button with the pointer leaves the focus
    g.tick(mouse(50.0, 125.0, true, true));
    let t = g.tick(mouse(50.0, 125.0, false, false));
    assert_eq!(t.events, vec![Event::Pressed("undo".into())]);
    assert_eq!(g.focused(), Some("room"));

    // So does a list that opened and closed
    g.tick(mouse(50.0, 175.0, true, true));
    g.tick(mouse(50.0, 175.0, false, false));
    assert_eq!(g.view.state().opened(), Some("map"));
    let t = g.tick(press(&["ArrowRight", "Escape"]));
    assert_eq!((t.events, t.input.keys_pressed), (vec![], vec![]));
    g.tick(Input::default());
    assert_eq!(g.view.state().opened(), None);
    assert_eq!(g.focused(), Some("room"));

    // Tab goes on to the button, whose keys are its own
    g.tick(press(&["Tab"]));
    assert_eq!(g.focused(), Some("undo"));
    let t = g.tick(press(&["KeyZ", "Enter"]));
    assert_eq!(t.events, vec![Event::Pressed("undo".into())]);
    g.tick(press(&["Escape"]));
    g.tick(Input::default());
    assert_eq!(g.focused(), Some("room"));
}

#[test]
fn a_canvas_in_a_dialog_shares_its_keys_with_the_script() {
    let reg = registry();
    let tree = r#"ui::dialog() {
            ui::canvas("room", keys: ["ArrowLeft", "ArrowRight"]).size(200, 100)
            ui::button("quit", "Quit")
        }"#;
    let p = program(&showing(tree), &reg);
    let mut g = Played::new(&p, &reg);
    let t = g.tick(press(&["ArrowRight", "Space"]));
    assert_eq!(
        t.events,
        vec![Event::Key("room".into(), "ArrowRight".into())]
    );
    assert_eq!(t.input.keys_pressed, names(&["ArrowRight"]));
    let t = g.tick(Input {
        pads_pressed: names(&["DPadLeft", "East"]),
        left_stick: Point { x: 1.0, y: 0.0 },
        ..Default::default()
    });
    assert_eq!(t.input.pads_pressed, names(&["DPadLeft"]));
    assert_eq!(t.input.left_stick.x, 1.0);

    // The keys of the button are its own
    g.tick(Input::default());
    g.tick(press(&["Tab"]));
    assert_eq!(g.focused(), Some("quit"));
    assert!(g.tick(press(&["ArrowRight"])).input.keys_pressed.is_empty());
}

// @spec: pkg-ui.keys.pad
#[test]
fn the_buttons_and_the_stick_of_a_gamepad_give_the_keys_of_a_canvas() {
    let reg = registry();
    let p = program(&showing(ROOM), &reg);
    let mut g = Played::new(&p, &reg);
    let pad = |b: &str| Input {
        pads_pressed: names(&[b]),
        pads_down: names(&[b]),
        ..Default::default()
    };
    let key = |k: &str| vec![Event::Key("room".into(), k.into())];
    let t = g.tick(pad("DPadLeft"));
    assert_eq!(t.events, key("ArrowLeft"));
    assert_eq!(t.input.pads_pressed, names(&["DPadLeft"]));
    assert_eq!(g.tick(pad("South")).events, key("Enter"));
    let t = g.tick(Input {
        left_stick: Point { x: 1.0, y: 0.0 },
        ..Default::default()
    });
    assert_eq!(t.events, key("ArrowRight"));
    assert_eq!(t.input.left_stick.x, 1.0);
}

// @spec: pkg-ui.show.canvas
#[test]
fn a_canvas_of_ui_show_answers_with_a_key() {
    let reg = registry();
    let src = format!("use ui\n\nlabel start {{\n    @ui::show({ROOM})\n}}\n");
    let p = program(&src, &reg);
    let mut g = Played::new(&p, &reg);
    let answer = |g: &mut Played<'_>, i| {
        let answer = g.draw(i).answer;
        answer.map(|(_, v)| Event::from_value(&v).unwrap())
    };
    assert_eq!(answer(&mut g, press(&["KeyX"])), None);
    let key = Event::Key("room".into(), "KeyZ".into());
    assert_eq!(answer(&mut g, press(&["KeyZ", "ArrowLeft"])), Some(key));
    // A key that it does not take moves the focus, as from any other part
    assert_eq!(answer(&mut g, press(&["ArrowDown"])), None);
    assert_eq!(g.focused(), Some("undo"));
}

// @spec: pkg-ui.keys.reserved
#[test]
fn a_reserved_key_and_an_answer_no_part_gives_are_errors() {
    let reg = registry();
    let tree = r#"ui::canvas("room", keys: ["Tab"])"#;
    let p = program(&showing(tree), &reg);
    let e = Vm::new(&p, &reg, VmConfig::default())
        .unwrap()
        .run()
        .unwrap_err();
    assert_eq!(code_of(&e), "ui.reserved_key");

    let p = program(&showing(ROOM), &reg);
    for (tick, code) in [
        (
            Tick::idle(Some(Event::Pressed("gone".into()))),
            "ui.unknown_id",
        ),
        (
            Tick::idle(Some(Event::Key("room".into(), "KeyQ".into()))),
            "ui.unknown_id",
        ),
        (
            Tick {
                dt: -1.0,
                ..Tick::default()
            },
            "frame.negative_delta",
        ),
    ] {
        let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let e = vm.resume(Answer::Return(tick.into_value())).unwrap_err();
        assert_eq!(code_of(&e), code);
    }
}

// @spec: pkg-ui.rust.explore
#[test]
fn the_exploration_takes_a_frame_without_and_with_each_event() {
    let reg = registry();
    let p = program(&showing(ROOM), &reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let stop = vm.run().unwrap();
    let ticks = yomi_ui::test_answers(&reg, &stop).unwrap();
    let ticks: Vec<Tick> = ticks.iter().map(|v| Tick::from_value(v).unwrap()).collect();
    assert!(ticks[0].events.is_empty());
    assert!(ticks[1..].iter().all(|t| t.events.len() == 1));
    let key = Event::Key("room".into(), "KeyZ".into());
    assert!(ticks.iter().any(|t| t.events == [key.clone()]));
}

const GAME: &str = r#"use ui
use sketch::frame
use sketch::gfx
use sketch::play

save var x: int = 0
save var over: bool = false

label game {
    loop {
        let { events } = @ui::frame(ui::column() {
            ui::canvas("room", keys: ["ArrowLeft", "ArrowRight"]).size(200, 100)
            ui::button("quit", "Quit")
        })
        for e in events {
            match e {
                ui::Event::Key(_, k) => { x += if k == "ArrowRight" { 1 } else { -1 } }
                ui::Event::Pressed(_) => {
                    over = true
                    return
                }
                _ => {}
            }
        }
    }
}

label start {
    call game()
}

fn right() -> frame::Input {
    frame::Input { keys_pressed: ["ArrowRight"], .. }
}
"#;

fn tested(test: &str) -> Result<usize, String> {
    let reg = registry();
    let p = program(&format!("{GAME}{test}"), &reg);
    let mut options = TestOptions::new().player(UiPlayer::default());
    let report = run_test(&p, &reg, &p.tests()[0], &mut options);
    match report.error {
        Some(e) => Err(code_of(&e)),
        None => Ok(report.frames),
    }
}

// @spec: pkg-ui.rust.run-test pkg-play.frame.ui
#[test]
fn a_test_plays_a_screen_with_input_and_with_events() {
    let frames = tested(
        r#"
#[test]
label walks {
    spawn game()
    @play::frame(right())
    @play::frame(right())
    assert(x == 2)
    @ui::answer(ui::Event::Key("room", "ArrowLeft"))
    assert(x == 1)
    @play::frames(3, frame::Input::default())
    @ui::answer(ui::Event::Pressed("quit"))
    assert(over)
}
"#,
    );
    assert_eq!(frames, Ok(7));
}

// @spec: pkg-ui.test.no-waiter pkg-ui.test.answer
#[test]
fn an_answer_where_nothing_is_shown_fails() {
    let code = |s: &str| tested(&format!("\n#[test]\nlabel t {{\n{s}\n}}\n")).unwrap_err();
    assert_eq!(
        code("    @ui::answer(ui::Event::Dismissed)"),
        "ui.nothing_shown"
    );
    assert_eq!(
        code("    spawn game()\n    @ui::answer(ui::Event::Pressed(\"gone\"))"),
        "ui.unknown_id"
    );
}

#[test]
fn a_test_waits_at_ui_show_until_its_event() {
    let frames = tested(
        r#"
save var picked: str = ""

label menu {
    match @ui::show(ui::button("play", "Play")) {
        ui::Event::Pressed(id) => { picked = id }
        _ => {}
    }
}

#[test]
label shows {
    spawn menu()
    @play::frames(2, frame::Input::default())
    assert(picked == "")
    @ui::answer(ui::Event::Pressed("play"))
    assert(picked == "play")
}
"#,
    );
    assert_eq!(frames, Ok(3));
}

#[test]
fn a_stop_at_a_frame_is_saved_and_loaded() {
    let reg = registry();
    let src = r#"use ui

#[history(local)]
label tidy() -> int {
    let mut steps = 0
    loop {
        let t = @ui::frame(ui::text("steps ${steps}"))
        steps += 1
        if t.dt > 5.0 { return steps }
    }
}

save var total: int = 0

label start {
    total = call tidy()
    @ui::show(ui::button("done", "total ${total}"))
}
"#;
    let p = program(src, &reg);
    let mut s = Played::new(&p, &reg);
    s.tick(Input::default());
    s.tick(Input::default());
    let bytes = s.vm.save().unwrap();
    let snap = s.vm.snapshot().unwrap();
    let shown = s.vm.current().cloned();
    let (vm, report) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(report.resolved_by, yomi_core::ResolvedBy::Hash);
    assert_eq!(format!("{:?}", vm.current()), format!("{shown:?}"));
    let mut loaded = Played {
        vm,
        reg: &reg,
        view: UiView::default(),
    };
    loaded.tick(Input::default());
    let finish = |vm: &mut Vm<'_>| {
        let tick = Tick {
            dt: 9.0,
            input: Input::default(),
            events: Vec::new(),
        };
        let stop = vm
            .resume(Answer::Return(tick.into_value()))
            .and_then(|()| vm.run());
        format!("{:?}", stop.unwrap())
    };
    assert!(finish(&mut loaded.vm).contains("total 4"));
    s.vm.restore(&snap).unwrap();
    assert!(finish(&mut s.vm).contains("total 3"));
}

// @spec: pkg-ui.frame.no-history pkg-play.no-history
#[test]
fn frames_of_a_tree_stay_out_of_the_history_and_keep_the_focus() {
    let reg = registry();
    let p = program(&showing(BUTTONS), &reg);
    let mut g = Played::new(&p, &reg);
    g.tick(press(&["Tab"]));
    assert_eq!(g.focused(), Some("a"));
    for _ in 0..5 {
        g.tick(Input::default());
    }
    assert_eq!(g.focused(), Some("a"));
    assert_eq!(g.vm.history().len(), 1);
    for name in ["play::frame", "play::frames", "play::recorded"] {
        let id = reg.command_id(name).expect(name);
        assert!(reg.command(id).no_history, "{name}");
    }
}

// @spec: pkg-ui.frame.overlay-buttons
#[test]
fn a_press_and_the_wheel_over_an_overlay_are_not_given_to_the_script() {
    let reg = registry();
    let src = r#"use ui

label start {
    @ui::overlay("hud", ui::scroll("log") {
        ui::button("menu", "Menu").size(100, 200)
    }.size(100, 50).anchor(ui::Anchor::TopLeft))
    loop {
        @ui::frame(ui::text("x").anchor(ui::Anchor::BottomRight))
    }
}
"#;
    let p = program(src, &reg);
    let mut g = Played::new(&p, &reg);
    let wheel = |x: f64, y: f64| Input {
        mouse: Some(Point { x, y }),
        wheel: -1.0,
        ..Default::default()
    };
    let t = g.tick(mouse(50.0, 25.0, true, true));
    assert!(t.input.mouse_pressed.is_empty() && t.input.mouse_down.is_empty());
    g.tick(mouse(50.0, 25.0, false, false));
    assert_eq!(g.tick(wheel(50.0, 25.0)).input.wheel, 0.0);
    // Away from the overlay the script gets both
    let t = g.tick(mouse(200.0, 150.0, true, true));
    assert_eq!(t.input.mouse_pressed, names(&["left"]));
    g.tick(mouse(200.0, 150.0, false, false));
    assert_eq!(g.tick(wheel(200.0, 150.0)).input.wheel, -1.0);
}

// @spec: pkg-ui.test.layout
#[test]
fn a_test_lays_the_parts_out_on_1280_by_720_and_one_step_of_the_wheel_is_100_pixels() {
    let frames = tested(
        r#"
save var picked: str = ""

label menu {
    loop {
        let { events } = @ui::frame(ui::stack() {
            ui::button("corner", "C").size(100, 50).anchor(ui::Anchor::BottomRight)
            ui::scroll("list") {
                ui::button("b0", "0").size(100, 100)
                ui::button("b1", "1").size(100, 100)
                ui::button("b2", "2").size(100, 100)
            }.size(100, 100).anchor(ui::Anchor::TopLeft)
        })
        for e in events {
            match e {
                ui::Event::Pressed(id) => { picked = id }
                _ => {}
            }
        }
    }
}

fn at(px: float, py: float) -> frame::Input {
    frame::Input { mouse: Some(gfx::Point { x: px, y: py }), .. }
}

fn down(px: float, py: float) -> frame::Input {
    frame::Input { mouse_pressed: ["left"], mouse_down: ["left"], ..at(px, py) }
}

fn up(px: float, py: float) -> frame::Input {
    frame::Input { mouse_released: ["left"], ..at(px, py) }
}

#[test]
label clicks {
    spawn menu()
    @play::frame(down(1270.0, 710.0))
    @play::frame(up(1270.0, 710.0))
    assert_eq(picked, "corner")
    @play::frame(down(50.0, 50.0))
    @play::frame(up(50.0, 50.0))
    assert_eq(picked, "b0")
    @play::frame(frame::Input { wheel: -1.0, ..at(50.0, 50.0) })
    @play::frame(down(50.0, 50.0))
    @play::frame(up(50.0, 50.0))
    assert_eq(picked, "b1")
}
"#,
    );
    assert_eq!(frames, Ok(7));
}
