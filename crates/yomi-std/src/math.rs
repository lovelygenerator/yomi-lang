//! The `math` package: numeric constants (query commands only; `spec/packages/math.md`). The numeric functions are the
//! built-in methods of the number types (`x.abs()`, `x.sqrt()`, …).

use yomi_core::{Ctx, Fixed, Package, PackageReg};

/// The `math` package. It has no state.
pub struct Math;

impl Package for Math {
    const NAME: &'static str = "math";
    const STD: bool = true;
    /// 3: the numeric functions moved to the built-in methods of the number types.
    const RULES_VERSION: u32 = 3;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query("math::pi", |_: &Ctx<Math>| std::f64::consts::PI)
            .doc("円周率");
        reg.query("math::tau", |_: &Ctx<Math>| std::f64::consts::TAU)
            .doc("円周率の 2 倍");
        reg.query("math::pi_fx", |_: &Ctx<Math>| {
            Fixed::from_f64(std::f64::consts::PI).unwrap_or(Fixed::ZERO)
        })
        .doc("円周率（最も近い固定小数点）");
    }
}
