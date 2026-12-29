//! Conditions that join `let` and other terms with `&&` in `if`, `else if`, `if` expressions and `while`.

use yomi_core::{CompileOptions, Input, Program, Registry, Source, Value, Vm, VmConfig, Yield};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

/// Compiles `src` as the core language module `main`.
fn core(src: &str, reg: &Registry) -> Program {
    yomi_core::compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{d:?}"))
    .0
}

/// Runs to the end, answering every stop, and returns what was said.
fn said(src: &str) -> Vec<String> {
    let reg = registry();
    let p = core(src, &reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => return out,
        }
    }
}

const ITEMS: &str = "enum Item { Key(int), Coin(int), Empty }

fn at(xs: list<Item>, i: int) -> Option<Item> {
    if i < xs.len() {
        return Some(xs[i])
    }
    return None
}
";

// @spec: let-chain.order let-chain.scope
#[test]
fn if_chains_bind_names_for_the_later_terms_and_the_body() {
    let src = format!(
        "{ITEMS}
label start {{
    let xs = [Item::Key(2), Item::Coin(3), Item::Empty, Item::Key(1)]
    for it in xs {{
        if let Key(k) = it && k > 1 && let true = k < 5 {{
            @ui::say(\"key ${{k}}\")
        }} else if let Coin(c) = it && c > 0 {{
            @ui::say(\"coin ${{c}}\")
        }} else {{
            @ui::say(\"other\")
        }}
    }}
}}
"
    );
    assert_eq!(said(&src), ["key 2", "coin 3", "other", "other"]);
}

// @spec: let-chain.while
#[test]
fn while_let_runs_while_every_term_holds() {
    let src = format!(
        "{ITEMS}
label start {{
    let xs = [Item::Coin(1), Item::Coin(2), Item::Key(9), Item::Coin(4)]
    let mut i = 0
    while let Some(Coin(c)) = at(xs, i) && c < 10 {{
        @ui::say(\"c ${{c}}\")
        i += 1
        if i > 5 {{
            break
        }}
    }}
    let mut j = 0
    while let Some(it) = at(xs, j) {{
        j += 1
        if let Key(_) = it {{
            continue
        }}
        @ui::say(\"j ${{j}}\")
    }}
}}
"
    );
    assert_eq!(said(&src), ["c 1", "c 2", "j 1", "j 2", "j 4"]);
}

// @spec: let-chain.types
#[test]
fn if_expressions_take_chains() {
    let src = "fn kind(x: Option<int>) -> str {
    return if let Some(v) = x && v > 0 && let true = v < 10 { \"small\" } else { \"other\" }
}

label start {
    @ui::say(\"${kind(Some(3))} ${kind(Some(30))} ${kind(Some(-1))} ${kind(None)}\")
}
";
    assert_eq!(said(src), ["small other other other"]);
}

// @spec: let-chain.rhs
#[test]
fn a_let_reads_only_up_to_the_first_and() {
    let src = "label start {
    let a = true
    let b = false
    if let true = a && b {
        @ui::say(\"both\")
    } else {
        @ui::say(\"not both\")
    }
    if let false = (a && b) {
        @ui::say(\"grouped\")
    }
}
";
    assert_eq!(said(src), ["not both", "grouped"]);
}

#[test]
fn saves_inside_a_while_let_body_resume_in_the_loop() {
    let reg = registry();
    let src = "fn next(n: int) -> Option<int> {
    if n < 3 {
        return Some(n + 1)
    }
    return None
}

label start {
    let mut n = 0
    while let Some(m) = next(n) && m != 99 {
        @ui::say(\"n ${m}\")
        n = m
    }
    @ui::say(\"done\")
}
";
    let p = core(src, &reg);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let save = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&p, &reg, VmConfig::default(), &save).unwrap();
    let mut out = Vec::new();
    let mut y = loaded.current().cloned().unwrap();
    while let Yield::Stop { args, .. } = y {
        out.push(args[0].to_text());
        loaded.resume(Input::Return(Value::Unit)).unwrap();
        y = loaded.run().unwrap();
    }
    assert_eq!(out, ["n 2", "n 3", "done"]);
}

#[test]
fn a_chain_with_a_mut_subject_holds_no_stop_whatever_term_has_it() {
    let reg = registry();
    let codes = |head: &str| -> Vec<&'static str> {
        let src = format!(
            "label start {{\n    let mut a = Some(1)\n    let b = Some(2)\n    {head} {{\n        @ui::say(\"${{v}} ${{w}}\")\n        end\n    }}\n}}\n"
        );
        match yomi_core::compile(
            &[Source::core("main", &src)],
            &reg,
            &CompileOptions::default(),
        ) {
            Ok(_) => Vec::new(),
            Err(d) => d.iter().map(|d| d.code.as_str()).collect(),
        }
    };
    for kw in ["if", "while"] {
        assert!(codes(&format!("{kw} let Some(v) = a && let Some(w) = b")).is_empty());
        for (v, w) in [("&mut a", "b"), ("b", "&mut a")] {
            assert_eq!(
                codes(&format!("{kw} let Some(v) = {v} && let Some(w) = {w}")),
                ["stop_in_mut_head"],
                "{kw} {v} {w}"
            );
        }
    }
}
