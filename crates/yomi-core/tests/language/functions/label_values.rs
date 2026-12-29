//! Label values (`label(int) -> str`): naming, calling, spawning, saving.

use super::*;
use yomi_core::TransitionKind;

const NPCS: &str = "struct Npc { name: str, talk: label(int) -> int }\nlabel elder(n: int) -> int {\n  長老 ${n}\n  return n * 2\n}\nlabel smith(n: int) -> int {\n  鍛冶屋 ${n}\n  return n * 3\n}\nconst NPCS: list<Npc> = [Npc { name: \"a\", talk: elder }, Npc { name: \"b\", talk: smith }]\n";

fn run_script(src: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_ok(src);
    run_all(&mut Vm::new(&prog, &reg, VmConfig::default()).unwrap())
}

// @spec: label-value.value label-value.call.args
#[test]
fn label_values_are_called_through_places() {
    let src = format!(
        "{NPCS}save var kept: Option<label(int) -> int> = None\npersistent var last: label(int) -> int = smith\nconst ASK: label(int) -> int = elder\nfn pick(late: bool) -> label(int) -> int {{ return if late {{ smith }} else {{ elder }} }}\nlabel start {{\n  let mut sum = 0\n  for npc in NPCS {{\n    let r = call npc.talk(1)\n    sum += r\n  }}\n  let steps = [elder, smith]\n  let r = call steps[1](sum)\n  kept = Some(elder)\n  if let Some(f) = kept {{\n    call f(r)\n  }}\n  call last(7)\n  call ASK(8)\n  let g = pick(true)\n  call g(9)\n  call NPCS[0].talk(10)\n}}\n"
    );
    assert_eq!(
        run_script(&src),
        [
            "長老 1",
            "鍛冶屋 1",
            "鍛冶屋 5",
            "長老 15",
            "鍛冶屋 7",
            "長老 8",
            "鍛冶屋 9",
            "長老 10",
            "<end>"
        ]
    );
}

// @spec: label-value.call.label-first
#[test]
fn a_declared_label_comes_before_a_variable_of_the_same_name() {
    let src = format!("{NPCS}label start {{\n  let elder = smith\n  call elder(1)\n}}\n");
    assert_eq!(run_script(&src), ["長老 1", "<end>"]);
}

#[test]
fn label_values_are_spawned_and_captured_by_spawn_blocks() {
    let src = format!(
        "{NPCS}label start {{\n  let f = smith\n  let h = spawn f(2)\n  let g = spawn {{\n    let r = call f(3)\n    return r\n  }}\n  let a = join h\n  let b = join g\n  ${{a}} ${{b}}\n}}\n"
    );
    let mut seen = run_script(&src);
    seen[..2].sort();
    assert_eq!(seen, ["鍛冶屋 2", "鍛冶屋 3", "Ok(6) Ok(9)", "<end>"]);
}

// @spec: label-value.where
#[test]
fn saves_inside_and_before_a_call_of_a_label_value_go_on() {
    let reg = registry();
    let script = |name: &str, body: &str| {
        format!(
            "label {name}(n: int) {{\n  一 ${{n}} #a\n  {body} #b\n  return\n}}\nsave var v: label(int) = {name}\nlabel start {{\n  let f = v\n  call f(1)\n  間 #m\n  call v(2)\n  おわり #e\n}}\n"
        )
    };
    let prog = compile_ok(&script("talk", "二"));
    let all = ["一 1", "二", "間", "一 2", "二", "おわり", "<end>"];
    let mut saves = Vec::new();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    while let Yield::Stop { .. } = vm.run().unwrap() {
        saves.push(vm.save().unwrap());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    assert_eq!(saves.len(), 6);
    for (i, bytes) in saves.iter().enumerate() {
        let (mut vm, report) = Vm::load(&prog, &reg, VmConfig::default(), bytes).unwrap();
        assert_ne!(report.resolved_by, ResolvedBy::LabelStart);
        assert_eq!(text_of(vm.current().unwrap()), all[i]);
        vm.resume(Input::Return(Value::Unit)).unwrap();
        assert_eq!(run_all(&mut vm), all[i + 1..]);
    }
    // The label was renamed: the variable changed its type, and the call it is in is gone
    let renamed = compile_ok(&script("speak", "二"));
    let lenient = || VmConfig::default().load_policy(LoadPolicy::Lenient);
    let (mut vm, report) = Vm::load(&renamed, &reg, lenient(), &saves[2]).unwrap();
    assert_eq!(report.type_changed_vars, ["main::v"]);
    assert_eq!(run_all(&mut vm).last().unwrap(), "<end>");
    assert!(Vm::load(&renamed, &reg, VmConfig::default(), &saves[2]).is_err());
    // Inside the call, a label of another type cannot be where the call went
    let other = script("talk", "二")
        .replace("label talk(n: int) {", "label talk(n: str) {")
        .replace("= talk", "= other")
        .replace(
            "label start",
            "label other(n: int) {\n  return\n}\nlabel start",
        );
    let other = compile_ok(&other);
    let loaded = Vm::load(&other, &reg, VmConfig::default(), &saves[0]);
    assert!(loaded.is_err());
}

#[test]
fn a_flow_waiting_in_a_label_value_is_saved() {
    let reg = registry();
    let src = format!(
        "{NPCS}save var h: Option<Fiber<int>> = None\nlabel start {{\n  let f = smith\n  h = Some(spawn f(4))\n  本流\n  if let Some(x) = h {{\n    let r = join x\n    ${{r}}\n  }}\n}}\n"
    )
    .replace("h = Some(spawn f(4))", "let s = spawn f(4)\n  h = Some(s)");
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(run_all(&mut vm), ["鍛冶屋 4", "Ok(12)", "<end>"]);
}

#[test]
fn compiled_programs_keep_label_values() {
    let reg = registry();
    let src = format!("{NPCS}label start {{\n  call NPCS[1].talk(5)\n}}\n");
    let bytes = compile_ok(&src).to_bytes(&reg).unwrap();
    let prog = Program::from_bytes(&bytes, &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(run_all(&mut vm), ["鍛冶屋 5", "<end>"]);
}

// @spec: label-value.counts-as-called
#[test]
fn labels_used_as_values_count_as_called() {
    let src = format!(
        "{NPCS}label idle {{\n  ひま\n}}\nlabel start {{\n  let f = idle\n  call f()\n  let g = elder\n  let h = spawn g(1)\n}}\n"
    );
    let prog = compile_ok(&src);
    assert!(!warning_codes(&src).contains(&"label_falls_through"));
    let to: Vec<(String, TransitionKind)> = prog
        .label_transitions()
        .into_iter()
        .map(|t| (t.to_label, t.kind))
        .collect();
    // A call reaches the labels of its type only
    assert_eq!(
        to,
        [
            ("idle".to_string(), TransitionKind::Call),
            ("elder".to_string(), TransitionKind::Spawn),
            ("smith".to_string(), TransitionKind::Spawn),
        ]
    );
}
