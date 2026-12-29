//! Compilation: the names of Rust's std that scripts can write (`String`, `Vec`, `HashMap`, `String::new()`, `i64::MAX`,
//! `std::f64::consts::PI`).

use super::*;
use crate::value::fixed::Fixed;

/// The path of the module of the `float` constants.
pub(in crate::compile) const FLOAT_CONSTS_PATH: &str = "std::f64::consts";

/// The built-in type that a std type name stands for.
pub(in crate::compile) fn std_type_alias(name: &str) -> Option<&'static str> {
    match name {
        "String" => Some("str"),
        "Vec" => Some("list"),
        "HashMap" => Some("map"),
        _ => None,
    }
}

/// The constants of `std::f64::consts` (all of Rust's, which are finite).
const FLOAT_CONSTS: &[(&str, f64)] = {
    use core::f64::consts::*;
    &[
        ("PI", PI),
        ("TAU", TAU),
        ("E", E),
        ("SQRT_2", SQRT_2),
        ("FRAC_1_SQRT_2", FRAC_1_SQRT_2),
        ("LN_2", LN_2),
        ("LN_10", LN_10),
        ("LOG2_E", LOG2_E),
        ("LOG10_E", LOG10_E),
        ("LOG2_10", LOG2_10),
        ("LOG10_2", LOG10_2),
        ("FRAC_PI_2", FRAC_PI_2),
        ("FRAC_PI_3", FRAC_PI_3),
        ("FRAC_PI_4", FRAC_PI_4),
        ("FRAC_PI_6", FRAC_PI_6),
        ("FRAC_PI_8", FRAC_PI_8),
        ("FRAC_1_PI", FRAC_1_PI),
        ("FRAC_2_PI", FRAC_2_PI),
        ("FRAC_2_SQRT_PI", FRAC_2_SQRT_PI),
    ]
};

/// The names of the constants of `std::f64::consts`.
pub(in crate::compile) fn float_const_names() -> impl Iterator<Item = &'static str> {
    FLOAT_CONSTS.iter().map(|&(n, _)| n)
}

/// A constant of `std::f64::consts`.
pub(in crate::compile) fn float_const(name: &str) -> Option<f64> {
    FLOAT_CONSTS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|&(_, x)| x)
}

/// The associated constant `name` of the built-in number type `ty` (`i64::MAX`).
fn number_const(ty: &str, name: &str) -> Option<(Value, Ty)> {
    Some(match (ty, name) {
        ("int" | "i64", "MAX") => (Value::Int(i64::MAX), Ty::Int),
        ("int" | "i64", "MIN") => (Value::Int(i64::MIN), Ty::Int),
        ("float" | "f64", "MAX") => (Value::Float(f64::MAX), Ty::Float),
        ("float" | "f64", "MIN") => (Value::Float(f64::MIN), Ty::Float),
        ("float" | "f64", "MIN_POSITIVE") => (Value::Float(f64::MIN_POSITIVE), Ty::Float),
        ("float" | "f64", "EPSILON") => (Value::Float(f64::EPSILON), Ty::Float),
        ("float" | "f64", name) if NUMBER_MATH_CONSTS.contains(&name) => {
            (Value::Float(float_const(name)?), Ty::Float)
        }
        ("fixed", "MAX") => (Value::Fixed(Fixed::MAX), Ty::Fixed),
        ("fixed", "MIN") => (Value::Fixed(Fixed::MIN), Ty::Fixed),
        ("fixed", "EPSILON") => (Value::Fixed(Fixed::from_bits(1)), Ty::Fixed),
        ("fixed", name) => (Value::Fixed(fixed_const(name)?), Ty::Fixed),
        ("char", "MAX") => (Value::Char(char::MAX), Ty::Char),
        ("char", "REPLACEMENT_CHARACTER") => (Value::Char(char::REPLACEMENT_CHARACTER), Ty::Char),
        _ => return None,
    })
}

/// The mathematical constants that `float` and `fixed` have as associated constants (`float::PI`, `fixed::PI`).
pub(in crate::compile) const NUMBER_MATH_CONSTS: &[&str] =
    &["PI", "TAU", "E", "FRAC_PI_2", "FRAC_PI_4", "SQRT_2", "LN_2"];

/// The mathematical constants of `fixed` (`fixed::PI`): the nearest value (computed from the `f64` constant, which is
/// closer to the true value than half a step of `fixed`).
fn fixed_const(name: &str) -> Option<Fixed> {
    if !NUMBER_MATH_CONSTS.contains(&name) {
        return None;
    }
    Fixed::from_f64(float_const(name)?)
}

