//! The `math` package: no functions of its own (`spec/packages/math.md`). The numeric functions are the built-in methods
//! of the number types (`x.abs()`, `x.sqrt()`, …) and the constants are their associated constants (`float::PI`,
//! `fixed::PI`). Calling an old function of `math` reports the new form.

use yomi_core::{Package, PackageReg};

/// The `math` package. It has no state.
pub struct Math;

impl Package for Math {
    const NAME: &'static str = "math";
    const STD: bool = true;
    /// 4: the constants moved to the associated constants of the number types.
    const RULES_VERSION: u32 = 4;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(_: &mut PackageReg<'_, Self>) {}
}
