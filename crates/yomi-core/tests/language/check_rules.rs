//! What the type check refuses, the suggestions of close names and private fields
//! (`spec/language/12-type-check.md`, `13-diagnostics/04-suggestions.md`, `09-modules/`).

use yomi_core::{CompileOptions, Diagnostic, Kind, Registry, Severity, Source, Sugar};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.var("game::level", Kind::Save, 1i64).unwrap().read_only();
    r
}

fn errors_with(reg: &Registry, modules: &[(&str, &str)]) -> Vec<Diagnostic> {
    let sources: Vec<Source<'_>> = modules.iter().map(|(m, s)| Source::script(*m, s)).collect();
    match yomi_core::compile(&sources, reg, &CompileOptions::default()) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect(),
    }
}

fn errors(src: &str) -> Vec<Diagnostic> {
    errors_with(&registry(), &[("main", src)])
}

fn codes(src: &str) -> Vec<String> {
    errors(src)
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect()
}

fn in_start(body: &str) -> String {
    format!("label start {{\n{body}\n}}\n")
}

// @spec: type-check.static type-check.commands type-check.return type-check.read-only command-reg.call-mismatch
#[test]
fn types_are_checked_before_the_script_runs() {
    // The line after the error would stop the script, and it is never reached: the compile fails
    assert_eq!(codes(&in_start("  let a: int = \"x\"")), ["type_mismatch"]);
    assert_eq!(codes(&in_start("  if 1 {\n  }")), ["condition_not_bool"]);
    assert_eq!(codes(&in_start("  @ui::shout(\"a\")")), ["unknown_command"]);
    assert_eq!(codes(&in_start("  @ui::say(1)")), ["arg_type_mismatch"]);
    assert_eq!(codes(&in_start("  @ui::say(\"a\", \"b\")")).len(), 1);
    assert_eq!(
        codes(
            "label count() -> int {\n  return \"x\"\n}\nlabel start {\n  let n = call count()\n}\n"
        ),
        ["type_mismatch"]
    );
    assert_eq!(codes(&in_start("  game::level = 2")).len(), 1);
}

// @spec: type-check.compound
#[test]
fn compound_values_are_checked_by_their_parts() {
    let decls = "struct Hero {\n  hp: int,\n}\nenum Mood {\n  Calm,\n  Angry,\n}\n";
    let check = |body: &str| codes(&format!("{decls}{}", in_start(body)));
    assert_eq!(check("  let xs = [1, \"a\"]"), ["type_mismatch"]);
    assert_eq!(check("  let h = Hero { hp: \"x\" }"), ["type_mismatch"]);
    assert_eq!(check("  let xs = []"), ["cannot_infer_type"]);
    assert_eq!(check("  let n = None"), ["cannot_infer_type"]);
    assert_eq!(
        check("  let h = Hero { hp: 1 }\n  let m = h.mp"),
        ["unknown_field"]
    );
    assert_eq!(check("  let m = Mood::Sad"), ["unknown_variant"]);
    assert_eq!(
        check("  let h = Hero { hp: 1 }\n  let r = h.heal()"),
        ["unknown_method"]
    );
}

// @spec: type-check.unbound-sugar
#[test]
fn a_choice_needs_a_bound_command() {
    let src = in_start("  choice {\n    「はい」 => {\n    }\n  }");
    assert_eq!(codes(&src), ["unbound_sugar"]);
}

fn suggestions(d: &Diagnostic) -> Option<Vec<String>> {
    d.arg_list("suggestions").map(<[String]>::to_vec)
}

