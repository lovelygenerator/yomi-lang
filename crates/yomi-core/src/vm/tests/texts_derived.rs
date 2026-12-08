//! Tests of text replacement for bodies without stable IDs (derived keys) and of the fingerprints of originals.

use super::util::{self, *};
use crate::host::registry::Sugar;
use crate::host::texts::TextIssueKind;
use crate::program::Program;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote, Sugar::Choice], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn body(y: &Yield) -> String {
    args_of(y).last().map(Value::to_text).unwrap_or_default()
}

/// The derived key of the only line whose original text is `text`, found through the template.
fn key_of(prog: &Program, text: &str) -> String {
    let t = TextTable::template(prog, "xx");
    t.iter()
        .find(|(_, v)| *v == text)
        .map(|(k, _)| k.to_string())
        .unwrap_or_else(|| panic!("{text} がひな形にない"))
}

const SRC: &str = "label start {\n  おはよう\n  またね\n  またね\n}\n";

#[test]
fn lines_without_ids_are_replaced_by_derived_keys_and_repeats_get_a_suffix() {
    let prog = compile_ok(SRC);
    let t = TextTable::template(&prog, "xx");
    let keys: Vec<&str> = t.iter().map(|(k, _)| k).collect();
    assert_eq!(keys.len(), 3);
    assert!(keys.iter().all(|k| k.starts_with("main::start@")));
    assert!(
        keys[1].len() == keys[0].len() && keys[2].ends_with("~2"),
        "{keys:?}"
    );
    assert_eq!(&keys[1], &keys[2].trim_end_matches("~2"));
    assert!(t.check(&prog).is_empty());

    let mut tr = TextTable::new("en");
    tr.insert(keys[0], "Good morning").unwrap();
    tr.insert(keys[1], "See you").unwrap();
    tr.insert(keys[2], "See you again").unwrap();
    let reg = registry();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.set_texts(Some(tr)).unwrap();
    let mut got = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::End => break,
            y => {
                got.push(body(&y));
                resume(&mut vm);
            }
        }
    }
    assert_eq!(got, ["Good morning", "See you", "See you again"]);
}

#[test]
fn an_explicit_key_wins_and_a_derived_key_also_finds_a_line_with_an_id() {
    let prog = compile_ok("label start {\n  おはよう #a\n}\n");
    let derived = {
        let bare = compile_ok("label start {\n  おはよう\n}\n");
        key_of(&bare, "おはよう")
    };
    let reg = registry();
    let run = |pairs: &[(&str, &str)]| {
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.set_texts(Some(table(pairs))).unwrap();
        body(&vm.run().unwrap())
    };
    assert_eq!(run(&[(&derived, "by derived")]), "by derived");
    assert_eq!(
        run(&[(&derived, "by derived"), ("main::start#a", "by id")]),
        "by id"
    );
}

#[test]
fn options_without_ids_are_found_even_when_an_earlier_option_is_hidden() {
    let src = "save var show: bool = false\nlabel start {\n  choice {\n    「ひとつめ」 if show => jump start\n    「ふたつめ」 => jump start\n  }\n}\n";
    let prog = compile_ok(src);
    let key = key_of(&prog, "「ふたつめ」");
    let reg = registry();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.set_texts(Some(table(&[(&key, "「Second」")]))).unwrap();
    let y = vm.run().unwrap();
    let opts = match &args_of(&y)[0] {
        Value::List(l) => l.iter().map(Value::to_text).collect::<Vec<_>>(),
        v => panic!("{v:?}"),
    };
    assert_eq!(opts, ["「Second」"]);
}

#[test]
fn history_of_lines_without_ids_is_rendered_in_the_current_language_even_after_a_load() {
    let prog = compile_ok(SRC);
    let key = key_of(&prog, "おはよう");
    let reg = registry();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    resume(&mut vm);
    vm.run().unwrap();
    vm.set_texts(Some(table(&[(&key, "Good morning")])))
        .unwrap();
    let h = vm.history();
    assert_eq!(vm.history_text(&h[0]).as_deref(), Some("Good morning"));
    assert_eq!(vm.history_text(&h[1]).as_deref(), Some("またね"));
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    loaded
        .set_texts(Some(table(&[(&key, "Good morning")])))
        .unwrap();
    let h = loaded.history();
    assert_eq!(loaded.history_text(&h[0]).as_deref(), Some("Good morning"));
}

#[test]
fn a_changed_original_makes_the_translation_stale_but_it_is_still_used() {
    let prog = compile_ok("label start {\n  おはよう\n}\n");
    let mut t = TextTable::template(&prog, "en");
    let key = t.iter().next().unwrap().0.to_string();
    assert!(t.source(&key).is_some());
    t.insert_with_source(&key, "Good morning", TextTable::source_hash("おはよう"))
        .unwrap();
    assert!(t.check(&prog).is_empty());
    // The same key (the line's `hash` is unchanged) with a different recorded original
    t.insert_with_source(&key, "Good morning", TextTable::source_hash("こんにちは"))
        .unwrap();
    let issues = t.check(&prog);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].kind, TextIssueKind::Stale);
    assert_eq!(issues[0].key, key);
    // An item inserted without a fingerprint is never stale
    t.insert(&key, "Good morning").unwrap();
    assert!(t.check(&prog).is_empty());
}

#[test]
fn the_fingerprint_of_an_original_survives_the_table_file() {
    let prog = compile_ok(SRC);
    let t = TextTable::template(&prog, "en");
    let text = t.to_file();
    assert!(text.lines().skip(1).all(|l| l.contains("\t@")), "{text}");
    let back = TextTable::from_file(&text).unwrap();
    assert_eq!(back, t);
    for (k, _) in t.iter() {
        assert_eq!(back.source(k), t.source(k));
    }
}
