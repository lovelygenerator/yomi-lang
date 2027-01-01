//! Finding a saved stop point again without stable IDs, by matching fingerprints (`spec/host/04-save/`, 4.4).

use yomi_core::{
    Input, LoadErrorKind, LoadPolicy, Program, Registry, ResolvedBy, Sugar, Value, Vm, VmConfig,
    Yield,
};

/// The positions are resolved the same under both policies; `Lenient` also shows where a lost position goes.
fn lenient() -> VmConfig {
    VmConfig::default().load_policy(LoadPolicy::Lenient)
}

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
    let (loaded, report) = Vm::load(new, reg, lenient(), &bytes).unwrap();
    let at = loaded.current().map(text);
    (report.resolved_by, at)
}

const A: &str = "朝の光が差し込む宿屋の一室で、私は目を覚ました。";
const B: &str = "窓の外では、鳥たちが賑やかに歌っている。";
const C: &str = "階段を降りると、宿屋の主人が声をかけてきた。";
const D: &str = "今日は街の広場で、年に一度の祭りが開かれる。";

// @spec: position.fingerprint-fallback match.kinds save.field.prints
#[test]
fn lines_without_ids_are_found_after_an_insertion_before_them() {
    let reg = registry();
    let old = compile_script(&script(&[A, B, C, D]), "main", &reg).unwrap();
    let new = compile_script(&script(&[A, "新しい一行。", B, C, D]), "main", &reg).unwrap();
    let (by, at) = resolve(&reg, &old, 2, &new);
    assert_eq!(by, ResolvedBy::Hash);
    assert_eq!(at.as_deref(), Some(C));
}

// @spec: match.kinds fingerprint.sim fingerprint.body fingerprint.distance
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

// @spec: match.kinds
#[test]
fn a_rewritten_line_keeps_its_rank_in_a_gap_of_the_same_size() {
    let reg = registry();
    let old = compile_script(&script(&[A, B, C, D]), "main", &reg).unwrap();
    let new = compile_script(&script(&[A, "全く違う書き出し。", C, D]), "main", &reg).unwrap();
    let (by, at) = resolve(&reg, &old, 1, &new);
    assert_eq!(by, ResolvedBy::Gap);
    assert_eq!(at.as_deref(), Some("全く違う書き出し。"));
}

// @spec: match.undecidable load.lost.lenient load.lost.main.none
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
    // Under `Strict`, a lost position is an error
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let e = Vm::load(&new, &reg, VmConfig::default(), &bytes).unwrap_err();
    assert_eq!(e.kind, LoadErrorKind::PositionLost("main::start".into()));
}

// @spec: position.label-and-id save.field.position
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

// @spec: match.kinds position.hash.plain-line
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
    let (loaded, report) = Vm::load(new, reg, lenient(), &bytes).unwrap();
    (report.resolved_by, loaded.call_depth())
}

// @spec: save.field.frames position.report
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

fn shop_script(calls: &[&str]) -> String {
    let calls: String = calls.iter().map(|c| format!("  {c}\n")).collect();
    format!("label shop(n: int) {{\n  ${{n}} 枚 #pay\n}}\nlabel start {{\n{calls}  おわり\n}}\n")
}

/// Saves inside the callee of the second call of `old`, loads into `new` under `Strict`, and returns how the position
/// was resolved and the lines shown from there to the end.
fn strict_from_second_call(
    old: &str,
    new: &str,
) -> Result<(ResolvedBy, Vec<String>), LoadErrorKind> {
    let reg = registry();
    let old = compile_script(old, "main", &reg).unwrap();
    let new = compile_script(new, "main", &reg).unwrap();
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_eq!(vm.call_depth(), 1);
    let bytes = vm.save().unwrap();
    let (mut loaded, report) =
        Vm::load(&new, &reg, VmConfig::default(), &bytes).map_err(|e| e.kind)?;
    let mut lines = vec![loaded.current().map(text).unwrap()];
    loop {
        loaded.resume(Input::Return(Value::Unit)).unwrap();
        match loaded.run().unwrap() {
            y @ Yield::Stop { .. } => lines.push(text(&y)),
            _ => break,
        }
    }
    Ok((report.resolved_by, lines))
}

#[test]
fn a_call_line_with_a_stable_id_keeps_the_call_stack_when_it_is_rewritten() {
    let old = shop_script(&[
        "call shop(1) #first",
        "call shop(2) #second",
        "call shop(3) #third",
    ]);
    // The second call is rewritten and moved, and a call is added before it
    let new = shop_script(&[
        "call shop(1) #first",
        "call shop(9)",
        "call shop(3) #third",
        "call shop(20 + 2) #second",
    ]);
    let (by, lines) = strict_from_second_call(&old, &new).unwrap();
    assert_eq!(by, ResolvedBy::Id);
    // The callee is entered with the saved argument, and the caller goes on after the call line with the ID
    assert_eq!(lines, ["2 枚", "おわり"]);
}

// @spec: position.frame.call-missing load.lost.strict load-error.position-lost position.frame.label-gone
#[test]
fn a_rewritten_call_line_without_a_stable_id_loses_the_position_under_strict() {
    let old = shop_script(&["call shop(1)", "call shop(2)", "call shop(3)"]);
    let new = shop_script(&["call shop(1)", "call shop(20 + 2)", "call shop(3)"]);
    assert!(matches!(
        strict_from_second_call(&old, &new),
        Err(LoadErrorKind::PositionLost(_))
    ));
}