// @spec: suggest.argument suggest.none suggest.distance.short suggest.distance.long suggest.limits
#[test]
fn close_names_are_suggested_by_their_distance() {
    let of = |body: &str| {
        let d = errors(&in_start(body));
        assert_eq!(d.len(), 1, "{body}: {d:?}");
        (d[0].code.as_str().to_string(), suggestions(&d[0]))
    };
    let some = |names: &[&str]| Some(names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
    // 4 characters or fewer: distance 1
    assert_eq!(
        of("  let gold = 1\n  let a = gld"),
        ("unknown_name".to_string(), some(&["gold"]))
    );
    assert_eq!(of("  let gold = 1\n  let a = gd").1, None);
    // 5 characters or more: distance 2
    assert_eq!(
        of("  let silver = 1\n  let a = silvre").1,
        some(&["silver"])
    );
    assert_eq!(of("  let silver = 1\n  let a = sxxxer").1, None);
    assert_eq!(of("  let silver = 1\n  let a = unrelated").1, None);
    // No search for a name of more than 64 characters
    let long = "a".repeat(65);
    assert_eq!(of(&format!("  let {long} = 1\n  let b = {long}b")).1, None);
    let fits = "a".repeat(63);
    assert_eq!(
        of(&format!("  let {fits} = 1\n  let b = {fits}b")).1,
        some(&[&fits])
    );
}

// @spec: suggest.call-names.not-for-print
#[test]
fn print_and_max_get_no_command_names() {
    let mut reg = registry();
    reg.stop::<(String,), ()>("log::print").unwrap();
    reg.stop::<(String,), ()>("log::println").unwrap();
    for call in ["print(\"a\")", "println(\"a\")", "max(1, 2)", "min(1, 2)"] {
        let d = errors_with(&reg, &[("main", &in_start(&format!("  let a = {call}")))]);
        assert_eq!(d.len(), 1, "{call}: {d:?}");
        assert_eq!(suggestions(&d[0]), None, "{call}");
    }
}

const VAULT: &str = "pub struct Vault {\n  pub name: str,\n  limit: int,\n}\npub fn open(name: str) -> Vault {\n  return Vault { name: name, limit: 3 }\n}\npub fn limit_of(v: Vault) -> int {\n  return v.limit\n}\n";

// @spec: private-field.patterns private-field.not-a-keyword
#[test]
fn a_private_field_is_left_out_of_the_patterns_of_other_modules() {
    let main = "use bank::Vault\nuse bank::limit_of\nuse bank::open\nlabel start {\n  let v = open(\"a\")\n  let n = limit_of(v)\n  let Vault { name } = v\n  ${name} ${n}\n}\n";
    let sources = [Source::script("bank", VAULT), Source::script("main", main)];
    let reg = registry();
    let (program, _) = yomi_core::compile(&sources, &reg, &CompileOptions::default()).unwrap();
    let mut vm = yomi_core::Vm::new(
        &program,
        &reg,
        yomi_core::VmConfig::default().start("main::start"),
    )
    .unwrap();
    assert_eq!(crate::util::run_all(&mut vm, 10)[0], "a 3");

    let read = "use bank::Vault\nuse bank::open\nlabel start {\n  let Vault { name, limit } = open(\"a\")\n}\n";
    assert_eq!(
        errors_with(&reg, &[("bank", VAULT), ("main", read)]).len(),
        1
    );

    assert_eq!(
        codes("struct A {\n  pub private: int,\n}\nlabel start {\n  let a = A { private: 1 }\n}\n"),
        [""; 0]
    );
    assert_eq!(
        codes("struct A {\n  private x: int,\n}\nlabel start {\n}\n"),
        ["private_removed"]
    );
}

// @spec: iter.as-value
#[test]
fn an_iterator_is_not_a_map_key() {
    for src in [
        "fn f(m: map<Iter<int>, int>) {}\n",
        "struct H { it: Iter<int> }\nfn f(m: map<H, int>) {}\n",
        "enum E { A(Iter<str>) }\nfn f(m: map<(int, E), int>) {}\n",
    ] {
        assert_eq!(codes(src), ["invalid_map_key"], "{src}");
    }
    for body in [
        "  let it = [1].iter()\n  let m = map { it: 1 }",
        "  let m = map { [1].iter(): 1 }",
    ] {
        assert!(
            codes(&in_start(body))
                .iter()
                .any(|c| c == "invalid_map_key"),
            "{body}: {:?}",
            codes(&in_start(body))
        );
    }
}
