//! The types of command functions, and conversion of return values.

use super::*;

/// The return value of a command function (`T` or `Result<T, CommandError>`).
pub trait IntoReturn {
    /// The return type as seen from scripts.
    fn ret_ty() -> Ty;
    /// Makes a value.
    fn into_return(self) -> Result<Value, CommandError>;
}

impl<T: IntoValue + YomiType> IntoReturn for T {
    fn ret_ty() -> Ty {
        T::ty()
    }
    fn into_return(self) -> Result<Value, CommandError> {
        Ok(self.into_value())
    }
}

impl<T: IntoValue + YomiType> IntoReturn for Result<T, CommandError> {
    fn ret_ty() -> Ty {
        T::ty()
    }
    fn into_return(self) -> Result<Value, CommandError> {
        self.map(IntoValue::into_value)
    }
}

/// The result of a command function with places to rewrite: the return value followed by the values to write back, in a
/// `list` (the VM takes it apart).
pub(crate) fn with_back(ret: Value, back: Vec<Box<dyn FnOnce() -> Value>>) -> Value {
    if back.is_empty() {
        return ret;
    }
    let mut all = vec![ret];
    all.extend(back.into_iter().map(|b| b()));
    Value::List(all.into())
}

/// The error when the number or types of arguments do not match the registration (the code is `core.bad_args`).
pub(super) fn bad_args(name: &str) -> CommandError {
    CommandError::with_code("core.bad_args", [("name", name.into())])
}

