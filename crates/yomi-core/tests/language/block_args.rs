//! Block arguments (`spec/language/08-block-args.md` 8.1): a save taken at a stop point inside a collecting block resumes
//! collecting where it stopped, with the arguments evaluated before the block kept.

use yomi_core::{CompileOptions, Input, Registry, Sugar, Value, Vm, VmConfig, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.bind(Sugar::Plain, "ui::say").unwrap();
    r.bind(Sugar::Choice, "ui::choose").unwrap();
    r
}

const SCRIPT: &str = r#"
fn join(head: str, parts: list<str>) -> str {
    return "${head}:${parts}"
}

label start {
    let mut n = 1
    let s = join("道${n}") {
        "始め"
        n = 2
        choice {
            「右」 => "右"
            「左」 => "左"
        }
        "終わり${n}"
    }
    ${s}
}
"#;

fn program(reg: &Registry) -> yomi_core::Program {
    let (p, diags) = yomi_core::compile(
        &[yomi_core::Source::script("main", SCRIPT)],
        reg,
        &CompileOptions::default(),
    )
    .unwrap();
    assert!(diags.is_empty(), "{diags:?}");
    p
}

fn said(vm: &mut Vm<'_>) -> String {
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => match &args[0] {
            Value::Str(s) => s.to_string(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

// @spec: save.field.blocks
#[test]
fn a_save_inside_a_collecting_block_resumes_collecting() {
    let reg = registry();
    let program = program(&reg);
    let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!("止まるはず");
    };
    assert_eq!(args.len(), 2, "choice の停止点");
    let bytes = vm.save().unwrap();
    drop(vm);
    let (mut vm, _) = Vm::load(&program, &reg, VmConfig::default(), &bytes).unwrap();
    vm.resume(Input::Return(Value::Int(1))).unwrap();
    assert_eq!(said(&mut vm), "道1:[始め, 左, 終わり2]");
}

const HELPERS: &str = "struct P { x: int, y: int }\nfn join(head: str, parts: list<str>) -> str {\n    let mut out = head\n    for p in parts { out.push_str(p) }\n    out\n}\nfn wrap<T>(items: list<T>) -> list<T> { items }\nfn note(notes: &mut list<str>, s: str) -> str {\n    notes.push(s)\n    s\n}\n";

fn shown(body: &str) -> Vec<String> {
    let reg = registry();
    let src = format!("{HELPERS}label start {{\n{body}}}\n");
    let (p, _) = yomi_core::compile(
        &[yomi_core::Source::core("main", &src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    while let Yield::Stop { args, .. } = vm.run().unwrap() {
        out.push(args[0].to_text());
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
    out
}

fn error_codes(body: &str) -> Vec<&'static str> {
    let src = format!("{HELPERS}label start {{\n{body}}}\n");
    match yomi_core::compile(
        &[yomi_core::Source::core("main", &src)],
        &registry(),
        &CompileOptions::default(),
    ) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == yomi_core::Severity::Error)
            .map(|d| d.code.as_str())
            .collect(),
    }
}

// @spec: block-arg.eval-order collect-block.let-scope block-arg.multi-line-reading block-arg.bracket
#[test]
fn the_block_is_evaluated_after_the_arguments_and_writes_the_locals_outside() {
    let out = shown(
        "    let mut notes: list<str> = []\n    let mut count = 0\n    let a = join(note(&mut notes, \"頭\")) {\n        let inner = \"一\"\n        note(&mut notes, inner)\n        count += 1\n        \"二\"\n    }\n    let p = P {\n        x: 1,\n        y: 2,\n    }\n    @ui::say(\"${a} ${notes[0]}${notes[1]} ${count} ${p.x + p.y}\")\n",
    );
    assert_eq!(out, ["頭一二 頭一 1 3"]);
    assert_eq!(
        error_codes(
            "    let a = join(\"\") {\n        let inner = \"一\"\n        inner\n    }\n    @ui::say(inner)\n"
        ),
        ["unknown_name"]
    );
}

// @spec: collect-block.one-line collect-block.generic fn-block.one-line block-arg.line-kind
#[test]
fn one_line_blocks_take_lets_and_expressions_between_semicolons() {
    let out = shown(
        "    let b = join(\"\") { \"a\"; let t = \"b\"; t }\n    let w = wrap() { 1; 2 }\n    let f = [1, 2, 3].fold(0) { acc, x => let d = x * 2; acc + d }\n    wrap { 1 }\n    @ui::say(\"${b} ${w.len()} ${f}\")\n",
    );
    assert_eq!(out, ["ab 2 12"]);
    assert!(!error_codes("    let b = join(\"\") { if true { \"a\" }; \"b\" }\n").is_empty());
    assert!(error_codes("    let w = wrap() { None }\n").contains(&"cannot_infer_type"));
}

// @spec: fn-block.lambda-rules
#[test]
fn a_function_block_follows_the_rules_of_a_lambda() {
    assert_eq!(
        error_codes(
            "    let mut total = 0\n    let f = [1, 2].map() { x =>\n        total += x\n        x\n    }\n"
        ),
        ["assign_in_lambda"]
    );
    assert_eq!(
        error_codes(
            "    let f = [1, 2].map() { x =>\n        @ui::say(\"止まる\")\n        x\n    }\n"
        ),
        ["not_allowed_in_fn"]
    );
    // A captured variable is a copy of the value
    let out = shown(
        "    let mut base = 10\n    let add = |x: int| x + base\n    base = 20\n    let ys = [1].map() { x => add(x) + base }\n    @ui::say(\"${ys[0]}\")\n",
    );
    assert_eq!(out, ["31"]);
}
