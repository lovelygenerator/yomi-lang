//! Registering a package's commands and variables.

use super::*;

/// The name of the type parameter of generic queries.
const GENERIC_PARAM: &str = "T";

/// The name of the second type parameter of generic commands: decided when scripts are compiled, like `T`, but only to
/// check the call (it is not passed to the command). `store::sum(table: store::Table<U>, …) -> T` uses it for the rows.
pub(crate) const INFERRED_PARAM: &str = "U";

/// A typed registration entry passed to [`Package::register`].
///
/// Registration failures (the first half of a name is not `P::NAME`, double registration of the same name, and so on) are
/// remembered (the first one), and [`Registry::package`] returns it as `Err` (the registry is then unchanged).
pub struct PackageReg<'r, P: Package> {
    pub(super) reg: &'r mut Registry,
    pub(super) package: usize,
    pub(super) error: Option<RegistryError>,
    /// The name of the command, variable or type registered just before (what `alias`, `doc` and `param_names` attach to).
    pub(super) last: Option<String>,
    /// Whether what was registered just before is a command.
    pub(super) last_is_command: bool,
    pub(super) _package: PhantomData<fn() -> P>,
}

impl<'r, P: Package> PackageReg<'r, P> {
    /// Makes the registration entry of a package. `package` is the position of the package.
    pub(crate) fn new(reg: &'r mut Registry, package: usize) -> Self {
        Self {
            reg,
            package,
            error: None,
            last: None,
            last_is_command: false,
            _package: PhantomData,
        }
    }

