//! The `regex` package: matching, extracting, replacing and splitting with regular expressions (query commands only;
//! `spec/packages/regex.md`).
//!
//! Patterns use the syntax of the `regex` crate. It has no backreferences or lookaround, so matching takes time
//! proportional to the length of the text, even for patterns written by users or AI agents. Compiled patterns are kept in
//! a small per-thread cache; the cache does not change results.

use crate::prelude::*;

use ::regex::{Regex, RegexBuilder};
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
            |_: &Ctx<RegexPkg>, s: String, pattern: String| {
                with("regex::is_match", &pattern, |re| re.is_match(&s))
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query(
            "regex::find",
            |_: &Ctx<RegexPkg>, s: String, pattern: String| {
                with("regex::find", &pattern, |re| {
                    re.find(&s).map(|m| m.as_str().to_string())
                })
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query(
            "regex::find_all",
            |_: &Ctx<RegexPkg>, s: String, pattern: String| {
                with("regex::find_all", &pattern, |re| {
                    re.find_iter(&s)
                        .map(|m| m.as_str().to_string())
                        .collect::<Vec<String>>()
                })
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern"]);
        reg.query(
            "regex::captures",
            |_: &Ctx<RegexPkg>, s: String, pattern: String| {
                with("regex::captures", &pattern, |re| {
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
            |_: &Ctx<RegexPkg>, s: String, pattern: String| {
                with("regex::named", &pattern, |re| {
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
            |_: &Ctx<RegexPkg>, s: String, pattern: String, to: String, limit: i64| {
                if limit < 0 {
                    return Err(CommandError::with_code(
                        "regex.negative_limit",
                        [("limit", limit.into())],
                    ));
                }
                with("regex::replace", &pattern, |re| {
                    re.replacen(&s, limit as usize, to.as_str()).into_owned()
                })
            },
        )
        .charge_by_size()
        .param_names(&["s", "pattern", "to", "limit"])
        .defaults(&[("limit", Value::Int(0))]);
        reg.query(
            "regex::split",
            |_: &Ctx<RegexPkg>, s: String, pattern: String| {
                with("regex::split", &pattern, |re| {
                    re.split(&s).map(str::to_string).collect::<Vec<String>>()
                })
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
    command: &'static str,
    pattern: &str,
    f: impl FnOnce(&Regex) -> T,
) -> Result<T, CommandError> {
    #[cfg(feature = "std")]
    let re = COMPILED.with_borrow_mut(|cache| cached(cache, command, pattern))?;
    #[cfg(not(feature = "std"))]
    let re = match COMPILED.try_lock() {
        Some(mut cache) => cached(&mut cache, command, pattern)?,
        None => compile(command, pattern)?,
    };
    Ok(f(&re))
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
