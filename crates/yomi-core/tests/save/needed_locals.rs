//! Which edits of the local variables keep a saved position: only those read after it have to be there (host 04-save, 4.6).

use crate::util::{compile_ok, text_of, ui_registry};
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice], |_| {})
}

/// Goes on to the line `HERE` (answering with the first option).
fn run_to_here<'a>(prog: &'a Program, reg: &'a Registry) -> Vm<'a> {
    let mut vm = Vm::new(prog, reg, VmConfig::default()).unwrap();
    for _ in 0..20 {
        let y = vm.run().unwrap();
        if stop_text(&y).contains("HERE") {
            return vm;
        }
        answer(&mut vm);
    }
    panic!("HERE is not reached");
}

fn stop_text(y: &Yield) -> String {
    match y {
        Yield::Stop { args, .. } if matches!(args[0], Value::List(_)) => args[0].to_text(),
        y => text_of(y),
    }
}

fn answer(vm: &mut Vm<'_>) {
    let choice =
        matches!(vm.current(), Some(Yield::Stop { args, .. }) if matches!(args[0], Value::List(_)));
    let v = if choice { Value::Int(0) } else { Value::Unit };
    vm.resume(Input::Return(v)).unwrap();
}

/// Saves at `HERE` of `old` and goes on in `new`: the lines from there to the end, or the variables that were lost.
fn edit(old: &str, new: &str) -> Result<String, String> {
    let reg = registry();
    let (old, new) = (compile_ok(old, &reg), compile_ok(new, &reg));
    let vm = run_to_here(&old, &reg);
    let loaded = Vm::load(&new, &reg, VmConfig::default(), &vm.save().unwrap());
    assert_eq!(vm.reload(&new).is_ok(), loaded.is_ok());
    let (mut vm, _) = loaded.map_err(|e| {
        assert_eq!(e.kind.code(), "position_lost");
        assert_eq!(vm.reload_lost_locals(&new), e.locals);
        e.locals.join(" ")
    })?;
    let mut lines = vec![stop_text(vm.current().unwrap())];
    for _ in 0..30 {
        answer(&mut vm);
        match vm.run().unwrap() {
            y @ Yield::Stop { .. } => lines.push(stop_text(&y)),
            _ => break,
        }
    }
    Ok(lines.join(" "))
}

fn label(body: &str) -> String {
    format!("label start {{\n{body}\n}}\n")
}

/// [`edit`] of the body of one label.
fn body(old: &str, new: &str) -> Result<String, String> {
    edit(&label(old), &label(new))
}

fn kept(lines: &str) -> Result<String, String> {
    Ok(lines.to_string())
}

fn lost(names: &str) -> Result<String, String> {
    Err(names.to_string())
}

// @spec: load.locals.needed load.locals.not-needed
#[test]
fn variables_not_read_after_the_position_can_be_changed() {
    let old = "let a = 1\nlet b = 2\nHERE #h\nb${b}";
    for new in [
        // After the position
        "let a = 1\nlet b = 2\nHERE #h\nlet c = 3\nb${b + c - 3}",
        "let a = 1\nlet b = 2\nHERE #h\nfor i in 0..1 {\nlet d = i\nb${b + d}\n}",
        // Before it, but not read after it
        "let z = 9\nlet a = z\nlet b = 2\nHERE #h\nb${b}",
        "let b = 2\nHERE #h\nb${b}",
        "let a = \"s\"\nlet b = 2\nHERE #h\nb${b}",
        "let a = 1\nlet b = 2\nHERE #h\nlet a = 5\nb${b + a - 5}",
    ] {
        assert_eq!(body(old, new), kept("HERE b2"), "{new}");
    }
    // Written before it is read
    let new = "let mut b = \"s\"\nHERE #h\nb = \"t\"\nb${b}";
    assert_eq!(body(old, new), kept("HERE bt"));
}

