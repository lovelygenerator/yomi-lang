//! Saves and persistent data written by released versions can still be loaded, and go on as they did.
//!
//! `tests/save/released/<version>/` holds a script, the bytes at each of its stop points (`<number>.save` and
//! `<number>.persistent`) and what the run does (`expected.txt`). They are frozen when the version is released: the bytes are
//! never rewritten. `BLESS=1 cargo test -p yomi-core --test save released` writes them for a directory that has only the
//! script.

use std::path::{Path, PathBuf};

use crate::common::Counter;
use crate::util::ui_registry;
use yomi_core::*;

fn registry() -> Registry {
    let mut r = ui_registry(&[Sugar::Quote, Sugar::Choice], |r| {
        r.stop::<(String,), String>("game::ask").unwrap();
    });
    r.package::<Counter>().unwrap();
    r
}

fn versions() -> Vec<PathBuf> {
    // A packaged crate does not have the directory
    let Ok(dirs) =
        std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/save/released"))
    else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = dirs.map(|d| d.unwrap().path()).collect();
    out.sort();
    out
}

fn program(dir: &Path, reg: &Registry) -> Program {
    let src = std::fs::read_to_string(dir.join("main.script.yomi")).unwrap();
    crate::util::compile_ok(&src, reg)
}

/// Answers the current stop point the same way each time.
fn answer(vm: &mut Vm<'_>) {
    let Some(Yield::Stop { args, .. }) = vm.current().cloned() else {
        panic!("not stopped");
    };
    let v = match &args[0] {
        Value::List(_) => Value::Int(0),
        // The question of `game::ask`
        q if q.to_text() == "名前" => Value::Str("ゆい".into()),
        _ => Value::Unit,
    };
    vm.resume(Input::Return(v)).unwrap();
}

/// The current stop point: the fiber and the arguments.
fn line(vm: &Vm<'_>) -> String {
    match vm.current() {
        Some(Yield::Stop { args, fiber, .. }) => {
            let args: Vec<String> = args.iter().map(Value::to_text).collect();
            format!("{} {}", fiber.get(), args.join(" | "))
        }
        _ => "not stopped".to_string(),
    }
}

/// Goes on from a stop point to the end: the stop points, then the variables and the history.
fn rest(vm: &mut Vm<'_>) -> Vec<String> {
    let mut out = vec![line(vm)];
    loop {
        answer(vm);
        match vm.run().unwrap() {
            Yield::End => break,
            _ => out.push(line(vm)),
        }
    }
    for v in vm.variables().iter().filter(|v| !v.local) {
        out.push(format!("{} = {}", v.name, v.value.to_text()));
    }
    out.push(format!("history {}", vm.history().len()));
    out
}

fn bless(dir: &Path, reg: &Registry) {
    let prog = program(dir, reg);
    let mut vm = Vm::new(&prog, reg, VmConfig::default()).unwrap();
    let mut lines = Vec::new();
    let mut n = 0;
    while !matches!(vm.run().unwrap(), Yield::End) {
        std::fs::write(dir.join(format!("{n:02}.save")), vm.save().unwrap()).unwrap();
        let persistent = vm.save_persistent().unwrap();
        std::fs::write(dir.join(format!("{n:02}.persistent")), persistent).unwrap();
        lines.push(line(&vm));
        answer(&mut vm);
        n += 1;
    }
    for v in vm.variables().iter().filter(|v| !v.local) {
        lines.push(format!("{} = {}", v.name, v.value.to_text()));
    }
    lines.push(format!("history {}", vm.history().len()));
    std::fs::write(dir.join("expected.txt"), lines.join("\n") + "\n").unwrap();
}

// @spec: format.compat.released record.missing-fields
#[test]
fn saves_of_released_versions_go_on_as_they_did() {
    let reg = registry();
    for dir in versions() {
        if !dir.join("expected.txt").exists() {
            assert!(
                std::env::var_os("BLESS").is_some(),
                "{} has no saves",
                dir.display()
            );
            bless(&dir, &reg);
        }
        let prog = program(&dir, &reg);
        let expected = std::fs::read_to_string(dir.join("expected.txt")).unwrap();
        let expected: Vec<&str> = expected.lines().collect();
        let mut n = 0;
        while let Ok(save) = std::fs::read(dir.join(format!("{n:02}.save"))) {
            let at = format!("{} {n:02}", dir.display());
            let persistent = std::fs::read(dir.join(format!("{n:02}.persistent"))).unwrap();
            let cfg = VmConfig::default().persistent_data(persistent);
            let (mut vm, report) =
                Vm::load(&prog, &reg, cfg, &save).unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert_ne!(report.resolved_by, ResolvedBy::LabelStart, "{at}");
            let lost = |l: &FiberLoad| !matches!(l, FiberLoad::Resolved(_));
            assert!(
                !report.fibers.iter().any(|(_, l)| lost(l)),
                "{at}: {report:?}"
            );
            assert_eq!(rest(&mut vm), expected[n..], "{at}");
            n += 1;
        }
        assert!(n > 0, "{}", dir.display());
    }
}
