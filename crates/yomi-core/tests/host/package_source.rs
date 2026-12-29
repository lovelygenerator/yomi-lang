//! Packages with a script source and internal commands (`spec/host/03-packages.md` 3.1a).

use yomi_core::{
    Ctx, DiagCode, Diagnostic, Input, Package, PackageReg, Program, Registry, Severity, Source,
    Value, Vm, VmConfig, Yield, YomiType,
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
            "use trace\n\npub label wrap(name: str) yields {\n    @trace::enter(name)\n    yield\n    @trace::exit()\n}\n",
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
            "pub persistent var n: int = 0\npub const K: int = 1\npub label l() yields {\n    yield\n}\n",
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

// @spec: package-source.caller ctx.caller path.package-source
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

// @spec: package-source.saved-frames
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

// @spec: package-source.internal
#[test]
fn internal_commands_are_only_for_the_source() {
    let reg = registry();
    let errs = compile("use trace\nlabel start {\n    @trace::exit()\n}\n", &reg).unwrap_err();
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert_eq!(errs[0].code, DiagCode::InternalCommand);
    assert_eq!(errs[0].line, 3);
}

// @spec: package-source.only
#[test]
fn the_source_is_left_out_when_the_package_is_not_used() {
    let mut reg = registry();
    reg.package::<Broken>().unwrap();
    let (prog, _) = compile(WRAPPED, &reg).unwrap();
    assert_eq!(prog.module_names().collect::<Vec<_>>(), ["main"]);
}

// @spec: package-source.allowed-items
#[test]
fn a_source_cannot_declare_variables_or_identities() {
    let mut reg = Registry::new();
    reg.package::<Broken>().unwrap();
    let errs = compile("use broken\nlabel start {\n}\n", &reg).unwrap_err();
    let found: Vec<_> = errs
        .iter()
        .filter(|d| d.code == DiagCode::InvalidPackageSource)
        .map(|d| (d.module.as_str(), d.line, d.severity))
        .collect();
    assert_eq!(found, [("broken", 1, Severity::Error)]);
}

// @spec: package-source.root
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

#[cfg(feature = "json")]
// @spec: decls.package-source decls.internal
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

#[derive(YomiType, Clone, Debug, PartialEq)]
#[yomi(namespace = "anim")]
struct Point {
    pub x: f64,
    pub y: f64,
}

/// A package whose source declares generic types, `fn`s, a trait and implementations.
struct Anim;
impl Package for Anim {
    const NAME: &'static str = "anim";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Point>();
        reg.query("anim::origin", |_: &Ctx<Anim>| Point { x: 0.0, y: 0.0 });
        reg.source(
            "use anim\n\npub const STEPS: int = 4\n\npub struct Key<T> {\n    pub from: T,\n    pub to: T,\n}\n\npub enum Mode {\n    Once,\n    Loop(int),\n}\n\npub trait Named {\n    fn describe(self) -> str\n}\n\nimpl Named for Mode {\n    fn describe(self) -> str {\n        return \"mode\"\n    }\n}\n\nimpl Lerp for anim::Point {\n    fn lerp(self, other: anim::Point, x: float) -> anim::Point {\n        return anim::Point { x: self.x.lerp(other.x, x), y: self.y.lerp(other.y, x) }\n    }\n}\n\npub fn key<T: Lerp>(from: T, to: T) -> Key<T> {\n    return Key { from: from, to: to }\n}\n\npub fn at<T: Lerp>(k: Key<T>, x: float) -> T {\n    return k.from.lerp(k.to, x)\n}\n\nfn hidden() -> int {\n    return 1\n}\n"
        );
    }
}

fn anim_registry() -> Registry {
    let mut r = registry();
    r.package::<Anim>().unwrap();
    r
}

fn run_says(src: &str, reg: &Registry) -> Vec<Value> {
    let (prog, warnings) = compile(src, reg).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut vm = Vm::new(&prog, reg, VmConfig::default()).unwrap();
    let mut said = Vec::new();
    while let Yield::Stop { args, .. } = vm.run().unwrap() {
        said.push(args[0].clone());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    said
}

// @spec: package-source.module package-source.visibility
#[test]
fn a_source_exports_types_fns_traits_and_impls_under_the_package_name() {
    let reg = anim_registry();
    let said = run_says(
        "use anim\n\nlabel start {\n    let k: anim::Key<float> = anim::key(1.0, 3.0)\n    let p = anim::key(anim::origin(), anim::Point { x: 2.0, y: 4.0 }).at(0.5)\n    let m = anim::Mode::Loop(anim::STEPS)\n    @ui::say(\"${k.at(0.25)} ${p.x} ${p.y} ${m.describe()} ${anim::key(0, 9).at(0.5)}\")\n}\n",
        &reg,
    );
    assert_eq!(said, [Value::Str("1.5 1.0 2.0 mode 5".into())]);
}

// @spec: package-source.type-names
#[test]
fn source_types_are_named_after_the_package_and_private_items_stay_inside() {
    let reg = anim_registry();
    let errs = compile(
        "use anim\n\nlabel start {\n    let k: anim::Key<str> = anim::key(\"a\", \"b\")\n    let n = anim::hidden()\n}\n",
        &reg,
    )
    .unwrap_err();
    let codes: Vec<String> = errs
        .iter()
        .map(|d| format!("{:?}@{}", d.code, d.line))
        .collect();
    assert_eq!(codes, ["ConstraintNotMet@4", "PrivateItem@5"], "{errs:?}");
    let msg = format!("{:?}", errs[0].args);
    assert!(msg.contains("anim::Key") || msg.contains("str"), "{msg}");
}

#[cfg(feature = "json")]
#[derive(YomiType)]
#[yomi(namespace = "bag")]
struct Bag {
    #[yomi(private)]
    items: Vec<String>,
    pub cap: i64,
}

#[cfg(feature = "json")]
struct BagPkg;
#[cfg(feature = "json")]
impl Package for BagPkg {
    const NAME: &'static str = "bag";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Bag>();
        reg.source("use bag\n\npub fn count(b: bag::Bag) -> int {\n    return b.items.len()\n}\n");
    }
}

