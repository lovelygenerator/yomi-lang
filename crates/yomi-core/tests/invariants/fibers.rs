//! Flows: random scripts with `spawn`, `join`, `join_next`, `cancel`, channels, `select` and `defer`, driven by a host that
//! answers the stop points in a random order. Saving and loading, reloading and going back never change what follows.
//! A script that fails is shown after taking out what is not needed to fail

use super::*;
use yomi_core::tools::explore::{Arrived, ExploreConfig, ExploreHost, Violation, explore_with};
use yomi_core::{FiberId, LoadReport};

/// How many labels can be started, besides `start`. A label only starts the ones after it, so that scripts end.
const LABELS: usize = 4;

struct Gen {
    rng: Rng,
    out: String,
    label: usize,
    names: usize,
    /// The handles in scope (`Fiber<int>`).
    handles: Vec<String>,
    depth: usize,
    /// Whether the statements are in a `spawn { … }` or a label that returns `int`.
    returns: bool,
}

impl Gen {
    fn name(&mut self, prefix: &str) -> String {
        self.names += 1;
        format!("{prefix}{}", self.names)
    }

    fn line(&mut self, s: &str) {
        self.out.push_str(s);
        self.out.push('\n');
    }

    /// The text of a stop point has only what other flows cannot change (loading computes the arguments again). With a
    /// stable ID, it also has the mark that [`edited`] changes.
    fn say(&mut self) -> String {
        let n = self.name("s");
        if self.rng.chance(1, 2) {
            format!("@ui::say(\"旧{n} ${{n}}\") #{n}")
        } else {
            format!("@ui::say(\"{n} ${{n}}\")")
        }
    }

    fn block(&mut self, len: usize) {
        let handles = self.handles.len();
        self.depth += 1;
        for _ in 0..len {
            self.statement();
        }
        self.depth -= 1;
        self.handles.truncate(handles);
    }

    /// `label(arguments)` of a label after this one.
    fn target(&mut self) -> Option<String> {
        let left = LABELS - self.label;
        (left > 0).then(|| {
            let j = self.label + 1 + self.rng.below(left);
            format!("w{j}(n + {}, tx, rx)", self.rng.below(3))
        })
    }

    fn spawn(&mut self) {
        let h = self.name("h");
        if self.rng.chance(1, 4) && self.depth < 3 {
            self.line(&format!("let {h} = spawn {{"));
            let returns = std::mem::replace(&mut self.returns, true);
            let len = 1 + self.rng.below(3);
            self.block(len);
            self.returns = returns;
            self.line(&format!("return n + {}\n}}", self.names));
        } else if let Some(t) = self.target() {
            self.line(&format!("let {h} = spawn {t}"));
        } else {
            return;
        }
        self.handles.push(h);
    }

    fn handle(&mut self) -> Option<String> {
        (!self.handles.is_empty()).then(|| self.rng.pick(&self.handles).clone())
    }

    fn result(&mut self, r: &str) {
        self.line(&format!(
            "match {r} {{\nOk(v) => log.push(\"ok ${{v}}\")\nErr(JoinError::Cancelled) => log.push(\"cancelled\")\nErr(JoinError::Failed(c)) => log.push(c)\n}}"
        ));
    }

    fn select(&mut self) {
        self.line("select {");
        let command = self.rng.chance(2, 3);
        for i in 0..1 + self.rng.below(3) {
            let r = self.name("r");
            let guard = if self.rng.chance(1, 5) {
                " if total % 2 == 0"
            } else {
                ""
            };
            match (self.rng.below(4), self.handle()) {
                (0, _) => {
                    let v = self.name("");
                    self.line(&format!("tx.send({v}){guard} => log.push(\"sent {i}\")"));
                }
                (1, Some(h)) => {
                    self.line(&format!("let {r} = {h}.join(){guard} => {{"));
                    self.result(&r);
                    self.line("}");
                }
                _ => {
                    self.line(&format!("let {r} = rx.recv(){guard} => {{"));
                    self.line(&format!("log.push(\"got ${{{r}.unwrap_or(-1)}}\")"));
                    if self.rng.chance(1, 3) {
                        self.block(1);
                    }
                    self.line("}");
                }
            }
        }
        if command {
            for _ in 0..1 + self.rng.below(2) {
                let r = self.name("r");
                let c = self.names;
                if self.rng.chance(1, 2) {
                    self.line(&format!("let {r} = @game::roll(n + {c}) => total += {r}"));
                } else {
                    let say = format!("@ui::say(\"腕{c} ${{n}}\")");
                    self.line(&format!("{say} => log.push(\"arm {c}\")"));
                }
            }
        } else if self.rng.chance(1, 2) {
            self.line("else => log.push(\"else\")");
        }
        self.line("}");
    }

