//! Label values: calling a label held in a variable, a `struct`, a `list` or a `map` is the same as choosing it with `match`,
//! also after a save

use super::*;

/// The same script in the two forms: with label values, and with numbers and `match`.
struct Pair {
    values: String,
    numbers: String,
}

impl Pair {
    fn both(&mut self, s: &str) {
        self.each(s, s);
    }

    fn each(&mut self, values: &str, numbers: &str) {
        self.values.push_str(values);
        self.numbers.push_str(numbers);
    }

    /// `label` where a value is written: its name, or its number.
    fn put(&mut self, before: &str, label: usize, after: &str) {
        self.each(
            &format!("{before}t{label}{after}"),
            &format!("{before}{label}{after}"),
        );
    }

    /// `call` or `spawn` of the label in the place `at`.
    fn go(&mut self, before: &str, at: &str, arg: &str, after: &str) {
        self.each(
            &format!("{before} {at}({arg}){after}"),
            &format!("{before} pick({at}, {arg}){after}"),
        );
    }
}

/// Where label values are held.
const PLACES: [&str; 5] = [
    "next",
    "npcs[i % 3].talk",
    "table[\"b\"]",
    "bag.0",
    "mine[i % 2]",
];

pub(super) fn gen_pair(rng: &mut Rng) -> (String, String) {
    let mut p = Pair {
        values: "type Talk = label(int) -> int\n".into(),
        numbers: "type Talk = int\n".into(),
    };
    let labels = 2 + rng.below(3);
    p.both("struct Npc { name: str, talk: Talk }\nsave var left: int = 12\nsave var log: list<int> = []\n");
    p.put("save var next: Talk = ", rng.below(labels), "\n");
    p.put("save var bag: (Talk, int) = (", rng.below(labels), ", 1)\n");
    p.both("save var npcs: list<Npc> = [");
    for i in 0..3 {
        p.put(
            &format!("Npc {{ name: \"n{i}\", talk: "),
            rng.below(labels),
            " }, ",
        );
    }
    p.put(
        "]\nsave var table: map<str, Talk> = map { \"a\": ",
        rng.below(labels),
        "",
    );
    p.put(", \"b\": ", rng.below(labels), " }\n");
    // The form with numbers
    p.numbers
        .push_str("label pick(which: int, x: int) -> int {\nmatch which {\n");
    for i in 0..labels {
        p.numbers
            .push_str(&format!("{i} => {{ return call t{i}(x) }}\n"));
    }
    p.numbers.push_str("_ => { return -1 }\n}\n}\n");
    for i in 0..labels {
        p.both(&format!(
            "label t{i}(x: int) -> int {{\n@ui::say(\"t{i} ${{x}}\")\n"
        ));
        for n in 0..rng.below(3) {
            match rng.below(4) {
                0 => {
                    let at = *rng.pick(&["next", "table[\"a\"]", "npcs[0].talk"]);
                    p.both("if left > 0 {\nleft -= 1\n");
                    p.go("let r = call", at, "x + 1", "\nlog.push(r)\n}\n");
                }
                1 => p.put("next = ", rng.below(labels), "\n"),
                2 => p.put(
                    &format!("npcs[{}].talk = ", rng.below(3)),
                    rng.below(labels),
                    "\n",
                ),
                _ => p.both(&format!("@ui::say(\"t{i} の途中 ${{x * {n}}}\")\n")),
            }
        }
        p.both(&format!("return x + {}\n}}\n", rng.range(1, 9)));
    }
    p.both("label start {\nlet mut x = 0\nlet mut i = 0\n");
    p.put("let mut mine: list<Talk> = [", rng.below(labels), "");
    p.put(", ", rng.below(labels), "]\n");
    p.both("loop {\nif i == 4 {\nbreak\n}\n");
    for n in 0..3 + rng.below(4) {
        let at = *rng.pick(&PLACES);
        match rng.below(7) {
            0..=2 => {
                p.go("x = call", at, "x", "\n");
                p.both("@ui::say(\"x は ${x} ${left} ${log}\")\n");
            }
            3 => p.put("mine[i % 2] = ", rng.below(labels), "\n"),
            4 => p.both("next = mine[(i + 1) % 2]\nbag.0 = npcs[i % 3].talk\n"),
            5 => {
                p.both(&format!("let o{n} = if x % 2 == 0 {{ Some({at}) }} else {{ None }}\nif let Some(talk) = o{n} {{\n"));
                p.go("x = call", "talk", "x", "\n}\n");
            }
            _ => {
                p.go(&format!("let f{n} = spawn"), at, "x", "\n");
                p.both(&format!(
                    "@ui::say(\"待つ前\")\nlet r{n} = join f{n}\n@ui::say(\"${{r{n}}}\")\n"
                ));
            }
        }
    }
    p.both("i += 1\n}\n@ui::say(\"${x} ${log}\")\nend\n}\n");
    (p.values, p.numbers)
}

#[test]
fn calling_a_label_value_gives_the_same_as_choosing_with_match() {
    let reg = registry();
    let (mut spawned, mut nested) = (0, 0);
    for case in 0..case_count() {
        let seed = base_seed() + 0x8000 + case as u64;
        let (values, numbers) = gen_pair(&mut Rng::new(seed));
        let (a, b) = (compile_ok(&values, &reg), compile_ok(&numbers, &reg));
        let (a, b) = (trace_of(&a, &reg, 2_000), trace_of(&b, &reg, 2_000));
        assert_eq!(a, b, "seed={seed}\n{values}\n--- 番号の形\n{numbers}");
        assert_eq!(a.last(), Some(&Ok(Yield::End)), "seed={seed}\n{values}");
        spawned += values.contains("spawn") as usize;
        nested += values.contains("let r = call") as usize;
    }
    let n = case_count();
    assert!(
        spawned * 5 >= n && nested * 5 >= n,
        "{spawned} {nested} / {n}"
    );
}

#[test]
fn scripts_with_label_values_continue_identically_after_save_and_restore() {
    let reg = registry();
    for case in 0..case_count() {
        let seed = base_seed() + 0x8000 + case as u64;
        let (src, _) = gen_pair(&mut Rng::new(seed));
        let prog = compile_ok(&src, &reg);
        let what = format!("label values seed={seed}");
        if let Err(p) = catch_unwind(AssertUnwindSafe(|| check_save_restore(&prog, &reg, &what))) {
            eprintln!("--- 失敗した台本（{what}）\n{src}");
            std::panic::resume_unwind(p);
        }
    }
}
