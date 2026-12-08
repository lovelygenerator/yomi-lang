//! Packages with a script source and internal commands (`spec/host/03-packages.md` 3.1a).

use yomi_core::{
    Ctx, DiagCode, Diagnostic, Input, Package, PackageReg, Program, Registry, Severity, Source,
    Value, Vm, VmConfig, Yield,
};

struct Trace;
impl Package for Trace {
    const NAME: &'static str = "trace";
    type State = Vec<String>;
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("trace::enter", |ctx: &mut Ctx<Trace>, name: String| {
            let c = ctx.caller();
            let at = format!("enter {name} {}::{} {}", c.module, c.function, c.line);
            ctx.state_mut().push(at);
        })
        .internal();
        reg.effect("trace::exit", |ctx: &mut Ctx<Trace>| {
            ctx.state_mut().push("exit".to_string());
        })
        .internal();
        reg.source(
            "use trace\n\nlabel wrap(name: str) yields {\n    @trace::enter(name)\n    yield\n    @trace::exit()\n}\n",
        );
    }
}

struct Broken;
impl Package for Broken {
    const NAME: &'static str = "broken";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source(
            "persistent var n: int = 0\nconst K: int = 1\nlabel l() yields {\n    yield\n}\n",
        );
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.package::<Trace>().unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
}

const WRAPPED: &str = "use trace\n\nlabel start {\n    @ui::say(\"before\")\n    call trace::wrap(\"quest\") {\n        @ui::say(\"inside\")\n    }\n    @ui::say(\"after\")\n}\n";

#[test]
fn a_label_of_the_source_wraps_the_block_and_reports_the_call_site() {
    let reg = registry();
    let (prog, warnings) = compile(WRAPPED, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut said = Vec::new();
    while let Yield::Stop { args, .. } = vm.run().unwrap() {
        said.push(args[0].clone());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert_eq!(said.len(), 3);
    let state = vm.package_state::<Trace>().unwrap();
    assert_eq!(*state, ["enter quest main::start 5", "exit"]);
}

#[test]
fn the_wrap_survives_a_save_inside_the_block() {
    let reg = registry();
    let (prog, _) = compile(WRAPPED, &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let save = vm.save().unwrap();
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &save).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    assert_eq!(
        *vm.package_state::<Trace>().unwrap(),
        ["enter quest main::start 5", "exit"]
    );
}

#[test]
fn internal_commands_are_only_for_the_source() {
    let reg = registry();
    let errs = compile("use trace\nlabel start {\n    @trace::exit()\n}\n", &reg).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].code, DiagCode::InternalCommand);
    assert_eq!(errs[0].line, 3);
}

#[test]
fn the_source_is_left_out_when_the_package_is_not_used() {
    let mut reg = registry();
    reg.package::<Broken>().unwrap();
    let (prog, _) = compile(WRAPPED, &reg).unwrap();
    assert_eq!(prog.module_names().collect::<Vec<_>>(), ["main"]);
}

#[test]
fn a_source_cannot_declare_variables_or_constants() {
    let mut reg = Registry::new();
    reg.package::<Broken>().unwrap();
    let errs = compile("use broken\nlabel start {\n}\n", &reg).unwrap_err();
    let found: Vec<_> = errs
        .iter()
        .filter(|d| d.code == DiagCode::InvalidPackageSource)
        .map(|d| (d.module.as_str(), d.line, d.severity))
        .collect();
    assert_eq!(
        found,
        [
            ("broken", 1, Severity::Error),
            ("broken", 2, Severity::Error)
        ]
    );
}

#[test]
fn a_second_source_is_an_error() {
    struct Twice;
    impl Package for Twice {
        const NAME: &'static str = "twice";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.source("");
            reg.source("");
        }
    }
    let mut reg = Registry::new();
    assert!(matches!(
        reg.package::<Twice>(),
        Err(yomi_core::RegistryError::DuplicateSource(_))
    ));
}

#[test]
fn declarations_keep_the_source_and_internal_commands() {
    let reg = registry();
    let json = reg.export_decls();
    assert!(json.contains("\"internal\": true"));
    assert!(json.contains("\"source\": \"use trace"));
    let back = Registry::from_decls(&json).unwrap();
    assert_eq!(back.export_decls(), json);
    assert!(compile(WRAPPED, &back).is_ok());
    let errs = compile("use trace\nlabel start {\n    @trace::exit()\n}\n", &back).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::InternalCommand);
}
