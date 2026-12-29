//! Waits and calls that stop written in the heads of statements, and how the formatter keeps them.

use super::*;

#[cfg(feature = "fmt")]
#[test]
fn formatter_roundtrips_select_send_scope_and_inline_spawn() {
    let src = "\
label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel(1)
  scope {
    let f = spawn {
      tx.send(1)
    }
    select {
      tx.send(2) => {
        out sent
      }
      let v = rx.recv() => {
        out ${v.unwrap_or(0)}
      }
      f.join() => out joined
      else => out none
    }
  }
}
";
    let formatted =
        yomi_core::tools::format::format_source(&[yomi_core::Source::core("main", src)], "main")
            .unwrap();
    let again = yomi_core::tools::format::format_source(
        &[yomi_core::Source::core("main", &formatted)],
        "main",
    )
    .unwrap();
    assert_eq!(formatted, again);
    assert!(formatted.contains("tx.send(2) =>"));
    assert!(formatted.contains("scope {"));
}

const WAIT_FORMS: &str = "\
struct Post { rx: Receiver<int> }

label feed(tx: Sender<int>) -> int {
  defer tx.close()
  for i in 1..=2 {
    out f${i}
    tx.send(i)
  }
  return 9
}

label sum(a: Fiber<int>, b: Fiber<int>) -> Result<int, JoinError> {
  let x = a.join()?
  b.join()?
  return Ok(x)
}

label start {
  let (tx, rx): (Sender<int>, Receiver<int>) = channel()
  let post = Post { rx }
  let f = spawn feed(tx)
  while let Some(v) = {recv post.rx} {
    out v${v}
  }
  let fs = [f]
  match {join fs[0]} {
    Ok(n) => {
      out m${n}
    }
    Err(_) => {}
  }
  let g = spawn feed(tx)
  g.cancel()
  if let Ok(n) = {join g} {
    out never${n}
  } else if let Ok(n) = {join f} {
    out e${n}
  }
  let Ok(n) = {join f} else {
    end
  }
  let last = {join f}
  let none = call sum(f, g)
  out l${last.unwrap_or(0) + n} ${none.is_err()}
  select {
    let r = {join f} => out s${r.unwrap_or(0)}
  }
}
";

/// `WAIT_FORMS` with the waits written before their target, or as methods.
fn wait_forms(prefix: bool) -> String {
    let mut out = WAIT_FORMS.to_string();
    for (place, word) in [
        ("post.rx", "recv"),
        ("fs[0]", "join"),
        ("g", "join"),
        ("f", "join"),
    ] {
        let to = if prefix {
            format!("{word} {place}")
        } else {
            format!("{place}.{word}()")
        };
        out = out.replace(&format!("{{{word} {place}}}"), &to);
    }
    out
}

