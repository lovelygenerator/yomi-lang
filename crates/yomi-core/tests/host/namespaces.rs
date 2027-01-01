//! Package namespaces (`Package::NAMESPACE`; `spec/host/03-packages.md` 3.1, `spec/language/09-modules/` 9.3).

use yomi_core::{Ctx, DiagCode, Package, PackageReg, Registry, RegistryError};

struct Tool;
impl Package for Tool {
    const NAME: &'static str = "tool";
    const NAMESPACE: Option<&'static str> = Some("kit");
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("tool::twice", |_: &Ctx<Tool>, x: i64| x * 2);
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Tool>().unwrap();
    r
}

fn codes(modules: &[(&str, &str)], r: &Registry) -> Vec<DiagCode> {
    match compile_script_modules(modules, r) {
        Ok(_) => vec![],
        Err(d) => d.iter().map(|d| d.code).collect(),
    }
}

// @spec: package.namespace
#[test]
fn a_package_with_a_namespace_is_imported_with_it_and_used_by_its_name() {
    let r = registry();
    let src = "use kit::tool\n\nlabel start {\n  let _x = tool::twice(2)\n  end\n}\n";
    assert!(compile_script(src, "main", &r).is_ok());
}

#[test]
fn importing_without_the_namespace_suggests_it_first() {
    let r = registry();
    let d = compile_script("use tool\n\nlabel start {\n  end\n}\n", "main", &r).unwrap_err();
    assert_eq!(d[0].code, DiagCode::UnknownModule);
    let text = format!("{:?}", d[0].args);
    assert!(text.contains("kit::tool"), "{text}");
}

#[test]
fn modules_may_start_with_a_namespace_unless_the_path_is_a_package() {
    let r = registry();
    let main = "use kit::util\n\nlabel start {\n  jump util::go\n}\n";
    let util = "label go {\n  end\n}\n";
    assert_eq!(codes(&[("main", main), ("kit::util", util)], &r), []);
    assert_eq!(
        codes(&[("main", "label start {\n  end\n}\n"), ("kit", util)], &r),
        []
    );
    assert_eq!(
        codes(
            &[("main", "label start {\n  end\n}\n"), ("kit::tool", util)],
            &r
        ),
        [DiagCode::DuplicateModule]
    );
    assert_eq!(
        codes(
            &[("main", "label start {\n  end\n}\n"), ("std::util", util)],
            &r
        ),
        [DiagCode::InvalidModuleName]
    );
}