// @spec: load.locals.needed-missing load.locals.from load-error.locals reload.lost-locals load.locals.not-in-schema
#[test]
fn a_variable_read_after_the_position_must_be_in_the_save() {
    let old = "let a = 1\nHERE #h\na${a}";
    let new = "let a = 1\nlet b = 2\nHERE #h\na${a + b}";
    assert_eq!(body(old, new), lost("main::start::b"));
    let new = "let c = 1\nHERE #h\na${c}";
    assert_eq!(body(old, new), lost("main::start::c"));
    let new = "let a = \"s\"\nHERE #h\na${a}";
    assert_eq!(body(old, new), lost("main::start::a"));
    // In the arguments of the stop point itself
    let new = "let a = 1\nlet b = 2\nHERE ${b} #h\na${a}";
    assert_eq!(body(old, new), lost("main::start::b"));
    // Only on one of the ways from there
    let new = "let a = 1\nlet b = 2\nHERE #h\nif a > 1 {\nb${b}\n}\na${a}";
    assert_eq!(body(old, new), lost("main::start::b"));
}

// @spec: load.locals.needed-missing save.locals.held
#[test]
fn a_variable_declared_after_the_position_when_saved_has_no_value_to_go_on_with() {
    let old = "let a = 1\nHERE #h\nlet z = 3\na${a + z}";
    let new = "let a = 1\nlet z = 3\nHERE #h\na${a + z}";
    assert_eq!(body(old, new), lost("main::start::z"));
    assert_eq!(body(new, old), kept("HERE a4"));
    // Its scope ended before the position
    let old = "let mut a = 1\nif a > 0 {\nlet z = 3\na = z\n}\nHERE #h\na${a}";
    let new = "let mut a = 1\nlet z = 3\nHERE #h\na${a + z}";
    assert_eq!(body(old, new), lost("main::start::z"));
}

// @spec: load.locals.shadowed
#[test]
fn variables_of_the_same_name_are_matched_from_the_outside() {
    let nested = |outer: &str, inner: &str| {
        format!("let a = {outer}\nif true {{\nlet a = {inner}\nHERE #h\ni${{a}}\n}}\nout${{a}}")
    };
    assert_eq!(
        body(&nested("1", "2"), &nested("1", "2")),
        kept("HERE i2 out1")
    );
    let added = format!("let n = 0\n{}\nlet m = 0\nm${{m}}", nested("1", "2"));
    assert_eq!(body(&nested("1", "2"), &added), kept("HERE i2 out1 m0"));
    // Not known which of the two the only one is
    let one = "let a = 1\nif true {\nHERE #h\ni${a}\n}\nout${a}";
    assert_eq!(body(&nested("1", "2"), one), lost("main::start::a"));
    assert_eq!(body(one, &nested("1", "2")), lost("main::start::a"));
}

// @spec: load.locals.for
#[test]
fn the_loops_around_the_position_go_on() {
    let old = "let xs = [1, 2]\nfor x in xs {\nfor y in 0..2 {\nHERE ${x}${y} #h\n}\n}\nend";
    let rest = kept("HERE 10 HERE 11 HERE 20 HERE 21");
    assert_eq!(body(old, old), rest);
    let before = format!("for q in 0..3 {{\nlet w = q\n}}\n{old}");
    assert_eq!(body(old, &before), rest);
    assert_eq!(body(&before, old), rest);
    let inside = old.replace("for y", "for _q in 0..1 {\n}\nfor y");
    assert_eq!(body(old, &inside), rest);
    // One more loop around it has no place to go on from
    let around = old
        .replace("for y", "for _q in 0..1 {\nfor y")
        .replace("\n}\n}\nend", "\n}\n}\n}\nend");
    assert_eq!(body(old, &around), lost(""));
    // What the next round reads is needed
    let next = "let xs = [1, 2]\nlet mut n = 0\nfor x in xs {\nfor y in 0..2 {\nif n > 5 {\nend\n}\nHERE ${x}${y} #h\nn = n + 1\n}\n}\nend";
    assert_eq!(body(old, next), lost("main::start::n"));
}

