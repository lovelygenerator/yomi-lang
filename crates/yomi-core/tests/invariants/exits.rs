//! Branches of `if` and `match` expressions that leave (`None => return 0`): the same as writing the branches as statements
//! that store the value or leave, also after a save

use super::*;

/// A value in the two forms: an expression whose branches leave, and statements that store it before an expression.
struct Pair {
    short: String,
    before: String,
    long: String,
}

/// Where a value is written.
#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Fn,
    Label,
    Start,
}

struct Gen {
    rng: Rng,
    unit: Unit,
    /// Whether each loop around has a label.
    loops: Vec<bool>,
    names: usize,
    exits: usize,
}

impl Gen {
    fn name(&mut self) -> usize {
        self.names += 1;
        self.names
    }

    fn plain(&mut self) -> String {
        match self.rng.below(4) {
            0 => self.rng.below(9).to_string(),
            1 => "t".into(),
            2 => format!("(t + {})", self.rng.below(5)),
            _ => format!("log.len() * {}", 1 + self.rng.below(3)),
        }
    }

    /// A statement that leaves, and the statements before it in the long form.
    fn exit(&mut self, depth: usize) -> (String, String, String) {
        self.exits += 1;
        let same = |s: String| (s.clone(), String::new(), s);
        if !self.loops.is_empty() && self.rng.chance(2, 3) {
            let word = *self.rng.pick(&["break", "continue"]);
            let labeled: Vec<usize> = (0..self.loops.len()).filter(|&i| self.loops[i]).collect();
            return same(if !labeled.is_empty() && self.rng.chance(1, 2) {
                format!("{word} 'l{}", self.rng.pick(&labeled))
            } else {
                word.into()
            });
        }
        match self.unit {
            Unit::Start => same((*self.rng.pick(&["end", "jump last"])).into()),
            Unit::Label if self.rng.chance(1, 4) => same("end".into()),
            _ => {
                let v = self.value(depth + 1);
                (
                    format!("return {}", v.short),
                    v.before,
                    format!("return {}", v.long),
                )
            }
        }
    }

    /// A branch in the two forms: `arm` for a `match` arm, where the braces can be left out.
    fn branch(&mut self, depth: usize, slot: usize, leaves: bool, arm: bool) -> (String, String) {
        let n = self.name();
        let (lets, head) = if self.rng.chance(1, 3) {
            (format!("let z{n} = t + {n}\nlog.push(z{n})\n"), true)
        } else {
            (String::new(), false)
        };
        let (last, before, then) = if leaves {
            self.exit(depth)
        } else {
            let v = self.value(depth + 1);
            (v.short, v.before, format!("h{slot} = {}", v.long))
        };
        let short = match () {
            () if head || last.contains('\n') || self.rng.chance(1, 4) => {
                format!("{{\n{lets}{last}\n}}")
            }
            () if arm && self.rng.chance(2, 3) => last,
            () => format!("{{ {last} }}"),
        };
        (short, format!("{{\n{lets}{before}{then}\n}}"))
    }

    fn value(&mut self, depth: usize) -> Pair {
        if depth > 3 || self.rng.chance(depth, 4) {
            let e = self.plain();
            return Pair {
                short: e.clone(),
                before: String::new(),
                long: e,
            };
        }
        let slot = self.name();
        let key = format!("(t + {}) % 3", self.rng.below(3));
        // At least one branch gives a value
        let mut leaves = [
            self.rng.chance(1, 2),
            self.rng.chance(1, 2),
            self.rng.chance(1, 2),
        ];
        let kind = self.rng.below(3);
        let count = if kind == 0 { 3 } else { 2 };
        leaves[self.rng.below(count)] = false;
        let b: Vec<(String, String)> = (0..count)
            .map(|i| self.branch(depth, slot, leaves[i], kind != 1))
            .collect();
        let (short, long) = match kind {
            0 => (
                format!(
                    "match {key} {{\n0 => {},\n1 => {},\n_ => {},\n}}",
                    b[0].0, b[1].0, b[2].0
                ),
                format!(
                    "match {key} {{\n0 => {}\n1 => {}\n_ => {}\n}}",
                    b[0].1, b[1].1, b[2].1
                ),
            ),
            1 => (
                format!("if {key} == 0 {} else {}", b[0].0, b[1].0),
                format!("if {key} == 0 {} else {}", b[0].1, b[1].1),
            ),
            _ => (
                format!(
                    "match maybe({key}) {{\nSome(_) => {},\nNone => {},\n}}",
                    b[0].0, b[1].0
                ),
                format!(
                    "match maybe({key}) {{\nSome(_) => {}\nNone => {}\n}}",
                    b[0].1, b[1].1
                ),
            ),
        };
        let (head, tail) = *self.rng.pick(&[
            ("", ""),
            ("t + ", ""),
            ("[t, ", "][1]"),
            ("add(t, ", ")"),
            ("P { a: 1, b: ", " }.b"),
        ]);
        // What is read before the branches keeps the value it had
        let (kept, before) = if head.contains('t') {
            (
                head.replace('t', &format!("k{slot}")),
                format!("let k{slot} = t\n"),
            )
        } else {
            (head.to_string(), String::new())
        };
        Pair {
            short: format!("{head}{short}{tail}"),
            before: format!("{before}let mut h{slot} = 0\n{long}\n"),
            long: format!("{kept}h{slot}{tail}"),
        }
    }