#[cfg(feature = "json")]
// @spec: host-type.private-fields private-field.package-source
#[test]
fn private_fields_of_host_types_are_only_for_the_package_source() {
    let mut reg = registry();
    reg.package::<BagPkg>().unwrap();
    let ok = "use bag\n\nlabel start {\n    let b = bag::Bag { items: [], cap: 1 }\n}\n";
    let errs = compile(ok, &reg).unwrap_err();
    assert!(
        errs.iter().any(|d| d.code == DiagCode::PrivateField),
        "{errs:?}"
    );
    let read = "use bag\n\nfn f(b: bag::Bag) -> int {\n    return b.cap + bag::count(b)\n}\n";
    compile(read, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    let hidden = "use bag\n\nfn f(b: bag::Bag) -> int {\n    return b.items.len()\n}\n";
    let errs = compile(hidden, &reg).unwrap_err();
    assert!(
        errs.iter().any(|d| d.code == DiagCode::PrivateField),
        "{errs:?}"
    );
    let decls = reg.export_decls();
    assert!(decls.contains("\"private\": true"));
    let back = Registry::from_decls(&decls).unwrap();
    assert_eq!(back.export_decls(), decls);
    assert!(compile(hidden, &back).is_err());
}

struct Divider;
impl Package for Divider {
    const NAME: &'static str = "divider";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source("pub fn half(n: int) -> int {\n    return 10 / n\n}\n");
    }
}

// @spec: package-source.runtime-error-position
#[test]
fn a_runtime_error_inside_a_source_is_placed_at_the_call() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.package::<Divider>().unwrap();
    let src =
        "use divider\n\nlabel start {\n    let zero = 0\n    let a = divider::half(zero)\n}\n";
    let (prog, _) = compile(src, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let err = vm.run().unwrap_err();
    assert_eq!(
        (err.module.as_deref(), err.label.as_deref(), err.line),
        (Some("main"), Some("start"), Some(5))
    );
}

struct Faulty;
impl Package for Faulty {
    const NAME: &'static str = "faulty";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source("pub fn half(n: int) -> int {\n    return missing / n\n}\n");
    }
}

// @spec: package-source.diagnostics
#[test]
fn a_compile_error_inside_a_source_is_placed_in_the_module_of_the_package() {
    let mut reg = Registry::new();
    reg.package::<Faulty>().unwrap();
    let src = "use faulty\n\nlabel start {\n    let a = faulty::half(2)\n}\n";
    let d = compile(src, &reg).unwrap_err();
    let errors: Vec<_> = d
        .iter()
        .filter(|d| d.severity == yomi_core::Severity::Error)
        .map(|d| (d.module.as_str(), d.line, d.code.as_str()))
        .collect();
    assert_eq!(errors, [("faulty", 2, "unknown_name")]);
}

#[cfg(feature = "json")]
// @spec: attr.decls-file
#[test]
fn the_attributes_of_a_source_are_kept_in_the_declarations() {
    struct Old;
    impl Package for Old {
        const NAME: &'static str = "old";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.source(
                "#[deprecated(since = \"0.2\", note = \"use twice\")]\npub fn double(n: int) -> int {\n    return n * 2\n}\n",
            );
        }
    }
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.package::<Old>().unwrap();
    let json = reg.export_decls();
    assert!(
        json.contains(r#"#[deprecated(since = \"0.2\", note = \"use twice\")]"#),
        "{json}"
    );
    // A registry read back from the declarations warns the same way
    let back = Registry::from_decls(&json).unwrap();
    let src = "use old\nlabel start {\n    @ui::say(\"${old::double(2)}\")\n}\n";
    for r in [&reg, &back] {
        let (_, warnings) = compile(src, r).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(warnings[0].code, DiagCode::DeprecatedItem);
    }
}

#[cfg(feature = "json")]
#[derive(YomiType)]
#[yomi(namespace = "purse")]
struct Purse {
    #[yomi(private)]
    coins: Vec<i64>,
    pub owner: String,
}

