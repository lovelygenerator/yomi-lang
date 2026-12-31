//! Tests of the generic `tween` through scripts and from Rust.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};
use yomi_std::geom::Vec2;
use yomi_std::tween::{Ease, Player, Timeline, Track};

fn shown(decls: &str, expr: &str) -> Result<String, VmErrorKind> {
    let src = format!(
        "use std::tween\nuse std::geom\nuse std::color\n{decls}\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n"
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

fn t(expr: &str) -> String {
    shown("", expr).unwrap()
}

fn code(expr: &str) -> String {
    match shown("", expr) {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-tween.track.lerp pkg-tween.value-type
#[test]
fn any_lerp_type_can_be_tweened() {
    assert_eq!(t("tween::from(0).to(10, 1).at(0.25)"), "3");
    assert_eq!(
        t(
            "tween::from(geom::Vec2 { x: 0.0, y: 0.0 }).to(geom::Vec2 { x: 10.0, y: 20.0 }, 2.0).at(1.0)"
        ),
        "Vec2 { x: 5.0, y: 10.0 }"
    );
    assert_eq!(
        t("tween::from(color::BLACK).to(color::WHITE, 1.0).at(0.5).to_hex()"),
        "#808080ff"
    );
    let decls = "struct Pose { x: float, turn: float }\nimpl Lerp for Pose {\n    fn lerp(self, other: Pose, x: float) -> Pose {\n        return Pose { x: self.x.lerp(other.x, x), turn: self.turn.lerp(other.turn, x) }\n    }\n}\n";
    assert_eq!(
        shown(
            decls,
            "tween::from(Pose { x: 0.0, turn: 1.0 }).to(Pose { x: 4.0, turn: 3.0 }, 1.0).at(0.5)"
        )
        .unwrap(),
        "Pose { x: 2.0, turn: 2.0 }"
    );
}

// @spec: pkg-tween.negative-time pkg-tween.at.delay pkg-tween.ease-name.format pkg-tween.ease.formulas
#[test]
fn delay_easing_names_and_new_eases() {
    assert_eq!(
        t("tween::from(0.0).to(10.0, 1.0).delay(2.0).at(2.5)"),
        "5.0"
    );
    assert_eq!(
        t("tween::from(0.0).to(10.0, 1.0).delay(2.0).length()"),
        "3.0"
    );
    assert_eq!(t("tween::ease_named(\"out_back\")"), "Some(Ease::OutBack)");
    assert_eq!(t("tween::ease_named(\"nope\")"), "None");
    assert_eq!(t("tween::ease_name(tween::Ease::Steps(4))"), "steps(4)");
    assert_eq!(t("tween::ease(tween::Ease::Steps(4), 0.3)"), "0.25");
    assert_eq!(t("tween::ease(tween::Ease::InOutBounce, 1.0)"), "1.0");
    assert_eq!(
        code("tween::from(0.0).to(1.0, 1.0, ease: tween::Ease::CubicBezier(2.0, 0.0, 0.5, 1.0))"),
        "tween.bad_ease"
    );
    assert_eq!(
        code("tween::from(0.0).to(1.0, -1.0)"),
        "tween.negative_time"
    );
}

#[test]
fn ease_of_a_fixed_rounds_the_float_easing_to_the_nearest_fixed() {
    assert_eq!(t("tween::ease(tween::Ease::Steps(4), 0.3fx)"), "0.25");
    assert_eq!(t("tween::ease(tween::Ease::InQuad, 0.5fx)"), "0.25");
    // 1 - (1 - 0.1)^3 = 0.271 (0.1fx is 6554/65536); the nearest step of 1/65536
    assert_eq!(
        t("tween::ease(tween::Ease::OutCubic, 0.1fx).to_bits()"),
        format!(
            "{}",
            (65536.0 * (1.0 - (1.0 - 6554.0 / 65536.0f64).powi(3))).round_ties_even() as i64
        )
    );
    assert_eq!(
        t("0.0fx.lerp(100.0fx, tween::ease(tween::Ease::InQuad, 0.5fx))"),
        "25.0"
    );
    assert_eq!(
        code("tween::ease(tween::Ease::Steps(0), 0.5fx)"),
        "tween.bad_ease"
    );
}

// @spec: pkg-tween.timeline.marks
#[test]
fn marks_are_counted_between_times() {
    let tl = "tween::seq([tween::mark(\"go\"), tween::track(\"x\", tween::from(0.0).to(1.0, 1.0)), tween::mark(\"hit\")])";
    assert_eq!(
        t(&format!("{tl}.marks(-1.0, 1.0).map(|m| m.name)")),
        "[go, hit]"
    );
    assert_eq!(t(&format!("{tl}.marks(0.0, 0.5).len()")), "0");
    assert_eq!(
        t(&format!(
            "{tl}.cycle_forever().marks(0.5, 3.0).map(|m| m.at)"
        )),
        "[1.0, 1.0, 2.0, 2.0, 3.0, 3.0]"
    );
    assert_eq!(
        code("tween::track(\"x\", tween::from(0.0)).cycle_forever()"),
        "tween.endless"
    );
}

// @spec: pkg-tween.rust.player
#[test]
fn rust_players_evaluate_without_a_vm_and_save_with_serde() {
    let track = Track::from(Vec2 { x: 0.0, y: 0.0 })
        .to(Vec2 { x: 10.0, y: 0.0 }, 1.0, Ease::Linear)
        .unwrap()
        .yoyo()
        .repeat(2)
        .unwrap();
    let mut p = Player::new(track);
    p.advance(0.5);
    assert_eq!(p.value(), Vec2 { x: 5.0, y: 0.0 });
    p.advance(1.0);
    let json = serde_json::to_string(&p).unwrap();
    let back: Player<Track<Vec2>> = serde_json::from_str(&json).unwrap();
    assert_eq!(back.value(), Vec2 { x: 5.0, y: 0.0 });
    assert!(!back.finished());
    let tl = Timeline::seq(vec![
        Timeline::mark("start"),
        Timeline::track(
            "a",
            Track::from(0.0)
                .to(1.0, 1.0, "out_quad".parse().unwrap())
                .unwrap(),
        ),
        Timeline::mark("end"),
    ])
    .unwrap();
    let mut p = Player::new(tl);
    let passed: Vec<String> = p.advance_marks(2.0).into_iter().map(|m| m.name).collect();
    assert_eq!(passed, ["end"]);
    assert_eq!(p.get("a").unwrap(), 1.0);
    assert!(p.finished());
}

fn host_registry() -> Registry {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    reg.stop::<(), Track<f64>>("game::make").unwrap();
    reg.stop::<(Track<f64>,), ()>("game::play").unwrap();
    reg.stop::<(Timeline<f64>,), ()>("game::run").unwrap();
    reg
}

fn stop_args(vm: &mut Vm<'_>) -> Vec<Value> {
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => args,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-tween.rust.types pkg-tween.rust.conversion
#[test]
fn host_commands_take_and_return_source_types() {
    use yomi_core::{FromValue, Input, IntoValue};
    let reg = host_registry();
    let src = "use std::tween\nlabel start {\n    let t = @game::make()\n    @ui::show(\"${t.at(0.5)}\")\n    @game::play(tween::from(0.0).to(10.0, 2.0).delay(1.0))\n    @game::run(tween::seq([tween::track(\"a\", t), tween::mark(\"m\")]))\n}\n";
    let prog = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    stop_args(&mut vm);
    let made = Track::from(0.0).to(4.0, 1.0, Ease::Linear).unwrap();
    vm.resume(Input::Return(made.clone().into_value())).unwrap();
    assert_eq!(stop_args(&mut vm), [Value::Str("2.0".into())]);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let played = Track::<f64>::from_value(&stop_args(&mut vm)[0]).unwrap();
    assert_eq!(played.at(2.0), 5.0);
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let run = Timeline::<f64>::from_value(&stop_args(&mut vm)[0]).unwrap();
    assert_eq!(run.get("a", 0.25), Ok(1.0));
    assert_eq!(run.layout.marks.len(), 1);
}

// @spec: host-type.source-type-order
#[test]
fn source_types_reach_scripts_that_do_not_use_the_package() {
    let reg = host_registry();
    let src = "label start {\n    let t = @game::make()\n    @game::play(t)\n}\n";
    yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn values_that_break_the_rules_are_not_taken() {
    use yomi_core::{FromValue, IntoValue, StructValue};
    let good = Track::from(0.0)
        .to(1.0, 1.0, Ease::Linear)
        .unwrap()
        .into_value();
    assert!(Track::<f64>::from_value(&good).is_some());
    assert!(Track::<i64>::from_value(&good).is_none());
    let Value::Struct(st) = &good else { panic!() };
    let broken = StructValue::from_pairs(
        "tween::Track",
        [
            ("start", Value::Float(0.0)),
            ("ends", Value::List(Default::default())),
            ("timing", st.get("timing").unwrap().clone()),
        ],
    );
    assert!(Track::<f64>::from_value(&Value::Struct(broken.into())).is_none());
}

// @spec: host-type.source-types
#[test]
fn source_types_are_checked_at_registration_and_survive_decls() {
    use yomi_core::{RegistryError, Ty, YomiType};
    struct NoArgs;
    impl YomiType for NoArgs {
        fn ty() -> Ty {
            Ty::Struct("tween::Track".into(), Default::default())
        }
    }
    let mut reg = Registry::new();
    assert!(matches!(
        reg.stop::<(Track<f64>,), ()>("game::play"),
        Err(RegistryError::UnknownType { .. })
    ));
    yomi_std::register_all(&mut reg).unwrap();
    assert!(matches!(
        reg.stop::<(NoArgs,), ()>("game::bad"),
        Err(RegistryError::TypeArgCount { .. })
    ));
    reg.stop::<(Track<f64>,), ()>("game::play").unwrap();
    let decls = reg.export_decls();
    assert!(decls.contains("tween::Track<float>"), "{decls}");
    let back = Registry::from_decls(&decls).unwrap();
    assert!(back.export_decls() == decls);
}

#[test]
fn calls_of_a_package_fn_name_the_package() {
    let src =
        "use std::tween\n\nlabel start {\n    let t = tween::from(1.0)\n    @ui::show(\"x\")\n}\n";
    let prog = yomi_core::compile(
        &[Source::core("main", src)],
        &host_registry(),
        &Default::default(),
    )
    .unwrap_or_else(|e| panic!("{e:?}"))
    .0;
    let calls = prog.unit_calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        (calls[0].callee_module.as_str(), calls[0].callee.as_str()),
        ("tween", "from")
    );
    assert!(prog.units().iter().all(|u| u.module == "main"));
}

// @spec: pkg-tween.seconds pkg-tween.pure pkg-tween.at.values pkg-tween.at.cycle-length pkg-tween.at.edges pkg-tween.at.repeat
#[test]
fn the_value_at_a_time_follows_the_segments_the_repeats_and_the_way_back() {
    let decls = "fn two() -> tween::Track<float> {\n    return tween::from(0.0).to(10.0, 1.0).to(30.0, 2.0)\n}\n";
    let v = |expr: &str| shown(decls, expr).unwrap();
    assert_eq!(v("two().at(-1.0)"), "0.0");
    assert_eq!(v("two().at(0.5)"), "5.0");
    assert_eq!(v("two().at(2.0)"), "20.0");
    assert_eq!(v("two().at(3.0)"), "30.0");
    assert_eq!(v("two().at(9.0)"), "30.0");
    assert_eq!(v("two().length()"), "3.0");
    assert_eq!(v("two().at(2.0) == two().at(2.0)"), "true");
    assert_eq!(v("two().at(7.5 - 7.0)"), "5.0");

    assert_eq!(v("two().yoyo().length()"), "6.0");
    assert_eq!(v("two().yoyo().at(4.0)"), "20.0");
    assert_eq!(v("two().yoyo().at(5.5)"), "5.0");
    assert_eq!(v("two().yoyo().at(6.0)"), "0.0");

    assert_eq!(v("two().repeat(2).length()"), "6.0");
    assert_eq!(v("two().repeat(2).at(3.5)"), "5.0");
    assert_eq!(v("two().repeat(2).at(6.0)"), "30.0");
    assert_eq!(v("two().repeat(2).delay(1.0).length()"), "7.0");
    assert_eq!(v("two().forever().at(300.5)"), "5.0");

    assert_eq!(v("tween::from(7.0).at(5.0)"), "7.0");
    assert_eq!(v("tween::from(7.0).to(1.0, 0.0).at(0.0)"), "1.0");
    assert_eq!(
        v("tween::from(0.0).to(4.0, 0.0).to(8.0, 2.0).at(1.0)"),
        "6.0"
    );
}

// @spec: pkg-tween.track.fields
#[test]
fn the_fields_of_a_track_can_be_read() {
    assert_eq!(t("tween::from(1.0).to(2.0, 3.0).timing.secs"), "[3.0]");
    assert_eq!(t("tween::from(1.0).to(2.0, 3.0).ends"), "[2.0]");
    assert_eq!(t("tween::from(1.0).yoyo().timing.yoyo"), "true");
}

// @spec: pkg-tween.type-without-value pkg-tween.timeline.mark-names pkg-tween.timeline.mark-time
#[test]
fn marks_move_with_their_place_and_names_may_repeat() {
    let decls = "fn tl() -> tween::Timeline<float> {\n    return tween::seq([\n        tween::track(\"x\", tween::from(0.0).to(1.0, 1.0)),\n        tween::mark(\"hit\"),\n        tween::wait(1.0),\n        tween::track(\"x\", tween::from(5.0).to(6.0, 1.0)),\n        tween::mark(\"hit\"),\n    ])\n}\nfn only_marks() -> tween::Timeline<float> {\n    return tween::stagger(0.5, [tween::mark(\"a\"), tween::mark(\"b\")])\n}\nfn times(ms: list<tween::Mark>) -> list<float> {\n    return ms.map(|m| m.at)\n}\n";
    let v = |expr: &str| shown(decls, expr).unwrap();
    assert_eq!(v("tl().span()"), "3.0");
    assert_eq!(v("times(tl().marks(-1.0, 10.0))"), "[1.0, 3.0]");
    assert_eq!(v("tl().get(\"x\", 2.5)"), "5.5");
    assert_eq!(
        v("times(tween::mirror(tl()).marks(-1.0, 10.0))"),
        "[1.0, 3.0, 3.0, 5.0]"
    );
    assert_eq!(v("times(only_marks().marks(-1.0, 9.0))"), "[0.0, 0.5]");
}

// @spec: pkg-tween.same-type
#[test]
fn the_tweens_of_one_timeline_have_one_type() {
    let src = "use std::tween\nuse std::geom\nlabel start {\n    let tl = tween::par([\n        tween::track(\"x\", tween::from(0.0).to(1.0, 1.0)),\n        tween::track(\"p\", tween::from(geom::Vec2 { x: 0.0, y: 0.0 }).to(geom::Vec2 { x: 1.0, y: 1.0 }, 1.0)),\n    ])\n}\n";
    let mut reg = Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    let errors = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .expect_err("a float and a point in one timeline");
    assert!(
        errors
            .iter()
            .any(|d| d.code == yomi_core::DiagCode::TypeMismatch),
        "{errors:?}"
    );
}

// @spec: host-type.source-type-not-key host-type.constraints-unchecked
#[test]
fn a_source_type_is_not_a_map_key_and_its_constraints_are_left_to_the_script() {
    use yomi_core::{RegistryError, Ty, YomiType};
    fn track(of: Ty) -> Ty {
        Ty::Struct("tween::Track".into(), vec![of].into())
    }
    struct Keyed;
    impl YomiType for Keyed {
        fn ty() -> Ty {
            Ty::map(track(Ty::Float), Ty::Int)
        }
    }
    struct OfStr;
    impl YomiType for OfStr {
        fn ty() -> Ty {
            track(Ty::Str)
        }
    }
    let mut reg = host_registry();
    assert!(matches!(
        reg.stop::<(Keyed,), ()>("game::keyed"),
        Err(RegistryError::InvalidMapKey(_))
    ));
    // `str` is not `Lerp`: the registration takes it, and the script that hands it to a `fn` with the constraint does not
    reg.stop::<(), OfStr>("game::words").unwrap();
    let src = "use std::tween\n\nlabel start {\n    let t = @game::words()\n    let u = t.to(\"b\", 1.0, tween::Ease::Linear)\n}\n";
    let errs =
        yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default()).unwrap_err();
    assert!(
        errs.iter().any(|d| d.code.as_str() == "constraint_not_met"),
        "{errs:?}"
    );
}

// @spec: pkg-tween.timeline.cost
#[test]
fn repeats_without_end_are_counted_and_do_not_make_more_than_a_value_holds() {
    let run = |expr: &str, limit: Option<u64>| {
        let src = format!(
            "use std::tween\nfn waiting() -> tween::Timeline<float> {{\n    return tween::wait(1.0)\n}}\nfn marked() -> tween::Timeline<float> {{\n    return tween::seq([tween::mark(\"a\"), tween::wait(1.0)])\n}}\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n"
        );
        let mut reg = Registry::new();
        reg.stop::<(String,), ()>("ui::show").unwrap();
        yomi_std::register_all(&mut reg).unwrap();
        let prog = yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
            .unwrap_or_else(|e| panic!("{e:?}"))
            .0;
        let cfg = VmConfig::default().max_cost_per_run(limit);
        let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
        match vm.run().map_err(|e| e.kind)? {
            Yield::Stop { args, .. } => Ok(args[0].to_text()),
            other => panic!("{other:?}"),
        }
    };
    let free = |expr: &str| run(expr, Some(1000));
    assert_eq!(
        free("waiting().cycle(1000000000000).span()").unwrap(),
        "1000000000000.0"
    );
    assert_eq!(
        free("waiting().cycle_forever().marks(0.0, 1e300).len()").unwrap(),
        "0"
    );
    // 100 repeats of 41 bytes, each ÷ 16
    assert!(run("marked().cycle_forever().marks(0.0, 0.5).len()", Some(200)).is_ok());
    let hundred = "marked().cycle_forever().marks(0.0, 100.0).len()";
    assert_eq!(run(hundred, Some(200)), Err(VmErrorKind::CostLimitExceeded));
    assert_eq!(run(hundred, Some(1000)).unwrap(), "100");
    // Without a cost limit, the size of the result ends them
    for expr in [
        "marked().cycle_forever().marks(0.0, 1e12).len()",
        "marked().cycle_forever().marks(1e300, 1.5e300).len()",
        "marked().cycle(1000000000000).span()",
    ] {
        let r = run(expr, None);
        let far = expr.contains("1e300");
        assert!(
            if far {
                r.is_ok()
            } else {
                r == Err(VmErrorKind::ValueTooLarge)
            },
            "{expr}: {r:?}"
        );
    }
    // The first repeats, with no mark in them yet, do not take the place of the last
    assert_eq!(
        free("marked().cycle_forever().marks(1000000.0, 1000003.0).len()").unwrap(),
        "3"
    );
}