    fn statement(&mut self) {
        let deep = self.depth > 3;
        match self.rng.below(33) {
            0..=5 => {
                let s = self.say();
                self.line(&s);
            }
            6..=10 => self.spawn(),
            11..=13 => {
                if let Some(h) = self.handle() {
                    let r = self.name("r");
                    self.line(&format!("let {r} = {h}.join()"));
                    self.result(&r);
                }
            }
            14 => {
                if let Some(h) = self.handle() {
                    self.line(&format!("{h}.cancel()"));
                }
            }
            15 | 16 => {
                let v = self.name("");
                self.line(&format!(
                    "if !tx.is_closed() {{\nlog.push(\"${{tx.try_send({v})}}\")\n}}"
                ));
            }
            17 => {
                let v = self.name("");
                self.line(&format!("tx.send({v})"));
            }
            18 => {
                let r = self.name("r");
                self.line(&format!(
                    "let {r} = rx.recv()\nlog.push(\"got ${{{r}.unwrap_or(-1)}}\")"
                ));
            }
            19..=22 if !deep => self.select(),
            23 if self.handles.len() > 1 => {
                let hs = self.name("hs");
                let list = self.handles.join(", ");
                let r = self.name("r");
                self.line(&format!(
                    "let mut {hs} = [{list}]\nwhile let Some({r}) = {hs}.join_next() {{"
                ));
                self.result(&r);
                if self.rng.chance(1, 2) {
                    let s = self.say();
                    self.line(&s);
                }
                self.line("}");
            }
            24 => {
                let d = self.name("d");
                self.line(&format!("defer log.push(\"{d} ${{n}}\")"));
            }
            25 if !deep => {
                let i = self.name("i");
                let times = 1 + self.rng.below(3);
                self.line(&format!("for {i} in 0..{times} {{"));
                let len = 1 + self.rng.below(2);
                self.block(len);
                self.line("}");
            }
            26 if !deep => {
                self.line("if (total + log.len()) % 2 == 0 {");
                let len = 1 + self.rng.below(2);
                self.block(len);
                self.line("}");
            }
            27 => match self.rng.below(4) {
                0 => self.line("tx.close()"),
                1 if self.returns => self.line("total += [1][n + 5]"),
                2 => self.line("if let Some(p) = Fiber::parent() {\np.cancel()\n}"),
                _ => self.line("if let Some(k) = keep {\nk.cancel()\n}"),
            },
            28 => {
                if let Some(t) = self.target() {
                    let r = self.name("r");
                    self.line(&format!("let {r} = call {t}\ntotal += {r}"));
                }
            }
            29 => {
                if let Some(h) = self.handle() {
                    self.line(&format!(
                        "keep = Some({h})\nlog.push(\"${{{h}.is_done()}}\")"
                    ));
                }
            }
            30 => {
                let r = self.name("r");
                self.line(&format!("let {r} = @game::roll(n)\ntotal += {r}"));
            }
            31 => {
                let (x, y) = (self.name("x"), self.name("y"));
                self.line(&format!(
                    "let Pair {{ a as {x}, b as {y} }} = Pair {{ a: n, b: total }}\n@ui::say(\"${{{x}}}\")\ntotal += {y} % 3"
                ));
            }
            _ => {
                let s = self.name("t");
                self.line(&format!(
                    "let {s} = \"${{total}} ${{log.len()}} ${{rx.len()}}\"\n@ui::say({s})"
                ));
            }
        }
    }
}

