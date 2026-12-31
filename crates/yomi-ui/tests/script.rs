//! Scripts that build and show trees: what they can write, the checks of `ui::show`, overlays, saves and exploration.

use yomi_core::{
    CompileOptions, Input, IntoValue, Program, Registry, Source, Value, Vm, VmConfig, VmError,
    VmErrorKind, Yield, compile,
};
use yomi_ui::{Event, Kind, Node, Ui};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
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

fn start<'a>(p: &'a Program, reg: &'a Registry) -> Vm<'a> {
    Vm::new(p, reg, VmConfig::default()).unwrap()
}

fn stop(vm: &mut Vm<'_>) -> Vec<Value> {
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => args,
        other => panic!("{other:?}"),
    }
}

fn answer(vm: &mut Vm<'_>, e: Event) -> Result<(), VmError> {
    vm.resume(Input::Return(e.into_value()))
}

const SAVE_MENU: &str = r#"use ui

struct Slot {
    index: int,
    title: str,
}

fn save_screen(slots: list<Slot>, page: int) -> ui::Node {
    ui::column(gap: 16) {
        ui::text("セーブ", size: 40)
        ui::grid(cols: 4, gap: 12) {
            for s in slots {
                ui::button("slot${s.index}") {
                    image("thumbnail").size(280, 158)
                    text(s.title)
                }
            }
        }
        ui::row(gap: 8) {
            ui::button("prev", "◀").enabled(page > 0)
            ui::text("${page + 1} / 10")
            ui::button("next", "▶")
            ui::spacer()
            ui::button("close", "戻る")
        }
    }.padding(32)
}

label start {
    let slots = [Slot { index: 0, title: "町" }, Slot { index: 1, title: "森" }]
    let mut page = 0
    loop {
        match @ui::show(save_screen(slots, page)) {
            Pressed(id) => {
                if id == "close" { return }
                if id == "next" { page += 1 }
                if id == "prev" { page -= 1 }
            }
            Dismissed => { return }
            _ => {}
        }
    }
}
"#;

// @spec: pkg-ui.tree.block-args pkg-ui.tree.value
#[test]
fn a_screen_is_built_shown_and_answered() {
    let reg = registry();
    let p = program(SAVE_MENU, &reg);
    let mut vm = start(&p, &reg);
    let node = yomi_ui::shown(&stop(&mut vm)).unwrap();
    assert_eq!(node.kind, Kind::Column);
    assert_eq!(node.padding.unwrap().left, 32.0);
    let slot = &node.children[1].children[1];
    assert_eq!(slot.id.as_deref(), Some("slot1"));
    assert_eq!(slot.children.len(), 2);
    assert!(!node.children[2].children[0].enabled);

    answer(&mut vm, Event::Pressed("next".into())).unwrap();
    let node = yomi_ui::shown(&stop(&mut vm)).unwrap();
    assert!(node.children[2].children[0].enabled);
    answer(&mut vm, Event::Dismissed).unwrap();
    assert!(!matches!(vm.run().unwrap(), Yield::Stop { .. }));
}

// @spec: pkg-ui.show.one-event
#[test]
fn only_events_of_the_shown_tree_are_accepted() {
    let reg = registry();
    let p = program(SAVE_MENU, &reg);
    for event in [
        Event::Pressed("nothing".into()),
        // Disabled on the first page
        Event::Pressed("prev".into()),
        Event::Changed("next".into(), 1.0),
    ] {
        let mut vm = start(&p, &reg);
        stop(&mut vm);
        let e = answer(&mut vm, event.clone()).unwrap_err();
        assert_eq!(code(&e), "ui.unknown_id", "{event:?}");
    }
}