#[test]
fn adding_or_removing_the_stable_id_of_a_call_line_keeps_the_position_by_its_hash() {
    let plain = shop_script(&["call shop(1)", "call shop(2)", "call shop(3)"]);
    let with_ids = shop_script(&["call shop(1) #a", "call shop(2) #b", "call shop(3) #c"]);
    for (old, new) in [(&plain, &with_ids), (&with_ids, &plain)] {
        let (by, lines) = strict_from_second_call(old, new).unwrap();
        assert_eq!(by, ResolvedBy::Hash);
        assert_eq!(lines, ["2 枚", "3 枚", "おわり"]);
    }
}

// @spec: position.fingerprint-fallback load.lost.strict
#[test]
fn the_second_of_two_same_call_lines_is_found_among_other_calls() {
    const PAY: &str = "call shop(5)";
    let script = |lines: &[&str]| {
        let all: Vec<&str> = lines.iter().copied().chain(["合計 ${gold}"]).collect();
        format!("save var gold: int = 0\n{}", shop_script(&all))
    };
    let old = script(&[PAY, "gold += 100", PAY, "gold += 10"]);
    for (new, sum) in [
        (
            vec!["call shop(1)", PAY, "gold += 100", PAY, "gold += 10"],
            "合計 110",
        ),
        (
            vec![
                "call shop(1)",
                "call shop(2)",
                PAY,
                "gold += 100",
                PAY,
                "gold += 10",
            ],
            "合計 110",
        ),
        (
            vec![PAY, "gold += 100", "call shop(1)", PAY, "gold += 10"],
            "合計 110",
        ),
        (
            vec![
                "call shop(1)",
                PAY,
                "gold += 100",
                PAY,
                "gold += 10",
                "call shop(1)",
            ],
            "1 枚",
        ),
        // Fewer of the same lines than before: the nearest
        (vec!["call shop(1)", PAY, "gold += 10"], "合計 110"),
    ] {
        let (by, lines) = strict_from_second_call(&old, &script(&new)).unwrap();
        assert_eq!(by, ResolvedBy::Hash, "{new:?}");
        assert_eq!(lines[..2], ["5 枚", sum], "{new:?}");
    }
}

// @spec: position.frame.callee-mismatch
#[test]
fn a_call_line_with_a_stable_id_that_now_calls_another_label_loses_the_position() {
    let old = shop_script(&["call shop(1) #first", "call shop(2) #second"]);
    let new = format!(
        "label inn(n: int) {{\n  宿 #stay\n}}\n{}",
        shop_script(&["call shop(1) #first", "call inn(2) #second"])
    );
    assert!(matches!(
        strict_from_second_call(&old, &new),
        Err(LoadErrorKind::PositionLost(_))
    ));
}

// @spec: position.hash.comments position.hash.body-as-written position.hash.quote-and-option
#[test]
fn the_hash_of_a_line_is_made_of_its_text_and_not_of_its_layout() {
    let mut reg = registry();
    reg.stop::<(Option<yomi_core::Identity>, String), ()>("ui::say_as")
        .unwrap();
    reg.bind(Sugar::Quote, "ui::say_as").unwrap();
    let program = |lines: &[&str]| {
        let src = format!("save var gold: int = 3\n\n{}", script(lines));
        compile_script(&src, "main", &reg).unwrap()
    };
    let by = |old: &str, new: &[&str]| {
        let old = program(&[A, old, C]);
        let mut all = vec![A, D];
        all.extend_from_slice(new);
        all.push(C);
        let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        vm.resume(Input::Return(Value::Unit)).unwrap();
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let (_, report) = Vm::load(&program(&all), &reg, lenient(), &bytes).unwrap();
        report.resolved_by
    };
    // A comment, and the layout of an expression in `${}`, are not in the hash
    assert_eq!(
        by(
            "@ui::say(\"夜が来た\")",
            &["// 夜", "@ui::say(\"夜が来た\")  // ここで暗くする"]
        ),
        ResolvedBy::Hash
    );
    assert_eq!(
        by("所持金は ${ gold+1 } 枚", &["所持金は ${gold + 1} 枚"]),
        ResolvedBy::Hash
    );
    // The other characters of a body are taken as written
    assert_ne!(
        by("所持金は ${gold} 枚", &["所持金は　${gold} 枚"]),
        ResolvedBy::Hash
    );
    // Where a quote line is folded does not matter
    assert_eq!(
        by("「長い話の続きです」", &["「長い話の", "      続きです」"]),
        ResolvedBy::Hash
    );
    assert_ne!(
        by("「長い話の続きです」", &["「長い話の 続きです」"]),
        ResolvedBy::Hash
    );
}

// @spec: choice.fingerprint
#[test]
fn an_option_written_as_an_expression_is_matched_by_its_standard_form() {
    let mut reg = registry();
    reg.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    reg.bind(Sugar::Choice, "ui::choose").unwrap();
    let with = |before: &str, option: &str| {
        let src = format!(
            "label start {{\n  let name = \"薬草\"\n{before}  choice {{\n    {option} => 買った\n    \"やめる\" => やめた\n  }}\n}}\n"
        );
        compile_script(&src, "main", &reg).unwrap()
    };
    let resolved = |new: &Program| {
        let old = with("", "\"${name}を買う\" + \"？\"");
        let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let (_, report) = Vm::load(new, &reg, lenient(), &vm.save().unwrap()).unwrap();
        report.resolved_by
    };
    // Written with other spacing, after a new line: the same expression in its standard form
    let spaced = with(&format!("  {A}\n"), "\"${name}を買う\"+\"？\"");
    assert_eq!(resolved(&spaced), ResolvedBy::Hash);
    let other = with(&format!("  {A}\n"), "\"${name}を売る\" + \"？\"");
    assert_ne!(resolved(&other), ResolvedBy::Hash);
}
