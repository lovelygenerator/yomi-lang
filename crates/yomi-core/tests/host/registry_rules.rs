//! Names in the registry and what a registered command looks like from a script (`spec/host/02-registry.md`, 2.1 to
//! 2.4): `::` in names, error codes of packages, `Result` in a command's function, deprecated commands and the names
//! attached to the command registered last.

use yomi_core::{
    CommandError, Ctx, Kind, Package, PackageReg, Registry, RegistryError, Severity, Source, Value,
    Vm, VmConfig, Yield, YomiType,
};

struct Kit;

impl Package for Kit {
    const NAME: &'static str = "kit";
    type State = i64;
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect("kit::add", |ctx: &mut Ctx<Kit>, n: i64| {
            *ctx.state_mut() += n;
        })
        .doc("Adds to the total.")
        .param_names(&["amount"])
        .alias("kit::plus");
        reg.query("kit::total", |ctx: &Ctx<Kit>| *ctx.state());
        reg.query(
            "kit::half",
            |_: &Ctx<Kit>, n: i64| -> Result<i64, CommandError> {
                if n % 2 == 0 {
                    Ok(n / 2)
                } else {
                    Err(CommandError::with_code("kit.odd_number", []))
                }
            },
        )
        .deprecated("n / 2");
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.package::<Kit>().unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> (yomi_core::Program, Vec<yomi_core::Diagnostic>) {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
}

// @spec: registry-name.dot-rejected registry-name.separator registry.host-registers registry.compiler-input
#[test]
fn names_are_joined_with_colons_and_only_registered_commands_are_known() {
    let mut reg = registry();
    assert!(matches!(
        reg.stop::<(String,), ()>("audio.play"),
        Err(RegistryError::InvalidName(_))
    ));
    let (prog, _) = compile(
        "fn two() -> int { 2 }\nlabel start {\n    @ui::say(\"a\")\n}\n",
        &reg,
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(vm.call_fn("main::two", vec![]).unwrap(), Value::Int(2));
    let dotted = vm.call_fn("main.two", vec![]).unwrap_err();
    let missing = vm.call_fn("main::none", vec![]).unwrap_err();
    assert_eq!(dotted.kind.code(), missing.kind.code());
    assert!(vm.start_label("main.start", vec![]).is_err());

    let unknown = yomi_core::compile(
        &[Source::core(
            "main",
            "label start {\n    @ui::shout(\"a\")\n}\n",
        )],
        &reg,
        &Default::default(),
    )
    .unwrap_err();
    assert_eq!(unknown[0].code.as_str(), "unknown_command");
}

// @spec: registry-name.error-codes command-reg.result-transparent command-alias.deprecated-with-hint command-call.state-slice command-call.stop-type command-reg.ctx
#[test]
fn a_command_that_returns_a_result_is_seen_as_its_value_and_fails_with_its_code() {
    let reg = registry();
    let src = "use kit\nlabel start {\n    @kit::add(3)\n    @kit::add(1)\n    let n: int = kit::half(kit::total())\n    @ui::say(\"${n}\")\n    let m = kit::half(3)\n    @ui::say(\"${m}\")\n}\n";
    let (prog, warnings) = compile(src, &reg);
    let old: Vec<_> = warnings
        .iter()
        .filter(|w| w.code.as_str() == "deprecated_command_name")
        .collect();
    assert_eq!(old.len(), 2, "{warnings:?}");
    assert_eq!(old[0].severity, Severity::Warning);
    assert_eq!(
        (old[0].arg_str("name"), old[0].arg_str("new")),
        (Some("kit::half"), Some("n / 2"))
    );

    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("stops at ui::say");
    };
    assert_eq!(args, [Value::Str("2".into())]);
    vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
    let e = vm.run().unwrap_err();
    assert_eq!(
        e.kind.command_error().map(|(code, _)| code),
        Some("kit.odd_number")
    );
}

// @spec: command-reg.doc-names-alias
#[test]
fn doc_names_and_an_alias_go_to_the_command_registered_last() {
    let mut reg = registry();
    let commands = reg.commands();
    let add = commands
        .iter()
        .find(|c| c.name == "kit::add")
        .expect("kit::add");
    assert_eq!(add.doc.as_deref(), Some("Adds to the total."));
    assert_eq!(add.params, [Some("amount".to_string())]);
    assert_eq!(add.aliases, ["kit::plus"]);
    let (_, warnings) = compile(
        "use kit\nlabel start {\n    @kit::plus(amount: 1)\n}\n",
        &reg,
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");

    reg.doc("ui::say", "Shows a line.").unwrap();
    reg.param_names("ui::say", &["text"]).unwrap();
    reg.alias("ui::tell", "ui::say").unwrap();
    assert!(matches!(
        reg.param_names("ui::say", &["a", "b"]),
        Err(RegistryError::InvalidParams(_))
    ));
    let (_, warnings) = compile("label start {\n    @ui::tell(text: \"a\")\n}\n", &reg);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

// @spec: ident.host-names diag.code-and-args diag.severity.warning
#[test]
fn a_host_name_that_is_not_nfc_is_refused_and_warnings_come_with_the_program() {
    let mut reg = registry();
    // "が" as `か` and a combining mark
    assert!(matches!(
        reg.stop::<(String,), ()>("ui::か\u{3099}"),
        Err(RegistryError::InvalidName(_))
    ));
    assert!(reg.stop::<(String,), ()>("ui::が").is_ok());
    let (_, warnings) = compile(
        "label start {\n    let unused = 1\n    @ui::say(\"a\")\n}\n",
        &reg,
    );
    assert_eq!(warnings.len(), 1);
    let w = &warnings[0];
    assert_eq!(w.severity, yomi_core::Severity::Warning);
    assert_eq!(w.code.as_str(), "unused_variable");
    assert_eq!(w.args[0].0, "name");
}

// @spec: command-name.form
#[test]
fn a_package_name_cannot_be_a_keyword_and_a_command_name_can() {
    let mut reg = registry();
    assert!(matches!(
        reg.stop::<(String,), ()>("label::show"),
        Err(RegistryError::InvalidName(_))
    ));
    assert!(reg.stop::<(String,), ()>("shop::match").is_ok());
}

// @spec: host-type.registration-rules host-var.types value.type-size
#[test]
fn types_written_with_too_many_parts_are_refused() {
    type Row = (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64);
    // The largest tuple of the largest tuples: 1 + 12 * 13 = 157 parts
    type Rows = (Row, Row, Row, Row, Row, Row, Row, Row, Row, Row, Row, Row);
    type Two = (Rows, Rows);
    #[derive(YomiType)]
    #[yomi(namespace = "kit")]
    struct Holds {
        pub rows: Two,
    }
    let mut r = Registry::new();
    r.var("kit::rows", Kind::Save, Rows::default()).unwrap();
    assert!(matches!(
        r.var("kit::two", Kind::Save, Two::default()),
        Err(RegistryError::TypeTooLarge(_))
    ));
    assert!(matches!(
        r.ty::<Holds>(),
        Err(RegistryError::TypeTooLarge(_))
    ));
}
