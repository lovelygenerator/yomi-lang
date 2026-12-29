//! The `heap` package: a binary min-heap kept in a `list<T>` whose element type is `Ord` (`spec/packages/heap.md`).
//!
//! The functions are written in Yomi (the package source `heap.yomi`), so they work with any ordered element type;
//! descending order and priorities are tuples (`(priority, value)`), compared from the first element.

use yomi_core::{Package, PackageReg};

/// The `heap` package.
pub struct Heap;

impl Package for Heap {
    const NAME: &'static str = "heap";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.source(include_str!("heap.yomi"));
    }
}