    /// Finishes registration. If there was an error along the way, returns the first error.
    pub(crate) fn finish(self) -> Result<(), RegistryError> {
        match self.error {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Records an error (keeps only the first one).
    fn fail(&mut self, e: RegistryError) {
        if self.error.is_none() {
            self.error = Some(e);
        }
    }

    /// Calls `f` for the command registered just before. `NoCommand` if the previous one is not a command.
    fn with_last_command(
        &mut self,
        f: impl FnOnce(&mut Registry, &str) -> Result<(), RegistryError>,
    ) -> &mut Self {
        let result = match self.last.clone() {
            Some(name) if self.last_is_command => f(self.reg, &name),
            _ => Err(RegistryError::NoCommand),
        };
        if let Err(e) = result {
            self.fail(e);
        }
        self
    }

    /// Receives the result of registering a command (on success, it becomes what `alias` and `doc` attach to).
    fn done_command<T>(&mut self, name: &str, result: Result<T, RegistryError>) -> &mut Self {
        match result {
            Ok(_) => {
                self.last = Some(name.to_string());
                self.last_is_command = true;
            }
            Err(e) => self.fail(e),
        }
        self
    }

    /// Registers an old name (alias) of the command registered just before (section 2.2 of `spec/host/02-registry.md`). The
    /// old name is `namespace.name`, and may be in another package's namespace.
    pub fn alias(&mut self, old: &str) -> &mut Self {
        self.with_last_command(|reg, name| reg.alias(old, name))
    }

    /// Marks the command registered just before as deprecated ([`Registry::deprecate`]); `instead` is what to write
    /// instead.
    pub fn deprecated(&mut self, instead: &str) -> &mut Self {
        self.with_last_command(|reg, name| reg.deprecate(name, instead))
    }

    /// Adds a description to the command, variable or type registered just before.
    pub fn doc(&mut self, text: &str) -> &mut Self {
        match self.last.clone() {
            Some(name) => {
                if let Err(e) = self.reg.doc(&name, text) {
                    self.fail(e);
                }
            }
            None => self.fail(RegistryError::NoCommand),
        }
        self
    }

    /// Names the parameters of the command registered just before. The count must be the same as the parameters.
    pub fn param_names(&mut self, names: &[&str]) -> &mut Self {
        self.with_last_command(|reg, name| reg.param_names(name, names))
    }

    /// Adds default values to the parameters of the command registered just before (names are those given with
    /// `param_names`; [`Registry::param_defaults`]).
    pub fn defaults(&mut self, defaults: &[(&str, Value)]) -> &mut Self {
        self.with_last_command(|reg, name| reg.param_defaults(name, defaults))
    }

    /// Makes parameter `index` (`str`) of the stop command registered just before a body that text tables can translate (such
    /// as input prompts). It is replaced with that line's key only when the script writes it as a string literal and the line
    /// has a stable ID.
    pub fn text_param(&mut self, index: usize) -> &mut Self {
        self.with_last_command(|reg, name| reg.text_param(name, index))
    }

    /// Marks parameter `param` (`str`) of the command registered just before as one with allowed values: scripts can write
    /// only a string literal that the host added with [`Registry::allow_values`] ([`Registry::allowed_values`]).
    pub fn allowed_values(&mut self, param: &str) -> &mut Self {
        self.with_last_command(|reg, name| reg.allowed_values(name, param))
    }

    /// Gives the `int` parameter `param` of the command registered just before a range ([`Registry::param_range`]).
    pub fn param_range(&mut self, param: &str, range: impl Into<crate::IntRange>) -> &mut Self {
        let range = range.into();
        self.with_last_command(|reg, name| reg.param_range(name, param, range))
    }

    /// Gives the `int` return value of the command registered just before a range ([`Registry::returns_range`]).
    pub fn returns_range(&mut self, range: impl Into<crate::IntRange>) -> &mut Self {
        let range = range.into();
        self.with_last_command(|reg, name| reg.returns_range(name, range))
    }

    /// Marks parameter `param` (`map<str, T>`) of the command registered just before as one whose keys are decided by the
    /// value of the parameter `by` (which has allowed values; [`Registry::allowed_keys`]). The host adds the keys with
    /// [`Registry::allow_keys`].
    pub fn allowed_keys(&mut self, param: &str, by: &str) -> &mut Self {
        self.with_last_command(|reg, name| reg.allowed_keys(name, param, by))
    }

    /// Makes the stop command registered just before one that is not kept in the history once resumed
    /// ([`Registry::no_history`]).
    pub fn no_history(&mut self) -> &mut Self {
        self.with_last_command(|reg, name| reg.no_history(name))
    }

    /// Makes the effect or query command registered just before one whose cost grows with the sizes of its arguments and
    /// result ([`Registry::charge_by_size`]).
    pub fn charge_by_size(&mut self) -> &mut Self {
        self.with_last_command(|reg, name| reg.charge_by_size(name))
    }

    /// Lets scripts call the query command registered just before (two parameters) as `left name right`
    /// ([`Registry::infix`]).
    pub fn infix(&mut self) -> &mut Self {
        self.with_last_command(|reg, name| reg.infix(name))
    }

    /// Makes the effect command registered just before one that the replay of a load does not call again
    /// ([`Registry::skip_on_replay`]).
    pub fn skip_on_replay(&mut self) -> &mut Self {
        self.with_last_command(|reg, name| reg.skip_on_replay(name))
    }

    /// Makes the effect or query command registered just before one that only the source of this package
    /// ([`PackageReg::source`]) can call. Calling it from elsewhere is the diagnostic `internal_command`.
    pub fn internal(&mut self) -> &mut Self {
        self.with_last_command(|reg, name| reg.internal(name))
    }

    /// Gives the package a script source: labels and `fn`s, such as a label that takes a block and calls the package's
    /// commands around `yield` (`spec/host/03-packages.md` 3.1a). Its labels are reached through the package's name
    /// (`call log::span(…) { … }`). One source per package (`DuplicateSource`).
    pub fn source(&mut self, text: &str) -> &mut Self {
        if let Err(e) = self.reg.package_source(P::NAME, text) {
            self.fail(e);
        }
        self
    }

    /// Gives the package the source of a module under it: `reg.module("widgets", …)` is the module `ui::widgets` of the
    /// package `ui` (`gamekit::ui::widgets` with the namespace `gamekit`). `path` is one or more identifiers joined by
    /// `::` (`InvalidName` otherwise), at most once per path (`DuplicateSource`). The same rules as for
    /// [`Self::source`] apply, and all the sources of a package are one crate (`pub(crate)` reaches all of them).
    pub fn module(&mut self, path: &str, text: &str) -> &mut Self {
        if let Err(e) = self.reg.package_module(P::NAME, path, text) {
            self.fail(e);
        }
        self
    }

    /// Registers a `struct` or `enum` (a type with `#[derive(YomiType)]`). The namespace must be the package's name
    /// (`InvalidName` otherwise). Register the types it uses first.
    pub fn ty<T: crate::host::registry::YomiDecl>(&mut self) -> &mut Self {
        let decl = T::decl();
        let name = decl.name.clone();
        match self.reg.add_type(Some(P::NAME), decl) {
            Ok(()) => {
                self.reg.set_private_fields::<T>();
                self.last = Some(name.to_string());
                self.last_is_command = false;
            }
            Err(e) => self.fail(e),
        }
        self
    }

    /// Registers a type with type parameters that its fields do not use (like `PhantomData` in Rust: `store::Table<T>`
    /// holds only a name, and `T` is the type of its rows). Scripts write the type with as many type arguments as
    /// `params`; the values do not hold them. Fields that use a type parameter are an error, as for [`Self::ty`].
    pub fn ty_with_params<T: crate::host::registry::YomiDecl>(
        &mut self,
        params: &[&str],
    ) -> &mut Self {
        let mut decl = T::decl();
        decl.params = params
            .iter()
            .map(|p| crate::value::TypeParam {
                name: (*p).to_string().into(),
                constraints: Vec::new(),
            })
            .collect();
        let name = decl.name.clone();
        match self.reg.add_type(Some(P::NAME), decl) {
            Ok(()) => {
                self.reg.set_private_fields::<T>();
                self.last = Some(name.to_string());
                self.last_is_command = false;
            }
            Err(e) => self.fail(e),
        }
        self
    }

    /// Checks the type arguments of the type registered last with [`Self::ty_with_params`] wherever a script writes the
    /// type or a call decides it (`store::Table<T>` checks that `T` can be a row). A problem is the compile error
    /// `invalid_type_arg`.
    pub fn check_type_args(&mut self, check: crate::host::registry::TypeArgCheck) -> &mut Self {
        if let Some(name) = self.last.clone().filter(|_| !self.last_is_command) {
            self.reg.type_arg_checks.insert(name, check);
        }
        self
    }

    /// Registers an effect command. The function is `Fn(&mut Ctx<P>, args...) -> R` (`R` is `()`, a type usable in scripts,
    /// or `Result<that, CommandError>`). Parameter and return types are derived from the function. The function is
    /// `Send + Sync` (so the VM can run on other threads).
    pub fn effect<Args, R, F: EffectFn<P, Args, R> + Send + Sync + 'static>(
        &mut self,
        name: &str,
        f: F,
    ) -> &mut Self {
        let result = self.reg.add_native(
            self.package,
            name,
            crate::host::registry::NativeKind::Effect,
            (F::arg_types(), F::muts()),
            F::ret_ty(),
            alloc::sync::Arc::new(move |env: Env<'_>, args: &[Value]| {
                let mut ctx = Ctx::<P>::new(env)?;
                f.call(&mut ctx, args)
            }),
        );
        self.done_command(name, result)
    }

