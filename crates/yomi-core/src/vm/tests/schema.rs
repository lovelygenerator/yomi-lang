//! Tests of the schema in saves and persistent data: `LoadPolicy`, schema mismatches and version checks.

use super::util::{self, *};
use crate::host::registry::Sugar;
use crate::program::Program;
use crate::vm::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

const OLD: &str = "struct P { hp: int }\nsave var p: P = P { hp: 5 }\nsave var n: int = 1\nsave var s: str = \"a\"\npersistent var best: int = 0\nlabel start {\n  n = 2\n  one #a\n  two\n}\n";

// @spec: load.schema.newer load.schema.too-old load-error.newer load-error.too-old
#[test]
fn schema_versions_outside_the_supported_range_fail() {
    let prog = compile_ok(OLD);
    assert!(crate::vm::save::check_schema_version(&prog, 1).is_ok());
    assert_eq!(
        crate::vm::save::check_schema_version(&prog, 2)
            .unwrap_err()
            .kind,
        LoadErrorKind::SaveFromNewerVersion {
            saved: 2,
            current: 1,
            package: None,
        }
    );
    assert_eq!(
        crate::vm::save::check_schema_version(&prog, 0)
            .unwrap_err()
            .kind,
        LoadErrorKind::SaveVersionUnsupported {
            saved: 0,
            min: 1,
            package: None
        }
    );
}