#[test]
fn std_and_another_namespace_together_are_invalid() {
    struct Both;
    impl Package for Both {
        const NAME: &'static str = "both";
        const STD: bool = true;
        const NAMESPACE: Option<&'static str> = Some("kit");
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(_: &mut PackageReg<'_, Self>) {}
    }
    struct Reserved;
    impl Package for Reserved {
        const NAME: &'static str = "reserved";
        const NAMESPACE: Option<&'static str> = Some("label");
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(_: &mut PackageReg<'_, Self>) {}
    }
    let mut r = Registry::new();
    assert_eq!(
        r.package::<Both>(),
        Err(RegistryError::InvalidName("both".into()))
    );
    assert_eq!(
        r.package::<Reserved>(),
        Err(RegistryError::InvalidName("reserved".into()))
    );
}

#[cfg(feature = "json")]
// @spec: decls-load.package-namespace
#[test]
fn declaration_files_keep_the_namespace() {
    let r = registry();
    let json = r.export_decls();
    assert!(json.contains("\"namespace\": \"kit\""), "{json}");
    let from = Registry::from_decls(&json).unwrap();
    let pkg = from.packages().find(|p| p.name == "tool").unwrap();
    assert_eq!(pkg.namespace.as_deref(), Some("kit"));
    assert!(compile_script("use kit::tool\n\nlabel start {\n  end\n}\n", "main", &from).is_ok());
}

#[test]
fn a_module_may_share_the_name_of_a_package_in_another_namespace() {
    let r = registry();
    let main = "use tool\n\nlabel start {\n  let _x = tool::n\n  jump tool::go\n}\n";
    let tool = "pub save var n: int = 1\n\npub label go {\n  end\n}\n";
    assert_eq!(codes(&[("main", main), ("tool", tool)], &r), []);
    let both = "use tool\nuse kit::tool\n\nlabel start {\n  end\n}\n";
    assert_eq!(
        codes(&[("main", both), ("tool", tool)], &r),
        [DiagCode::DuplicateImport]
    );
    let mut std_reg = Registry::new();
    std_reg.package::<Std>().unwrap();
    assert_eq!(
        codes(
            &[("main", "label start {\n  end\n}\n"), ("stdpkg", tool)],
            &std_reg
        ),
        [DiagCode::DuplicateModule]
    );
}

struct Std;
impl Package for Std {
    const NAME: &'static str = "stdpkg";
    const STD: bool = true;
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(_: &mut PackageReg<'_, Self>) {}
}

#[test]
fn names_in_a_module_sharing_a_package_name_resolve_to_the_module() {
    use yomi_core::{Value, Vm, VmConfig, Yield};

    let r = registry();
    let main =
        "use tool\n\npub save var x: int = 0\n\nlabel start {\n  x = tool::twice(5)\n  end\n}\n";
    let tool = "pub fn twice(n: int) -> int {\n  return n * 3\n}\n";
    let program = compile_script_modules(&[("main", main), ("tool", tool)], &r).unwrap();
    let mut vm = Vm::new(&program, &r, VmConfig::default().start("main::start")).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
    let x = vm
        .variables()
        .into_iter()
        .find(|v| v.name == "x")
        .map(|v| v.value.clone());
    assert_eq!(
        x,
        Some(Value::Int(15)),
        "{:?}",
        vm.variables()
            .iter()
            .map(|v| v.name.clone())
            .collect::<Vec<_>>()
    );
}

/// A package with a source that declares its types (with a private field).
struct Art;
impl Package for Art {
    const NAME: &'static str = "art";
    const NAMESPACE: Option<&'static str> = Some("kit");
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source(
            "pub struct Dot { n: int }\n\npub const TEN: Dot = Dot { n: 10 }\n\npub fn dot(n: int) -> Dot {\n    Dot { n }\n}\n\npub infix fn plus(a: Dot, b: Dot) -> Dot {\n    Dot { n: a.n + b.n }\n}\n\npub fn sum(items: list<Dot>) -> int {\n    let mut t = 0\n    for i in items {\n        t += i.n\n    }\n    t\n}\n",
        );
    }
}

/// A package whose types and functions are registered by the host.
struct Sheet;

#[derive(yomi_core::YomiType, Clone, Debug, PartialEq)]
#[yomi(namespace = "sheet")]
struct Row {
    n: i64,
}

impl Package for Sheet {
    const NAME: &'static str = "sheet";
    const NAMESPACE: Option<&'static str> = Some("kit");
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Row>();
        reg.query("sheet::row", |_: &Ctx<Sheet>, n: i64| Row { n });
        reg.query("sheet::sum", |_: &Ctx<Sheet>, rows: Vec<Row>| -> i64 {
            rows.iter().map(|r| r.n).sum()
        });
    }
}

/// The value of `f()` of the first of the modules (core language).
fn value_of_f(modules: &[(&str, &str)]) -> yomi_core::Value {
    use yomi_core::{Vm, VmConfig};

    let mut r = Registry::new();
    r.package::<Art>().unwrap();
    r.package::<Sheet>().unwrap();
    let sources: Vec<yomi_core::Source<'_>> = modules
        .iter()
        .map(|(m, s)| yomi_core::Source::core(*m, s))
        .collect();
    let (p, _) = yomi_core::compile(&sources, &r, &yomi_core::CompileOptions::default())
        .unwrap_or_else(|d| panic!("{modules:?}: {d:?}"));
    let mut vm = Vm::new(&p, &r, VmConfig::default().start("")).unwrap();
    vm.call_fn(&format!("{}::f", modules[0].0), vec![]).unwrap()
}

// @spec: collect-block.short-names use.package-module-clash
#[test]
fn names_are_omitted_in_a_module_sharing_the_name_of_the_package() {
    use yomi_core::Value;

    let art = "use kit::art\n\nfn f() -> int {\n    art::sum() {\n        dot(2)\n        dot(3) plus TEN\n    }\n}\n";
    let sheet = "use kit::sheet\n\nfn f() -> int {\n    sheet::sum() {\n        row(2)\n        row(3)\n    }\n}\n";
    // The name of the module makes no difference
    for module in ["main", "art", "x::art"] {
        assert_eq!(value_of_f(&[(module, art)]), Value::Int(15), "{module}");
    }
    for module in ["main", "sheet"] {
        assert_eq!(value_of_f(&[(module, sheet)]), Value::Int(5), "{module}");
    }
    // The module's own names come first, as in any module
    let own = format!("{art}\nfn dot(n: int) -> art::Dot {{\n    art::dot(n * 100)\n}}\n");
    assert_eq!(value_of_f(&[("art", &own)]), Value::Int(510));
    // In a block of the module's own type nothing changes
    let mine = "struct Mark { n: int }\n\nfn mark(n: int) -> Mark {\n    Mark { n }\n}\n\nfn count(items: list<Mark>) -> int {\n    items.len()\n}\n\nfn f() -> int {\n    count() {\n        mark(1)\n        mark(2)\n    }\n}\n";
    assert_eq!(value_of_f(&[("art", mine)]), Value::Int(2));
}

// @spec: use.package-module-clash
#[test]
fn a_module_sharing_the_name_of_a_package_does_not_hide_the_fields_of_the_package_from_its_source()
{
    use yomi_core::Value;

    let main = "use kit::art\n\nfn f() -> int {\n    art::sum([art::dot(4)])\n}\n";
    let other = "pub fn name() -> str {\n    \"art\"\n}\n";
    assert_eq!(value_of_f(&[("main", main), ("art", other)]), Value::Int(4));
    // The fields stay private to the package
    let mut r = Registry::new();
    r.package::<Art>().unwrap();
    let peek = "use kit::art\n\nfn f() -> int {\n    art::dot(4).n\n}\n";
    assert_eq!(codes(&[("art", peek)], &r), [DiagCode::PrivateField]);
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

/// Test helper: compiles the modules as scripts.
fn compile_script_modules(
    modules: &[(&str, &str)],
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    let sources: Vec<yomi_core::Source<'_>> = modules
        .iter()
        .map(|(m, s)| yomi_core::Source::script(*m, s))
        .collect();
    yomi_core::compile(&sources, registry, &yomi_core::CompileOptions::default()).map(|(p, _)| p)
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}
