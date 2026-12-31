//! The commands of `image` and `audio` that look for a slot or a channel cost more when more of them are there.

use yomi_core::{Registry, Source, Vm, VmConfig, VmErrorKind};

/// Whether `call`, with 3,200 slots and channels in use, goes over a limit of 200.
fn over(call: &str) -> bool {
    let src = format!(
        "use present::audio\nuse present::image\nlabel start {{\n    for i in 0..3200 {{\n        @image::show(\"${{i}}\", \"a\")\n        @audio::play(\"${{i}}\", \"a\")\n    }}\n    @t::stop()\n    {call}\n    end\n}}\n"
    );
    let mut reg = Registry::new();
    reg.stop::<(), ()>("t::stop").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    yomi_present::register(&mut reg).unwrap();
    let (program, _) =
        yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default()).unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let saved = vm.save().unwrap();
    let small = VmConfig::default().max_cost_per_run(Some(200));
    let (mut vm, _) = Vm::load(&program, &reg, small, &saved).unwrap();
    vm.resume(yomi_core::Input::Return(yomi_core::Value::Unit))
        .unwrap();
    match vm.run() {
        Ok(_) => false,
        Err(e) => {
            assert_eq!(e.kind, VmErrorKind::CostLimitExceeded, "{call}");
            true
        }
    }
}

// @spec: pkg-image.cost pkg-audio.cost
#[test]
fn looking_for_a_slot_or_a_channel_costs_the_number_in_use() {
    for call in [
        "@image::show(\"0\", \"b\")",
        "@image::move(\"0\", 1.0, 1.0)",
        "@image::hide(\"0\")",
        "@image::layer(\"0\", 1)",
        "@image::scale(\"0\", 2.0)",
        "@image::flip(\"0\", true)",
        "@image::alpha(\"0\", 0.5)",
        "let r = image::shown(\"0\")",
        "let r = image::name(\"0\")",
        "@audio::play(\"0\", \"b\")",
        "@audio::stop(\"0\")",
        "@audio::volume(\"0\", 0.5)",
        "let r = audio::playing(\"0\")",
    ] {
        // One call is 200, and the instructions around it are over that
        assert!(over(call), "{call}");
    }
    assert!(!over("@audio::se(\"a\")"));
}
