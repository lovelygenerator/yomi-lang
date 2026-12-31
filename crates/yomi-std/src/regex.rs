//! The `regex` package: matching, extracting, replacing and splitting with regular expressions (query commands only;
//! `spec/packages/regex.md`).
//!
//! Patterns use the syntax of the `regex` crate. It has no backreferences or lookaround, so matching takes time
//! proportional to the length of the text, even for patterns written by users or AI agents. Compiled patterns are kept in
//! a small per-thread cache; the cache does not change results.

use crate::prelude::*;

use ::regex::{Regex, RegexBuilder};
use core::ops::Range;
use regex_automata::hybrid::dfa::{Cache, DFA};
use regex_automata::{Anchored, Input, MatchKind};
use yomi_core::{CommandError, Ctx, Package, PackageReg, Value, YomiMap};

/// The longest pattern (bytes).
const MAX_PATTERN: usize = 1024;
/// The limit on the size of a compiled pattern (bytes).
const MAX_COMPILED: usize = 1 << 20;
/// How many compiled patterns are kept (per thread with `std`).
const CACHE: usize = 32;

/// The `regex` package.
pub struct RegexPkg;

impl Package for RegexPkg {
    const NAME: &'static str = "regex";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query(
            "regex::is_match",
            |ctx: &Ctx<RegexPkg>, s: String, pattern: String| {
                with(ctx, "regex::is_match", &pattern, &s, |re| re.is_match(&s))
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query(
            "regex::find",
            |ctx: &Ctx<RegexPkg>, s: String, pattern: String| {
                with(ctx, "regex::find", &pattern, &s, |re| {
                    re.find(&s).map(|m| m.as_str().to_string())
                })
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query(
            "regex::find_all",
            |ctx: &Ctx<RegexPkg>, s: String, pattern: String| {
                let found = with(ctx, "regex::find_all", &pattern, &s, |re| {
                    matches(ctx, re, &pattern, &s, usize::MAX)
                })??;
                Ok::<_, CommandError>(
                    found
                        .into_iter()
                        .map(|m| s[m].to_string())
                        .collect::<Vec<String>>(),
                )
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query(
            "regex::captures",
            |ctx: &Ctx<RegexPkg>, s: String, pattern: String| {
                with(ctx, "regex::captures", &pattern, &s, |re| {
                    re.captures(&s).map(|c| {
                        c.iter()
                            .map(|g| g.map(|m| m.as_str().to_string()))
                            .collect::<Vec<Option<String>>>()
                    })
                })
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query(
            "regex::named",
            |ctx: &Ctx<RegexPkg>, s: String, pattern: String| {
                with(ctx, "regex::named", &pattern, &s, |re| {
                    re.captures(&s).map(|c| {
                        YomiMap(
                            re.capture_names()
                                .flatten()
                                .filter_map(|name| {
                                    c.name(name)
                                        .map(|m| (name.to_string(), m.as_str().to_string()))
                                })
                                .collect(),
                        )
                    })
                })
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query(
            "regex::replace",
            |ctx: &Ctx<RegexPkg>, s: String, pattern: String, to: String, limit: i64| {
                if limit < 0 {
                    return Err(CommandError::with_code(
                        "regex.negative_limit",
                        [("limit", limit.into())],
                    ));
                }
                let limit = limit as usize;
                with(ctx, "regex::replace", &pattern, &s, |re| {
                    let most = if limit == 0 { usize::MAX } else { limit };
                    matches(ctx, re, &pattern, &s, most)?;
                    Ok(re.replacen(&s, limit, to.as_str()).into_owned())
                })?
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern", "to", "limit"])
        .defaults(&[("limit", Value::Int(0))]);
        reg.query(
            "regex::split",
            |ctx: &Ctx<RegexPkg>, s: String, pattern: String| {
                let found = with(ctx, "regex::split", &pattern, &s, |re| {
                    matches(ctx, re, &pattern, &s, usize::MAX)
                })??;
                let mut parts = Vec::with_capacity(found.len() + 1);
                let mut at = 0;
                for m in found {
                    parts.push(s[at..m.start].to_string());
                    at = m.end;
                }
                parts.push(s[at..].to_string());
                Ok::<_, CommandError>(parts)
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query("regex::escape", |_: &Ctx<RegexPkg>, s: String| {
            ::regex::escape(&s)
        })
        .charge_by_size()
        .param_names(&["s"]);
    }
}

// Recently used patterns, the most recent last. Per thread with `std`. Without it there is no thread-local storage, so
// the list is shared behind a spin lock that is only tried: if it is busy, the pattern is compiled for that use only.
#[cfg(feature = "std")]
std::thread_local! {
    static COMPILED: core::cell::RefCell<Vec<(String, Regex)>> = const { core::cell::RefCell::new(Vec::new()) };
}
#[cfg(not(feature = "std"))]
static COMPILED: spin::mutex::SpinMutex<Vec<(String, Regex)>> =
    spin::mutex::SpinMutex::new(Vec::new());

/// Calls `f` with the compiled `pattern`.
fn with<T>(
    ctx: &Ctx<RegexPkg>,
    command: &'static str,
    pattern: &str,
    s: &str,
    f: impl FnOnce(&Regex) -> T,
) -> Result<T, CommandError> {
    let states = compile_cost(pattern);
    ctx.charge(states + s.len() as u64 * states / STEPS)?;
    #[cfg(feature = "std")]
    let re = COMPILED.with_borrow_mut(|cache| cached(cache, command, pattern))?;
    #[cfg(not(feature = "std"))]
    let re = match COMPILED.try_lock() {
        Some(mut cache) => cached(&mut cache, command, pattern)?,
        None => compile(command, pattern)?,
    };
    Ok(f(&re))
}

/// How many states the search goes through for one unit of cost, when it cannot do a byte in one step.
const STEPS: u64 = 4096;

/// The first `most` matches in `s`. To find one, the search may read far past its end (`a+b|a` reads all the `a` left, for
/// each `a`), so the bytes read are added to the cost.
fn matches(
    ctx: &Ctx<RegexPkg>,
    re: &Regex,
    pattern: &str,
    s: &str,
    most: usize,
) -> Result<Vec<Range<usize>>, CommandError> {
    let states = compile_cost(pattern);
    let mut found = Vec::new();
    let mut reads = None;
    let (mut at, mut units) = (0, 0);
    for m in re.find_iter(s).take(most) {
        let reads = match &mut reads {
            Some(r) => r,
            None => {
                ctx.charge(states)?;
                reads.insert(Reads::new(pattern))
            }
        };
        reads.count(s, at, m.start(), |bytes| {
            // In units of 1/STEPS
            units += bytes as u64 * (states + STEPS / 16);
            ctx.charge(units / STEPS)?;
            units %= STEPS;
            Ok(())
        })?;
        at = m.end();
        found.push(m.range());
    }
    Ok(found)
}

/// Counts the bytes that a search reads: until no way to match, or to match better, is left.
struct Reads {
    dfa: Option<(DFA, Cache)>,
    /// `dfa` is for the pattern without its word boundaries, which it cannot test next to a character that is not ASCII.
    /// Each start is then followed until no way to match is left, which reads at least as much as the search.
    relaxed: bool,
}

impl Reads {
    fn new(pattern: &str) -> Self {
        let any = without_boundaries(pattern);
        let relaxed = any != pattern;
        let kind = if relaxed {
            MatchKind::All
        } else {
            MatchKind::LeftmostFirst
        };
        let config = DFA::config()
            .match_kind(kind)
            .skip_cache_capacity_check(true);
        let dfa = DFA::builder().configure(config).build(&any).ok();
        let dfa = dfa.map(|dfa| {
            let cache = dfa.create_cache();
            (dfa, cache)
        });
        Self { dfa, relaxed }
    }

    /// Gives `charge` the bytes read by the search from `at` that found a match at `start`.
    fn count(
        &mut self,
        s: &str,
        at: usize,
        start: usize,
        mut charge: impl FnMut(usize) -> Result<(), CommandError>,
    ) -> Result<(), CommandError> {
        if !self.relaxed {
            return charge(self.walk(s, at, Anchored::No));
        }
        let starts = s[at..].char_indices().map(|(i, _)| at + i);
        for i in starts.take_while(|&i| i <= start) {
            charge(self.walk(s, i, Anchored::Yes))?;
        }
        Ok(())
    }

    fn walk(&mut self, s: &str, at: usize, anchored: Anchored) -> usize {
        let left = s.len() - at;
        let Some((dfa, cache)) = &mut self.dfa else {
            return left;
        };
        let input = Input::new(s).range(at..).anchored(anchored);
        let Ok(mut state) = dfa.start_state_forward(cache, &input) else {
            return left;
        };
        for (i, b) in s.as_bytes()[at..].iter().enumerate() {
            match dfa.next_state(cache, state, *b) {
                Ok(next) if next.is_dead() => return i + 1,
                Ok(next) if !next.is_quit() => state = next,
                _ => return left,
            }
        }
        left
    }
}

/// `pattern` with `(?:)`, which matches anywhere, for each word boundary (`\b`, `\B`, `\b{start}`, `\<`…).
fn without_boundaries(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(i) = rest.find('\\') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let named = ["{start}", "{end}", "{start-half}", "{end-half}"];
        let len = match rest.as_bytes().get(1) {
            Some(b'b') => {
                let name = named.iter().find(|n| rest[2..].starts_with(**n));
                Some(2 + name.map_or(0, |n| n.len()))
            }
            Some(b'B' | b'<' | b'>') => Some(2),
            _ => None,
        };
        let taken = match len {
            Some(n) => {
                out.push_str("(?:)");
                n
            }
            None => {
                let n = 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
                out.push_str(&rest[..n]);
                n
            }
        };
        rest = &rest[taken..];
    }
    out + rest
}

/// The cost of compiling `pattern`, a rough count of the states it is made into. It is added to each call, because whether
/// the pattern is in the cache depends on what else the thread has run.
fn compile_cost(pattern: &str) -> u64 {
    const MOST: u64 = 5000;
    let mut states = 64 + 4 * pattern.len() as u64;
    let mut times = 1u64;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('w' | 'W' | 'b' | 'B' | 'p' | 'P') => states += 400,
                Some('d' | 'D' | 's' | 'S') => states += 100,
                _ => {}
            },
            '.' => states += 40,
            // The greatest count of `{n}`, `{n,}` or `{n,m}`
            '{' => {
                let counts = chars.as_str().split('}').next().unwrap_or("");
                let most = counts
                    .split(',')
                    .filter_map(|n| n.trim().parse().ok())
                    .max();
                times = times.saturating_mul(most.unwrap_or(1).max(1));
            }
            _ => {}
        }
    }
    states.saturating_mul(times).min(MOST)
}

/// The compiled `pattern` from `cache`, compiling and keeping it if it is not there.
fn cached(
    cache: &mut Vec<(String, Regex)>,
    command: &'static str,
    pattern: &str,
) -> Result<Regex, CommandError> {
    if let Some(i) = cache.iter().position(|(p, _)| p == pattern) {
        let hit = cache.remove(i);
        cache.push(hit);
    } else {
        let re = compile(command, pattern)?;
        if cache.len() == CACHE {
            cache.remove(0);
        }
        cache.push((pattern.to_string(), re));
    }
    Ok(cache.last().expect("just pushed").1.clone())
}

fn compile(command: &'static str, pattern: &str) -> Result<Regex, CommandError> {
    let bad = |reason: &'static str| {
        CommandError::with_code(
            "regex.bad_pattern",
            [("command", command.into()), ("reason", reason.into())],
        )
    };
    if pattern.len() > MAX_PATTERN {
        return Err(bad("too_large"));
    }
    RegexBuilder::new(pattern)
        .size_limit(MAX_COMPILED)
        .build()
        .map_err(|e| match e {
            ::regex::Error::CompiledTooBig(_) => bad("too_large"),
            _ => bad("syntax"),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pattern: &str, s: &str) -> usize {
        let mut total = 0;
        let start = Regex::new(pattern).unwrap().find(s).unwrap().start();
        Reads::new(pattern)
            .count(s, 0, start, |n| {
                total += n;
                Ok(())
            })
            .unwrap();
        total
    }

    #[test]
    fn a_search_reads_until_no_longer_match_is_possible() {
        // The end of a match is known one or two bytes later
        assert_eq!(read("a+", "aaab____"), 5);
        assert_eq!(read("a+c|a", "aaaaaaaa"), 8);
        assert_eq!(read("a", "aaaaaaaa"), 3);
        // With a boundary, each start up to the match is read
        assert_eq!(read(r"\ba+\b", "aaa bbbb"), 5);
        assert_eq!(read(r"x\b.*Z|あ", "xああ"), 7 + 5);
    }

    #[test]
    fn word_boundaries_are_replaced_by_nothing() {
        for (pattern, without) in [
            (r"\bfoo\b", "(?:)foo(?:)"),
            (r"\b{start}\w+\b{end-half}", r"(?:)\w+(?:)"),
            (r"\B\<a\>\b{2}", "(?:)(?:)a(?:)(?:){2}"),
            (r"\\b\.あ", r"\\b\.あ"),
        ] {
            assert_eq!(without_boundaries(pattern), without);
        }
    }
}