fn code(e: &VmError) -> &str {
    match &e.kind {
        VmErrorKind::CommandFailed { code, .. } => code.as_ref(),
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-ui.check.text pkg-ui.show.tree-checked
#[test]
fn trees_with_mistakes_do_not_stop_but_fail() {
    let reg = registry();
    for (tree, want) in [
        (
            r#"ui::row { button("a", "1"); button("a", "2") }"#,
            "ui.duplicate_id",
        ),
        (r#"ui::text("a").width(-1)"#, "ui.negative_size"),
        (r#"ui::grid(0) { text("a") }"#, "ui.invalid_columns"),
        (r#"ui::image("a", alpha: 2)"#, "ui.out_of_unit_range"),
        (r#"ui::slider("a", 0, min: 1, max: 0)"#, "ui.range_reversed"),
        (
            r#"ui::calendar("a", time::Date { year: 2026, month: 2, day: 30 })"#,
            "ui.invalid_date",
        ),
        (
            r#"ui::date_picker("a", time::date(2026, 2, 1), weekdays: ["S"])"#,
            "ui.invalid_weekdays",
        ),
        (
            r#"ui::stack { area("a"); popover("b") { text("c") } }"#,
            "ui.unknown_anchor",
        ),
    ] {
        for show in ["@ui::show(TREE)", "@ui::overlay(\"hud\", TREE)"] {
            let src = format!(
                "use std::time\nuse ui\nlabel start {{\n  {}\n}}\n",
                show.replace("TREE", tree)
            );
            let p = program(&src, &reg);
            let e = start(&p, &reg).run().unwrap_err();
            assert_eq!(code(&e), want, "{src}");
        }
    }
}

// @spec: pkg-ui.part.infix pkg-ui.tree.modifiers
#[test]
fn infix_functions_and_modifiers_work_outside_blocks_with_a_glob_use() {
    let reg = registry();
    let src = r#"use ui
use ui::*

label start {
    let a = ui::text("a") beside ui::text("b") above ui::text("c")
    let b = ui::text("front") over ui::image("back").anchor(ui::Anchor::Center)
    @ui::show(ui::row(children: [a, b.style("frame").action("open").focus_order(2)]))
}
"#;
    let p = program(src, &reg);
    let node = yomi_ui::shown(&stop(&mut start(&p, &reg))).unwrap();
    let [a, b] = &node.children[..] else { panic!() };
    assert_eq!(a.kind, Kind::Column);
    assert_eq!(a.children[0].kind, Kind::Row);
    assert_eq!(b.kind, Kind::Stack);
    assert!(matches!(b.children[0].kind, Kind::Image(..)));
    assert_eq!(b.style.as_deref(), Some("frame"));
    assert_eq!(b.action.as_deref(), Some("open"));
}

// @spec: pkg-ui.show.overlay-silent
#[test]
fn overlays_keep_their_order_and_go_into_saves() {
    let reg = registry();
    let src = r#"use ui

save var kept: Option<ui::Node> = None

label start {
    @ui::overlay("hp", ui::gauge(3, max: 10))
    @ui::overlay("money", ui::text("100"))
    @ui::overlay("hp", ui::gauge(2, max: 10))
    kept = Some(ui::text("kept"))
    @ui::say("1")
    @ui::remove("hp")
    @ui::say("2")
    @ui::clear()
    @ui::say("3")
}
"#;
    let p = program(src, &reg);
    let mut vm = start(&p, &reg);
    stop(&mut vm);
    let bytes = vm.save().unwrap();
    let ids = |vm: &Vm<'_>| -> Vec<String> {
        let overlays = &vm.package_state::<Ui>().unwrap().overlays;
        overlays.iter().map(|o| o.id.clone()).collect()
    };
    let (mut vm, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(ids(&vm), ["hp", "money"]);
    let hp = &vm.package_state::<Ui>().unwrap().overlays[0].node;
    assert_eq!(hp.kind, Kind::Gauge(2.0, 10.0));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    stop(&mut vm);
    assert_eq!(ids(&vm), ["money"]);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    stop(&mut vm);
    assert!(ids(&vm).is_empty());
}

// @spec: pkg-ui.part.nesting
#[test]
fn thirty_parts_can_be_nested() {
    let reg = registry();
    let src = r#"use ui

fn deep(n: int) -> ui::Node {
    let mut node = ui::text("a")
    for _ in 0..n {
        node = ui::column { node }
    }
    node
}

label start {
    @ui::show(deep(29))
}
"#;
    let p = program(src, &reg);
    let node = yomi_ui::shown(&stop(&mut start(&p, &reg))).unwrap();
    let size = yomi_sketch::gfx::Size { w: 100.0, h: 100.0 };
    let laid = yomi_ui::layout(
        &node,
        size,
        &yomi_ui::UiState::default(),
        &yomi_ui::PlainHost,
    );
    assert_eq!(
        laid.shapes(&Default::default(), &yomi_ui::PlainHost).len(),
        1
    );
}

#[test]
fn exploration_tries_every_part_that_answers() {
    let reg = registry();
    let src = r#"use ui

label start {
    @ui::show(ui::column {
        button("a", "A")
        button("off", "B").enabled(false)
        column { area("inside") }.enabled(false)
        check("c", true)
        slider("s", 5, min: 0, max: 10)
        area("d")
    })
}
"#;
    let p = program(src, &reg);
    let mut vm = start(&p, &reg);
    let y = vm.run().unwrap();
    let answers = yomi_ui::test_answers(&reg, &y).unwrap();
    let want = [
        Event::Pressed("a".into()),
        Event::Changed("c".into(), 0.0),
        Event::Changed("s".into(), 0.0),
        Event::Changed("s".into(), 10.0),
        Event::Pressed("d".into()),
        Event::Dismissed,
    ];
    assert_eq!(answers, want.map(IntoValue::into_value));
}

#[test]
fn a_host_registers_it_alone_or_after_the_others() {
    let mut reg = Registry::new();
    yomi_ui::register(&mut reg).unwrap();
    let mut names: Vec<String> = reg.packages().map(|p| p.name).collect();
    names.sort();
    // `ui::frame` gives the input of the package `frame`
    names.retain(|n| cfg!(not(feature = "frame")) || n != "frame");
    assert_eq!(names, ["color", "geom", "gfx", "time", "ui"]);
    assert!(yomi_ui::register(&mut reg).is_err());
    assert_eq!(Node::new(Kind::Spacer).grow, 1.0);
}

const FORM: &str = r#"use sketch::gfx
use std::color
use std::time
use ui

struct Hero {
    name: str,
    job: int,
    birthday: time::Date,
    hair: color::Color,
}

label start {
    let hair = color::rgb(1, 0, 0)
    let mut hero = Hero { name: "", job: 0, birthday: time::date(2026, 12, 24), hair }
    let mut last = gfx::Point { x: 0.0, y: 0.0 }
    ui::theme("light")
    loop {
        let form = ui::column(gap: 8) {
            ui::text_input("name", hero.name, placeholder: "名前")
            ui::text_area("memo", "a", rows: 2)
            ui::dropdown("job", ["戦士", "魔法使い"], hero.job)
            ui::date_picker("birthday", hero.birthday, monday_first: true)
            ui::color_picker("hair", hero.hair)
            ui::canvas("map", [])
        }
        match @ui::show(form) {
            Edited(id, s) => {
                if id == "name" { hero.name = s }
            }
            Changed(_, v) => { hero.job = to_int(v) }
            Dated(_, d) => { hero.birthday = d }
            Colored(_, c) => { hero.hair = c }
            Touched(_, _, p) => { last = p }
            Pressed(_) | Key(_, _) => {}
            Dismissed => { break }
        }
    }
    ui::toast("${hero.name} ${hero.job} ${hero.birthday.month} ${hero.hair.g} ${last.x}")
}
"#;

#[test]
fn a_form_takes_the_values_of_its_parts() {
    let reg = registry();
    let p = program(FORM, &reg);
    let mut vm = start(&p, &reg);
    let id = |s: &str| s.to_string();
    let day = yomi_std::time::Date::new(2027, 1, 31).unwrap();
    let green = yomi_sketch::gfx::Color::rgb(0.0, 1.0, 0.0);
    let point = yomi_sketch::gfx::Point { x: 3.0, y: 4.0 };
    for event in [
        Event::Edited(id("name"), id("森の番人")),
        Event::Edited(id("memo"), id("a\nb")),
        Event::Changed(id("job"), 1.0),
        Event::Dated(id("birthday"), day),
        Event::Colored(id("hair"), green),
        Event::Touched(id("map"), yomi_ui::Touch::Down, point),
    ] {
        stop(&mut vm);
        answer(&mut vm, event).unwrap();
    }
    stop(&mut vm);
    let slice = vm.package_state::<Ui>().unwrap();
    assert_eq!(slice.theme.as_deref(), Some("light"));
    answer(&mut vm, Event::Dismissed).unwrap();
    assert!(!matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let slice = vm.package_state::<Ui>().unwrap();
    assert_eq!(slice.toast.as_ref().unwrap().text, "森の番人 1 1 1.0 3.0");
    for wrong in [
        // A part gives only its own kind of value
        Event::Edited(id("job"), id("a")),
        Event::Changed(id("name"), 2.0),
        Event::Dated(id("job"), day),
        Event::Touched(id("hair"), yomi_ui::Touch::Up, point),
    ] {
        let mut vm = start(&p, &reg);
        stop(&mut vm);
        assert!(answer(&mut vm, wrong.clone()).is_err(), "{wrong:?}");
    }
}

#[test]
fn an_arm_of_select_takes_the_event_in_a_variable() {
    let src = r#"use ui
use std::flow

label start {
    select {
        let ev = @ui::show(ui::button("a", "A")) => {
            if let ui::Event::Pressed(id) = ev {
                @ui::say(id)
            }
        }
        @flow::wait(1.0) => {}
    }
}
"#;
    let reg = registry();
    let program = program(src, &reg);
    let mut vm = start(&program, &reg);
    let Yield::Stop { fiber, .. } = vm.run().unwrap() else {
        panic!()
    };
    let event = Event::Pressed("a".into()).into_value();
    vm.resume_fiber(fiber, Input::Return(event)).unwrap();
    assert_eq!(stop(&mut vm), ["a".to_string().into_value()]);
}

// @spec: pkg-ui.state.not-saved
#[test]
fn the_notice_and_the_theme_go_into_saves_and_clear_takes_the_notice_away() {
    let reg = registry();
    let src = r#"use ui

label start {
    @ui::theme("light")
    @ui::toast("Saved")
    @ui::say("1")
    @ui::clear()
    @ui::say("2")
}
"#;
    let p = program(src, &reg);
    let mut vm = start(&p, &reg);
    stop(&mut vm);
    let bytes = vm.save().unwrap();
    let (mut vm, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    let state = vm.package_state::<Ui>().unwrap();
    assert_eq!(state.theme.as_deref(), Some("light"));
    // The host of the loaded VM shows the last notice again
    assert_eq!(state.toast.as_ref().map(|t| t.text.as_str()), Some("Saved"));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    stop(&mut vm);
    let state = vm.package_state::<Ui>().unwrap();
    assert!(state.toast.is_none());
    assert_eq!(state.theme.as_deref(), Some("light"));
}

// @spec: source-map.commands.targets source-map.command-arg.value
#[test]
fn the_calls_of_parts_in_blocks_are_listed_with_their_constant_arguments() {
    let reg = registry();
    let p = program(
        "use ui\nlabel start {\n    let name = \"bg.let\"\n    let p = ui::panel() {\n        image(\"bg.one\")\n        button(\"b\", \"B\", icon: \"bg.icon\")\n        row() {\n            image(name)\n            for i in 0..2 {\n                image(\"bg.${i}\")\n            }\n        }\n    }\n    end\n}\n",
        &reg,
    );
    let calls: Vec<_> = p
        .command_calls()
        .into_iter()
        .map(|c| {
            let last = c.args.last().and_then(|a| a.value.clone());
            (c.name, (c.range.start.line, c.range.start.col), last)
        })
        .collect();
    let s = |v: &str| Some(Value::Str(v.into()));
    let expected = [
        ("ui::panel", (4, 13), None),
        ("ui::image", (5, 9), s("bg.one")),
        ("ui::button", (6, 9), s("bg.icon")),
        ("ui::row", (7, 9), None),
        ("ui::image", (8, 13), s("bg.let")),
        ("ui::image", (10, 17), None),
    ];
    assert_eq!(
        calls,
        expected.map(|(name, at, value)| (name.to_string(), at, value))
    );
}

// @spec: pkg-ui.show.overlay-cost
#[test]
fn putting_and_removing_a_tree_costs_the_number_of_trees_shown() {
    let reg = registry();
    let shown = |n: usize| {
        let src = format!(
            "use ui\nlabel start {{\n    for i in 0..{n} {{\n        @ui::overlay(\"${{i}}\", ui::text(\"a\"))\n    }}\n    @ui::say(\"\")\n    for i in 0..10 {{\n        @ui::overlay(\"0\", ui::text(\"b\"))\n        @ui::remove(\"none\")\n    }}\n    @ui::say(\"\")\n    end\n}}\n"
        );
        let p = program(&src, &reg);
        let mut vm = start(&p, &reg);
        stop(&mut vm);
        // 20 commands, with 200 for each when 3,200 trees are shown
        let small = VmConfig::default().max_cost_per_run(Some(2000));
        let (mut vm, _) = Vm::load(&p, &reg, small, &vm.save().unwrap()).unwrap();
        vm.resume(Input::Return(Value::Unit)).unwrap();
        vm.run().map(|_| ()).map_err(|e| e.kind.code().to_string())
    };
    assert_eq!(shown(10), Ok(()));
    assert_eq!(shown(3200), Err("cost_limit_exceeded".to_string()));
}
