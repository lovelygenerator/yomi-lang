//! What a private declaration can be used from, the deprecated forms of `pub(…)` and what the host may use
//! (`spec/language/09-modules/05-visibility.md`).

use crate::util::{compile_modules, ui_registry};
use yomi_core::{CompileOptions, Diagnostic, Severity, Source, Vm, VmConfig, Yield};

fn diagnostics(modules: &[(&str, &str)]) -> Vec<Diagnostic> {
    let sources: Vec<Source<'_>> = modules.iter().map(|(m, s)| Source::core(*m, s)).collect();
    match yomi_core::compile(
        &sources,
        &ui_registry(&[], |_| {}),
        &CompileOptions::default(),
    ) {
        Ok((_, w)) => w,
        Err(d) => d,
    }
}

fn errors(modules: &[(&str, &str)]) -> Vec<&'static str> {
    diagnostics(modules)
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.as_str())
        .collect()
}

const STORY: &str = "struct Secret { n: int }\nfn hidden() -> int { 1 }\npub fn make() -> Secret { Secret { n: hidden() } }\npub fn show(s: Secret) -> int { s.n }\n";

// @spec: vis.private-reach
#[test]
fn a_private_declaration_is_used_from_its_module_and_the_modules_under_it() {
    let child = "use story\npub fn go() -> int { story::hidden() }\n";
    let main = "use story::ch1\nlabel start {\n    let n = ch1::go()\n}\n";
    assert_eq!(
        errors(&[("main", main), ("story", STORY), ("story::ch1", child)]),
        [""; 0]
    );
    let main = "use story\nlabel start {\n    let n = story::hidden()\n}\n";
    assert_eq!(
        errors(&[("main", main), ("story", STORY)]),
        ["private_item"]
    );
}

// @spec: vis.private-type-values
#[test]
fn a_value_of_a_private_type_is_passed_on_but_its_fields_are_not_read() {
    let main =
        "use story\nlabel start {\n    let t = story::make()\n    let n = story::show(t)\n}\n";
    assert_eq!(errors(&[("main", main), ("story", STORY)]), [""; 0]);
    let main = "use story\nlabel start {\n    let t = story::make()\n    let n = t.n\n}\n";
    assert_eq!(
        errors(&[("main", main), ("story", STORY)]),
        ["private_item"]
    );
}

// @spec: vis.deprecated-forms vis.pub-self
#[test]
fn pub_self_and_pub_super_are_deprecated_and_pub_self_means_private() {
    let story = "pub(self) fn own() -> int { 2 }\npub(super) fn up() -> int { 3 }\n";
    let child = "use story\npub fn go() -> int { story::own() }\n";
    let main = "use story::ch1\nlabel start {\n    let n = ch1::go()\n}\n";
    let d = diagnostics(&[("main", main), ("story", story), ("story::ch1", child)]);
    let what: Vec<_> = d
        .iter()
        .filter(|d| d.code.as_str() == "deprecated_syntax")
        .filter_map(|d| d.arg_str("what"))
        .collect();
    assert_eq!(what, ["pub_self", "pub_super"]);
    assert!(d.iter().all(|d| d.severity != Severity::Error), "{d:?}");

    let main = "use story\nlabel start {\n    let n = story::own()\n}\n";
    assert_eq!(
        errors(&[("main", main), ("story", story)]),
        ["private_item"]
    );
}

// @spec: vis.host-unaffected
#[test]
fn the_host_starts_a_label_that_is_not_public() {
    let reg = ui_registry(&[], |_| {});
    let prog = compile_modules(
        &[("main", "label start {\n    @ui::say(\"はじまり\")\n}\n")],
        &reg,
    )
    .unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
}

#[test]
fn a_private_inherent_const_fn_is_not_called_in_a_const_of_another_module() {
    let hp = "pub struct Hp { pub n: int }\nimpl Hp {\n    pub const fn open(n: int) -> int { Hp::inner(n) }\n    const fn inner(n: int) -> int { n * 2 }\n}\n";
    let codes = |init: &str| {
        let main = format!("use hp::Hp\nconst N: int = {init}\nlabel start {{\n}}\n");
        errors(&[("main", &main), ("hp", hp)])
    };
    assert!(codes("Hp::open(2)").is_empty());
    assert_eq!(codes("Hp::inner(2)"), ["private_item"]);
}
