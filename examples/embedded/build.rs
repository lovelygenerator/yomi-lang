//! Puts `memory.x` where the linker script of `cortex-m-rt` finds it, and, unless the board compiles the script itself
//! (feature `compiler`), compiles `src/device.yomi` here on the PC into the program the board reads.

extern crate alloc;

use std::{env, fs, path::PathBuf};

include!("src/registry.rs");

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    fs::copy("memory.x", out.join("memory.x")).expect("memory.x is readable");
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=memory.x");
    println!("cargo:rerun-if-changed=src/device.yomi");
    println!("cargo:rerun-if-changed=src/registry.rs");

    let reg = registry().expect("the registry is valid");
    let source = fs::read_to_string("src/device.yomi").expect("src/device.yomi is readable");
    let (program, _warnings) = yomi_core::compile(
        &[yomi_core::Source::core("device", &source)],
        &reg,
        &yomi_core::CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("src/device.yomi does not compile: {d:?}"));
    let bytes = program.to_bytes(&reg).expect("the program is small");
    fs::write(out.join("device.program"), bytes).expect("OUT_DIR is writable");
}