// @spec: position.frame.locals-mismatch
#[test]
fn the_callers_need_what_they_read_after_the_call() {
    let src = |before: &str, after: &str| {
        format!(
            "label start {{\nlet a = 1\n{before}\nlet r = call f(a)\nr${{r}}\n{after}\n}}\nlabel f(n: int) -> int {{\nHERE #h\nreturn n + 1\n}}\n"
        )
    };
    let old = src("", "a${a}");
    assert_eq!(edit(&old, &old), kept("HERE r2 a1"));
    assert_eq!(
        edit(&old, &src("let b = 2", "let c = 3\na${c}")),
        kept("HERE r2 a3")
    );
    assert_eq!(
        edit(&old, &src("let b = 2", "b${b}")),
        lost("main::start::b")
    );
    // The arguments were already passed
    let passed = old
        .replace("let a = 1", "let a = 1\nlet k = 5")
        .replace("f(a)", "f(k)");
    assert_eq!(
        edit(&passed, &passed.replace("let k = 5", "let k = 2 + 3")),
        kept("HERE r6 a1")
    );
}

// @spec: position.frame.locals-mismatch load.locals.block
#[test]
fn a_block_of_a_label_call_needs_what_the_block_and_the_caller_read() {
    let src = |before: &str, inside: &str, after: &str| {
        format!(
            "label start {{\nlet a = 1\n{before}\ncall twice() {{ n =>\nHERE ${{n}} #h\n{inside}\n}}\n{after}\n}}\nlabel twice() yields(int) {{\nlet k = 7\nyield(1)\nyield(2)\nk${{k}}\n}}\n"
        )
    };
    let old = src("", "i${a}", "out${a}");
    let rest = kept("HERE 1 i1 HERE 2 i1 k7 out1");
    assert_eq!(edit(&old, &old), rest);
    assert_eq!(
        edit(
            &old,
            &src(
                "let b = 0",
                "let c = 0\ni${a + c}",
                "let d = 0\nout${a + d}"
            )
        ),
        rest
    );
    assert_eq!(
        edit(&old, &src("let b = 0", "i${a + b}", "out${a}")),
        lost("main::start::b")
    );
    assert_eq!(
        edit(&old, &src("let b = 0", "i${a}", "out${a + b}")),
        lost("main::start::b")
    );
    // The label running the block waits at its `yield`
    let more = old.replace("let k = 7", "let k = 7\nlet m = 1");
    assert_eq!(edit(&old, &more), rest);
    let read = more.replace("k${k}", "k${k + m}");
    assert_eq!(edit(&old, &read), lost("main::twice::m"));
}

// @spec: position.frame.locals-mismatch
#[test]
fn a_block_in_a_block_shares_the_variables_of_the_label() {
    let src = |before: &str, inside: &str| {
        format!(
            "label start {{\nlet a = 1\n{before}\ncall once() {{\nlet b = 2\ncall once() {{\nlet c = 3\nHERE #h\nc${{c + b + a}}\n}}\nb${{b}}\n{inside}\n}}\na${{a}}\n}}\nlabel once() yields {{\nyield\n}}\n"
        )
    };
    let old = src("", "");
    assert_eq!(edit(&old, &old), kept("HERE c6 b2 a1"));
    assert_eq!(
        edit(&old, &src("let z = 0", "let y = 4\ny${y}")),
        kept("HERE c6 b2 y4 a1")
    );
    assert_eq!(
        edit(&old, &src("let z = 0", "z${z}")),
        lost("main::start::z")
    );
}

// @spec: load.locals.needed load.locals.needed-missing load.locals.from
#[test]
fn the_other_flows_need_what_they_read_after_what_they_wait_for() {
    // The main flow waits; `w` is at the stop point
    let src = |wait: &str, before: &str, after: &str| {
        format!("label start {{\nlet (tx, rx): (Sender<int>, Receiver<int>) = channel(1)\ntx.send(0)\nlet a = 1\n{before}\nlet f = spawn w(tx, rx)\n{wait}\na${{a}}\n{after}\n}}\nlabel w(tx: Sender<int>, rx: Receiver<int>) {{\nHERE #h\ntx.try_recv_dummy\n}}\n")
            .replace("tx.try_recv_dummy", match wait {
                "tx.send(5)" => "let _x = rx.recv()",
                _ => "let _y = tx.try_send(8)",
            })
    };
    for wait in [
        "let r = join f\nif r.is_err() {\nerr\n}",
        "let q = rx.recv()\nlet r = rx.recv()\nr${r.unwrap_or(0)}",
        "tx.send(5)",
        "let q = rx.recv()\nselect {\nlet v = rx.recv() => {\nv${v.unwrap_or(0)}\n}\n}",
    ] {
        let old = src(wait, "", "");
        let rest = edit(&old, &old);
        assert!(
            rest.as_ref().is_ok_and(|r| r.ends_with("a1")),
            "{wait}: {rest:?}"
        );
        assert_eq!(
            edit(&old, &src(wait, "let b = 2", "let c = 0\nif c > 0 {\nc\n}")),
            rest,
            "{wait}"
        );
        assert_eq!(
            edit(&old, &src(wait, "let b = 2", "b${b}")),
            lost("main::start::b"),
            "{wait}"
        );
    }
}

