//! The compile cache keeps results in memory and tells apart sources, options and registries.

use std::sync::Arc;

use yomi_core::{CompileOptions, ProgramCache, Registry, Source};

const SRC: &str = "label start {\n  let x = 1\n}\n";

// @spec: program-cache.same-result
#[test]
fn same_input_returns_the_same_program() {
    let reg = Registry::new();
    let mut cache = ProgramCache::new();
    let opts = CompileOptions::default();
    let (a, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &opts)
        .unwrap();
    let (b, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &opts)
        .unwrap();
    assert!(Arc::ptr_eq(&a, &b));
}

#[test]
fn changed_source_or_options_are_compiled_again() {
    let reg = Registry::new();
    let mut cache = ProgramCache::new();
    let opts = CompileOptions::default();
    let (a, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &opts)
        .unwrap();
    let other = "label start {\n  let y = 2\n}\n";
    let (b, _) = cache
        .compile(&[Source::core("main", other)], &reg, &opts)
        .unwrap();
    assert!(!Arc::ptr_eq(&a, &b));
    let with_ids = CompileOptions::default().require_text_ids(true);
    let (c, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &with_ids)
        .unwrap();
    assert!(!Arc::ptr_eq(&a, &c));
    // The first one is still kept
    let (d, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &opts)
        .unwrap();
    assert!(Arc::ptr_eq(&a, &d));
}

// @spec: program-cache.registry-revision
#[test]
fn a_changed_registry_is_compiled_again() {
    let mut reg = Registry::new();
    let mut cache = ProgramCache::new();
    let opts = CompileOptions::default();
    let (a, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &opts)
        .unwrap();
    let before = reg.revision();
    reg.stop::<(), ()>("ui::pause").unwrap();
    assert_ne!(before, reg.revision());
    let (b, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &opts)
        .unwrap();
    assert!(!Arc::ptr_eq(&a, &b));
    // Another registry with the same contents is not the same
    assert_ne!(Registry::new().revision(), Registry::new().revision());
    assert_ne!(reg.revision(), reg.clone().revision());
}

// @spec: program-cache.capacity
#[test]
fn errors_are_kept_too_and_old_entries_are_dropped() {
    let reg = Registry::new();
    let mut cache = ProgramCache::new();
    let opts = CompileOptions::default();
    let bad = "label start {\n  let x: int = \"a\"\n}\n";
    let a = cache
        .compile(&[Source::core("main", bad)], &reg, &opts)
        .unwrap_err();
    let b = cache
        .compile(&[Source::core("main", bad)], &reg, &opts)
        .unwrap_err();
    assert_eq!(a, b);
    let (first, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &opts)
        .unwrap();
    for i in 0..8 {
        let src = format!("label start {{\n  let v{i} = {i}\n}}\n");
        cache
            .compile(&[Source::core("main", &src)], &reg, &opts)
            .unwrap();
    }
    let (again, _) = cache
        .compile(&[Source::core("main", SRC)], &reg, &opts)
        .unwrap();
    assert!(!Arc::ptr_eq(&first, &again));
}
