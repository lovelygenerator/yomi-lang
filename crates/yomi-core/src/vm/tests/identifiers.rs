//! Identifiers: NFC normalization, UAX #31, and position hashes that ignore how the source is spaced.

use super::util::{self, *};
use crate::host::registry::Sugar;
use crate::program::Program;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice, Sugar::Quote], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn run_all(vm: &mut Vm<'_>) -> Vec<String> {
    util::run_all(vm, 5000)
}

// ---------------------------------------------------------------------------
// Identifiers: UAX #31 and NFC
// ---------------------------------------------------------------------------

/// The decomposed form of "が" (か + dakuten).
const GA_D: &str = "\u{304B}\u{3099}";

/// The composed form of "が".
const GA_C: &str = "\u{304C}";

#[test]
fn decomposed_identifier_scripts_give_same_save_bytes_and_position_hashes() {
    // The position hash is made from the original text of command arguments. Only identifiers are normalized to NFC;
    // string literals and bodies stay as written
    let src = "save var m{D}: str = \"x\"\nlabel start {\n  let t{D} = \"{D}\"\n  @ui::say(\"${m{D}}${t{D}}\")\n  {D}x「{D}」\n  本文{D} ${m{D}}\n}\nidentity {D}x = \"が\"\n";
    let comp = src.replace("{D}", GA_C);
    let decomp = src.replace("{D}", GA_D);
    // Only identifiers are decomposed (strings and bodies stay composed)
    let src2 = "save var m{D}: str = \"x\"\nlabel start {\n  let t{D} = \"{C}\"\n  @ui::say(\"${m{D}}${t{D}}\")\n  {D}x「{C}」\n  本文{C} ${m{D}}\n}\nidentity {D}x = \"が\"\n"
        .replace("{D}", GA_D)
        .replace("{C}", GA_C);
    let reg = registry();
    let mut hashes = Vec::new();
    let mut saves = Vec::new();
    for s in [&comp, &src2] {
        let prog = compile_ok(s);
        hashes.push(
            prog.labels
                .iter()
                .flat_map(|l| l.stops.iter().map(|st| st.hash))
                .collect::<Vec<_>>(),
        );
        // Run to the same stop point and take a save
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        saves.push(vm.save().unwrap());
    }
    assert_eq!(saves[0], saves[1], "セーブのバイト列も同じ");
    assert_eq!(
        hashes[0], hashes[1],
        "識別子の綴りの形でハッシュが変わらない"
    );
    assert_eq!(hashes[0].len(), 3);
    // Decomposed strings and bodies stay as written (not normalized), so the hash changes
    let prog_d = compile_ok(&decomp);
    let hd: Vec<u64> = prog_d
        .labels
        .iter()
        .flat_map(|l| l.stops.iter().map(|st| st.hash))
        .collect();
    assert_ne!(hd, hashes[0]);
}

fn stop_hashes(src: &str) -> Vec<u64> {
    compile_ok(src)
        .labels
        .iter()
        .flat_map(|l| l.stops.iter().map(|st| st.hash))
        .collect()
}

#[test]
fn position_hashes_ignore_spacing_redundant_parentheses_and_line_breaks_of_quotes() {
    let a = "identity 案内人 = \"案内人\"\nlabel start {\n  @ui::say(\"a ${1 + 1 * 2}\")\n  朝です\n  案内人「あいう」\n  call other(1_000, 2)\n}\nlabel other(a: int, b: int) {\n  終わり\n}\n";
    let b = "identity 案内人 = \"案内人\"\nlabel start {\n  @ui::say( (\"a ${ (1 + (1*2)) }\") )   // comment\n  朝です   \n  案内人「あ\n      い\n\tう」\n  call other( 1000 , 2 )\n}\nlabel other(a: int, b: int) {\n  終わり\n}\n";
    assert_eq!(stop_hashes(a), stop_hashes(b));
    assert_eq!(stop_hashes(a).len(), 4);
}

#[test]
fn position_hashes_change_with_body_text_and_string_literals() {
    let base = stop_hashes("label start {\n  @ui::say(\"a\")\n  朝です\n}\n");
    assert_ne!(
        base,
        stop_hashes("label start {\n  @ui::say(\"b\")\n  朝です\n}\n")
    );
    assert_ne!(
        base,
        stop_hashes("label start {\n  @ui::say(\"a\")\n  朝です。\n}\n")
    );
    // A different spelling of the same character in a string literal is a different literal
    assert_ne!(
        stop_hashes("label start {\n  @ui::say(\"a$\")\n}\n"),
        stop_hashes("label start {\n  @ui::say(\"a\\$\")\n}\n")
    );
}

#[test]
fn module_names_are_normalized_to_nfc() {
    let reg = registry();
    let b = "label go {\n  届いた\n}\n";
    let main = format!("use {GA_C}\nlabel start {{\n  jump {GA_D}::go\n}}\n");
    let prog = crate::compile::compile_script_modules(&[("main", &main), (GA_D, b)], &reg)
        .unwrap_or_else(|d| panic!("{d:?}"));
    assert_eq!(prog.modules, ["main".to_string(), GA_C.to_string()]);
    let cfg = VmConfig::default().start("main::start");
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(run_all(&mut vm), ["届いた", "<end>"]);
    // Same even if the host passes the start position in decomposed form
    let cfg = VmConfig::default().start(&format!("{GA_D}::go"));
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    assert_eq!(run_all(&mut vm), ["届いた", "<end>"]);
}
