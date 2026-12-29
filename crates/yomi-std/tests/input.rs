//! `input`: values the host returns are checked, and the text limit counts graphemes.

use yomi_core::{Input, Registry, Sugar, Value, Vm, VmConfig, VmErrorKind, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

fn stop(vm: &mut Vm<'_>) {
    match vm.run().expect("動く") {
        Yield::Stop { .. } => {}
        other => panic!("停止点のはず: {other:?}"),
    }
}

// @spec: pkg-input.answer-constraints pkg-input.arg-constraints
#[test]
fn resume_turns_input_return_check_failures_into_runtime_errors() {
    let reg = registry();
    let prog = compile_script(
        "use std::input\nlabel start {\n  @input::text(\"n\", \"\", 3)\n  @input::integer(\"i\", 1, 1, 9)\n  @input::confirm(\"c\")\n}\n",
        "main",
        &reg,
    )
    .unwrap();
    let cfg = || VmConfig::default().start("main::start");
    // Values within range pass
    let mut vm = Vm::new(&prog, &reg, cfg()).unwrap();
    stop(&mut vm);
    vm.resume(Input::Return(Value::Str("あいう".into())))
        .unwrap();
    stop(&mut vm);
    vm.resume(Input::Return(Value::Int(9))).unwrap();
    stop(&mut vm);
    vm.resume(Input::Return(Value::Bool(false))).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::End));
    // Exceeding the character count or the range is a runtime error (the VM code is command_failed, with the package's code
    // and arguments)
    for (bad, case, want_code) in [
        (Value::Str("あいうえ".into()), 0, "input.text_too_long"),
        (Value::Int(0), 1, "input.integer_out_of_range"),
        (Value::Int(10), 1, "input.integer_out_of_range"),
    ] {
        let mut vm = Vm::new(&prog, &reg, cfg()).unwrap();
        stop(&mut vm);
        if case == 1 {
            vm.resume(Input::Return(Value::Str("a".into()))).unwrap();
            stop(&mut vm);
        }
        let e = vm.resume(Input::Return(bad.clone())).unwrap_err();
        assert_eq!(e.kind.code(), "command_failed", "{bad:?}");
        let (code, args) = e.kind.command_error().expect("コマンドの失敗");
        assert_eq!(code, want_code, "{bad:?}");
        assert!(!args.is_empty());
        assert_eq!(e.label.as_deref(), Some("start"));
    }
    // Type errors are bad_input, as before
    let mut vm = Vm::new(&prog, &reg, cfg()).unwrap();
    stop(&mut vm);
    let e = vm.resume(Input::Return(Value::Int(1))).unwrap_err();
    assert!(matches!(e.kind, VmErrorKind::BadInput { .. }));
}

#[test]
fn input_text_limit_counts_graphemes_like_text_len() {
    let reg = registry();
    // A string containing combining characters, ZWJ emoji and flags. It passes with a `max_len` equal to the count of
    // `text::len`, and is refused with one less
    let samples = [
        "か\u{3099}e\u{301}",
        "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}x",
        "\u{1F1EF}\u{1F1F5}\u{1F1FA}\u{1F1F8}",
        "\u{2764}\u{FE0F}x",
        "",
    ];
    for s in samples {
        let n = {
            let prog = compile_script(
                &format!("use std::text\nlabel start {{\n  ${{text::len(\"{s}\")}}\n}}\n"),
                "main",
                &reg,
            )
            .unwrap();
            let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
            match vm.run().unwrap() {
                Yield::Stop { args, .. } => match &args[0] {
                    Value::Str(t) => t.parse::<i64>().unwrap(),
                    other => panic!("{other:?}"),
                },
                other => panic!("{other:?}"),
            }
        };
        for (max, ok) in [(n, true), (n - 1, false)] {
            if max <= 0 {
                continue; // `max_len <= 0` is a runtime error before stopping
            }
            let prog = compile_script(
                &format!(
                    "use std::input\nlabel start {{\n  @input::text(\"p\", \"\", {max})\n}}\n"
                ),
                "main",
                &reg,
            )
            .unwrap();
            let mut vm = Vm::new(&prog, &reg, VmConfig::default().start("main::start")).unwrap();
            stop(&mut vm);
            let r = vm.resume(Input::Return(Value::Str(s.into())));
            assert_eq!(r.is_ok(), ok, "{s:?} max_len={max}");
        }
    }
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

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}

// @spec: pkg-input.prompt-translated
#[test]
fn a_prompt_written_as_a_literal_is_replaced_by_the_text_table_and_the_default_is_not() {
    let reg = registry();
    let src = "use std::input\n\nlabel start {\n  let name = @input::text(\"名前は？\", \"ゆみ\", 8) #name\n  let again = @input::text(\"もう一度\", \"ゆみ\", 8)\n  ${name}${again}\n}\n";
    let program = compile_script(src, "main", &reg).unwrap();
    let missing = yomi_core::TextTable::new("en").check(&program);
    let derived = missing
        .into_iter()
        .map(|i| i.key)
        .find(|k| k.starts_with("main::start@"))
        .expect("a derived key");
    let mut table = yomi_core::TextTable::new("en");
    table.insert("main::start#name", "Your name?").unwrap();
    table.insert(derived.as_str(), "Once more").unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    vm.set_texts(Some(table)).unwrap();
    for prompt in ["Your name?", "Once more"] {
        let Yield::Stop { args, .. } = vm.run().unwrap() else {
            panic!("a stop")
        };
        assert_eq!(args[0], Value::Str(prompt.into()));
        assert_eq!(args[1], Value::Str("ゆみ".into()));
        vm.resume(Input::Return(Value::Str("a".into()))).unwrap();
    }
}
