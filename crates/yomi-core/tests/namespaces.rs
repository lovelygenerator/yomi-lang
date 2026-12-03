//! Package namespaces (`Package::NAMESPACE`; `spec/host/03-packages.md` 3.1, `spec/language/04-labels-modules.md` 4.2).

use yomi_core::{
    Ctx, DiagCode, Package, PackageReg, Registry, RegistryError, compile, compile_modules,
};

struct Tool;
impl Package for Tool {
    const NAME: &'static str = "tool";
    const NAMESPACE: Option<&'static str> = Some("kit");
    type State = ();
    type Persistent = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("tool.twice", |_: &Ctx<Tool>, x: i64| x * 2);
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Tool>().unwrap();
    r
}

fn codes(modules: &[(&str, &str)], r: &Registry) -> Vec<DiagCode> {
    match compile_modules(modules, r) {
        Ok(_) => vec![],
        Err(d) => d.iter().map(|d| d.code).collect(),
    }
}

#[test]
fn a_package_with_a_namespace_is_imported_with_it_and_used_by_its_name() {
    let r = registry();
    let src = "import kit::tool\n\nlabel start {\n  let _x = tool.twice(2)\n  end\n}\n";
    assert!(compile(src, "main", &r).is_ok());
}

#[test]
fn importing_without_the_namespace_suggests_it_first() {
    let r = registry();
    let d = compile("import tool\n\nlabel start {\n  end\n}\n", "main", &r).unwrap_err();
    assert_eq!(d[0].code, DiagCode::UnknownModule);
    let text = format!("{:?}", d[0].args);
    assert!(text.contains("kit::tool"), "{text}");
}

#[test]
fn modules_may_start_with_a_namespace_unless_the_path_is_a_package() {
    let r = registry();
    let main = "import kit::util\n\nlabel start {\n  jump util.go\n}\n";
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
        fn register(_: &mut PackageReg<'_, Self>) {}
    }
    struct Reserved;
    impl Package for Reserved {
        const NAME: &'static str = "reserved";
        const NAMESPACE: Option<&'static str> = Some("label");
        type State = ();
        type Persistent = ();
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

#[test]
fn declaration_files_keep_the_namespace() {
    let r = registry();
    let json = r.export_decls();
    assert!(json.contains("\"namespace\": \"kit\""), "{json}");
    let from = Registry::from_decls(&json).unwrap();
    let pkg = from.packages().find(|p| p.name == "tool").unwrap();
    assert_eq!(pkg.namespace.as_deref(), Some("kit"));
    assert!(
        compile(
            "import kit::tool\n\nlabel start {\n  end\n}\n",
            "main",
            &from
        )
        .is_ok()
    );
}

#[test]
fn a_module_may_share_the_name_of_a_package_in_another_namespace() {
    let r = registry();
    let main = "import tool\n\nlabel start {\n  let _x = tool.n\n  jump tool.go\n}\n";
    let tool = "save var n: int = 1\n\nlabel go {\n  end\n}\n";
    assert_eq!(codes(&[("main", main), ("tool", tool)], &r), []);
    let both = "import tool\nimport kit::tool\n\nlabel start {\n  end\n}\n";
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
    fn register(_: &mut PackageReg<'_, Self>) {}
}

#[test]
fn names_in_a_module_sharing_a_package_name_resolve_to_the_module() {
    use yomi_core::{Value, Vm, VmConfig, Yield};
    let r = registry();
    let main =
        "import tool\n\nsave var x: int = 0\n\nlabel start {\n  x = tool.twice(5)\n  end\n}\n";
    let tool = "fn twice(n: int) -> int {\n  return n * 3\n}\n";
    let program = compile_modules(&[("main", main), ("tool", tool)], &r).unwrap();
    let mut vm = Vm::new(&program, &r, VmConfig::default().start("main.start")).unwrap();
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