    fn body(&mut self, depth: usize, out: &mut [String; 2]) {
        let both = |out: &mut [String; 2], s: &str| out.iter_mut().for_each(|o| o.push_str(s));
        for _ in 0..2 + self.rng.below(3) {
            match self.rng.below(if depth < 2 { 6 } else { 4 }) {
                0 | 1 => {
                    let v = self.value(0);
                    let n = self.name();
                    out[0].push_str(&format!("let x{n} = {}\n", v.short));
                    out[1].push_str(&format!("{}let x{n} = {}\n", v.before, v.long));
                    both(out, &format!("log.push(x{n})\n"));
                }
                2 => {
                    let v = self.value(0);
                    out[0].push_str(&format!("t += {}\n", v.short));
                    out[1].push_str(&format!("{}t += {}\n", v.before, v.long));
                }
                3 => match self.unit {
                    Unit::Fn if depth == 0 => {
                        let n = self.name();
                        both(out, &format!("defer {{ log.push(1000 + {n}) }}\n"));
                    }
                    Unit::Fn => both(out, "t += 1\n"),
                    _ => both(out, "@ui::say(\"${t} ${log}\")\n"),
                },
                _ => {
                    let labeled = self.rng.chance(1, 2);
                    let at = self.loops.len();
                    let head = if labeled {
                        format!("'l{at}: ")
                    } else {
                        String::new()
                    };
                    both(out, &format!("{head}for i{at} in 0..3 {{\nt += i{at}\n"));
                    self.loops.push(labeled);
                    self.body(depth + 1, out);
                    self.loops.pop();
                    both(out, "}\n");
                }
            }
        }
    }
}

pub(super) fn gen_pair(seed: u64) -> ([String; 2], usize) {
    let mut g = Gen {
        rng: Rng::new(seed),
        unit: Unit::Fn,
        loops: Vec::new(),
        names: 0,
        exits: 0,
    };
    let mut out = [String::new(), String::new()];
    let both = |out: &mut [String; 2], s: &str| out.iter_mut().for_each(|o| o.push_str(s));
    both(
        &mut out,
        "struct P { a: int, b: int }\nsave var log: list<int> = []\n\
         fn maybe(n: int) -> Option<int> {\nif n == 0 { return None }\nreturn Some(n)\n}\n\
         fn add(a: int, b: int) -> int { return a + b }\n\
         fn f(n: int, own: &mut list<int>) -> int {\nlet mut t = n\n",
    );
    let start = out.each_ref().map(String::len);
    g.body(0, &mut out);
    for (o, start) in out.iter_mut().zip(start) {
        let body = o.split_off(start).replace("log.", "own.");
        o.push_str(&body);
    }
    both(
        &mut out,
        "return t\n}\nlabel side(n: int) -> int {\nlet mut t = n\n",
    );
    g.unit = Unit::Label;
    g.body(0, &mut out);
    both(
        &mut out,
        "return t\n}\nlabel start {\nlet mut t = 0\n\
         for i in 0..3 {\nlet a = f(i, &mut log)\nlet b = call side(i)\nt += a + b\n@ui::say(\"${a} ${b} ${log}\")\n}\n",
    );
    g.unit = Unit::Start;
    g.body(0, &mut out);
    both(
        &mut out,
        "@ui::say(\"${t} ${log}\")\njump last\n}\nlabel last {\n@ui::say(\"${log}\")\nend\n}\n",
    );
    (out, g.exits)
}

#[test]
fn branches_that_leave_are_the_same_as_statements() {
    let reg = registry();
    let mut exits = 0;
    for case in 0..case_count() {
        let seed = base_seed() + 0xa000 + case as u64;
        let ([short, long], n) = gen_pair(seed);
        exits += n;
        let (a, b) = (compile_ok(&short, &reg), compile_ok(&long, &reg));
        let (a, b) = (trace_of(&a, &reg, 2_000), trace_of(&b, &reg, 2_000));
        assert_eq!(a, b, "seed={seed}\n{short}\n--- statements\n{long}");
    }
    assert!(exits >= case_count(), "{exits}");
}

#[test]
fn scripts_with_branches_that_leave_continue_identically_after_save_and_restore() {
    let reg = registry();
    for case in 0..case_count() {
        let seed = base_seed() + 0xa000 + case as u64;
        let ([src, _], _) = gen_pair(seed);
        let prog = compile_ok(&src, &reg);
        let what = format!("exits seed={seed}");
        if let Err(p) = catch_unwind(AssertUnwindSafe(|| check_save_restore(&prog, &reg, &what))) {
            eprintln!("--- the script that failed ({what})\n{src}");
            std::panic::resume_unwind(p);
        }
    }
}

#[cfg(feature = "fmt")]
#[test]
fn formatting_branches_that_leave_keeps_the_meaning() {
    let reg = registry();
    let format = |src: &str| {
        let sources = [yomi_core::Source::script("main", src)];
        yomi_core::tools::format::format_source(&sources, "main")
    };
    for case in 0..case_count().div_ceil(5) {
        let seed = base_seed() + 0xa000 + case as u64;
        let ([src, _], _) = gen_pair(seed);
        let once = format(&src).unwrap_or_else(|e| panic!("seed={seed} {e:?}\n{src}"));
        assert_eq!(format(&once).unwrap(), once, "seed={seed}");
        let (a, b) = (compile_ok(&src, &reg), compile_ok(&once, &reg));
        let (a, b) = (trace_of(&a, &reg, 2_000), trace_of(&b, &reg, 2_000));
        assert_eq!(a, b, "seed={seed}\n{src}\n--- formatted\n{once}");
    }
}
