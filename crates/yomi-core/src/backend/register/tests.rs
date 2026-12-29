//! Unit tests of the limits of the register backend: the size of an instruction and the number of registers of a label.

use super::*;
use crate::{DiagArg, DiagCode, Registry, compile_modules};

#[test]
fn instructions_fit_in_16_bytes() {
    assert!(
        core::mem::size_of::<RegOp>() <= 16,
        "{}",
        core::mem::size_of::<RegOp>()
    );
}

// @spec: vm-code.register-limit
#[test]
fn label_exceeding_register_limit_is_error() {
    // The local variables alone reach the limit, and the temporaries of an expression that builds a `list` exceed it
    let mut src = String::from("label start {\n");
    for i in 0..MAX_REGS - 1 {
        src.push_str(&format!("  let v{i} = {i}\n"));
    }
    src.push_str("  let w = [1]\n}\n");
    let Err(diags) = compile_modules(&[("main", &src)], &Registry::new()) else {
        panic!("上限を超えるはず");
    };
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0].code, DiagCode::TooManyRegisters);
    assert_eq!(
        diags[0].args,
        vec![("limit", DiagArg::Int(i64::from(MAX_REGS)))]
    );
    // The position of the label name
    assert_eq!((diags[0].line, diags[0].col), (1, 7));
}

#[test]
fn label_with_exactly_max_registers_compiles() {
    let mut src = String::from("label start {\n");
    for i in 0..MAX_REGS - 1 {
        src.push_str(&format!("  let v{i} = 0\n"));
    }
    src.push_str("}\n");
    let p = compile_modules(&[("main", &src)], &Registry::new()).expect("コンパイルできる");
    assert_eq!(p.labels[0].reg.regs, MAX_REGS - 1);
}
