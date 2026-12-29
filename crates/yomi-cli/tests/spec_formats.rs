//! Checks the format versions written in `spec/host/04-save/` against the bytes that the crate writes.

use std::path::Path;

use yomi_core::{Registry, Source, Sugar, Vm, VmConfig};

/// The format version in the common header (a magic of 4 bytes, then a little-endian `u16`).
fn format_version(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[4], bytes[5]])
}

#[test]
fn the_spec_has_the_current_format_versions() {
    let mut registry = Registry::new();
    registry.stop::<(String,), ()>("ui::say").unwrap();
    registry.bind(Sugar::Plain, "ui::say").unwrap();
    let sources = [Source::script("main", "label start {\n    a\n}\n")];
    let (program, _) = yomi_core::compile(&sources, &registry, &Default::default()).unwrap();
    let compiled = format_version(&program.to_bytes(&registry).unwrap());
    let mut vm = Vm::new(&program, &registry, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let save = format_version(&vm.save().unwrap());
    let persistent = format_version(&vm.save_persistent().unwrap());

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("spec/host/04-save");
    let written = [
        (
            "02-structure.md",
            format!(
                "いまはセーブ {save}・永続データ {persistent}・コンパイル済みのプログラム {compiled}。"
            ),
        ),
        ("02-structure.md", format!("いまの版数（{save}）")),
        ("03-body.md", format!("形式の版数は {save}。")),
        ("05-persistent.md", format!("形式の版数 {persistent}。")),
    ];
    for (file, text) in written {
        let spec = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(spec.contains(&text), "{file} does not have `{text}`");
    }
}