pub(super) fn gen_script(seed: u64) -> String {
    let mut g = Gen {
        rng: Rng::new(seed),
        out: String::new(),
        label: 0,
        names: 0,
        handles: Vec::new(),
        depth: 0,
        returns: true,
    };
    g.line("struct Pair { a: int, b: int }\nsave var total: int = 0\nsave var log: list<str> = []\nsave var keep: Option<Fiber<int>> = None");
    for i in 1..=LABELS {
        g.label = i;
        g.line(&format!(
            "label w{i}(n: int, tx: Sender<int>, rx: Receiver<int>) -> int {{"
        ));
        let len = 2 + g.rng.below(4);
        g.block(len);
        g.line(&format!("return n + {i}\n}}"));
    }
    g.label = 0;
    g.returns = false;
    let capacity = *g.rng.pick(&["", "", "1", "2"]);
    g.line(&format!(
        "label start {{\nlet n = 0\nlet (tx, rx): (Sender<int>, Receiver<int>) = channel({capacity})"
    ));
    g.spawn();
    g.spawn();
    let len = 5 + g.rng.below(6);
    g.block(len);
    g.line("@ui::say(\"終わり\")\n}");
    g.out
}

/// The script with other lines, another variable and label, and other texts where a stop point has a stable ID.
pub(super) fn edited(src: &str) -> String {
    let src = src
        .replace("\"旧s", "\"新s")
        .replace("-> int {\n", "-> int {\n// 足した行\n\n");
    format!("save var added: int = 7\nlabel first {{\n足した行\n}}\n{src}")
}

/// What the host does at a step, decided by the seed and what waits.
enum Act {
    Resume(Vec<(FiberId, Value)>),
    Cancel(FiberId),
}

fn act(rng: &mut Rng, reg: &Registry, vm: &Vm<'_>) -> Act {
    let mut waiting = vm.waiting();
    let mut answers = Vec::new();
    loop {
        let y = waiting.remove(rng.below(waiting.len()));
        let Yield::Stop { fiber, .. } = &y else {
            unreachable!()
        };
        if answers.is_empty() && *fiber != FiberId::MAIN && rng.chance(1, 15) {
            return Act::Cancel(*fiber);
        }
        answers.push((*fiber, answer(reg, &y)));
        if waiting.is_empty() || rng.chance(3, 4) {
            return Act::Resume(answers);
        }
    }
}

fn apply(vm: &mut Vm<'_>, act: &Act) {
    match act {
        Act::Resume(answers) => {
            for (f, v) in answers {
                vm.resume_fiber(*f, Input::Return(v.clone())).unwrap();
            }
        }
        Act::Cancel(f) => {
            vm.cancel_fiber(*f).unwrap();
        }
    }
}

/// Drives two VMs with the same answers. `replace` changes the second one at stop points, and `same` compares them after
/// every step. Gives the last step and the number of stop points.
pub(super) fn lockstep<'a>(
    prog: &'a Program,
    reg: &'a Registry,
    seed: u64,
    mut replace: impl FnMut(&mut Rng, Vm<'a>) -> Vm<'a>,
    same: impl Fn(&Step, &Vm<'a>, &Step, &Vm<'a>),
) -> (Step, usize) {
    let mut host = Rng::new(seed ^ 0x5EED);
    let mut when = Rng::new(seed ^ 0xF1BE);
    let mut a = Vm::new(prog, reg, config()).unwrap();
    let mut b = Vm::new(prog, reg, config()).unwrap();
    for stops in 0.. {
        let (x, y) = (step(&mut a), step(&mut b));
        same(&x, &a, &y, &b);
        if !matches!(x, Ok(Yield::Stop { .. })) || stops == 200 {
            return (x, stops);
        }
        if when.chance(1, 2) {
            b = replace(&mut when, b);
            same(&x, &a, &x, &b);
        }
        let next = act(&mut host, reg, &a);
        apply(&mut a, &next);
        apply(&mut b, &next);
    }
    unreachable!()
}

pub(super) fn all_resolved(report: &LoadReport) {
    assert!(
        matches!(report.resolved_by, ResolvedBy::Id | ResolvedBy::Hash)
            && report.fibers.iter().all(|(_, l)| matches!(
                l,
                yomi_core::FiberLoad::Resolved(ResolvedBy::Id | ResolvedBy::Hash)
            )),
        "{report:?}"
    );
}

fn same_state(x: &Step, a: &Vm<'_>, y: &Step, b: &Vm<'_>) {
    assert_eq!(x, y);
    assert_eq!(a.waiting(), b.waiting());
    for f in a.fibers() {
        assert_eq!(a.stop_key_of(f).ok(), b.stop_key_of(f).ok(), "{f:?}");
    }
    assert_eq!(a.fibers(), b.fibers());
    assert_eq!(a.variables(), b.variables());
    assert_eq!(a.history(), b.history());
    if a.is_stopped() {
        assert_eq!(a.save().unwrap(), b.save().unwrap(), "the bytes of saves");
    }
}

