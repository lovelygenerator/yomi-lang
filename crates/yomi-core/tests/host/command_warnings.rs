//! Warnings that commands leave without stopping the script (`spec/host/01-execution/` 1.4, `spec/host/03-packages.md` 3.3).

use yomi_core::{
    CommandError, Ctx, FiberId, Input, Package, PackageReg, Program, Registry, Value, Vm, VmConfig,
    Yield,
};

/// A package whose only state is a number of lamps lit.
struct Lamp;

impl Package for Lamp {
    const NAME: &'static str = "lamp";
    type State = i64;
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("lamp::light", |ctx: &mut Ctx<Lamp>| *ctx.state_mut() += 1);
        reg.effect("lamp::dim", |ctx: &mut Ctx<Lamp>, level: i64| {
            if *ctx.state() == 0 {
                ctx.warn(
                    "lamp.none",
                    [("command", "lamp::dim".into()), ("level", level.into())],
                );
            }
            // After the warning, so that a failing call has one to drop
            if level < 0 {
                return Err(CommandError::with_code("lamp.negative", []));
            }
            Ok(())
        });
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Lamp>().unwrap();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(), i64>("ui::ask").unwrap();
    r
}

/// `src` starts at line 2.
fn program(src: &str, reg: &Registry) -> Program {
    let src = format!("use lamp\n{src}");
    let sources = [yomi_core::Source::script("main", &src)];
    let compiled = yomi_core::compile(&sources, reg, &yomi_core::CompileOptions::default());
    compiled.unwrap_or_else(|d| panic!("{d:?}")).0
}

fn lines(vm: &Vm<'_>) -> Vec<u32> {
    vm.command_warnings().iter().map(|w| w.line).collect()
}

// @spec: runtime-error.command-warnings
#[test]
fn a_warning_has_its_place_and_the_script_goes_on() {
    let reg = registry();
    let p = program(
        "label guard {\n  @lamp::dim(2)\n  @ui::say(\"g\")\n}\nlabel start {\n  @lamp::dim(1)\n  spawn guard()\n  @ui::say(\"a\")\n  @ui::say(\"b\")\n}\n",
        &reg,
    );
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run(), Ok(Yield::Stop { .. })));
    let [main, guard] = vm.command_warnings() else {
        panic!("{:?}", vm.command_warnings());
    };
    assert_eq!((main.fiber, main.line), (FiberId::MAIN, 7));
    assert_eq!((&main.module[..], &main.function[..]), ("main", "start"));
    assert_eq!(main.code, "lamp.none");
    assert_eq!(
        main.args,
        [("command", "lamp::dim".into()), ("level", 1_i64.into())]
    );
    assert_eq!((guard.fiber.get(), &guard.function[..]), (1, "guard"));
    assert_eq!(vm.command_warnings_dropped(), 0);

    // The next run has none, and neither does a loaded save
    let save = vm.save().unwrap();
    let (loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &save).unwrap();
    assert!(loaded.command_warnings().is_empty());
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert!(vm.command_warnings().is_empty());
}

// @spec: vm-fibers.events.lifetime
#[test]
fn a_restored_snapshot_has_no_warnings() {
    let reg = registry();
    let p = program(
        "label start {\n  @lamp::dim(1)\n  @ui::say(\"a\")\n}\n",
        &reg,
    );
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    assert_eq!(lines(&vm), [3]);
    let snap = vm.snapshot().unwrap();
    vm.restore(&snap).unwrap();
    assert!(vm.command_warnings().is_empty());
}

// @spec: ctx.warn.dropped-on-err
#[test]
fn a_call_that_fails_leaves_only_its_error() {
    let reg = registry();
    let p = program(
        "label start {\n  @lamp::dim(1)\n  @lamp::dim(-1)\n}\n",
        &reg,
    );
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(e.line, Some(4));
    // Those before the error can still be read
    assert_eq!(lines(&vm), [3]);
}

// @spec: vm-fibers.events.limit
#[test]
fn only_the_latest_warnings_are_kept() {
    let reg = registry();
    let p = program(
        "label start {\n  for i in 0..5000 {\n    @lamp::dim(i)\n  }\n  @ui::say(\"a\")\n}\n",
        &reg,
    );
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let kept = vm.command_warnings();
    assert_eq!(kept.len(), 1024);
    assert_eq!(kept[0].args[1], ("level", (5000_i64 - 1024).into()));
    assert_eq!(kept[1023].args[1], ("level", 4999_i64.into()));
    assert_eq!(vm.command_warnings_dropped(), 5000 - 1024);
}

#[cfg(feature = "dev")]
mod explore {
    use super::*;
    use yomi_core::tools::explore::{ExploreConfig, ExploreReport, SearchStrategy, explore};

    fn run(src: &str, config: &ExploreConfig) -> ExploreReport {
        let reg = registry();
        let p = program(src, &reg);
        let mut answers = |_: &Yield| Some((0..3).map(Value::Int).collect());
        explore(&p, &reg, config, &mut answers).unwrap()
    }

    // @spec: explore.command-warnings explore-report.warnings
    #[test]
    fn the_search_reports_each_place_once_and_goes_on() {
        let src = "label start {\n  let n = @ui::ask()\n  if n > 0 {\n    @lamp::dim(n)\n    @ui::say(\"x\")\n    @lamp::dim(9)\n    @ui::say(\"y\")\n  }\n}\n";
        for strategy in [SearchStrategy::Breadth, SearchStrategy::IterativeDeepening] {
            let mut config = ExploreConfig::default();
            config.strategy = strategy;
            let r = run(src, &config);
            let found: Vec<(u32, usize)> = r
                .warnings
                .iter()
                .map(|w| (w.warning.line, w.steps.len()))
                .collect();
            assert_eq!(found, [(5, 1), (7, 2)], "{strategy:?}");
            assert!(r.errors.is_empty() && r.unreached_stops.is_empty());
        }
        let mut config = ExploreConfig::default();
        config.jobs = 2;
        assert_eq!(run(src, &config).warnings.len(), 2);
    }

    #[test]
    fn a_warning_before_the_first_stop_has_no_steps() {
        let r = run(
            "label start {\n  @lamp::dim(1)\n  @ui::say(\"a\")\n}\n",
            &ExploreConfig::default(),
        );
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].steps.is_empty());
        assert_eq!(r.paths.len(), 1);
    }

    #[test]
    fn fuzz_runs_find_a_warning_past_the_cut_off_and_shrink_it() {
        let mut config = ExploreConfig::default();
        config.max_states = 5;
        config.fuzz_runs = 100;
        let r = run(
            "save var n: int = 0\nlabel start {\n  loop {\n    let k = @ui::ask()\n    n += k\n    if n == 20 {\n      @lamp::dim(n)\n    }\n  }\n}\n",
            &config,
        );
        let [w] = &r.warnings[..] else {
            panic!("{:?}", r.warnings);
        };
        assert!(w.fuzzed);
        let given: Vec<&Value> = w.steps.iter().map(|s| &s.answer).collect();
        let sum: i64 = given.iter().filter_map(|v| v.as_int()).sum();
        assert_eq!(sum, 20, "{given:?}");
        assert!(!given.contains(&&Value::Int(0)), "{given:?}");
    }
}