impl Compiler<'_> {
    /// Whether `name` means the built-in name and not something of the script (a variable, type, module or package).
    pub(in crate::compile) fn std_head(&self, name: &str) -> bool {
        !self.var_exists(name)
            && !self.md().type_map.contains_key(name)
            && !self.md().aliases.contains_key(name)
            && !self.md().imports.contains_key(name)
            && !self.md().pkg_imports.contains(name)
            && !self.is_self_head(name)
    }

    /// The value of a built-in constant written as `e` (`i64::MAX`, `std::f64::consts::PI`, or a name brought in by
    /// `use std::f64::consts::PI`).
    #[inline(never)]
    pub(in crate::compile) fn std_const(&self, e: &Expr) -> Option<(Value, Ty)> {
        let float = |x: f64| (Value::Float(x), Ty::Float);
        match e {
            Expr::Name(n, _) => {
                let c = self.md().std_consts.get(n)?.as_deref()?;
                self.mark_import(n);
                float_const(c).map(float)
            }
            Expr::Qualified(head, name, _) if self.std_head(head) => {
                if let Some(Some(_)) | None = self.md().std_consts.get(head) {
                    return number_const(head, name);
                }
                self.mark_import(head);
                float_const(name).map(float)
            }
            Expr::Field(base, name, _, Sep::Path) => {
                let head = crate::syntax::canon::expr(base);
                (head == FLOAT_CONSTS_PATH && self.std_head("std"))
                    .then(|| float_const(name).map(float))
                    .flatten()
            }
            _ => None,
        }
    }

    /// `String::new()`, `String::from(s)`, `Vec::new()`, `HashMap::new()` and the other `fn`s of built-in types. `None` if it is not one of them.
    #[inline(never)]
    pub(in crate::compile) fn std_constructor(
        &mut self,
        head: &str,
        name: &str,
        args: &[Expr],
        p: Pos,
    ) -> Option<Typed> {
        if head == "fixed" && name == "from_bits" && self.std_head(head) {
            return Some(self.fixed_from_bits(args, p));
        }
        if head == "char" && matches!(name, "from_u32" | "from_digit") && self.std_head(head) {
            return Some(self.char_from(name, args, p));
        }
        if self.is_fiber_self(head, name) {
            return Some(self.fiber_self(name, args, p));
        }
        if std_type_alias(head).is_none() || !self.std_head(head) {
            return None;
        }
        let hint = self.call_hint(p);
        let lit = match (head, name, args) {
            ("String", "new", []) => Expr::Str(Vec::new(), p),
            ("Vec", "new", []) => Expr::List(Vec::new(), p),
            ("HashMap", "new", []) => Expr::Map(Vec::new(), p),
            ("String", "from", [s]) => {
                let (t, id) = self.expr_ir(s, Some(&Ty::Str));
                self.expect_ty(s, t.clone(), Ty::Str);
                return Some((t.map(|_| Ty::Str), id));
            }
            _ => return None,
        };
        Some(self.expr_ir(&lit, hint.as_ref()))
    }

    /// `fixed::from_bits(n)`: the `fixed` whose integer inside is `n` (a method node on the `int`).
    fn fixed_from_bits(&mut self, args: &[Expr], p: Pos) -> Typed {
        let [n] = args else {
            self.discard_exprs(args);
            self.arg_count_error("fixed::from_bits", 1, args.len(), p);
            return (Some(Ty::Fixed), self.error_node());
        };
        let (got, id) = self.expr_ir(n, Some(&Ty::Int));
        self.expect_ty(n, got, Ty::Int);
        let kind = ExprKind::Method {
            method: Method::Num(crate::value::numeric::NumMethod::FromBits),
            base: id,
            args: Vec::new(),
        };
        (Some(Ty::Fixed), self.node(kind, p.line))
    }

    /// `char::from_u32(n)` and `char::from_digit(n, radix)`: an `Option<char>` (a method node on the `int`).
    fn char_from(&mut self, name: &str, args: &[Expr], p: Pos) -> Typed {
        use crate::value::numeric::NumMethod;
        let ret = Ty::option(Ty::Char);
        let (method, want) = if name == "from_u32" {
            (NumMethod::CharFromU32, 1)
        } else {
            (NumMethod::CharFromDigit, 2)
        };
        if args.len() != want {
            self.discard_exprs(args);
            self.arg_count_error(&format!("char::{name}"), want, args.len(), p);
            return (Some(ret), self.error_node());
        }
        let mut ids = Vec::new();
        for a in args {
            let (got, id) = self.expr_ir(a, Some(&Ty::Int));
            self.expect_ty(a, got, Ty::Int);
            ids.push(id);
        }
        let base = ids.remove(0);
        let kind = ExprKind::Method {
            method: Method::Num(method),
            base,
            args: ids,
        };
        (Some(ret), self.node(kind, p.line))
    }

    /// A built-in constant written as a path (`i64::MAX`, `std::f64::consts::PI`) as a constant node.
    #[inline(never)]
    pub(in crate::compile) fn std_const_expr(&mut self, e: &Expr) -> Option<Typed> {
        if !matches!(e, Expr::Qualified(..) | Expr::Field(_, _, _, Sep::Path)) {
            return None;
        }
        let c = self.std_const(e)?;
        Some(self.const_expr(Some(c), e.pos()))
    }
}