// @spec: wait.positions
#[test]
fn waits_in_the_heads_of_statements_run_and_survive_saves() {
    let reg = registry();
    let prog = compile_ok(&wait_forms(true));
    let mut whole = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let expected = trace(&mut whole);
    assert_eq!(
        expected,
        vec![
            t("out f1", 1),
            t("out f2", 1),
            t("out v1", 0),
            t("out v2", 0),
            t("out m9", 0),
            t("out e9", 0),
            t("out l18 true", 0),
            t("out s9", 0)
        ]
    );
    for skip in 0..expected.len() {
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let mut out = run_to(&mut vm, skip);
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let (mut loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        assert_ne!(report.resolved_by, ResolvedBy::LabelStart, "skip {skip}");
        assert!(
            report
                .fibers
                .iter()
                .all(|(_, l)| matches!(l, FiberLoad::Resolved(_))),
            "skip {skip}: {:?}",
            report.fibers
        );
        let Some(Yield::Stop { args, fiber, .. }) = loaded.current().cloned() else {
            panic!("止まっている");
        };
        out.push((args[0].to_text(), fiber.get()));
        loaded.resume(Input::Return(Value::Unit)).unwrap();
        out.extend(trace(&mut loaded));
        assert_eq!(out, expected, "skip {skip}");
    }
}

// @spec: wait.question
#[test]
fn question_after_a_wait_runs_the_defers_of_the_label() {
    let reg = registry();
    let prog = compile_ok(
        "label w() -> int {\n  stay\n  return 1\n}\n\nlabel first(f: Fiber<int>, tx: Sender<int>) -> Result<int, JoinError> {\n  defer tx.close()\n  let x = f.join()?\n  return Ok(x)\n}\n\nlabel start {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  let f = spawn w()\n  f.cancel()\n  let r = call first(f, tx)\n  let sent = recv rx\n  done ${r.is_err()} ${sent.is_none()}\n}\n",
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(trace(&mut vm), vec![t("done true true", 0)]);
}

// @spec: wait.positions
#[test]
fn waits_in_the_heads_of_statements_of_a_collecting_block() {
    let reg = registry();
    let src = "label feed(tx: Sender<int>) {\n  defer tx.close()\n  for i in 1..=2 {\n    f${i}\n    tx.send(i)\n  }\n}\n\nlabel start {\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  let f = spawn feed(tx)\n  let xs: list<int> = collect {\n    0\n    while let Some(v) = recv rx {\n      v * 10\n    }\n    match join f {\n      Ok(_) => 5,\n      Err(_) => 6,\n    }\n  }\n  ${xs}\n}\n";
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let expected = vec![t("f1", 1), t("f2", 1), t("[0, 10, 20, 5]", 0)];
    assert_eq!(trace(&mut vm), expected);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = run_to(&mut vm, 1);
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (mut loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    out.push(t("f2", 1));
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    out.extend(trace(&mut loaded));
    assert_eq!(out, expected);
}

#[cfg(feature = "fmt")]
#[test]
fn the_formatter_keeps_the_form_of_a_wait() {
    let src = "label w() -> int {\n    return 1\n}\n\nlabel g(h: Fiber<int>, rx: Receiver<int>) -> Option<int> {\n    join   h\n    h.join()\n    h.join()?\n    let a = recv  rx\n    while let Some(v) = recv  rx { let _w = v }\n    match join h {\n        Some(_) => join h,\n        None => rx.recv(),\n    }\n    select {\n        let r = join  h => {}\n        recv  rx if a.is_none() => {}\n        h.join() => {}\n    }\n    return Some(1)\n}\n";
    let fmt = |s: &str| {
        yomi_core::tools::format::format_source(&[yomi_core::Source::core("main", s)], "main")
    };
    let formatted = fmt(src).unwrap();
    for line in [
        "    join h\n    h.join()\n    h.join()?\n    let a = recv rx\n",
        "while let Some(v) = recv rx {",
        "match join h {",
        "Some(_) => join h",
        "None => rx.recv()",
        "let r = join h => {",
        "recv rx if a.is_none() => {",
        "        h.join() => {",
    ] {
        assert!(formatted.contains(line), "{line}\n{formatted}");
    }
    assert_eq!(fmt(&formatted).unwrap(), formatted);
}

// @spec: load.fibers.wait-position
#[test]
fn a_flow_waiting_before_it_declares_a_handle_goes_on_after_a_load() {
    let reg = registry();
    for later in [
        "let g = spawn feed(tx)\n  g.cancel()",
        "let p = Post { rx }\n  let n = p.rx.len()",
        "let (_a, _b): (Sender<int>, Receiver<int>) = channel()",
    ] {
        let src = format!(
            "struct Post {{ rx: Receiver<int> }}\n\nlabel feed(tx: Sender<int>) {{\n  defer tx.close()\n  f1\n  tx.send(1)\n}}\n\nlabel start {{\n  let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n  spawn feed(tx)\n  let v = rx.recv()\n  {later}\n  m${{v.unwrap_or(0)}}\n}}\n"
        );
        let prog = compile_ok(&src);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let (mut loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        assert_eq!(
            report.fibers,
            vec![(FiberId::MAIN, FiberLoad::Resolved(ResolvedBy::Hash))],
            "{later}"
        );
        loaded.resume(Input::Return(Value::Unit)).unwrap();
        assert_eq!(trace(&mut loaded), vec![t("m1", 0)], "{later}");
    }
}

const CALL_FORMS: &str = "\
label load(id: int) -> Option<int> {
  load ${id}
  if id > 2 { return None }
  return Some(id * 10)
}

label chain(id: int) -> Option<int> {
  defer @tick()
  call load(id)?
  let v = call load(id + 1)?
  return call load(v / 10)
}

label tail(f: Fiber<int>) -> Result<int, JoinError> {
  return f.join()
}

label ask() -> int {
  return @pick(\"ask\")
}

label pass(id: int) -> Option<int> {
  return Some(id)
}

label try_return(id: int) -> int {
  if let Some(v) = call pass(id) {
    return v
  }
  return 0
}

label start {
  match @pick(\"m\") {
    7 => {
      seven
    }
    _ => {
      other
    }
  }
  if let Some(v) = call load(3) {
    never ${v}
  } else if let 7 = @pick(\"e\") {
    eseven
  }
  let mut i = 1
  while let Some(v) = call load(i) {
    i += 1
    w${v}
  }
  let f = spawn try_return(5)
  let a = call chain(1)
  let b = call tail(f)
  let c = call ask()
  sum ${a.unwrap_or(0)} ${b.unwrap_or(0)} ${c}
}

fn tick() {}
";

/// Answers the stop point the VM is at (`pick` with 7) and gives its first argument. `None` at the end.
fn answer(vm: &mut Vm<'_>) -> Option<String> {
    let at = vm.current().cloned();
    let Yield::Stop { args, .. } = at.unwrap_or_else(|| vm.run().unwrap()) else {
        return None;
    };
    let text = args[0].to_text();
    let v = if ["m", "e", "ask"].contains(&text.as_str()) {
        Value::Int(7)
    } else {
        Value::Unit
    };
    vm.resume(Input::Return(v)).unwrap();
    Some(text)
}

#[test]
fn calls_that_stop_run_in_the_heads_of_statements_and_survive_saves() {
    let mut reg = registry();
    reg.stop::<(String,), i64>("pick").unwrap();
    let prog = util::compile_ok(CALL_FORMS, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let expected: Vec<String> = core::iter::from_fn(|| answer(&mut vm)).collect();
    let want =
        "m|seven|load 3|e|eseven|load 1|w10|load 2|w20|load 3|load 1|load 2|load 2|ask|sum 20 5 7";
    assert_eq!(expected.join("|"), want);
    for skip in 0..expected.len() {
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let mut out: Vec<String> = (0..skip).filter_map(|_| answer(&mut vm)).collect();
        vm.run().unwrap();
        let bytes = vm.save().unwrap();
        let (mut loaded, report) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
        assert_ne!(report.resolved_by, ResolvedBy::LabelStart, "skip {skip}");
        out.extend(core::iter::from_fn(|| answer(&mut loaded)));
        assert_eq!(out, expected, "skip {skip}");
    }
}

#[test]
fn calls_that_stop_are_errors_in_the_middle_of_an_expression() {
    for (line, code) in [
        (
            "if let Some(x) = call f() && x > 0 { end }",
            "call_in_expression",
        ),
        ("if let Some(x) = call f()? { end }", "unexpected_token"),
        (
            "let x = match call f() { Some(v) => v, None => 0 }",
            "call_in_expression",
        ),
        ("return Some(call f())", "call_in_expression"),
        ("return spawn f()", "spawn_in_expression"),
        ("let x = spawn f()?", "unexpected_token"),
        ("return call f() { end }", "unexpected_token"),
        ("if @pick(\"a\") == 7 { end }", "invalid_command_use"),
    ] {
        let mut reg = registry();
        reg.stop::<(String,), i64>("pick").unwrap();
        let src = format!(
            "label f() -> Option<int> {{\n  return None\n}}\n\nlabel g() -> Option<int> {{\n  {line}\n  return None\n}}\n\nlabel start {{\n  let r = call g()\n}}\n"
        );
        assert_eq!(util::error_codes(&src, &reg).first(), Some(&code), "{line}");
    }
}

#[cfg(feature = "fmt")]
#[test]
fn the_formatter_writes_calls_that_stop_in_the_heads_of_statements() {
    let src = "label f() -> Option<int> {\n    call  g()?\n    if let Some(x) = call  g() { return Some(x) }\n    while let Some(_) = @ask( 1 ) { continue }\n    match call  g() {\n        Some(_) => return @ask( 2 ),\n        None => return call  g()?,\n    }\n}\n";
    let fmt = |s: &str| {
        yomi_core::tools::format::format_source(&[yomi_core::Source::core("main", s)], "main")
    };
    let formatted = fmt(src).unwrap();
    for line in [
        "    call g()?\n",
        "if let Some(x) = call g() {",
        "while let Some(_) = @ask(1) {",
        "match call g() {",
        "Some(_) => return @ask(2)",
        "None => return call g()?",
    ] {
        assert!(formatted.contains(line), "{line}\n{formatted}");
    }
    assert_eq!(fmt(&formatted).unwrap(), formatted);
}
