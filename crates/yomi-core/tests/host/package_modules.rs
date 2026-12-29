//! Packages whose source has modules under the package's own module (`spec/host/03-packages.md` 3.1a).

use yomi_core::{
    Ctx, DiagCode, Diagnostic, Input, Package, PackageReg, Program, Registry, RegistryError,
    Source, Value, Vm, VmConfig, Yield,
};

struct Ui;
impl Package for Ui {
    const NAME: &'static str = "ui";
    const NAMESPACE: Option<&'static str> = Some("gamekit");
    type State = Vec<String>;
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("ui::log", |ctx: &mut Ctx<Ui>, s: String| {
            ctx.state_mut().push(s);
        })
        .internal();
        reg.source(
            "use gamekit::ui::widgets\n\npub fn title(s: str) -> str {\n    widgets::boxed(s)\n}\n",
        );
        reg.module(
            "widgets",
            "use gamekit::ui\nuse gamekit::ui::layout\n\npub fn boxed(s: str) -> str {\n    layout::pad(s)\n}\n\npub label note(s: str) {\n    @ui::log(s)\n}\n",
        );
        reg.module(
            "layout",
            "pub(crate) fn pad(s: str) -> str {\n    \"[${s}]\"\n}\n",
        );
    }
}

/// A package with modules only, and no commands.
struct Kit;
impl Package for Kit {
    const NAME: &'static str = "kit";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.module(
            "text::shout",
            "pub fn shout(s: str) -> str {\n    \"${s}!\"\n}\n",
        );
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("game::say").unwrap();
    r.package::<Ui>().unwrap();
    r.package::<Kit>().unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
}

fn said(prog: &Program, reg: &Registry) -> (Vec<Value>, Vec<String>) {
    let mut vm = Vm::new(prog, reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    while let Yield::Stop { args, .. } = vm.run().unwrap() {
        out.push(args[0].clone());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    let logged = vm.package_state::<Ui>().unwrap().clone();
    (out, logged)
}

// @spec: package-source.use-own
#[test]
fn the_modules_of_a_package_use_each_other_and_its_internal_commands() {
    let reg = registry();
    let src = "use gamekit::ui\nuse gamekit::ui::widgets\n\nlabel start {\n    @game::say(ui::title(\"街\"))\n    @game::say(widgets::boxed(\"森\"))\n    call widgets::note(\"森\")\n}\n";
    let (prog, warnings) = compile(src, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let (out, logged) = said(&prog, &reg);
    assert_eq!(out, [Value::Str("[街]".into()), Value::Str("[森]".into())]);
    assert_eq!(logged, ["森"]);
}

// @spec: package-source.one-crate
#[test]
fn crate_visible_items_of_a_package_are_hidden_from_scripts() {
    let reg = registry();
    let src = "use gamekit::ui::layout\n\nlabel start {\n    @game::say(layout::pad(\"x\"))\n}\n";
    let errs = compile(src, &reg).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!((errs[0].code, errs[0].line), (DiagCode::PrivateItem, 4));
}

#[test]
fn a_package_can_have_modules_only() {
    let reg = registry();
    let src = "use kit::text::shout\n\nlabel start {\n    @game::say(shout::shout(\"はい\"))\n}\n";
    let (prog, _) = compile(src, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("no stop");
    };
    assert_eq!(args[0], Value::Str("はい!".into()));
}

#[test]
fn the_modules_are_left_out_when_the_package_is_not_used() {
    let reg = registry();
    let (prog, _) = compile("label start {\n    @game::say(\"a\")\n}\n", &reg).unwrap();
    assert_eq!(prog.module_names().collect::<Vec<_>>(), ["main"]);
}

#[test]
fn internal_commands_stay_inside_the_package() {
    let reg = registry();
    let errs = compile(
        "use gamekit::ui\nlabel start {\n    @ui::log(\"x\")\n}\n",
        &reg,
    )
    .unwrap_err();
    assert_eq!(errs[0].code, DiagCode::InternalCommand, "{errs:?}");
}

#[test]
fn module_paths_are_checked_at_registration() {
    struct Bad;
    impl Package for Bad {
        const NAME: &'static str = "bad";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.module("a", "");
            reg.module("a", "");
        }
    }
    struct Reserved;
    impl Package for Reserved {
        const NAME: &'static str = "reserved";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.module("fn", "");
        }
    }
    let mut r = Registry::new();
    assert!(matches!(
        r.package::<Bad>(),
        Err(RegistryError::DuplicateSource(_))
    ));
    assert!(matches!(
        r.package::<Reserved>(),
        Err(RegistryError::InvalidName(_))
    ));
}

#[cfg(feature = "json")]
// @spec: decls.package-modules
#[test]
fn declaration_files_keep_the_modules() {
    let reg = registry();
    let json = reg.export_decls();
    let back = Registry::from_decls(&json).unwrap();
    assert_eq!(back.export_decls(), json);
    let src = "use gamekit::ui\n\nlabel start {\n    @game::say(ui::title(\"街\"))\n}\n";
    let (_, warnings) = compile(src, &back).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
}
