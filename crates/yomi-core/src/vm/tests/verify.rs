//! A program whose instructions do not fit its type declarations is refused when read from bytes.

use alloc::sync::Arc;

use super::util::compile_ok;
use crate::Sugar;
use crate::program::{Program, Reg, RegOp};
use crate::value::TypeKind;
use crate::vm::*;

const SRC: &str = "struct Item { name: str, price: int }
enum Mood { Calm, Angry(int) }
label start {
  let item = Item { name: \"剣\", price: 120 }
  let mood = Mood::Angry(3)
  ${item.price} ${mood}
}
";

fn read_back(p: &Program, reg: &Registry) -> Result<Program, LoadError> {
    Program::from_bytes(&p.to_bytes(reg).unwrap(), reg)
}

// @spec: compiled-check.type-shapes
#[test]
fn an_instruction_that_builds_a_value_must_fit_the_declaration_of_its_type() {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.bind(Sugar::Plain, "ui::say").unwrap();
    let p = compile_ok(SRC, &reg);
    assert!(read_back(&p, &reg).is_ok());

    // The `struct` loses a field: the instruction gives one value too many
    let mut fewer = p.clone();
    let item = fewer.types.iter_mut().find(|t| &*t.name == "main::Item");
    let TypeKind::Struct { fields } = &mut item.expect("the type").kind else {
        panic!("a struct");
    };
    fields.pop();
    let e = read_back(&fewer, &reg).unwrap_err();
    assert_eq!(e.kind.code(), "corrupt", "{e:?}");

    // The variant gains an argument: the instruction gives one too few
    let mut more = p.clone();
    let mood = more.types.iter_mut().find(|t| &*t.name == "main::Mood");
    let TypeKind::Enum { variants } = &mut mood.expect("the type").kind else {
        panic!("an enum");
    };
    variants[1].args.push(Ty::Int);
    let e = read_back(&more, &reg).unwrap_err();
    assert_eq!(e.kind.code(), "corrupt", "{e:?}");
}

const CALLS: &str = "fn add(a: int, b: int) -> int { return a + b }
fn total(xs: list<int>, k: int) -> int {
  let mut t = 0
  for x in xs { t += add(x, k) }
  return t
}
fn main_fn(n: int) -> int {
  let mut xs = [n, 2]
  xs[0] = 5
  let f = |x: int| x + n
  let pair = (f(1), n)
  return total(xs, n) + pair.0
}
label start {
  let _r = main_fn(3)
}
";

/// Changes the first instruction of the `fn`s that `change` takes (it returns whether it did), given its position and the
/// number of registers. The program must then be refused.
fn assert_refused(p: &Program, reg: &Registry, change: impl Fn(&mut RegOp, usize, u32) -> bool) {
    let mut broken = p.clone();
    let changed = broken.fns.iter_mut().any(|f| {
        let code = &mut Arc::make_mut(f).reg;
        let regs = code.regs;
        (code.ops.iter_mut().enumerate()).any(|(pc, op)| change(op, pc, regs))
    });
    assert!(changed, "no such instruction");
    let e = read_back(&broken, reg).unwrap_err();
    assert_eq!(e.kind.code(), "corrupt", "{e:?}");
}

// @spec: compiled-check.indexes
#[test]
fn an_instruction_must_have_the_registers_it_reads_and_a_loop_goes_back() {
    let reg = Registry::new();
    let p = compile_ok(CALLS, &reg);
    assert!(read_back(&p, &reg).is_ok());
    assert_refused(&p, &reg, |op, _, _| match op {
        RegOp::CallFn { n, .. } if *n > 0 => {
            *n -= 1;
            true
        }
        _ => false,
    });
    assert_refused(&p, &reg, |op, _, _| match op {
        RegOp::MakeFn { n, .. } if *n > 0 => {
            *n -= 1;
            true
        }
        _ => false,
    });
    assert_refused(&p, &reg, |op, _, _| match op {
        RegOp::MakeTuple { n, .. } => {
            *n = 0;
            true
        }
        _ => false,
    });
    // What is written to the place follows the index
    assert_refused(&p, &reg, |op, _, regs| match op {
        RegOp::Mutate { start, .. } => {
            *start = (regs - 1) as Reg;
            true
        }
        _ => false,
    });
    assert_refused(&p, &reg, |op, pc, _| match op {
        RegOp::ForNextBack { body, .. } | RegOp::ForRangeBack { body, .. } => {
            *body = pc as u32 + 1;
            true
        }
        _ => false,
    });
}
