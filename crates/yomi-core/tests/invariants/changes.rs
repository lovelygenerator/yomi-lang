//! Edits that change what a script does after the stop point: when a load of an old save succeeds with
//! `LoadPolicy::Strict`, the script goes on as the edited script does when run from its start. It never goes on with a
//! value that the script did not make. What is right does not come from the rules of the spec, so a wrong rule fails too.
//!
//! A name that gets another meaning is left out: a save keeps values by name, so the old value of the name is right there

use super::*;

/// What a script has at two places of one block, before and after an edit.
struct Edit {
    name: &'static str,
    old: [&'static str; 2],
    new: [&'static str; 2],
}

/// Labels that every script has, for the edits of parameters.
const LABELS: &str = "
label told(zz: int) {
    前
    値${zz}
}
";

const EDITS: &[Edit] = &[
    Edit {
        name: "a `let` moved up",
        old: ["", "let zz = 3\n値${zz}"],
        new: ["let zz = 3", "値${zz}"],
    },
    Edit {
        name: "a `let` moved down",
        old: ["let zz = 3", "値${zz}"],
        new: ["", "let zz = 3\n値${zz}"],
    },
    Edit {
        name: "a `let` added",
        old: ["", ""],
        new: ["let zz = 3", "値${zz}"],
    },
    Edit {
        name: "a `let` taken away",
        old: ["let zz = 3", "値${zz}"],
        new: ["", ""],
    },
    Edit {
        name: "a `let` renamed",
        old: ["let zz = 3", "値${zz}"],
        new: ["let yy = 3", "値${yy}"],
    },
    Edit {
        name: "the type of a `let` changed",
        old: ["let zz = 3", "値${zz}"],
        new: ["let zz = 3.5", "値${zz}"],
    },
    // The value stays 3: a save keeps the value of a name, as it does when only the first value of a `let` is edited
    Edit {
        name: "a second `let` of the same name added",
        old: ["let zz = 3", "値${zz}"],
        new: ["let zz = 3\nlet zz = zz + 0", "値${zz}"],
    },
    // Loops of one round: what a second round shows could be taken for the lines after the loop
    Edit {
        name: "a loop put around the lines",
        old: ["", "値"],
        new: ["for zz in 3..4 {", "値${zz}\n}"],
    },
    Edit {
        name: "a loop around the lines taken away",
        old: ["for zz in 3..4 {", "値${zz}\n}"],
        new: ["", "値3"],
    },
    Edit {
        name: "the counter of a loop replaced by a variable outside",
        old: ["", "for i, zz in [3, 4] {\n前\n値${zz}\n}"],
        new: ["let yy = 7", "for zz in [3, 4] {\n前\n値${zz} ${yy}\n}"],
    },
    Edit {
        name: "a parameter renamed",
        old: ["", "call told(3)"],
        new: ["", "call told(3)"],
    },
    Edit {
        name: "the type of a parameter changed",
        old: ["", "call told(3)"],
        new: ["", "call told(3.5)"],
    },
    Edit {
        name: "a parameter added",
        old: ["", "call told(3)"],
        new: ["", "call told(3, 4)"],
    },
];

/// The labels after the edit.
fn labels(edit: &Edit) -> String {
    match edit.name {
        "a parameter renamed" => LABELS.replace("zz", "yy"),
        "the type of a parameter changed" => LABELS.replace("int", "float"),
        "a parameter added" => LABELS
            .replace("zz: int", "zz: int, yy: int")
            .replace("値${zz}", "値${zz} ${yy}"),
        _ => LABELS.into(),
    }
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Two places of one block, as line numbers to put lines before.
fn places(lines: &[&str], rng: &mut Rng) -> Option<(usize, usize)> {
    let from = 1 + lines.iter().position(|l| l.contains("label start"))?;
    let end = from + lines[from..].iter().position(|l| *l == "}")?;
    let starts: Vec<usize> = (from..end)
        .filter(|&i| !lines[i].trim().is_empty() && !lines[i].trim().starts_with('}'))
        .collect();
    if starts.is_empty() {
        return None;
    }
    let first = *rng.pick(&starts);
    let depth = indent(lines[first]);
    // A line of less depth ends the block
    let same: Vec<usize> = (first..=end)
        .take_while(|&i| indent(lines[i]) >= depth)
        .filter(|&i| indent(lines[i]) == depth && !lines[i].trim().starts_with('}'))
        .collect();
    Some((first, *rng.pick(&same)))
}

fn put(lines: &[&str], (a, b): (usize, usize), parts: [&str; 2], labels: &str) -> String {
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        for (at, part) in [a, b].into_iter().zip(parts) {
            if at == i && !part.is_empty() {
                out = format!("{out}{part}\n");
            }
        }
        out = format!("{out}{line}\n");
    }
    out + labels
}

/// The variables of the modules, by name.
fn globals(vm: &Vm<'_>) -> Vec<(String, String)> {
    let vars = vm.variables();
    let of_modules = vars.iter().filter(|v| !v.local);
    of_modules
        .map(|v| (v.name.clone(), format!("{:?}", v.value)))
        .collect()
}

/// Loads every save of the old script into the new one: `(loads that went on, loads refused)`.
fn check(reg: &Registry, old: &Program, new: &Program) -> (usize, usize) {
    const STEPS: usize = 40;
    let (was, fresh) = (trace_of(old, reg, STEPS), trace_of(new, reg, STEPS));
    let (mut kept, mut refused) = (0, 0);
    let (Ok(mut vm), Ok(mut right)) = (Vm::new(old, reg, config()), Vm::new(new, reg, config()))
    else {
        return (0, 0);
    };
    for n in 1..=12 {
        let Ok(y @ Yield::Stop { .. }) = step(&mut vm) else {
            break;
        };
        // The run from the start shows what is right only when it comes to the same stop point the same way
        let _ = step(&mut right);
        if was.get(..n) != fresh.get(..n) || globals(&vm) != globals(&right) {
            break;
        }
        let at = right.stop_position();
        let go_on = |mut vm: Vm<'_>| {
            // Another line that shows the same
            if vm.stop_position() != at {
                return;
            }
            vm.resume(Input::Return(answer(reg, &y))).unwrap();
            assert_eq!(trace(&mut vm, reg, STEPS - n), fresh[n..], "停止点 {n}");
        };
        let persistent = vm.save_persistent().unwrap();
        let cfg = config()
            .load_policy(LoadPolicy::Strict)
            .persistent_data(persistent);
        match Vm::load(new, reg, cfg, &vm.save().unwrap()) {
            Ok((loaded, _)) => {
                kept += 1;
                go_on(loaded);
            }
            Err(_) => refused += 1,
        }
        // A reload also goes to positions that are only guessed, which may be other lines
        if let Ok((loaded, report)) = vm.reload(new)
            && matches!(report.resolved_by, ResolvedBy::Id | ResolvedBy::Hash)
        {
            go_on(loaded);
        }
        for vm in [&mut vm, &mut right] {
            vm.resume(Input::Return(answer(reg, &y))).unwrap();
        }
    }
    (kept, refused)
}

#[test]
fn a_save_loaded_into_an_edited_script_goes_on_as_the_edited_script_does() {
    let reg = registry();
    for (e, edit) in EDITS.iter().enumerate() {
        let (mut kept, mut refused) = (0, 0);
        for case in 0..case_count().div_ceil(4) {
            let seed = base_seed() + 0xC4A_0000 + (e * 1_000_000 + case) as u64;
            let mut rng = Rng::new(seed);
            let src = gen_script(&mut rng);
            let lines: Vec<&str> = src.lines().collect();
            let Some(at) = places(&lines, &mut rng) else {
                continue;
            };
            let (old, new) = (
                put(&lines, at, edit.old, LABELS),
                put(&lines, at, edit.new, &labels(edit)),
            );
            // A place in the middle of a text of several lines, or after an `end`, may not compile
            let (Ok(a), Ok(b)) = (compile(&old, "main", &reg), compile(&new, "main", &reg)) else {
                continue;
            };
            match catch_unwind(AssertUnwindSafe(|| check(&reg, &a, &b))) {
                Ok((k, r)) => (kept, refused) = (kept + k, refused + r),
                Err(p) => {
                    eprintln!("--- {}（seed={seed}）\n{old}\n--- 編集後\n{new}", edit.name);
                    std::panic::resume_unwind(p);
                }
            }
        }
        eprintln!("{}: {kept} loaded, {refused} refused", edit.name);
        assert!(
            kept > 0 || case_count() < 64,
            "{}: no save was loaded",
            edit.name
        );
    }
}
