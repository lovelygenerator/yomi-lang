//! Moving a local variable out on its last read: the results must not change.

use super::*;

const GROW: &str = "fn grow(mut xs: list<int>, n: int) -> list<int> {\n  xs.push(n)\n  return xs\n}\nfn both(a: list<int>, b: list<int>) -> int {\n  return a.len() * 10 + b.len()\n}\n";

#[test]
fn passing_a_variable_and_writing_it_back_works() {
    let body = "  let mut xs: list<int> = []\n  for i in range(0, 5) {\n    xs = grow(xs, i)\n  }\n  ${xs}";
    assert_eq!(one(GROW, body), "[0, 1, 2, 3, 4]");
}

#[test]
fn the_same_variable_twice_in_one_call_keeps_both_values() {
    assert_eq!(one(GROW, "  let xs = [1, 2]\n  ${both(xs, xs)}"), "22");
    assert_eq!(
        one(GROW, "  let xs = [1, 2]\n  ${both(xs, grow(xs, 3))}"),
        "23"
    );
}

#[test]
fn a_variable_read_again_in_a_loop_is_not_moved() {
    let body = "  let xs = [1, 2]\n  let mut t = 0\n  for i in range(0, 3) {\n    t += both(xs, [i])\n  }\n  ${t} ${xs}";
    assert_eq!(one(GROW, body), "63 [1, 2]");
    let body = "  let xs = [1, 2]\n  let mut i = 0\n  while i < 3 {\n    i += 1\n    if i == 2 {\n      continue\n    }\n    let n = both(xs, [i])\n  }\n  ${xs}";
    assert_eq!(one(GROW, body), "[1, 2]");
}

#[test]
fn a_variable_read_on_one_branch_only_is_safe() {
    let body = "  let xs = [1, 2]\n  let mut n = 0\n  if n == 0 {\n    n = both(xs, [])\n  }\n  ${n} ${xs}";
    assert_eq!(one(GROW, body), "20 [1, 2]");
}

#[test]
fn a_variable_saved_at_a_stop_point_is_not_moved() {
    // `ys` is read before the line and not afterwards, but a save at the line must still hold it
    let src = format!(
        "{GROW}label start {{\n  let ys = [1, 2]\n  let n = both(ys, [])\n  次の行 #a\n  ${{n}} #b\n}}\n"
    );
    let reg = registry();
    let prog = compile_ok(&src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "次の行");
    let bytes = vm.save().unwrap();
    let (mut vm2, _) = Vm::load(&prog, &reg, VmConfig::default(), &bytes).unwrap();
    assert_eq!(run_all(&mut vm2), ["20", "<end>"]);
}

#[test]
fn a_variable_written_before_the_next_stop_point_is_moved() {
    let src = format!(
        "{GROW}label start {{\n  let mut xs: list<int> = []\n  xs = grow(xs, 1)\n  xs = grow(xs, 2)\n  次の行\n  ${{xs}}\n}}\n"
    );
    assert_eq!(texts(&src), ["次の行", "[1, 2]", "<end>"]);
}

#[test]
fn memory_is_counted_after_a_move() {
    // A moved list does not keep counting in the frames below
    let src = "fn grow(xs: list<int>, n: int) -> int {\n  if n == 0 {\n    return xs.len()\n  }\n  return grow(xs, n - 1)\n}\nlabel start {\n  let xs = range(0, 100)\n  ${grow(xs, 200)}\n}\n";
    let t = texts_with(src, VmConfig::default().max_total_bytes(Some(50_000)));
    assert_eq!(t, ["100", "<end>"]);
}

#[test]
fn variables_in_value_blocks_keep_the_values_read_around_them() {
    let body = "  let xs = [1, 2]\n  let same = xs == if xs.len() > 1 { xs } else { [] }\n  let ys = [3]\n  let zs = if same {\n    let t = ys\n    grow(t, 4)\n  } else {\n    []\n  }\n  ${same} ${zs} ${both(xs, match zs.len() { 2 => zs, _ => [] })}";
    assert_eq!(one(GROW, body), "true [3, 4] 22");
}

#[test]
fn a_guard_does_not_move_the_subject_read_by_later_arms() {
    let fns = "fn never(o: Option<list<int>>) -> bool {\n  return false\n}\nfn pick(o: Option<list<int>>) -> int {\n  match o {\n    Some(xs) if never(o) => {\n      return 0\n    }\n    Some(xs) => {\n      return xs.len()\n    }\n    None => {\n      return -1\n    }\n  }\n}\nfn pick2(o: Option<list<int>>) -> int {\n  return match o { Some(xs) if never(o) => 0, Some(xs) => xs.len(), None => -1 }\n}\n";
    assert_eq!(
        one(fns, "  ${pick(Some([7, 8]))} ${pick2(Some([7, 8, 9]))}"),
        "2 3"
    );
}

#[test]
fn a_variable_read_inside_a_later_value_branch_is_not_moved() {
    // In a `fn`, because nothing moves before a stop point of a label
    for (value, want) in [
        ("if n > 0 { xs.len() } else { 0 }", "6"),
        (
            "if let Some(k) = o && k > 0 { xs.len() + k } else { 0 }",
            "9",
        ),
    ] {
        let fns = format!(
            "{GROW}fn used(xs: list<int>, o: Option<int>) -> int {{\n  let n = grow(xs, 3).len()\n  return 1 + n + {value}\n}}\n"
        );
        assert_eq!(one(&fns, "  ${used([1, 2], Some(3))}"), want);
    }
}

#[test]
fn a_variable_read_after_the_loop_that_a_break_leaves_is_not_moved() {
    let body = "  let xs = [1, 2]\n  let mut n = 0\n  for i in 0..3 {\n    n += both(xs, [i])\n    break\n  }\n  ${n} ${xs}";
    assert_eq!(one(GROW, body), "21 [1, 2]");
    let body = "  let xs = [1, 2]\n  let mut n = 0\n  'outer: for i in 0..3 {\n    for j in 0..3 {\n      n += both(xs, [j])\n      break 'outer\n    }\n  }\n  ${n} ${xs}";
    assert_eq!(one(GROW, body), "21 [1, 2]");
}

#[test]
fn a_value_that_a_defer_reads_is_not_moved_out_before_the_defer_runs() {
    let src = "\
fn count(xs: list<int>) -> int { xs.len() }
fn plain(xs: list<int>, log: &mut list<int>) -> list<int> {
  defer log.push(xs.len())
  let ys = xs
  return ys
}
fn early(xs: list<int>, log: &mut list<int>) -> Option<int> {
  let zs = xs.map(|x| x + 1)
  defer {
    log.push(count(zs))
  }
  let moved = zs
  let first = moved.get(5)?
  return Some(first)
}
fn each_time(log: &mut list<int>) -> int {
  let mut n = 0
  for i in 1..3 {
    let xs = [i, i * 2]
    defer log.push(xs[1] * 10)
    n += count(xs)
  }
  return n
}
label start {
  let mut log: list<int> = []
  let a = plain([1, 2, 3], &mut log)
  let b = early([1, 2, 3, 4], &mut log)
  let c = each_time(&mut log)
  ${log} ${a} ${b} ${c}
}
";
    assert_eq!(texts(src)[0], "[3, 4, 20, 40] [1, 2, 3] None 4");
}