    /// Registers a query command. The function is `Fn(&Ctx<P>, args...) -> R`. It does not change state and returns the same
    /// value for the same state. The return value cannot be `()`. The function is `Send + Sync`.
    pub fn query<Args, R, F: QueryFn<P, Args, R> + Send + Sync + 'static>(
        &mut self,
        name: &str,
        f: F,
    ) -> &mut Self {
        let result = self.reg.add_native(
            self.package,
            name,
            crate::host::registry::NativeKind::Query,
            (F::arg_types(), F::muts()),
            F::ret_ty(),
            alloc::sync::Arc::new(move |env: Env<'_>, args: &[Value]| {
                let ctx = Ctx::<P>::new(env)?;
                f.call(&ctx, args)
            }),
        );
        self.done_command(name, result)
    }

    /// Registers a constant query command (`spec/host/02-registry.md`, 2.4). The function is `Fn(args...) -> R`: it takes no
    /// [`Ctx`], so its value depends only on its arguments. Scripts call it as a query, and constant expressions (`const`,
    /// initial values, default values, and the bodies of `const fn`) can call it too: the compiler calls the function while
    /// compiling. The return value cannot be `()`, and no argument can be [`crate::Mut`] (`InvalidParams`). The function is
    /// `Send + Sync` and must not panic or loop for long (calls while compiling are not counted as cost).
    pub fn query_const<
        Args,
        R,
        F: crate::host::package::ConstQueryFn<Args, R> + Send + Sync + 'static,
    >(
        &mut self,
        name: &str,
        f: F,
    ) -> &mut Self {
        let f = alloc::sync::Arc::new(f);
        let g = f.clone();
        let result = self.reg.add_native(
            self.package,
            name,
            crate::host::registry::NativeKind::Query,
            (F::arg_types(), F::muts()),
            F::ret_ty(),
            alloc::sync::Arc::new(move |_: Env<'_>, args: &[Value]| g.call(args)),
        );
        let result = result.and_then(|()| {
            self.reg.set_pure(
                name,
                alloc::sync::Arc::new(move |args: &[Value]| f.call(args)),
            )
        });
        self.done_command(name, result)
    }

    /// Registers a generic query command `fn<T: bound>(args) -> ret` (`spec/host/02-registry.md`, 2.4b). `args` and `ret`
    /// write the type parameter as `Ty::Param("T")`; `bound` is a built-in constraint (`Eq`, `Ord`, `Key` or
    /// `Serializable` of [`Constraint`](crate::Constraint)) or `None`. Each call decides `T` when the script is compiled
    /// (from the arguments and the type expected where the call is), and the function gets it as a [`TypeArg`] with the
    /// argument values. Scripts call it as `package::name(...)` only, not as a method. The continuations (`.doc`,
    /// `.param_names`, `.charge_by_size`, …) apply as with [`PackageReg::query`].
    pub fn query_generic<F>(
        &mut self,
        name: &str,
        bound: Option<crate::value::Constraint>,
        (args, ret): (Vec<Ty>, Ty),
        f: F,
    ) -> &mut Self
    where
        F: Fn(&Ctx<'_, P>, &TypeArg, &[Value]) -> Result<Value, CommandError>
            + Send
            + Sync
            + 'static,
    {
        if let Err(e) = check_generic(name, bound.as_ref(), &args, &ret) {
            self.fail(e);
            return self;
        }
        let n = args.len();
        let command = name.to_string();
        let result = self.reg.add_native(
            self.package,
            name,
            crate::host::registry::NativeKind::Query,
            (args, vec![false; n]),
            ret,
            alloc::sync::Arc::new(move |env: Env<'_>, args: &[Value]| {
                let Some((ty, rest)) = args
                    .split_last()
                    .and_then(|(last, rest)| Some((TypeArg::decode(last)?, rest)))
                else {
                    return Err(bad_args(&command));
                };
                let ctx = Ctx::<P>::new(env)?;
                f(&ctx, &ty, rest)
            }),
        );
        if result.is_ok()
            && let Some(d) = self.reg.natives.last_mut().map(alloc::sync::Arc::make_mut)
        {
            d.type_param = Some(crate::value::TypeParam {
                name: GENERIC_PARAM.into(),
                constraints: bound.into_iter().collect(),
            });
        }
        self.done_command(name, result)
    }

    /// Registers an operator of a type of this package (`spec/host/02-registry.md`, 2.4). The function is
    /// `Fn(&Ctx<P>, lhs, rhs) -> R` (it may return `Result<R, CommandError>`); the operand and result types come from its
    /// signature, and one of the operands must be a type registered in this package's namespace. Like a query, it only
    /// reads state and returns the same value for the same arguments. Only `.doc` can be attached to it.
    pub fn binary_op<Args, R, F: QueryFn<P, Args, R> + Send + Sync + 'static>(
        &mut self,
        op: crate::host::registry::BinaryOp,
        f: F,
    ) -> &mut Self {
        self.operator(op.name(), f)
    }

    /// Registers a unary operator of a type of this package (`Fn(&Ctx<P>, x) -> R`). See [`PackageReg::binary_op`].
    pub fn unary_op<Args, R, F: QueryFn<P, Args, R> + Send + Sync + 'static>(
        &mut self,
        op: crate::host::registry::UnaryOp,
        f: F,
    ) -> &mut Self {
        self.operator(op.name(), f)
    }

    fn operator<Args, R, F: QueryFn<P, Args, R> + Send + Sync + 'static>(
        &mut self,
        op: &'static str,
        f: F,
    ) -> &mut Self {
        let result = self.reg.add_operator(
            self.package,
            op,
            F::muts().contains(&true),
            F::arg_types(),
            F::ret_ty(),
            alloc::sync::Arc::new(move |env: Env<'_>, args: &[Value]| {
                let ctx = Ctx::<P>::new(env)?;
                f.call(&ctx, args)
            }),
        );
        match result {
            Ok(native) => {
                self.last = Some(native);
                self.last_is_command = false;
            }
            Err(e) => self.fail(e),
        }
        self
    }

    /// Registers a random query (`spec/host/02-registry.md`, 2.3). The function is `Fn(&Ctx<P>, &mut Rngs, args...) -> R`.
    /// Like a query, it only reads state, the return value cannot be `()`, and scripts call it in expressions and in `fn`.
    /// It may advance the core's random generators through [`Rngs`], and returns the same value for the same state and the
    /// same random state. The function is `Send + Sync`.
    pub fn query_random<Args, R, F: RandomQueryFn<P, Args, R> + Send + Sync + 'static>(
        &mut self,
        name: &str,
        f: F,
    ) -> &mut Self {
        let result = self.reg.add_native(
            self.package,
            name,
            crate::host::registry::NativeKind::Query,
            (F::arg_types(), F::muts()),
            F::ret_ty(),
            alloc::sync::Arc::new(move |env: Env<'_>, args: &[Value]| {
                let (ctx, mut rngs) = Ctx::<P>::with_rngs(env)?;
                f.call(&ctx, &mut rngs, args)
            }),
        );
        if result.is_ok()
            && let Some(d) = self.reg.natives.last_mut()
        {
            alloc::sync::Arc::make_mut(d).random = true;
        }
        self.done_command(name, result)
    }

    /// Registers a stop command by declaring only its types (the host does the work).
    pub fn stop<A: YomiArgs, R: YomiType>(&mut self, name: &str) -> &mut Self {
        let result = self
            .reg
            .add_stop(name, A::types(), R::ty(), Some(P::NAME), None, None);
        self.done_command(name, result)
    }

    /// Registers a stop command with validation. `check` is called with the evaluated arguments before the VM returns the stop
    /// notification. If it is `Err`, it does not stop and becomes a runtime error (the VM adds the position). `check` is
    /// `Send + Sync`.
    pub fn stop_checked<A, R, F>(&mut self, name: &str, check: F) -> &mut Self
    where
        A: FromArgs + 'static,
        R: YomiType,
        F: Fn(A) -> Result<(), CommandError> + Send + Sync + 'static,
    {
        let verify = crate::host::registry::StopCheck::new(move |args: &[Value]| {
            match A::from_values(args) {
                Some(a) => check(a),
                None => Err(bad_args("stop")),
            }
        });
        let result =
            self.reg
                .add_stop(name, A::types(), R::ty(), Some(P::NAME), Some(verify), None);
        self.done_command(name, result)
    }

    /// Registers a generic stop command `fn<T: bound>(args) -> ret` (`spec/host/02-registry.md`, 2.4c), declaring only its
    /// types like [`PackageReg::stop`]. `args` and `ret` write the type parameter as `Ty::Param("T")`, and `bound` is as for
    /// [`PackageReg::query_generic`]. Each call decides `T` when the script is compiled, and the stop notification carries it
    /// (the `type_arg` of [`Yield::Stop`](crate::Yield::Stop)); `resume` checks the returned value against `ret` with `T`
    /// put in.
    pub fn stop_generic(
        &mut self,
        name: &str,
        bound: Option<crate::value::Constraint>,
        (args, ret): (Vec<Ty>, Ty),
    ) -> &mut Self {
        if let Err(e) = check_generic(name, bound.as_ref(), &args, &ret) {
            self.fail(e);
            return self;
        }
        let result = self
            .reg
            .add_stop(name, args, ret, Some(P::NAME), None, None);
        if result.is_ok()
            && let Some(d) = self.reg.stops.last_mut()
        {
            d.type_param = Some(crate::value::TypeParam {
                name: GENERIC_PARAM.into(),
                constraints: bound.into_iter().collect(),
            });
        }
        self.done_command(name, result)
    }

    /// Registers a stop command with checks of arguments and return values.
    ///
    /// - `check_args` is the same as `check` of `stop_checked` (called with the evaluated arguments before stopping; if `Err`,
    ///   it does not stop and becomes a runtime error).
    /// - `check_return` is called with the arguments at the stop and the returned value, after the type of the value the host
    ///   returned with `Input::Return` has matched and before the value is passed to the script. If `Err`, `resume` returns a
    ///   runtime error (the VM adds the position; the VM is left in the state after a runtime error and can be restored from a
    ///   snapshot with `restore`).
    /// - Both functions are `Send + Sync`.
    pub fn stop_validated<A, R, F, G>(
        &mut self,
        name: &str,
        check_args: F,
        check_return: G,
    ) -> &mut Self
    where
        A: FromArgs + 'static,
        R: FromValue + YomiType + 'static,
        F: Fn(&A) -> Result<(), CommandError> + Send + Sync + 'static,
        G: Fn(&A, &R) -> Result<(), CommandError> + Send + Sync + 'static,
    {
        let verify = crate::host::registry::StopCheck::new(move |args: &[Value]| {
            match A::from_values(args) {
                Some(a) => check_args(&a),
                None => Err(bad_args("stop")),
            }
        });
        let verify_return =
            crate::host::registry::RetCheck::new(move |args: &[Value], ret: &Value| {
                match (A::from_values(args), R::from_value(ret)) {
                    (Some(a), Some(r)) => check_return(&a, &r),
                    _ => Err(bad_args("stop")),
                }
            });
        let result = self.reg.add_stop(
            name,
            A::types(),
            R::ty(),
            Some(P::NAME),
            Some(verify),
            Some(verify_return),
        );
        self.done_command(name, result)
    }

    /// Registers a variable declared by the host. The name is `P::NAME.variable`. `.read_only()` makes it impossible for
    /// scripts to assign to it. The type is one of `int`, `float`, `bool`, `str`.
    pub fn var<T: YomiType + IntoValue>(
        &mut self,
        name: &str,
        kind: Kind,
        initial: T,
    ) -> VarHandle<'_> {
        match self
            .reg
            .add_var(Some(P::NAME), name, T::ty(), kind, initial.into_value())
        {
            Ok(index) => {
                self.last = Some(name.to_string());
                self.last_is_command = false;
                self.reg.var_handle(Some(index))
            }
            Err(e) => {
                self.fail(e);
                self.reg.var_handle(None)
            }
        }
    }
}

/// The checks of the signature of a generic command: no type parameter but `T`, and a built-in constraint usable there.
fn check_generic(
    name: &str,
    bound: Option<&crate::value::Constraint>,
    args: &[Ty],
    ret: &Ty,
) -> Result<(), RegistryError> {
    fn other_param(t: &Ty) -> Option<String> {
        match t {
            Ty::Param(p) if &p[..] != GENERIC_PARAM && &p[..] != INFERRED_PARAM => {
                Some(p.to_string())
            }
            _ => t.inner().find_map(other_param),
        }
    }
    if let Some(p) = args
        .iter()
        .chain(core::iter::once(ret))
        .find_map(other_param)
    {
        return Err(RegistryError::UnknownType {
            name: p,
            used_by: name.to_string(),
        });
    }
    if bound.is_some_and(|c| {
        !matches!(
            c,
            crate::value::Constraint::Eq
                | crate::value::Constraint::Ord
                | crate::value::Constraint::Key
                | crate::value::Constraint::Serializable
        )
    }) {
        return Err(RegistryError::InvalidName(name.to_string()));
    }
    Ok(())
}