/// The start of the message, without numbers, with which `check` fails. `None` when it passes or the script does not compile.
pub(super) fn failure(check: &dyn Fn(u64, &str, &Program), seed: u64, src: &str) -> Option<String> {
    let prog = compile(src, "main", &registry()).ok()?;
    let e = catch_unwind(AssertUnwindSafe(|| check(seed, src, &prog))).err()?;
    let text = e.downcast_ref::<String>().map_or("", |s| s);
    let letters = text.chars().filter(|c| !c.is_ascii_digit());
    Some(letters.take(75).collect())
}

/// Takes out lines and blocks (or only the braces of a block) as long as the script still fails in the same way.
pub(super) fn shrink(check: &dyn Fn(u64, &str, &Program), seed: u64, src: &str) -> String {
    // Each try that fails would show its panic
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let how = failure(check, seed, src);
    let mut lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let mut depth = 0;
        let len = lines[i..].iter().position(|l| {
            depth += l.matches('{').count() as i64 - l.matches('}').count() as i64;
            depth <= 0
        });
        let end = i + len.unwrap_or(0);
        let without = [&lines[..i], &lines[end + 1..]].concat();
        let opened = [
            &lines[..i],
            &lines[(i + 1).min(end)..end],
            &lines[end + 1..],
        ]
        .concat();
        match [without, opened]
            .into_iter()
            .find(|l| failure(check, seed, &l.join("\n")) == how)
        {
            // What was before may not be needed any more
            Some(shorter) => (lines, i) = (shorter, 0),
            None => i += 1,
        }
    }
    std::panic::set_hook(hook);
    lines.join("\n")
}

/// Runs `check` for every case, showing the script of a case that fails.
fn each_case(check: impl Fn(u64, &str, &Program)) {
    each_case_of(case_count(), check);
}

fn each_case_of(cases: usize, check: impl Fn(u64, &str, &Program)) {
    for case in 0..cases {
        let seed = base_seed() + 0xF000 + case as u64;
        let src = gen_script(seed);
        let prog = compile_ok(&src, &registry());
        if let Err(p) = catch_unwind(AssertUnwindSafe(|| check(seed, &src, &prog))) {
            let small = shrink(&check, seed, &src);
            eprintln!("--- 失敗した台本（seed={seed}、縮めたもの）\n{small}");
            std::panic::resume_unwind(p);
        }
    }
}

#[test]
fn generated_flows_reach_the_end_and_use_every_way_to_wait() {
    let reg = registry();
    let (mut ended, mut stops) = (0, 0);
    let mut waits = [0; 6];
    let words = [
        "join()",
        "join_next()",
        "recv()",
        "select {",
        ".cancel()",
        "defer ",
    ];
    for case in 0..case_count() {
        let seed = base_seed() + 0xF000 + case as u64;
        let src = gen_script(seed);
        let prog = compile_ok(&src, &reg);
        let (last, n) = lockstep(&prog, &reg, seed, |_, b| b, same_state);
        ended += last.is_ok() as usize;
        stops += n;
        for (w, word) in waits.iter_mut().zip(words) {
            *w += src.contains(word) as usize;
        }
    }
    let n = case_count();
    assert!(ended * 2 >= n && stops >= n * 4, "{ended} {stops} / {n}");
    assert!(waits.iter().all(|w| w * 20 >= n), "{waits:?} / {n}");
}

#[test]
fn flows_continue_identically_after_save_and_load() {
    let reg = registry();
    each_case(|seed, _, prog| {
        let load = |_: &mut Rng, b: Vm<'_>| {
            let cfg = config().persistent_data(b.save_persistent().unwrap());
            let (vm, report) = Vm::load(prog, &reg, cfg, &b.save().unwrap()).unwrap();
            all_resolved(&report);
            vm
        };
        let _ = lockstep(prog, &reg, seed, load, same_state);
    });
}

