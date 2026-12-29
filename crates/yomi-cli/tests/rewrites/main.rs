//! `yomi fmt` and `yomi fix` on the scripts of this repository, laid out in other ways and with the mistakes `yomi fix`
//! corrects put into them. A script that compiles must be formatted, and must do the same afterwards; the fixes must end,
//! keep the comments, and not break a script.
//!
//! `YOMI_INVARIANT_CASES` is the number of edited scripts per test, `YOMI_INVARIANT_SEED` the seed of the first one. A
//! failure prints its seed (run it alone with `YOMI_INVARIANT_CASES=1`) and the script, cut down to what still fails.

mod check;
mod corpus;
mod edits;
#[path = "../../../yomi-core/tests/common/rng.rs"]
#[allow(dead_code)]
mod rng;
mod tokens;

use std::any::Any;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

use check::Checker;
use corpus::Sample;
use rng::{Rng, base_seed_or, case_count_or};

/// The number of failures cut down and shown.
const SHOWN: usize = 5;
/// The longest script that is edited (in bytes), so that a case stays quick.
const EDITED_BYTES: usize = 6000;

type Outcome = Result<(), String>;

/// The scripts to edit: core language files that compile alone.
static EDITED: LazyLock<Vec<Sample>> = LazyLock::new(|| {
    let checker = Checker::new();
    let mut all = corpus::all();
    all.retain(|s| !s.script && s.text.len() < EDITED_BYTES && checker.compiles(s));
    assert!(all.len() > 100, "only {} scripts to edit", all.len());
    all
});

/// The result of `f`, with a panic as a failure.
fn caught(f: impl FnOnce() -> Outcome) -> Outcome {
    let text = |e: Box<dyn Any + Send>| match e.downcast::<String>() {
        Ok(s) => *s,
        Err(e) => e.downcast_ref::<&str>().unwrap_or(&"").to_string(),
    };
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|e| Err(format!("panic: {}", text(e))))
}

/// Runs `case` for each of `0..n` on all the processors, and fails with the first failures.
fn for_each(n: usize, case: impl Fn(&Checker, usize) -> Outcome + Sync) {
    let next = AtomicUsize::new(0);
    let found: Mutex<BTreeMap<usize, String>> = Mutex::default();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                let checker = Checker::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n || found.lock().unwrap().len() >= SHOWN {
                        break;
                    }
                    if let Err(e) = case(&checker, i) {
                        found.lock().unwrap().insert(i, e);
                    }
                }
            });
        }
    });
    let found = found.into_inner().unwrap();
    let shown: Vec<String> = found.into_values().collect();
    assert!(shown.is_empty(), "{}", shown.join("\n\n"));
}

/// The first line of a failure, without its details: what stays the same while the script is cut down.
fn kind(failure: &str) -> &str {
    let line = failure.lines().next().unwrap_or_default();
    line.split(" [").next().unwrap_or(line)
}

/// `text` with the lines, then the characters, that are not needed for `fails` taken out.
fn shrink(text: &str, fails: impl Fn(&str) -> bool) -> String {
    let mut parts: Vec<String> = text.split_inclusive('\n').map(String::from).collect();
    for by_char in [false, true] {
        if by_char {
            if parts.concat().len() > 1000 {
                break;
            }
            parts = parts.concat().chars().map(String::from).collect();
        }
        let mut size = parts.len().div_ceil(2);
        while size > 0 {
            let mut at = 0;
            while at < parts.len() {
                let mut less = parts.clone();
                less.drain(at..(at + size).min(parts.len()));
                if fails(&less.concat()) {
                    parts = less;
                } else {
                    at += size;
                }
            }
            size /= 2;
        }
    }
    parts.concat()
}

/// Runs `check` on the script; its failure comes with the script cut down.
fn checked(what: &str, s: &Sample, check: impl Fn(&Sample) -> Outcome) -> Outcome {
    let Err(e) = caught(|| check(s)) else {
        return Ok(());
    };
    let small = shrink(&s.text, |t| {
        let less = caught(|| check(&s.with(t.to_string())));
        less.is_err_and(|less| kind(&less) == kind(&e))
    });
    Err(format!(
        "{e}\n--- {what}, from {}, cut down:\n{small}",
        s.name
    ))
}

/// Another layout of the script: up to `n` edits, each of which leaves it compiling. With the names of the edits.
fn laid_out(rng: &mut Rng, checker: &Checker, s: &Sample, n: usize) -> (Sample, Vec<&'static str>) {
    let mut out = s.clone();
    let mut names = Vec::new();
    for _ in 0..n {
        let (name, edit) = rng.pick(edits::LAYOUTS);
        let Some(next) = edit(rng, &out.text).map(|t| out.with(t)) else {
            continue;
        };
        if checker.compiles(&next) {
            out = next;
            names.push(*name);
        }
    }
    (out, names)
}

#[test]
fn the_scripts_of_the_repository_are_formatted() {
    let all = corpus::all();
    for_each(all.len(), |c, i| {
        checked("as written", &all[i], |s| c.formats(s))
    });
}

#[test]
fn scripts_laid_out_in_other_ways_are_formatted() {
    let first = base_seed_or(0x5eed_0001);
    for_each(case_count_or(300), |c, i| {
        let seed = first + i as u64;
        let mut rng = Rng::new(seed);
        let base = rng.pick(&EDITED);
        let n = 1 + rng.below(3);
        let (s, names) = laid_out(&mut rng, c, base, n);
        let what = format!("seed={seed} {names:?}");
        checked(
            &what,
            &s,
            |s| {
                if c.compiles(s) { c.formats(s) } else { Ok(()) }
            },
        )?;
        if names == ["spaces"] {
            c.same_format(&s, base)
                .map_err(|e| format!("{e}\n--- {what}, from {}", s.name))?;
        }
        Ok(())
    });
}

// @spec: cli-fmt.format-source-with
#[test]
fn mistakes_are_fixed() {
    let first = base_seed_or(0x5eed_0002);
    for_each(case_count_or(300), |c, i| {
        let seed = first + i as u64;
        let mut rng = Rng::new(seed);
        let base = rng.pick(&EDITED);
        let n = rng.below(2);
        let (base, mut names) = laid_out(&mut rng, c, base, n);
        let mut s = base.clone();
        let mut same = true;
        for _ in 0..1 + rng.below(3) {
            let m = rng.pick(edits::MISTAKES);
            if let Some(text) = (m.edit)(&mut rng, &s.text) {
                s = s.with(text);
                names.push(m.name);
                same &= m.undone;
            }
        }
        let what = format!("seed={seed} {names:?}");
        checked(&what, &s, |s| c.fixes(s))?;
        if same {
            c.fixed_does_as(&s, &base)
                .map_err(|e| format!("{e}\n--- {what}, from {}:\n{}", s.name, s.text))?;
        }
        Ok(())
    });
}