// @spec: load.locals.needed load.locals.needed-missing
#[test]
fn a_choice_needs_what_its_options_and_their_blocks_read() {
    let src = |before: &str, first: &str, inside: &str| {
        format!(
            "let a = 1\n{before}\nchoice {{\n\"HERE {first}\" => {{\none${{a}}\n{inside}\n}}\n\"no\" => {{\ntwo\n}}\n}}\nend"
        )
    };
    let old = src("", "x", "");
    assert_eq!(body(&old, &old), kept("[HERE x, no] one1"));
    assert_eq!(
        body(&old, &src("let b = 2", "x", "let c = 3\nc${c}")),
        kept("[HERE x, no] one1 c3")
    );
    assert_eq!(
        body(&old, &src("let b = 2", "x", "b${b}")),
        lost("main::start::b")
    );
}

// @spec: load.locals.needed-missing load.locals.defer
#[test]
fn what_a_defer_reads_is_needed_because_a_waiting_flow_can_be_cancelled() {
    // The body runs only when the flow is cancelled
    let src = |before: &str, read: &str| {
        format!(
            "save var total: int = 0\nlabel start {{\nlet f = spawn w()\nmain ${{total}}\nlet _r = join f\n}}\nlabel w {{\nlet a = 1\n{before}\ndefer total = total + {read}\nwhile true {{\nHERE #h\n}}\n}}\n"
        )
    };
    let old = src("", "a");
    let rest = edit(&old, &old);
    assert!(rest.is_ok());
    assert_eq!(edit(&old, &src("let b = 2", "a")), rest);
    assert_eq!(edit(&old, &src("let b = 2", "b")), lost("main::w::b"));
}

// @spec: load.locals.sender
#[test]
fn a_variable_with_a_sender_needs_a_place_because_dropping_it_closes_the_channel() {
    let old = "let (tx, rx): (Sender<int>, Receiver<int>) = channel()\nlet _k = tx\nHERE #h\nselect {\nlet v = rx.recv() => {\nv${v.unwrap_or(0)}\n}\nelse => {\nopen\n}\n}";
    assert_eq!(body(old, old), kept("HERE open"));
    let added = old.replace("HERE", "let _n = 0\nHERE");
    assert_eq!(body(old, &added), kept("HERE open"));
    let removed = old.replace("let _k = tx\n", "");
    assert_eq!(body(old, &removed), lost("main::start::_k"));
}

// @spec: load.locals.needed
#[test]
fn a_function_value_goes_on() {
    let old = "let f = |x: int| x + 1\nHERE #h\nf${f(1)}";
    assert_eq!(body(old, old), kept("HERE f2"));
    let new = old.replace("HERE", "let b = 2\nHERE") + "\nlet c = 3\nc${c}";
    assert_eq!(body(old, &new), kept("HERE f2 c3"));
    assert_eq!(
        body(old, &new.replace("c${c}", "b${b + c}")),
        lost("main::start::b")
    );
}

// @spec: load.locals.contract
#[test]
fn the_condition_values_of_ensures_are_not_needed() {
    let old = "label start {\nlet r = call f(3)\nr${r}\n}\nlabel f(n: int) -> int {\nHERE #h\nreturn n + 1\n}\n";
    let new = old.replace("label f", "#[ensures(|r| r > n)]\nlabel f");
    assert_eq!(edit(old, &new), kept("HERE r4"));
    assert_eq!(edit(&new, old), kept("HERE r4"));
}