#[test]
fn flows_continue_identically_after_reload_and_after_going_back() {
    let reg = registry();
    each_case(|seed, _, prog| {
        let _ = lockstep(
            prog,
            &reg,
            seed,
            |rng, mut b| {
                if rng.chance(1, 2) {
                    let (vm, report) = Vm::reload(&b, prog).unwrap();
                    all_resolved(&report);
                    return vm;
                }
                // Go on for some steps, and back
                let snap = b.snapshot().unwrap();
                for _ in 0..1 + rng.below(6) {
                    let next = act(rng, &reg, &b);
                    apply(&mut b, &next);
                    if !matches!(step(&mut b), Ok(Yield::Stop { .. })) {
                        break;
                    }
                }
                b.restore(&snap).unwrap();
                b
            },
            same_state,
        );
    });
}

#[test]
fn flows_continue_identically_after_reload_to_an_edited_script() {
    let reg = registry();
    each_case(|seed, src, prog| {
        let new = compile_ok(&edited(src), &reg);
        let mut is_new = false;
        // The texts and the added variable differ
        let plain = |v: &dyn std::fmt::Debug| format!("{v:?}").replace("新s", "旧s");
        let swap = |_: &mut Rng, b| {
            is_new = !is_new;
            let (vm, report) = Vm::reload(&b, if is_new { &new } else { prog }).unwrap();
            all_resolved(&report);
            vm
        };
        let _ = lockstep(prog, &reg, seed, swap, |x, a, y, b| {
            assert_eq!(plain(x), plain(y));
            assert_eq!(plain(&a.waiting()), plain(&b.waiting()));
            assert_eq!(a.fibers(), b.fibers());
            for f in a.fibers() {
                assert_eq!(a.is_read_of(f).ok(), b.is_read_of(f).ok(), "{f:?}");
            }
            let mut vars = b.variables();
            vars.retain(|v| v.name != "added");
            assert_eq!(a.variables(), vars);
        });
    });
}

/// What the exploration and a run have in common at a stop: the variables of the module and what waits (the numbers of
/// fibers and channels are not part of a state).
fn seen_at(vm: &Vm<'_>) -> String {
    let mut vars = vm.variables();
    vars.retain(|v| !v.local && v.name != "keep");
    let mut waiting: Vec<String> = vm
        .waiting()
        .iter()
        .map(|y| match y {
            Yield::Stop { command, args, .. } => format!("{command:?} {args:?}"),
            y => format!("{y:?}"),
        })
        .collect();
    waiting.sort();
    format!("{vars:?} {waiting:?}")
}

struct Explored<'a> {
    reg: &'a Registry,
    seen: std::collections::HashSet<String>,
}

impl ExploreHost for Explored<'_> {
    fn answers(&mut self, stop: &Yield) -> Option<Vec<Value>> {
        Some(vec![answer(self.reg, stop)])
    }

    fn inspect(&mut self, vm: &Vm<'_>, _: Arrived) -> Option<Violation> {
        self.seen.insert(seen_at(vm));
        None
    }
}

#[test]
fn exploring_flows_meets_every_state_that_a_run_comes_to() {
    let reg = registry();
    let whole = std::cell::Cell::new(0);
    let cases = case_count().div_ceil(10);
    each_case_of(cases, |seed, _, prog| {
        let mut host = Explored {
            reg: &reg,
            seen: Default::default(),
        };
        let mut cfg = ExploreConfig::default();
        cfg.vm = config();
        cfg.max_states = 1_000;
        let report = explore_with(prog, &reg, &cfg, &mut host).unwrap();
        if report.truncated {
            return;
        }
        whole.set(whole.get() + 1);
        let mut rng = Rng::new(seed);
        for _ in 0..4 {
            let mut vm = Vm::new(prog, &reg, config()).unwrap();
            while let Ok(Yield::Stop { .. }) = step(&mut vm) {
                // The exploration does not go on from an error, even one of a fiber
                if !vm.failed_fibers().is_empty() {
                    break;
                }
                let at = seen_at(&vm);
                assert!(host.seen.contains(&at), "探索が着いていない: {at}");
                let waiting = vm.waiting();
                let y = rng.pick(&waiting);
                let Yield::Stop { fiber, .. } = y else {
                    unreachable!()
                };
                vm.resume_fiber(*fiber, Input::Return(answer(&reg, y)))
                    .unwrap();
            }
        }
    });
    assert!(whole.get() * 4 >= cases, "{} / {}", whole.get(), cases);
}
