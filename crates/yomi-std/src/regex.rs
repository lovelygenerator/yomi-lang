//! The `regex` package: matching, extracting, replacing and splitting with regular expressions (query commands only;
//! `spec/packages/regex.md`).
//!
//! Patterns use the syntax of the `regex` crate. It has no backreferences or lookaround, so matching takes time
//! proportional to the length of the text, even for patterns written by users or AI agents. Compiled patterns are kept in
//! a small per-thread cache; the cache does not change results.

use std::cell::RefCell;

use ::regex::{Regex, RegexBuilder};
use yomi_core::{CommandError, Ctx, Package, PackageReg, Value, YomiMap};

/// The longest pattern (bytes).
const MAX_PATTERN: usize = 1024;
/// The limit on the size of a compiled pattern (bytes).
const MAX_COMPILED: usize = 1 << 20;
/// How many compiled patterns each thread keeps.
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
        .doc("どこかで一致するか")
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
        .doc("最初の一致の文字列")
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
        .doc("すべての一致の文字列（前から順）")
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
        .doc("最初の一致の、グループごとの文字列（0 番目は全体）")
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
        .doc("最初の一致の、名前つきグループの文字列")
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
        .doc("一致を前から limit 個（0 ならすべて）置き換える")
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
        .doc("一致で区切る")
        .param_names(&["s", "pattern"]);
        reg.query("regex::escape", |_: &Ctx<RegexPkg>, s: String| {
            ::regex::escape(&s)
        })
        .charge_by_size()
        .doc("s にそのまま一致するパターン")
        .param_names(&["s"]);
    }
}

thread_local! {
    /// Recently used patterns, the most recent last.
    static COMPILED: RefCell<Vec<(String, Regex)>> = const { RefCell::new(Vec::new()) };
}

/// Calls `f` with the compiled `pattern`.
fn with<T>(
    command: &'static str,
    pattern: &str,
    f: impl FnOnce(&Regex) -> T,
) -> Result<T, CommandError> {
    let re = COMPILED.with_borrow_mut(|cache| {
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
        Ok::<_, CommandError>(cache.last().expect("just pushed").1.clone())
    })?;
    Ok(f(&re))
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
