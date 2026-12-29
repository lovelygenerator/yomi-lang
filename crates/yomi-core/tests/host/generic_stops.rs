//! Generic stop commands (`spec/host/02-registry.md` 2.4c).

use yomi_core::{
    Constraint, Input, Package, PackageReg, Program, Registry, Source, StructValue, Ty, Value, Vm,
    VmConfig, Yield,
};

struct Shelf;
impl Package for Shelf {
    const NAME: &'static str = "shelf";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        let t = || Ty::Param("T".into());
        reg.stop_generic(
            "shelf::get",
            Some(Constraint::Serializable),
            (vec![Ty::Str], Ty::option(t())),
        );
        reg.stop_generic(
            "shelf::put",
            Some(Constraint::Serializable),
            (vec![Ty::Str, t()], Ty::Unit),
        );
    }
}

fn compile(src: &str) -> Result<(Program, Registry), Vec<String>> {
    let mut reg = Registry::new();
    reg.package::<Shelf>().unwrap();
    yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .map(|(p, _)| (p, reg))
        .map_err(|e| e.iter().map(|d| d.code.as_str().to_string()).collect())
}

const SRC: &str = "use shelf\n\nstruct Item { name: str, price: int }\n\nlabel start {\n    shelf::put(\"a\", Item { name: \"剣\", price: 10 })\n    let got: Option<Item> = @shelf::get(\"a\")\n    shelf::put(\"b\", got)\n}\n";

fn item(name: &str, price: i64) -> Value {
    Value::Struct(yomi_core::Shared::new(StructValue::from_pairs(
        "main::Item",
        [
            ("name", Value::Str(name.into())),
            ("price", Value::Int(price)),
        ],
    )))
}

// @spec: yield.stop.type-arg generic-stop.decided-at-compile generic-stop.yield-type-arg generic-stop.register generic-stop.resume-type
#[test]
fn each_stop_carries_the_type_decided_at_the_call() {
    let (prog, reg) = compile(SRC).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, type_arg, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args[1], item("剣", 10));
    let t = type_arg.expect("generic");
    assert_eq!(t.ty(), &Ty::Struct("main::Item".into(), vec![].into()));
    assert!(t.decl("main::Item").is_some());
    vm.resume(Input::Return(Value::Unit)).unwrap();

    let Yield::Stop { type_arg, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(
        type_arg.unwrap().ty(),
        &Ty::Struct("main::Item".into(), vec![].into())
    );
    let save = vm.save().unwrap();
    // A value of another type is refused
    assert!(
        vm.resume(Input::Return(Value::some(Value::Int(1))))
            .is_err()
    );
    vm.resume(Input::Return(Value::some(item("盾", 5))))
        .unwrap();
    let Yield::Stop { args, type_arg, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args[1], Value::some(item("盾", 5)));
    assert_eq!(
        type_arg.unwrap().ty(),
        &Ty::option(Ty::Struct("main::Item".into(), vec![].into()))
    );

    // A loaded VM gives the stop point the same type
    let (loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &save).unwrap();
    let Some(Yield::Stop { type_arg, .. }) = loaded.current() else {
        panic!()
    };
    assert!(type_arg.is_some());
}

// @spec: generic-stop.decided-at-compile
#[test]
fn a_type_that_cannot_be_decided_is_an_error() {
    let src = "use shelf\n\nlabel start {\n    let got = @shelf::get(\"a\")\n}\n";
    assert_eq!(compile(src).err().unwrap(), vec!["cannot_infer_type"]);
}

struct Desk;
impl Package for Desk {
    const NAME: &'static str = "desk";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        let t = || Ty::Param("T".into());
        reg.stop_generic(
            "desk::pick",
            Some(Constraint::Serializable),
            (vec![Ty::Str, Ty::Int], Ty::option(t())),
        )
        .doc("picks one")
        .param_names(&["key", "count"])
        .defaults(&[("count", Value::Int(1))])
        .alias("desk::take");
        reg.stop_generic(
            "desk::swap",
            Some(Constraint::Serializable),
            (vec![Ty::Param("U".into())], Ty::option(t())),
        );
    }
}

fn desk(src: &str) -> Result<(Program, Registry), Vec<String>> {
    let mut reg = Registry::new();
    reg.package::<Desk>().unwrap();
    yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
        .map(|(p, _)| (p, reg))
        .map_err(|e| e.iter().map(|d| d.code.as_str().to_string()).collect())
}

