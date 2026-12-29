//! Without the `compiler` feature (`spec/host/18-compiled.md` 18.4): what the registry leaves unchecked.
//!
//! Run with `cargo test -p yomi-core --no-default-features --features std,json --test no_compiler`.
#![cfg(all(not(feature = "compiler"), feature = "json"))]

use yomi_core::{Package, PackageReg, Registry, Ty, YomiType};

struct Kit;
impl Package for Kit {
    const NAME: &'static str = "kit";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source("pub struct Key {\n    pub n: int,\n}\n");
    }
}

struct Key;
impl YomiType for Key {
    fn ty() -> Ty {
        Ty::Struct("kit::Key".into(), Default::default())
    }
}

struct Missing;
impl YomiType for Missing {
    fn ty() -> Ty {
        Ty::Struct("kit::Missing".into(), Default::default())
    }
}

// @spec: compiler-feature.package-sources
#[test]
fn the_types_of_a_source_are_not_checked_and_a_declaration_file_cannot_name_them() {
    let mut reg = Registry::new();
    reg.package::<Kit>().unwrap();
    reg.stop::<(Key,), ()>("game::turn").unwrap();

    let decls = reg.export_decls();
    let e = Registry::from_decls(&decls).map(|_| ()).unwrap_err();
    assert!(
        format!("{e:?}").contains("InvalidType(\"kit::Key\")"),
        "{e:?}"
    );

    // The source is not read, so a type it does not declare passes too.
    reg.stop::<(Missing,), ()>("game::lose").unwrap();
}
