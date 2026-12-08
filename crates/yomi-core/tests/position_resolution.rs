//! Finding a saved stop point again without stable IDs, by matching fingerprints (`spec/host/04-save/`, 4.4).

use yomi_core::{Input, Program, Registry, ResolvedBy, Sugar, Value, Vm, VmConfig, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r
}

fn script(lines: &[&str]) -> String {
    let body: String = lines.iter().map(|l| format!("  {l}\n")).collect();
    format!("label start {{\n{body}}}\n")
}

fn text(y: &Yield) -> String {
    match y {
        Yield::Stop { args, .. } => match &args[0] {
            Value::Str(s) => s.to_string(),
            v => panic!("{v:?}"),
        },
        _ => panic!("not a stop"),
    }
}

/// Saves while stopped at the `n`-th line (0-based) of `old`, loads into `new`, and returns how it was resolved and the
/// line it stopped at (`None` when it went back to the start of the label).
fn resolve(reg: &Registry, old: &Program, n: usize, new: &Program) -> (ResolvedBy, Option<String>) {
    let mut vm = Vm::new(old, reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    for _ in 0..n {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        vm.run().unwrap();
    }
    let bytes = vm.save().unwrap();
    let (loaded, report) = Vm::load(new, reg, VmConfig::default(), &bytes).unwrap();
    let at = loaded.current().map(text);
    (report.resolved_by, at)
}

const A: &str = "朝の光が差し込む宿屋の一室で、私は目を覚ました。";
const B: &str = "窓の外では、鳥たちが賑やかに歌っている。";
const C: &str = "階段を降りると、宿屋の主人が声をかけてきた。";
const D: &str = "今日は街の広場で、年に一度の祭りが開かれる。";

#[test]
fn lines_without_ids_are_found_after_an_insertion_before_them() {
    let reg = registry();
    let old = compile_script(&script(&[A, B, C, D]), "main", &reg).unwrap();
    let new = compile_script(&script(&[A, "新しい一行。", B, C, D]), "main", &reg).unwrap();
    let (by, at) = resolve(&reg, &old, 2, &new);
    assert_eq!(by, ResolvedBy::Hash);
    assert_eq!(at.as_deref(), Some(C));
}

#[test]
fn a_line_edited_slightly_is_found_by_similarity() {
    let reg = registry();
    let old = compile_script(&script(&[A, B, C, D]), "main", &reg).unwrap();
    let edited = "階段を降りると、宿屋の主人が笑顔で声をかけてきた。";
    let new = compile_script(&script(&["追加の一行目。", A, B, edited, D]), "main", &reg).unwrap();
    let (by, at) = resolve(&reg, &old, 2, &new);
    assert_eq!(by, ResolvedBy::Similar);
    assert_eq!(at.as_deref(), Some(edited));
}

#[test]
fn a_rewritten_line_keeps_its_rank_in_a_gap_of_the_same_size() {
    let reg = registry();
    let old = compile_script(&script(&[A, B, C, D]), "main", &reg).unwrap();
    let new = compile_script(&script(&[A, "全く違う書き出し。", C, D]), "main", &reg).unwrap();
    let (by, at) = resolve(&reg, &old, 1, &new);
    assert_eq!(by, ResolvedBy::Gap);
    assert_eq!(at.as_deref(), Some("全く違う書き出し。"));
}

#[test]
fn an_undecidable_rewrite_goes_back_to_the_start_of_the_label() {
    let reg = registry();
    let old = compile_script(&script(&[A, B, C]), "main", &reg).unwrap();
    // One saved line, two unrelated new lines in its place: they cannot be told apart
    let new = compile_script(
        &script(&[A, "宿の裏手の井戸", "長い廊下の先の扉", C]),
        "main",
        &reg,
    )
    .unwrap();
    let (by, at) = resolve(&reg, &old, 1, &new);
    assert_eq!(by, ResolvedBy::LabelStart);
    assert_eq!(at, None);
}

#[test]
fn an_explicit_id_wins_over_the_fingerprints() {
    let reg = registry();
    let old = compile_script(&script(&[A, "選んだ行 #pin", C]), "main", &reg).unwrap();
    let new = compile_script(
        &script(&[A, C, "全く別の内容に直した行 #pin"]),
        "main",
        &reg,
    )
    .unwrap();
    let (by, at) = resolve(&reg, &old, 1, &new);
    assert_eq!(by, ResolvedBy::Id);
    assert_eq!(at.as_deref(), Some("全く別の内容に直した行"));
}

#[test]
fn a_moved_line_is_found_by_its_hash() {
    let reg = registry();
    let old = compile_script(&script(&[A, B, C, D]), "main", &reg).unwrap();
    let new = compile_script(&script(&[A, C, D, B]), "main", &reg).unwrap();
    let (by, at) = resolve(&reg, &old, 1, &new);
    assert_eq!(by, ResolvedBy::Hash);
    assert_eq!(at.as_deref(), Some(B));
}

fn calls_script(args: &[&str]) -> String {
    let calls: String = args.iter().map(|a| format!("  call a({a})\n")).collect();
    format!("label a(n: int) {{\n  あ\n}}\nlabel start {{\n{calls}  おわり\n}}\n")
}

/// Saves while stopped inside the callee `a` of the `n`-th call (0-based), and loads into `new`.
fn load_in_callee(reg: &Registry, old: &Program, n: usize, new: &Program) -> (ResolvedBy, usize) {
    let mut vm = Vm::new(old, reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    for _ in 0..n {
        vm.resume(Input::Return(Value::Unit)).unwrap();
        vm.run().unwrap();
    }
    assert_eq!(vm.call_depth(), 1);
    let bytes = vm.save().unwrap();
    let (loaded, report) = Vm::load(new, reg, VmConfig::default(), &bytes).unwrap();
    (report.resolved_by, loaded.call_depth())
}

#[test]
fn an_edited_call_line_keeps_the_call_stack_by_the_gap_rule() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.bind(Sugar::Plain, "ui::say").unwrap();
    let old = compile_script(&calls_script(&["1", "2", "3"]), "main", &reg).unwrap();
    let new = compile_script(&calls_script(&["1", "20", "3"]), "main", &reg).unwrap();
    assert_eq!(load_in_callee(&reg, &old, 1, &new), (ResolvedBy::Gap, 1));
    // Two edited lines and one added: the gaps differ in size, so the call stack is dropped
    let new = compile_script(&calls_script(&["1", "20", "30", "3", "4"]), "main", &reg).unwrap();
    let (by, depth) = load_in_callee(&reg, &old, 1, &new);
    assert_eq!((by, depth), (ResolvedBy::LabelStart, 0));
}

/// Test helper: compiles one script module, with the warnings.
fn compile_script_with_warnings(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<(yomi_core::Program, Vec<yomi_core::Diagnostic>), Vec<yomi_core::Diagnostic>> {
    yomi_core::compile(
        &[yomi_core::Source::script(module, source)],
        registry,
        &yomi_core::CompileOptions::default(),
    )
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}