// @spec: generic-stop.modifiers generic-stop.decls
#[test]
fn a_generic_stop_takes_names_defaults_and_an_alias_and_is_declared_with_its_type_parameter() {
    let src = r#"use desk

label start {
    let a: Option<int> = @desk::pick(key: "a")
    let b: Option<str> = @desk::take("b", count: 2)
}
"#;
    let (prog, reg) = desk(src).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, type_arg, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args, [Value::Str("a".into()), Value::Int(1)]);
    assert_eq!(type_arg.unwrap().ty(), &Ty::Int);
    vm.resume(Input::Return(Value::none())).unwrap();
    let Yield::Stop { args, type_arg, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args, [Value::Str("b".into()), Value::Int(2)]);
    assert_eq!(type_arg.unwrap().ty(), &Ty::Str);

    let decls: serde_json::Value = serde_json::from_str(&reg.export_decls()).unwrap();
    let pick = decls["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "desk::pick")
        .unwrap();
    assert_eq!(pick["kind"], "stop");
    assert_eq!(pick["doc"], "picks one");
    assert_eq!(pick["type_params"][0]["name"], "T");
    assert_eq!(pick["type_params"][0]["bound"], "Serializable");
}

// @spec: generic-stop.second-param
#[test]
fn a_second_type_parameter_is_decided_by_the_arguments_and_is_not_in_the_stop() {
    let src = r#"use desk

label start {
    let a: Option<int> = @desk::swap("鍵")
}
"#;
    let (prog, reg) = desk(src).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, type_arg, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args, [Value::Str("鍵".into())]);
    assert_eq!(type_arg.unwrap().ty(), &Ty::Int);

    let none = "use desk\n\nlabel start {\n    let a: Option<int> = @desk::swap(None)\n}\n";
    let found = desk(none).unwrap_err();
    assert!(
        found.contains(&"cannot_infer_type".to_string()),
        "{found:?}"
    );
}

struct Probe;
impl Package for Probe {
    const NAME: &'static str = "probe";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query_generic(
            "probe::describe",
            Some(Constraint::Serializable),
            (vec![Ty::Param("T".into()), Ty::Str], Ty::Str),
            |_: &yomi_core::Ctx<Probe>, ty, args| {
                let Value::Str(sep) = &args[1] else {
                    return Ok(Value::Unit);
                };
                let name = match ty.ty() {
                    Ty::Struct(name, _) => name.to_string(),
                    _ => "?".to_string(),
                };
                let mut parts = vec![name];
                for t in ty.types() {
                    let fields = match t.kind_with(&[]).as_ref() {
                        yomi_core::TypeKind::Struct { fields } => fields
                            .iter()
                            .map(|(n, _)| n.to_string())
                            .collect::<Vec<_>>()
                            .join(" "),
                        _ => "enum".to_string(),
                    };
                    parts.push(format!("{}({fields})", t.name()));
                }
                let default = ty
                    .field_default("main::Gift", "tags")
                    .map(Value::to_text)
                    .unwrap_or_default();
                parts.push(format!("{}{default}", ty.decl("main::Gift").is_some()));
                Ok(Value::Str(parts.join(sep.as_ref()).into()))
            },
        )
        .doc("describes a type")
        .param_names(&["value", "sep"])
        .defaults(&[("sep", Value::Str(" | ".into()))])
        .alias("probe::explain");
    }
}

// @spec: generic-command.type-arg generic-command.modifiers
#[test]
fn a_generic_query_reads_the_declarations_of_its_type_and_takes_the_continuations() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.package::<Probe>().unwrap();
    let src = r#"use probe

struct Tag { text: str }
struct Gift { name: str, tags: list<Tag> = [] }

label start {
    let g = Gift { name: "花", .. }
    @ui::say(probe::describe(g))
    @ui::say(probe::explain(g, sep: "/"))
}
"#;
    let (prog, warnings) =
        yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default())
            .unwrap_or_else(|e| panic!("{e:?}"));
    // The old name still works and is reported
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].code.as_str(), "deprecated_command_name");
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut shown = Vec::new();
    while let Yield::Stop { args, .. } = vm.run().unwrap() {
        shown.push(args[0].to_text());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert_eq!(
        shown,
        [
            "main::Gift | main::Gift(name tags) | main::Tag(text) | true[]",
            "main::Gift/main::Gift(name tags)/main::Tag(text)/true[]"
        ]
    );
    let decl = reg
        .commands()
        .into_iter()
        .find(|c| c.name == "probe::describe")
        .unwrap();
    assert_eq!(decl.doc.as_deref(), Some("describes a type"));
    assert_eq!(decl.aliases, ["probe::explain"]);
    assert_eq!(
        decl.params,
        [Some("value".to_string()), Some("sep".to_string())]
    );
    assert_eq!(decl.defaults, [None, Some(Value::Str(" | ".into()))]);
}
