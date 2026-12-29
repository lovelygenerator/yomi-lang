//! Unit tests of the dialect internals: column conversion between graphemes and scalar values, and the cache of converters.

use super::*;

#[test]
fn grapheme_and_scalar_columns_go_both_ways() {
    // `か゛` is one cluster of two scalar values
    let line = "か\u{3099}な";
    assert_eq!(scalar_col(line, 2), 3);
    assert_eq!(grapheme_col(line, 3), 2);
    // Inside a cluster, the cluster's column
    assert_eq!(grapheme_col(line, 2), 1);
    // Past the end, one scalar value per column
    assert_eq!(grapheme_col(line, 5), 4);
    assert_eq!(scalar_col(line, 4), 5);
}

#[test]
fn the_cache_keeps_the_converters_while_their_modules_are_the_same() {
    const CONV: &str = "use dialect\n\nfn lower(input: dialect::Input) -> dialect::Lowered {\n    let mut b = dialect::Builder::new()\n    b.line(1, \"pub fn answer() -> int {\\n    return 42\\n}\")\n    return b.finish()\n}\n";
    let mut reg = Registry::new();
    reg.package::<Dialect>().unwrap();
    let options = CompileOptions::default().dialect("kv", "conv");
    let mut cache = DialectCache::default();
    let mut run = |conv: &str, data: &str, main: &str| {
        let sources = [
            Source::core("conv", conv),
            Source::dialect("data", "kv", data),
            Source::core("main", main),
        ];
        let (modules, opts) = prepare(&sources, &options);
        compile(&modules, &reg, &opts, &mut cache, &mut Vec::new())
            .unwrap_or_else(|e| panic!("{e:?}"));
        (cache.entries.len(), cache.entries[0].lowered.len())
    };
    let main = "use data\n\nfn total() -> int {\n    return data::answer()\n}\n";
    assert_eq!(run(CONV, "x", main), (1, 1));
    assert_eq!(run(CONV, "x", &format!("// changed\n{main}")), (1, 1));
    assert_eq!(run(CONV, "y", main), (1, 2));
    assert_eq!(run(&format!("// changed\n{CONV}"), "y", main), (2, 1));
}

#[test]
fn one_converter_is_called_from_the_set_compiled_for_all_dialect_files() {
    const CONV: &str = "use dialect\n\nfn lower(input: dialect::Input) -> dialect::Lowered {\n    return dialect::Builder::new().finish()\n}\n\nfn format(input: dialect::Input) -> Option<str> {\n    return Some(input.src.trim())\n}\n";
    let mut reg = Registry::new();
    reg.package::<Dialect>().unwrap();
    let mut options = CompileOptions::default();
    let mut sources = Vec::new();
    let names: Vec<(String, String, String)> = (0..5)
        .map(|i| (format!("d{i}"), format!("conv{i}"), format!("data{i}")))
        .collect();
    for (d, c, f) in &names {
        options = options.dialect(d, c);
        sources.push(Source::core(c, CONV));
        sources.push(Source::dialect(f, d, " x "));
    }
    let mut cache = DialectCache::default();
    let (modules, opts) = prepare(&sources, &options);
    compile(&modules, &reg, &opts, &mut cache, &mut Vec::new()).unwrap_or_else(|e| panic!("{e:?}"));
    for (_, _, f) in &names {
        let formatted = cache.format(&sources, &reg, &options, f).unwrap();
        assert_eq!(formatted.as_deref(), Some("x"));
    }
    assert_eq!(cache.entries.len(), 1);
}
