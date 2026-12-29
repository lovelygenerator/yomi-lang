//! The state panel of the windowed Bevy example (`crates/yomi-bevy/examples/mini_game_ui.rs`) reads module variables and
//! evaluates `quest::lines()` in the outermost frame. This checks that it works while a label of another module runs.

use yomi_core::{Identity, Input, Registry, Sugar, Value, Vm, VmConfig, Yield};

use super::game_dir;

fn registry() -> Registry {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.stop::<(Option<Identity>, String), ()>("ui::say_as")
        .unwrap();
    reg.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    yomi_present::register(&mut reg).unwrap();
    reg.bind(Sugar::Plain, "ui::say").unwrap();
    reg.bind(Sugar::Quote, "ui::say_as").unwrap();
    reg.bind(Sugar::Choice, "ui::choose").unwrap();
    reg
}

#[test]
fn quest_lines_evaluate_in_outermost_frame_inside_shop() {
    let names = ["chara", "shop", "game", "ending", "quest", "main"];
    let files: Vec<(String, String)> = names
        .iter()
        .map(|n| {
            let script = format!("{n}.script.yomi");
            let core = format!("{n}.yomi");
            let path = if game_dir().join(&script).exists() {
                script
            } else {
                core
            };
            let text = std::fs::read_to_string(game_dir().join(&path)).unwrap();
            (path, text)
        })
        .collect();
    let sources: Vec<yomi_core::Source<'_>> = files
        .iter()
        .map(|(path, text)| yomi_core::Source::from_path(path, text).unwrap().unwrap())
        .collect();
    let reg = registry();
    let (program, _) =
        yomi_core::compile(&sources, &reg, &yomi_core::CompileOptions::default()).unwrap();
    let mut vm = Vm::new(
        &program,
        &reg,
        VmConfig::default().start("main::start").seed(7),
    )
    .unwrap();
    // Go to the item store (the first option) and stop at its first line, inside the `shop` module.
    loop {
        let Yield::Stop { command, args, .. } = vm.run().unwrap() else {
            panic!("ended before the store");
        };
        let answer = match reg.command(command).name.as_str() {
            "ui::choose" => Value::Int(0),
            "input::text" => args[1].clone(),
            "input::confirm" => Value::Bool(true),
            "ui::say_as" if vm.module_name() == "shop" => break,
            _ => Value::Unit,
        };
        vm.resume(Input::Return(answer)).unwrap();
    }
    let stack = vm.call_stack().unwrap();
    let lines = vm.evaluate(stack.len() - 1, "quest::lines()").unwrap();
    let Value::List(lines) = &lines.value else {
        panic!("{:?}", lines.value);
    };
    let lines: Vec<String> = lines.iter().map(|v| v.to_text()).collect();
    assert_eq!(
        lines,
        [
            "［　］護符を手に入れる（まだ）",
            "［　］練習場の景品を 2 つ集める（0／2）",
            "［　］長老に挨拶する（まだ）"
        ]
    );
    // The `shop` module does not import `quest`
    assert!(vm.evaluate(0, "quest::lines()").is_err());
    let money = vm
        .variables()
        .into_iter()
        .find(|v| v.module.as_deref() == Some("shop") && v.name == "money")
        .unwrap();
    assert_eq!(money.value, Value::Int(1200));
}
