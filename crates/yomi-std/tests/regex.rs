//! `regex`: the functions through scripts, bad patterns and limits.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r
}

fn program(src: &str, reg: &Registry) -> yomi_core::Program {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0
}

/// Shows the value of `expr` (a `str`) and returns it.
fn shown(uses: &str, expr: &str) -> Result<String, VmErrorKind> {
    let src = format!("{uses}\nlabel start {{\n    @ui::show({expr})\n}}\n");
    let reg = registry();
    let prog = program(&src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().map_err(|e| e.kind)? {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => Ok(s.to_string()),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn code(r: Result<String, VmErrorKind>) -> String {
    match r {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-regex.string-results
#[test]
fn regex_functions_return_strings() {
    let r = |e: &str| shown("use std::regex", e).unwrap();
    assert_eq!(
        r("\"${regex::is_match(\"abc123\", \"^[a-z]+[0-9]+$\")}\""),
        "true"
    );
    assert_eq!(
        r("\"${regex::find(\"a1b22\", \"[0-9]+\")} ${regex::find(\"ab\", \"[0-9]\")}\""),
        "Some(1) None"
    );
    assert_eq!(
        r("\"${regex::find_all(\"a1b22c333\", \"[0-9]+\")}\""),
        "[1, 22, 333]"
    );
    assert_eq!(
        r("\"${regex::captures(\"2026-12\", \"([0-9]+)-([0-9]+)(x)?\")}\""),
        "Some([Some(2026-12), Some(2026), Some(12), None])"
    );
    assert_eq!(
        r("\"${regex::named(\"name=yomi\", \"(?P<key>[a-z]+)=(?<value>[a-z]+)\")}\""),
        "Some(map { key: name, value: yomi })"
    );
    assert_eq!(
        r("regex::replace(\"a1b22c3\", \"[0-9]+\", \"<$0>\", limit: 2)"),
        "a<1>b<22>c3"
    );
    assert_eq!(
        r("regex::replace(\"John Smith\", \"(\\\\w+) (\\\\w+)\", \"$2 $1\")"),
        "Smith John"
    );
    assert_eq!(
        r("\"${regex::split(\"a, b,c\", \",\\\\s*\")}\""),
        "[a, b, c]"
    );
    assert_eq!(r("regex::escape(\"1+1=2?\")"), "1\\+1=2\\?");
    assert_eq!(r("\"${regex::is_match(\"ABC\", \"(?i)^abc$\")}\""), "true");
}

// @spec: pkg-regex.limits pkg-regex.syntax
#[test]
fn bad_patterns_and_limits_are_runtime_errors() {
    let r = |e: &str| code(shown("use std::regex", e));
    assert_eq!(
        r("\"${regex::is_match(\"a\", \"(\")}\""),
        "regex.bad_pattern"
    );
    assert_eq!(
        r(&format!(
            "\"${{regex::is_match(\"a\", \"{}\")}}\"",
            "a".repeat(1025)
        )),
        "regex.bad_pattern"
    );
    assert_eq!(
        r("\"${regex::is_match(\"a\", \"\\\\w{1000}{1000}\")}\""),
        "regex.bad_pattern"
    );
    assert_eq!(
        r("regex::replace(\"a\", \"a\", \"b\", limit: -1)"),
        "regex.negative_limit"
    );
}

// @spec: pkg-regex.non-overlapping
#[test]
fn matches_do_not_overlap_and_empty_matches_count() {
    let r = |e: &str| shown("use std::regex", &format!("\"${{{e}}}\"")).unwrap();
    assert_eq!(r("regex::find_all(\"aaaaa\", \"aa\")"), "[aa, aa]");
    assert_eq!(r("regex::find_all(\"ab\", \"x*\").len()"), "3");
    assert_eq!(r("regex::replace(\"ab\", \"x*\", \"-\")"), "-a-b-");
}
