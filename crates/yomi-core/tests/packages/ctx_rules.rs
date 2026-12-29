//! What a command reaches through `Ctx`: the random series, the clock and the limit of values
//! (`spec/host/03-packages.md`, 3.3).

use yomi_core::{
    CommandError, CompileOptions, Ctx, Input, Package, PackageReg, Registry, Rng, Source,
    Timestamp, Value, Vm, VmConfig, Yield,
};

struct Probe;

impl Package for Probe {
    const NAME: &'static str = "probe";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("probe::roll", |ctx: &mut Ctx<Probe>| -> i64 {
            ctx.rng().range_inclusive(1, 1_000_000)
        });
        reg.effect(
            "probe::draw",
            |ctx: &mut Ctx<Probe>, name: String| -> Result<i64, CommandError> {
                Ok(ctx.rng_stream(&name)?.range_inclusive(1, 1_000_000))
            },
        );
        reg.query("probe::millis", |ctx: &Ctx<Probe>| -> i64 {
            ctx.now().map_or(-1, |t| t.unix_millis())
        });
        reg.query("probe::limit", |ctx: &Ctx<Probe>| -> i64 {
            ctx.max_value_bytes() as i64
        });
    }
}

/// Runs the script and returns the text of its only stop.
fn shown(src: &str, cfg: VmConfig) -> String {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.package::<Probe>().unwrap();
    let (prog, _) = yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    let text = match vm.run().unwrap() {
        Yield::Stop { args, .. } => args[0].to_text(),
        y => panic!("{y:?}"),
    };
    vm.resume(Input::Return(Value::Unit)).unwrap();
    text
}

fn script(lines: &str, text: &str) -> String {
    format!("use probe\nlabel start {{\n{lines}    @ui::say(\"{text}\")\n    end\n}}\n")
}

// @spec: ctx.rng
#[test]
fn a_command_draws_from_the_series_of_the_scripts_random() {
    let cfg = || VmConfig::default().seed(7);
    let script_only = shown(
        &script(
            "    let a = random(1, 1000000)\n    let b = random(1, 1000000)\n",
            "${a} ${b}",
        ),
        cfg(),
    );
    let command_first = shown(
        &script(
            "    let a = @probe::roll()\n    let b = random(1, 1000000)\n",
            "${a} ${b}",
        ),
        cfg(),
    );
    let command_second = shown(
        &script(
            "    let a = random(1, 1000000)\n    let b = @probe::roll()\n",
            "${a} ${b}",
        ),
        cfg(),
    );
    assert_eq!(command_first, script_only);
    assert_eq!(command_second, script_only);
}

fn fnv1a64(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

// @spec: ctx.rng-stream.created
#[test]
fn a_named_series_starts_from_the_seed_and_its_name() {
    let seed = 99;
    let mut expected = Rng::from_seed(seed ^ fnv1a64("yomi-rng-stream:drops"));
    let (first, second) = (
        expected.range_inclusive(1, 1_000_000),
        expected.range_inclusive(1, 1_000_000),
    );
    // Draws from the main series and from another series in between change nothing
    let lines = "    let a = @probe::draw(\"drops\")\n    let x = random(1, 6)\n    let y = @probe::draw(\"other\")\n    let b = @probe::draw(\"drops\")\n";
    let got = shown(&script(lines, "${a} ${b}"), VmConfig::default().seed(seed));
    assert_eq!(got, format!("{first} {second}"));
}

// @spec: ctx.now ctx.max-value-bytes vm-config.clock
#[test]
fn a_command_reads_the_clock_and_the_limit_of_the_host() {
    let src = script("", "${probe::millis()} ${probe::limit()}");
    let none = shown(&src, VmConfig::default().max_value_bytes(4321));
    assert_eq!(none, "-1 4321");
    let cfg = VmConfig::default()
        .clock(|| Timestamp::from_unix_millis(1_500))
        .max_value_bytes(8765);
    assert_eq!(shown(&src, cfg), "1500 8765");
}

struct Holder;

impl Package for Holder {
    const NAME: &'static str = "holder";
    type State = i64;
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("holder::set", |ctx: &mut Ctx<Holder>, n: i64| {
            *ctx.state_mut() = n
        });
    }
}

struct Reader;

impl Package for Reader {
    const NAME: &'static str = "reader";
    const DEPENDS: &'static [&'static str] = &["holder"];
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query(
            "reader::held",
            |ctx: &Ctx<Reader>| -> Result<i64, CommandError> { Ok(*ctx.dep::<Holder>()?) },
        );
    }
}

/// Reads the state of `holder` without naming it in `DEPENDS`.
struct Forgetful;

impl Package for Forgetful {
    const NAME: &'static str = "forgetful";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query(
            "forgetful::held",
            |ctx: &Ctx<Forgetful>| -> Result<i64, CommandError> { Ok(*ctx.dep::<Holder>()?) },
        );
    }
}

// @spec: ctx.depends
#[test]
fn only_a_package_named_in_depends_can_be_read() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.package::<Holder>().unwrap();
    reg.package::<Reader>().unwrap();
    reg.package::<Forgetful>().unwrap();
    let run = |call: &str| {
        let src = format!(
            "use holder\nuse reader\nuse forgetful\nlabel start {{\n    @holder::set(4)\n    @ui::say(\"${{{call}}}\")\n    end\n}}\n"
        );
        let (prog, _) = yomi_core::compile(
            &[Source::core("main", &src)],
            &reg,
            &CompileOptions::default(),
        )
        .unwrap_or_else(|d| panic!("{d:?}"));
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().map(|y| match y {
            Yield::Stop { args, .. } => args[0].to_text(),
            y => panic!("{y:?}"),
        })
    };
    assert_eq!(run("reader::held()").unwrap(), "4");
    let e = run("forgetful::held()").unwrap_err();
    assert_eq!(e.line, Some(6), "{e:?}");
}

// @spec: save.field.rng-streams
#[test]
fn a_named_series_goes_on_from_where_the_save_left_it() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.package::<Probe>().unwrap();
    let src = "use probe\nlabel start {\n    let a = @probe::draw(\"loot\")\n    @ui::say(\"${a}\")\n    let b = @probe::draw(\"loot\")\n    let c = @probe::draw(\"drops\")\n    @ui::say(\"${b} ${c}\")\n    end\n}\n";
    let (prog, _) = yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    let next = |vm: &mut Vm<'_>| {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        match vm.run().unwrap() {
            Yield::Stop { args, .. } => args[0].to_text(),
            y => panic!("{y:?}"),
        }
    };
    let cfg = || VmConfig::default().seed(7);
    let mut vm = Vm::new(&prog, &reg, cfg()).unwrap();
    vm.run().unwrap();
    let saved = vm.save().unwrap();
    let went_on = next(&mut vm);
    // Another seed at the load does not matter: the state of the series is in the save
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default().seed(8), &saved).unwrap();
    assert_eq!(next(&mut loaded), went_on);
}
