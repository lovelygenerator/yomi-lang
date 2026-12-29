//! Tests of state, cues, saves, rollback and registration for `audio`, `image` and `screen` (the output of scripts is in
//! `golden.rs`, and checks of individual arguments are in the scripts of `tests/golden/`).

use yomi_core::{
    CommandKind, Input, Package, Registry, RegistryError, Sugar, Value, Vm, VmConfig, Yield,
};
use yomi_present::audio::{Audio, AudioCue, Channel};
use yomi_present::image::{Image, ImageCue, Item};
use yomi_present::screen::{Cover, Screen, ScreenCue, ScreenState};
use yomi_std::input::Input as InputPkg;
/// The state where `town` is playing on the `"bgm"` channel at volume `volume`.
fn town(volume: f64) -> Vec<Channel> {
    vec![Channel {
        channel: "bgm".into(),
        name: "town".into(),
        volume,
    }]
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    yomi_present::register(&mut r).unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

fn stop(vm: &mut Vm<'_>) {
    match vm.run().expect("動く") {
        Yield::Stop { .. } => {}
        other => panic!("停止点のはず: {other:?}"),
    }
}

fn next(vm: &mut Vm<'_>) {
    vm.resume(Input::Return(Value::Unit)).expect("再開できる");
    stop(vm);
}

const SCRIPT: &str = "use present::audio\nuse present::image\nlabel start {\n  @audio::play(\"bgm\", \"town\", fade: 1.0)\n  @audio::volume(\"bgm\", 0.25)\n  @audio::se(\"door\")\n  @image::show(\"left\", \"guide\", 0.2, 0.4, 0.5)\n  一\n  @audio::voice(\"v1\")\n  @image::move(\"left\", 0.6, 0.4, 1.0)\n  二\n  三\n}\n";

#[test]
fn register_adds_the_three_packages_under_present_and_rejects_a_second_call() {
    let mut reg = Registry::new();
    yomi_present::register(&mut reg).unwrap();
    let mut names: Vec<String> = reg.packages().map(|p| p.name).collect();
    names.sort();
    assert_eq!(names, ["audio", "image", "screen"]);
    assert_eq!(reg.command_kind("audio::play"), Some(CommandKind::Effect));
    assert_eq!(reg.command_kind("audio::playing"), Some(CommandKind::Query));
    assert_eq!(reg.command_kind("image::shown"), Some(CommandKind::Query));
    assert!(matches!(
        yomi_present::register(&mut reg),
        Err(RegistryError::DuplicatePackage(_))
    ));
    assert_eq!(reg.packages().count(), 3);
}

#[test]
fn the_packages_are_not_under_std() {
    let reg = registry();
    let src = "use std::audio\nlabel start {\n  @audio::se(\"a\")\n}\n";
    let diags = compile_script(src, "main", &reg).expect_err("std::audio はない");
    assert_eq!(diags[0].code.as_str(), "unknown_module");
    let suggestions = diags[0]
        .args
        .iter()
        .find(|(name, _)| *name == "suggestions")
        .map(|(_, v)| v.clone());
    assert!(
        matches!(&suggestions, Some(yomi_core::DiagArg::List(v)) if v.first().map(String::as_str) == Some("present::audio")),
        "{suggestions:?}"
    );
}

// @spec: cue.input-stateless
#[test]
fn audio_and_image_have_state_and_input_has_none() {
    let reg = registry();
    let prog = compile_script(SCRIPT, "main", &reg).unwrap();
    let vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    assert!(vm.package_state::<Audio>().unwrap().channels.is_empty());
    assert!(vm.package_state::<Image>().unwrap().items.is_empty());
    assert_eq!(vm.package_state::<InputPkg>(), Some(&()));
}

// @spec: pkg-audio.state.cues pkg-image.state.cues cue.host-reads
#[test]
fn state_and_cues_are_readable_at_stop_point_and_only_cues_clear_on_next_resume() {
    let reg = registry();
    let prog = compile_script(SCRIPT, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    stop(&mut vm);
    let a = vm.package_state::<Audio>().unwrap().clone();
    assert_eq!(a.channels, town(0.25));
    assert_eq!(
        (*vm.package_cues::<Audio>().unwrap()),
        [
            AudioCue::Play {
                channel: "bgm".into(),
                name: "town".into(),
                volume: 1.0,
                fade: 1.0
            },
            AudioCue::Volume {
                channel: "bgm".into(),
                volume: 0.25,
                fade: 0.0
            },
            AudioCue::Se {
                name: "door".into()
            },
        ]
    );
    assert_eq!(
        (*vm.package_cues::<Image>().unwrap()),
        [ImageCue::Show {
            slot: "left".into(),
            name: "guide".into(),
            x: 0.2,
            y: 0.4,
            layer: 0,
            scale: 1.0,
            flip: false,
            alpha: 1.0,
            fade: 0.5
        }]
    );
    next(&mut vm);
    let a = vm.package_state::<Audio>().unwrap();
    assert_eq!(
        (*vm.package_cues::<Audio>().unwrap()),
        [AudioCue::Voice { name: "v1".into() }]
    );
    assert_eq!(a.channels, town(0.25), "永続的な部分は残る");
    let i = vm.package_state::<Image>().unwrap();
    assert_eq!(
        (*vm.package_cues::<Image>().unwrap()),
        [ImageCue::Move {
            slot: "left".into(),
            x: 0.6,
            y: 0.4,
            seconds: 1.0
        }]
    );
    assert_eq!(
        i.items,
        [Item {
            slot: "left".into(),
            name: "guide".into(),
            x: 0.6,
            y: 0.4,
            layer: 0,
            scale: 1.0,
            flip: false,
            alpha: 1.0
        }]
    );
    next(&mut vm);
    assert!((*vm.package_cues::<Audio>().unwrap()).is_empty());
    assert!((*vm.package_cues::<Image>().unwrap()).is_empty());
}

// @spec: pkg-image.state.items pkg-audio.state.channels
#[test]
fn save_and_load_restore_shown_items_and_empty_cues() {
    let reg = registry();
    let prog = compile_script(SCRIPT, "main", &reg).unwrap();
    let cfg = || VmConfig::default().start("main::start");
    let mut vm = Vm::new(&prog, &reg, cfg()).unwrap();
    stop(&mut vm);
    next(&mut vm);
    let bytes = vm.save().unwrap();
    let (loaded, report) = Vm::load(&prog, &reg, cfg(), &bytes).unwrap();
    // flow, math, text and input, which have no state, do not go into saves (they do not appear in the report of default
    // values either)
    assert!(
        report.defaulted_slices.is_empty(),
        "{:?}",
        report.defaulted_slices
    );
    let a = loaded.package_state::<Audio>().unwrap();
    assert_eq!(a.channels, town(0.25));
    assert!((*loaded.package_cues::<Audio>().unwrap()).is_empty());
    let i = loaded.package_state::<Image>().unwrap();
    assert_eq!(
        i.items,
        [Item {
            slot: "left".into(),
            name: "guide".into(),
            x: 0.6,
            y: 0.4,
            layer: 0,
            scale: 1.0,
            flip: false,
            alpha: 1.0
        }]
    );
    assert!((*loaded.package_cues::<Image>().unwrap()).is_empty());
}

#[test]
fn rollback_restores_sound_and_image_state_and_empties_cues() {
    let reg = registry();
    let prog = compile_script(SCRIPT, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    stop(&mut vm);
    let snap = vm.snapshot().unwrap();
    next(&mut vm);
    next(&mut vm);
    vm.restore(&snap).unwrap();
    let a = vm.package_state::<Audio>().unwrap();
    assert_eq!(a.channels, town(0.25));
    assert!((*vm.package_cues::<Audio>().unwrap()).is_empty());
    let i = vm.package_state::<Image>().unwrap();
    assert_eq!(
        i.items,
        [Item {
            slot: "left".into(),
            name: "guide".into(),
            x: 0.2,
            y: 0.4,
            layer: 0,
            scale: 1.0,
            flip: false,
            alpha: 1.0
        }]
    );
    assert!((*vm.package_cues::<Image>().unwrap()).is_empty());
    // Advancing after going back gives the same cues again
    next(&mut vm);
    assert_eq!(
        (*vm.package_cues::<Audio>().unwrap()),
        [AudioCue::Voice { name: "v1".into() }]
    );
}

// @spec: cue.order
#[test]
fn cue_order_follows_written_order_across_packages_and_empties_on_next_resume() {
    let reg = registry();
    let src = "use present::audio\nuse present::image\nuse present::screen\nlabel start {\n  @audio::se(\"a\")\n  @image::show(\"left\", \"x\", 0.0, 0.0, 0.0)\n  @screen::shake(0.5, 0.3)\n  @audio::voice(\"v\")\n  @image::move(\"left\", 0.1, 0.1, 0.0)\n  一\n  @audio::se(\"b\")\n  二\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    stop(&mut vm);
    let order: Vec<(&str, usize)> = vm.cue_order().map(|c| (c.package, c.index)).collect();
    // audio's cues are 0 and 1 in the order `se`, `voice`. image and screen are each one's number 0, and image's number 1
    // (move)
    assert_eq!(
        order,
        [
            ("audio", 0),
            ("image", 0),
            ("screen", 0),
            ("audio", 1),
            ("image", 1)
        ]
    );
    // The cues of each package can be taken from the entries of the table
    assert!(matches!(
        (*vm.package_cues::<Audio>().unwrap())[0],
        AudioCue::Se { .. }
    ));
    assert!(matches!(
        (*vm.package_cues::<Audio>().unwrap())[1],
        AudioCue::Voice { .. }
    ));
    next(&mut vm);
    let order: Vec<(&str, usize)> = vm.cue_order().map(|c| (c.package, c.index)).collect();
    assert_eq!(order, [("audio", 0)], "前の区間の分は空になる");
}

#[test]
fn image_cues_carry_values_after_each_command_at_the_same_stop_point() {
    let reg = registry();
    let src = "use present::image\nlabel start {\n  @image::show(\"left\", \"guide\", 0.0, 0.5, 0.5)\n  @image::move(\"left\", 0.3, 0.5, 1.0)\n  @image::move(\"left\", 0.6, 0.5, 1.0)\n  @image::scale(\"left\", 1.5, 0.2)\n  @image::scale(\"left\", 1.2)\n  @image::alpha(\"left\", 0.5, 0.3)\n  @image::layer(\"left\", 2)\n  @image::flip(\"left\", true)\n  @image::show(\"left\", \"guide2\", 0.1, 0.5)\n  一\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    stop(&mut vm);
    let slot = || "left".to_string();
    assert_eq!(
        (*vm.package_cues::<Image>().unwrap()),
        [
            ImageCue::Show {
                slot: slot(),
                name: "guide".into(),
                x: 0.0,
                y: 0.5,
                layer: 0,
                scale: 1.0,
                flip: false,
                alpha: 1.0,
                fade: 0.5
            },
            ImageCue::Move {
                slot: slot(),
                x: 0.3,
                y: 0.5,
                seconds: 1.0
            },
            ImageCue::Move {
                slot: slot(),
                x: 0.6,
                y: 0.5,
                seconds: 1.0
            },
            ImageCue::Scale {
                slot: slot(),
                scale: 1.5,
                seconds: 0.2
            },
            ImageCue::Scale {
                slot: slot(),
                scale: 1.2,
                seconds: 0.0
            },
            ImageCue::Alpha {
                slot: slot(),
                alpha: 0.5,
                seconds: 0.3
            },
            ImageCue::Layer {
                slot: slot(),
                layer: 2
            },
            ImageCue::Flip {
                slot: slot(),
                flip: true
            },
            ImageCue::Show {
                slot: slot(),
                name: "guide2".into(),
                x: 0.1,
                y: 0.5,
                layer: 2,
                scale: 1.2,
                flip: true,
                alpha: 0.5,
                fade: 0.0
            },
        ]
    );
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

// @spec: pkg-audio.volume-warning pkg-image.empty-slot-warning ctx.warn.no-change
#[test]
fn a_command_without_its_target_leaves_a_warning_and_changes_nothing() {
    let reg = registry();
    let src = "use present::audio\nuse present::image\nlabel start {\n  @image::move(\"left\", 0.5, 0.0)\n  @image::layer(\"left\", 1)\n  @image::scale(\"left\", 2.0)\n  @image::flip(\"left\", true)\n  @image::alpha(\"left\", 0.5)\n  @audio::volume(\"bgm\", 0.5)\n  @ui::say(\"a\")\n  @image::scale(\"left\", 0.0)\n}\n";
    let p = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    stop(&mut vm);
    let codes: Vec<(&str, u32)> = (vm.command_warnings().iter())
        .map(|w| (w.code.as_str(), w.line))
        .collect();
    let empty = "image.slot_empty";
    assert_eq!(
        codes,
        [
            (empty, 4),
            (empty, 5),
            (empty, 6),
            (empty, 7),
            (empty, 8),
            ("audio.channel_empty", 9)
        ]
    );
    assert_eq!(
        vm.command_warnings()[0].args,
        [("command", "image::move".into()), ("slot", "left".into())]
    );
    assert!(vm.package_state::<Image>().unwrap().items.is_empty());
    assert!(vm.package_cues::<Image>().unwrap().is_empty());
    assert!(vm.package_cues::<Audio>().unwrap().is_empty());
    // A wrong value is an error also without a target
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert!(vm.run().is_err());
}

// @spec: pkg-audio.state.no-persistent pkg-image.state.no-persistent pkg-screen.state.no-persistent
#[test]
fn the_packages_have_no_persistent_slice() {
    fn none<P: Package<Persistent = ()>>() {}
    none::<Audio>();
    none::<Image>();
    none::<Screen>();
}

// @spec: pkg-audio.state.version pkg-image.state.version pkg-screen.state.version
#[test]
fn the_state_slices_have_their_versions_and_an_old_screen_state_drops_its_cues() {
    assert_eq!(Audio::VERSION, 4);
    assert_eq!(Image::VERSION, 4);
    assert_eq!(Screen::VERSION, 2);
    #[derive(serde::Serialize)]
    struct V1 {
        cover: Option<Cover>,
        cues: Vec<ScreenCue>,
    }
    let cover = Some(Cover {
        color: "black".into(),
    });
    let old = V1 {
        cover: cover.clone(),
        cues: vec![ScreenCue::Shake {
            strength: 1.0,
            seconds: 0.5,
        }],
    };
    let raw = yomi_core::encode_slice(&old).unwrap();
    assert_eq!(Screen::migrate(1, &raw).unwrap(), ScreenState { cover });
    assert!(Screen::migrate(3, &raw).is_err());
}

// @spec: pkg-screen.state.cues pkg-screen.defaults
#[test]
fn screen_cues_are_emptied_by_resume_and_rollback_and_omitted_seconds_are_zero() {
    let reg = registry();
    let src = "use present::screen\nlabel start {\n  @screen::fade_out(\"black\")\n  一\n  @screen::fade_in(seconds: 0.5)\n  二\n  三\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
    stop(&mut vm);
    assert_eq!(
        *vm.package_cues::<Screen>().unwrap(),
        [ScreenCue::FadeOut {
            color: "black".into(),
            seconds: 0.0
        }]
    );
    let snap = vm.snapshot().unwrap();
    next(&mut vm);
    assert_eq!(
        *vm.package_cues::<Screen>().unwrap(),
        [ScreenCue::FadeIn { seconds: 0.5 }]
    );
    next(&mut vm);
    assert!(vm.package_cues::<Screen>().unwrap().is_empty());
    vm.restore(&snap).unwrap();
    assert!(vm.package_cues::<Screen>().unwrap().is_empty());
    assert_eq!(
        vm.package_state::<Screen>()
            .unwrap()
            .cover
            .as_ref()
            .map(|c| c.color.as_str()),
        Some("black")
    );
}

// @spec: pkg-audio.finite-numbers pkg-image.finite-numbers pkg-screen.finite-numbers
#[test]
fn numbers_out_of_range_fail_with_a_code_and_change_nothing() {
    let mut reg = registry();
    reg.stop::<(), f64>("host::number").unwrap();
    let head = "use present::audio\nuse present::image\nuse present::screen\nlabel start {\n  @audio::play(\"bgm\", \"town\")\n  @image::show(\"left\", \"guide\", 0.2, 0.4, 0.0)\n  @screen::fade_out(\"black\")\n  let n = @host::number()\n";
    for (call, code) in [
        (
            "@audio::play(\"bgm\", \"field\", fade: n)",
            "audio.negative",
        ),
        (
            "@image::show(\"left\", \"other\", 0.0, 0.0, n)",
            "image.negative",
        ),
        ("@screen::fade_out(\"white\", n)", "screen.negative"),
    ] {
        let src = format!("{head}  {call}\n  一\n}}\n");
        let prog = compile_script(&src, "main", &reg).unwrap();
        let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
        stop(&mut vm);
        // a number that is not finite does not reach a command: the VM refuses it where it comes in
        for bad in [f64::NAN, f64::INFINITY] {
            let refused = vm.resume(Input::Return(Value::Float(bad))).unwrap_err();
            assert_eq!(refused.kind, yomi_core::VmErrorKind::NonFiniteFloat);
        }
        let before = (
            vm.package_state::<Audio>().unwrap().clone(),
            vm.package_state::<Image>().unwrap().clone(),
            vm.package_state::<Screen>().unwrap().clone(),
        );
        vm.resume(Input::Return(Value::Float(-1.0))).unwrap();
        let e = vm.run().unwrap_err();
        assert_eq!(e.kind.command_error().map(|(c, _)| c), Some(code), "{call}");
        let after = (
            vm.package_state::<Audio>().unwrap().clone(),
            vm.package_state::<Image>().unwrap().clone(),
            vm.package_state::<Screen>().unwrap().clone(),
        );
        assert_eq!(before, after, "{call}");
    }
}
