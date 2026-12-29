//! Effect commands that the replay of a load does not call again (`spec/host/02-registry.md` 2.4,
//! `spec/host/04-save/` 4.6).

use std::sync::atomic::{AtomicU32, Ordering};

use yomi_core::{
    Ctx, Input, Package, PackageReg, Registry, RegistryError, ReplayResult, Source, Value, Vm,
    VmConfig,
};

static LOGGED: AtomicU32 = AtomicU32::new(0);
static PLAYED: AtomicU32 = AtomicU32::new(0);

struct Sound;
impl Package for Sound {
    const NAME: &'static str = "sound";
    type State = i64;
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        // Works only outside the state: not called again
        reg.effect("sound::log", |_: &mut Ctx<Sound>, _line: String| {
            LOGGED.fetch_add(1, Ordering::SeqCst);
        })
        .skip_on_replay();
        // Changes the state, so the replay must call it again
        reg.effect("sound::play", |ctx: &mut Ctx<Sound>, _name: String| {
            PLAYED.fetch_add(1, Ordering::SeqCst);
            *ctx.state_mut() += 1;
        });
        reg.query("sound::count", |ctx: &Ctx<Sound>| -> i64 { *ctx.state() });
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.package::<Sound>().unwrap();
    r
}

// @spec: command-reg.skip-on-replay
#[test]
fn the_replay_of_a_load_does_not_call_a_command_marked_skip_on_replay() {
    let reg = registry();
    // The iterator is alive at both stop points, so the save keeps the start of the label and the inputs since
    let src = "use sound\n\nlabel start {\n    let it = [1, 2, 3].iter()\n    @ui::say(\"one\")\n    @sound::log(\"passed one\")\n    @sound::play(\"bell\")\n    @ui::say(\"two\")\n    @ui::say(\"${it.sum() + sound::count()}\")\n}\n";
    let (prog, _) = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(
        (LOGGED.load(Ordering::SeqCst), PLAYED.load(Ordering::SeqCst)),
        (1, 1)
    );
    let bytes = vm.save().unwrap();
    let (mut loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(matches!(
        report.replay,
        Some(ReplayResult::Replayed { inputs: 1 })
    ));
    // The replay ran the lines between the stop points again: `play` was called, `log` was not
    assert_eq!(
        (LOGGED.load(Ordering::SeqCst), PLAYED.load(Ordering::SeqCst)),
        (1, 2)
    );
    // After the load the command is called as usual
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    match loaded.run().unwrap() {
        yomi_core::Yield::Stop { args, .. } => assert_eq!(args[0], Value::Str("7".into())),
        y => panic!("{y:?}"),
    }
}

// @spec: command-reg.skip-on-replay
#[test]
fn only_an_effect_without_a_value_can_be_marked() {
    let mut reg = registry();
    assert_eq!(reg.skip_on_replay("sound::play"), Ok(()));
    for name in ["sound::count", "ui::say"] {
        assert_eq!(
            reg.skip_on_replay(name),
            Err(RegistryError::InvalidParams(name.to_string()))
        );
    }
    assert_eq!(
        reg.skip_on_replay("sound::none"),
        Err(RegistryError::UnknownCommand("sound::none".to_string()))
    );
}

struct Bell;
impl Package for Bell {
    const NAME: &'static str = "bell";
    type State = i64;
    type Persistent = ();
    type Cues = Vec<String>;
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("bell::ring", |ctx: &mut Ctx<Bell>, name: String| {
            *ctx.state_mut() += 1;
            ctx.cues_mut().push(name);
        });
    }
}

// @spec: load.replay.cues load.replay.history
#[test]
fn a_replayed_load_has_no_cues_and_the_saved_history() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.package::<Bell>().unwrap();
    let src = "use bell\n\nlabel start {\n    let it = [1, 2, 3].iter()\n    @ui::say(\"one\")\n    @bell::ring(\"ding\")\n    @ui::say(\"two\")\n    @ui::say(\"${it.sum()}\")\n}\n";
    let (prog, _) = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"));
    let cfg = VmConfig::default().history_limit(10);
    let mut vm = Vm::new(&prog, &reg, cfg.clone()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.package_cues::<Bell>().unwrap(), &["ding"]);
    assert_eq!(vm.history().len(), 2);
    let bytes = vm.save().unwrap();
    let (loaded, report) = Vm::load(&prog, &reg, cfg, &bytes).unwrap();
    assert!(matches!(
        report.replay,
        Some(ReplayResult::Replayed { inputs: 1 })
    ));
    // The replay rang the bell again, but its cue is not handed to the host
    assert!(loaded.package_cues::<Bell>().unwrap().is_empty());
    assert_eq!(loaded.history(), vm.history());
}

// @spec: reload.cues
#[test]
fn a_reloaded_vm_starts_with_no_cues() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.package::<Bell>().unwrap();
    let src = "use bell\n\nlabel start {\n    @ui::say(\"one\")\n    @bell::ring(\"ding\")\n    @ui::say(\"two\")\n    @ui::say(\"three\")\n}\n";
    let compile = |src: &str| {
        yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
            .unwrap_or_else(|e| panic!("{e:?}"))
            .0
    };
    let (old, new) = (compile(src), compile(&src.replace("three", "3")));
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.package_cues::<Bell>().unwrap(), &["ding"]);
    let (next, _) = vm.reload(&new).unwrap();
    assert!(next.package_cues::<Bell>().unwrap().is_empty());
    // The old VM still has them for the host to take
    assert_eq!(vm.package_cues::<Bell>().unwrap(), &["ding"]);
}