#[cfg(feature = "json")]
struct PursePkg;
#[cfg(feature = "json")]
impl Package for PursePkg {
    const NAME: &'static str = "purse";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Purse>();
        reg.source(
            "use purse\n\nimpl Eq for purse::Purse {\n    fn eq(self, other: Self) -> bool {\n        return self.owner == other.owner\n    }\n}\n",
        );
    }
}

#[cfg(feature = "json")]
// @spec: host-value.display-private package-source.impl-where
#[test]
fn a_source_implements_builtin_traits_for_its_types_and_the_host_text_writes_every_field() {
    use yomi_core::{FromValue, Input, IntoValue, Yield};
    let purse = |coins: Vec<i64>| {
        Purse {
            coins,
            owner: "リオ".to_string(),
        }
        .into_value()
    };
    // On the host, the private field is written too
    assert_eq!(
        purse(vec![5]).to_text(),
        "Purse { coins: [5], owner: リオ }"
    );

    let mut reg = registry();
    reg.package::<PursePkg>().unwrap();
    reg.stop::<(), Purse>("ui::take").unwrap();
    // The `Eq` of the source decides `==` in the scripts; a script does not see the private field in `${}`
    let src = "use purse\n\nlabel start {\n    let a = @ui::take()\n    let b = @ui::take()\n    @ui::say(\"${a == b} ${a}\")\n}\n";
    let (prog, _) = compile(src, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(purse(vec![5]))).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(purse(vec![]))).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(
        String::from_value(&args[0]).unwrap(),
        "true Purse { owner: リオ, .. }"
    );
    assert_ne!(purse(vec![5]), purse(vec![]));

    // A script cannot implement a built-in trait for the type of a package
    let orphan = "use purse\n\nimpl Lerp for purse::Purse {\n    fn lerp(self, other: Self, x: float) -> Self {\n        return self\n    }\n}\n";
    let errs = compile(orphan, &reg).unwrap_err();
    assert!(
        errs.iter().any(|d| d.code == DiagCode::OrphanImpl),
        "{errs:?}"
    );
}

/// Records the line events and the labels entered, and pauses when it enters a label named in `pause`.
#[cfg(feature = "dev")]
#[derive(Default)]
struct Watch {
    lines: Vec<String>,
    entered: Vec<String>,
    pause: Vec<&'static str>,
}

#[cfg(feature = "dev")]
impl yomi_core::tools::debug::DebugHook for Watch {
    fn on_line(
        &mut self,
        e: &yomi_core::tools::debug::LineEvent<'_>,
    ) -> yomi_core::tools::debug::HookAction {
        self.lines.push(format!("{}:{}", e.module, e.line));
        yomi_core::tools::debug::HookAction::Continue
    }

    fn on_enter(
        &mut self,
        e: &yomi_core::tools::debug::EnterEvent<'_>,
    ) -> yomi_core::tools::debug::HookAction {
        self.entered.push(format!("{}::{}", e.module, e.label));
        if self.pause.contains(&e.label) {
            yomi_core::tools::debug::HookAction::Pause
        } else {
            yomi_core::tools::debug::HookAction::Continue
        }
    }
}

#[cfg(feature = "dev")]
// @spec: package-source.debugger debug-entry.package-source
#[test]
fn a_label_of_a_source_is_entered_and_in_the_stack_but_gives_no_line_events() {
    use yomi_core::tools::debug::DebugYield;
    let reg = registry();
    let (prog, _) = compile(WRAPPED, &reg).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut hook = Watch {
        pause: vec!["wrap"],
        ..Watch::default()
    };
    let mut stack = Vec::new();
    loop {
        match vm.run_debug(&mut hook).unwrap() {
            DebugYield::Paused => {
                stack = vm
                    .call_stack()
                    .unwrap()
                    .iter()
                    .map(|f| format!("{}::{}", f.module, f.name))
                    .collect();
            }
            DebugYield::Stop(yomi_core::Yield::Stop { .. }) => {
                vm.resume(yomi_core::Input::Return(yomi_core::Value::Unit))
                    .unwrap();
            }
            _ => break,
        }
    }
    assert_eq!(hook.entered, ["main::start", "trace::wrap"]);
    assert_eq!(stack, ["trace::wrap", "main::start"]);
    assert!(!hook.lines.is_empty());
    assert!(
        hook.lines.iter().all(|l| l.starts_with("main:")),
        "{:?}",
        hook.lines
    );
}

#[test]
fn a_package_with_a_source_does_not_silence_the_missing_dollar_of_the_script() {
    let src = "use trace\n\nlabel start {\n    let name = \"x\"\n    call trace::wrap(name) {\n        @ui::say(\"{name}\")\n    }\n}\n";
    let (_, warnings) = compile(src, &registry()).unwrap_or_else(|e| panic!("{e:?}"));
    let codes: Vec<_> = (warnings.iter())
        .map(|d| (d.line, d.code.as_str()))
        .collect();
    assert_eq!(codes, [(6, "possible_missing_dollar")]);
}
