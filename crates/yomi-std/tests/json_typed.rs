//! The limits of the typed reading and writing of `json` (depth and size), and the same reading and writing from Rust.

use yomi_core::{
    Constraint, Ctx, Package, PackageReg, Registry, Source, Ty, Value, Vm, VmConfig, VmErrorKind,
    Yield,
};

/// A host package whose commands read and write JSON with the functions of `yomi_std::json`.
struct Files;

impl Package for Files {
    const NAME: &'static str = "files";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        let t = || Ty::Param("T".into());
        reg.query_generic(
            "files::read",
            Some(Constraint::Serializable),
            (vec![Ty::Str], Ty::option(t())),
            |ctx: &Ctx<Files>, ty, args| {
                let Value::Str(s) = &args[0] else {
                    return Ok(Value::Unit);
                };
                Ok(Value::option(
                    yomi_std::json::from_str(s, ty, ctx.max_value_bytes()).ok(),
                ))
            },
        );
        reg.query_generic(
            "files::write",
            Some(Constraint::Serializable),
            (vec![t()], Ty::Str),
            |_: &Ctx<Files>, _, args| Ok(Value::Str(yomi_std::json::to_string(&args[0]).into())),
        );
    }
}

fn shown(decls: &str, expr: &str, config: VmConfig) -> Result<String, VmErrorKind> {
    let src = format!(
        "use std::json\nuse files\nenum Tree {{ Leaf, Node(list<Tree>) }}\nstruct Item {{ name: str, price: int }}\nfn kind<T>(r: Result<T, json::Error>) -> str {{\n    return match r {{\n        Ok(_) => \"Ok\"\n        Err(e) => \"${{e.kind}}\"\n    }}\n}}\n{decls}\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n"
    );
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    reg.package::<Files>().unwrap();
    let prog = yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, config).unwrap();
    match vm.run().map_err(|e| e.kind)? {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => Ok(s.to_string()),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-json.typed.depth
#[test]
fn documents_and_values_nested_too_deeply_or_too_large_are_refused() {
    let decls = "fn tree(n: int) -> str {\n    return \"{\\\"Node\\\":[\".repeat(n) + \"\\\"Leaf\\\"\" + \"]}\".repeat(n)\n}\nfn read_tree(n: int) -> str {\n    let r: Result<Tree, json::Error> = json::from_str(tree(n))\n    return kind(r)\n}\nfn read_lists(n: int) -> str {\n    let r: Result<list<list<int>>, json::Error> = json::from_str(\"[\".repeat(n) + \"]\".repeat(n))\n    return kind(r)\n}\nfn read_numbers(n: int) -> str {\n    let r: Result<list<int>, json::Error> = json::from_str(\"[\" + \"0,\".repeat(n) + \"0]\")\n    return kind(r)\n}\n";
    let v = |expr: &str| shown(decls, expr, VmConfig::default()).unwrap();
    assert_eq!(v("read_tree(10)"), "Ok");
    // 40 nodes are 80 levels of the document and more than 64 levels of the value
    assert_eq!(v("read_tree(40)"), "ErrorKind::TooDeep");
    assert_eq!(v("read_lists(2)"), "Ok");
    assert_eq!(v("read_lists(129)"), "ErrorKind::TooDeep");

    let small = || VmConfig::default().max_value_bytes(4096);
    assert_eq!(shown(decls, "read_numbers(10)", small()).unwrap(), "Ok");
    assert_eq!(
        shown(decls, "read_numbers(1500)", small()).unwrap(),
        "ErrorKind::TooLarge"
    );
}

// @spec: pkg-json.typed.size-limit
#[test]
fn a_written_document_larger_than_a_value_may_be_is_a_runtime_error() {
    let decls = "fn numbers(n: int) -> list<int> {\n    let mut xs: list<int> = []\n    let mut i = 0\n    while i < n {\n        xs.push(-9223372036854775807)\n        i += 1\n    }\n    return xs\n}\n";
    let small = || VmConfig::default().max_value_bytes(4096);
    assert_eq!(
        shown(decls, "json::to_string(numbers(3)).len()", small()).unwrap(),
        "64"
    );
    assert!(matches!(
        shown(decls, "json::to_string(numbers(220)).len()", small()),
        Err(VmErrorKind::ValueTooLarge)
    ));
}

// @spec: pkg-json.typed.rust generic-command.query-generic generic-command.fn-shape generic-command.call-form generic-command.max-value-bytes
#[test]
fn a_host_command_reads_and_writes_the_same_form_from_rust() {
    let decls = "fn round_trip() -> str {\n    let items = [Item { name: \"potion\", price: 30 }]\n    let s = files::write(items)\n    let back: Option<list<Item>> = files::read(s)\n    let bad: Option<list<Item>> = files::read(\"[{}]\")\n    return \"${s == json::to_string(items)} ${back == Some(items)} ${bad == None}\"\n}\n";
    assert_eq!(
        shown(decls, "round_trip()", VmConfig::default()).unwrap(),
        "true true true"
    );
}

// @spec: generic-command.pass-type-param
#[test]
fn a_fn_passes_its_type_parameter_only_to_a_command_that_does_not_return_it() {
    let decls = "fn written<T: Serializable>(x: T) -> str {\n    return files::write(x)\n}\n";
    assert_eq!(
        shown(decls, "written([1, 2])", VmConfig::default()).unwrap(),
        "[1,2]"
    );
    let src = "use files\nfn read_back<T: Serializable>(s: str) -> Option<T> {\n    return files::read(s)\n}\n";
    let mut reg = Registry::new();
    reg.package::<Files>().unwrap();
    let errors = yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .expect_err("the type is not decided until the fn runs");
    assert_eq!(errors[0].code.as_str(), "cannot_infer_type");
}