/// The function of an effect command (`Fn(&mut Ctx<P>, args...) -> R`; 0 to 10 arguments).
pub trait EffectFn<P: Package, Args, R> {
    /// The argument types.
    fn arg_types() -> Vec<Ty>;
    /// Which arguments rewrite the caller's place ([`crate::Mut`]).
    fn muts() -> Vec<bool>;
    /// The return type.
    fn ret_ty() -> Ty;
    /// Calls it.
    fn call(&self, ctx: &mut Ctx<'_, P>, args: &[Value]) -> Result<Value, CommandError>;
}

/// The function of a query command (`Fn(&Ctx<P>, args...) -> R`; 0 to 10 arguments).
pub trait QueryFn<P: Package, Args, R> {
    /// The argument types.
    fn arg_types() -> Vec<Ty>;
    /// Which arguments rewrite the caller's place ([`crate::Mut`]).
    fn muts() -> Vec<bool>;
    /// The return type.
    fn ret_ty() -> Ty;
    /// Calls it.
    fn call(&self, ctx: &Ctx<'_, P>, args: &[Value]) -> Result<Value, CommandError>;
}

/// The function of a random query (`Fn(&Ctx<P>, &mut Rngs, args...) -> R`; 0 to 10 arguments).
pub trait RandomQueryFn<P: Package, Args, R> {
    /// The argument types.
    fn arg_types() -> Vec<Ty>;
    /// Which arguments rewrite the caller's place ([`crate::Mut`]).
    fn muts() -> Vec<bool>;
    /// The return type.
    fn ret_ty() -> Ty;
    /// Calls it.
    fn call(
        &self,
        ctx: &Ctx<'_, P>,
        rngs: &mut Rngs<'_>,
        args: &[Value],
    ) -> Result<Value, CommandError>;
}

/// The function of a constant query (`Fn(args...) -> R`; 0 to 10 arguments): its value depends only on its arguments, so
/// constant expressions can call it while compiling ([`crate::PackageReg::query_const`]).
pub trait ConstQueryFn<Args, R> {
    /// The argument types.
    fn arg_types() -> Vec<Ty>;
    /// Which arguments rewrite the caller's place ([`crate::Mut`]; a constant query cannot have one).
    fn muts() -> Vec<bool>;
    /// The return type.
    fn ret_ty() -> Ty;
    /// Calls it.
    fn call(&self, args: &[Value]) -> Result<Value, CommandError>;
}

/// A macro that implements `EffectFn`, `QueryFn` and others for the types of command functions (0 to 10 arguments).
macro_rules! impl_fns {
    ($n:expr; $($A:ident $a:ident $i:tt),*) => {
        impl<P: Package, F, R, $($A),*> EffectFn<P, ($($A,)*), R> for F
        where
            F: Fn(&mut Ctx<'_, P>, $($A),*) -> R,
            R: IntoReturn,
            $($A: crate::host::registry::ArgOf,)*
        {
            fn arg_types() -> Vec<Ty> {
                vec![$($A::arg_ty()),*]
            }
            fn muts() -> Vec<bool> {
                vec![$($A::is_mut()),*]
            }
            fn ret_ty() -> Ty {
                R::ret_ty()
            }
            fn call(&self, ctx: &mut Ctx<'_, P>, args: &[Value]) -> Result<Value, CommandError> {
                if args.len() != $n {
                    return Err(bad_args(P::NAME));
                }
                // Only the expansion without arguments leaves it unchanged, so `expect` would be unfulfilled in the others
                #[allow(unused_mut)]
                let mut back = Vec::new();
                $(let $a = $A::from_arg(&args[$i], &mut back).ok_or_else(|| bad_args(P::NAME))?;)*
                let ret = self(ctx, $($a),*).into_return()?;
                Ok(with_back(ret, back))
            }
        }

        impl<P: Package, F, R, $($A),*> QueryFn<P, ($($A,)*), R> for F
        where
            F: Fn(&Ctx<'_, P>, $($A),*) -> R,
            R: IntoReturn,
            $($A: crate::host::registry::ArgOf,)*
        {
            fn arg_types() -> Vec<Ty> {
                vec![$($A::arg_ty()),*]
            }
            fn muts() -> Vec<bool> {
                vec![$($A::is_mut()),*]
            }
            fn ret_ty() -> Ty {
                R::ret_ty()
            }
            fn call(&self, ctx: &Ctx<'_, P>, args: &[Value]) -> Result<Value, CommandError> {
                if args.len() != $n {
                    return Err(bad_args(P::NAME));
                }
                // Only the expansion without arguments leaves it unchanged, so `expect` would be unfulfilled in the others
                #[allow(unused_mut)]
                let mut back = Vec::new();
                $(let $a = $A::from_arg(&args[$i], &mut back).ok_or_else(|| bad_args(P::NAME))?;)*
                let ret = self(ctx, $($a),*).into_return()?;
                Ok(with_back(ret, back))
            }
        }

        impl<F, R, $($A),*> ConstQueryFn<($($A,)*), R> for F
        where
            F: Fn($($A),*) -> R,
            R: IntoReturn,
            $($A: crate::host::registry::ArgOf,)*
        {
            fn arg_types() -> Vec<Ty> {
                vec![$($A::arg_ty()),*]
            }
            fn muts() -> Vec<bool> {
                vec![$($A::is_mut()),*]
            }
            fn ret_ty() -> Ty {
                R::ret_ty()
            }
            fn call(&self, args: &[Value]) -> Result<Value, CommandError> {
                if args.len() != $n {
                    return Err(bad_args("const"));
                }
                // Only the expansion without arguments leaves it unchanged, so `expect` would be unfulfilled in the others
                #[allow(unused_mut)]
                let mut back = Vec::new();
                $(let $a = $A::from_arg(&args[$i], &mut back).ok_or_else(|| bad_args("const"))?;)*
                let ret = self($($a),*).into_return()?;
                Ok(with_back(ret, back))
            }
        }

        impl<P: Package, F, R, $($A),*> RandomQueryFn<P, ($($A,)*), R> for F
        where
            F: Fn(&Ctx<'_, P>, &mut Rngs<'_>, $($A),*) -> R,
            R: IntoReturn,
            $($A: crate::host::registry::ArgOf,)*
        {
            fn arg_types() -> Vec<Ty> {
                vec![$($A::arg_ty()),*]
            }
            fn muts() -> Vec<bool> {
                vec![$($A::is_mut()),*]
            }
            fn ret_ty() -> Ty {
                R::ret_ty()
            }
            fn call(&self, ctx: &Ctx<'_, P>, rngs: &mut Rngs<'_>, args: &[Value]) -> Result<Value, CommandError> {
                if args.len() != $n {
                    return Err(bad_args(P::NAME));
                }
                // Only the expansion without arguments leaves it unchanged, so `expect` would be unfulfilled in the others
                #[allow(unused_mut)]
                let mut back = Vec::new();
                $(let $a = $A::from_arg(&args[$i], &mut back).ok_or_else(|| bad_args(P::NAME))?;)*
                let ret = self(ctx, rngs, $($a),*).into_return()?;
                Ok(with_back(ret, back))
            }
        }
    };
}

impl_fns!(0;);
impl_fns!(1; A1 a1 0);
impl_fns!(2; A1 a1 0, A2 a2 1);
impl_fns!(3; A1 a1 0, A2 a2 1, A3 a3 2);
impl_fns!(4; A1 a1 0, A2 a2 1, A3 a3 2, A4 a4 3);
impl_fns!(5; A1 a1 0, A2 a2 1, A3 a3 2, A4 a4 3, A5 a5 4);
impl_fns!(6; A1 a1 0, A2 a2 1, A3 a3 2, A4 a4 3, A5 a5 4, A6 a6 5);
impl_fns!(7; A1 a1 0, A2 a2 1, A3 a3 2, A4 a4 3, A5 a5 4, A6 a6 5, A7 a7 6);
impl_fns!(8; A1 a1 0, A2 a2 1, A3 a3 2, A4 a4 3, A5 a5 4, A6 a6 5, A7 a7 6, A8 a8 7);
impl_fns!(9; A1 a1 0, A2 a2 1, A3 a3 2, A4 a4 3, A5 a5 4, A6 a6 5, A7 a7 6, A8 a8 7, A9 a9 8);
impl_fns!(10; A1 a1 0, A2 a2 1, A3 a3 2, A4 a4 3, A5 a5 4, A6 a6 5, A7 a7 6, A8 a8 7, A9 a9 8, A10 a10 9);
