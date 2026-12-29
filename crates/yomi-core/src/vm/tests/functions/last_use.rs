//! Moving a local variable out on its last read: the results must not change.

use super::*;

const GROW: &str = "fn grow(mut xs: list<int>, n: int) -> list<int> {\n  xs.push(n)\n  return xs\n}\nfn both(a: list<int>, b: list<int>) -> int {\n  return a.len() * 10 + b.len()\n}\n";

#[test]
fn only_the_last_read_is_moved() {
    let takes = |body: &str| {
        let src = format!(
            "{GROW}fn used(xs: list<int>) -> int {{\n{body}\n}}\nlabel start {{\n  ${{used([1])}}\n}}\n"
        );
        let prog = compile_ok(&src);
        let used = prog.fns.iter().find(|f| f.name == "used").unwrap();
        ops_of(&used.reg)
            .iter()
            .filter(|op| matches!(op, RegOp::Take { .. }))
            .count()
    };
    assert_eq!(takes("  return grow(xs, 1).len()"), 1);
    assert_eq!(
        takes("  let n = grow(xs, 1).len()\n  return n + grow(xs, 2).len()"),
        1
    );
    assert_eq!(takes("  return both(grow(xs, 1), grow(xs, 2))"), 0);
}
