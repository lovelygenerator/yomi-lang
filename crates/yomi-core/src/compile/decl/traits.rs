//! Compilation: traits (`trait`, `impl`) and calls of their methods. A method with a body is a `fn` of the module; a call
//! is a direct call when the receiver's type is known and has an implementation, and is chosen by the receiver's kind at
//! run time otherwise.

use crate::compile::decl::assoc_types::written_params;
use crate::compile::decl::generic::fresh_name;
use crate::compile::*;

mod bounds;
mod builtin;
mod calls;
mod dyns;
mod impls;
mod instances;

use instances::trait_type_params;

/// The name of the built-in trait of values that can be interpolated (`spec/language/12-builtins/09-traits.md`).
pub(in crate::compile) const LERP: &str = "Lerp";

/// The name of the built-in trait `Lerp<fixed>`: values that can be interpolated by a `fixed` ratio (`Lerp` and
/// `Lerp<float>` are [`LERP`]).
pub(in crate::compile) const LERP_FIXED: &str = "Lerp<fixed>";

/// The name of the built-in trait of values with their own text in `${}` (`fn fmt(self) -> str`).
pub(in crate::compile) const DISPLAY: &str = "Display";

/// The name of the built-in trait of types with a default value (`fn default() -> Self`).
pub(in crate::compile) const DEFAULT: &str = "Default";

/// The name of the built-in trait of the types a script makes iterators of (`type Item; fn next(&mut self) ->
/// Option<Self::Item>`).
pub(in crate::compile) const ITERATOR: &str = "Iterator";

/// The name of the built-in trait of conversions from `T` (`fn from(value: T) -> Self`).
pub(in crate::compile) const FROM: &str = "From";

/// The name of the built-in trait of conversions into `T` (`fn into(self) -> T`).
pub(in crate::compile) const INTO: &str = "Into";

/// A trait declared by a script.
pub(in crate::compile) struct TraitInfo {
    /// `module.Trait`.
    pub(in crate::compile) name: String,
    pub(in crate::compile) module: usize,
    pub(in crate::compile) methods: Vec<TraitMethod>,
    /// Whether no method uses `Self` outside `self` (it can be `dyn`).
    pub(in crate::compile) dyn_ok: bool,
    /// Whether it has a `fn` without `self` (the reason it cannot be `dyn`).
    pub(in crate::compile) assoc: bool,
    /// The type parameters (`trait Convert<T>`). Such a trait is used through its instances.
    pub(in crate::compile) params: Vec<String>,
    /// For an instance (`Convert<int>`): the trait and the type arguments.
    pub(in crate::compile) base: Option<(usize, Vec<Ty>)>,
    /// The supertraits (`trait Shape: Display + Named`), as constraints on `Self`.
    pub(in crate::compile) supers: Vec<Constraint>,
    /// Whether a method has type parameters of its own (the reason it cannot be `dyn`).
    pub(in crate::compile) generic: bool,
    /// The associated types (`type Item: Bound;`), with their bounds.
    pub(in crate::compile) assoc_types: Vec<(String, Vec<Constraint>)>,
    /// The constraints of the type parameters (`trait Fill<T: Make>`), which the arguments of an instance must meet.
    pub(in crate::compile) param_bounds: Vec<TypeParam>,
    /// For `dyn Trait<Item = int>`: the trait (or instance) and the types of its associated types. Such a trait has no
    /// methods of its own: calls go to the trait's, with `Self::Item` read from here.
    pub(in crate::compile) bound: Option<(usize, Vec<(String, Ty)>)>,
}

/// A method of a trait. The signature includes `self` (the type parameter `Self`, constrained by the trait).
pub(in crate::compile) struct TraitMethod {
    pub(in crate::compile) name: String,
    pub(in crate::compile) sig: Sig,
    /// Whether it takes `self` (an associated `fn` does not, and is called as `Type::name()`).
    pub(in crate::compile) has_self: bool,
    /// The `fn` of the default body.
    pub(in crate::compile) default: Option<u32>,
    /// The index into `Program::trait_dispatch`.
    pub(in crate::compile) slot: u32,
    /// An associated constant (`const MAX: int`), read as `Type::MAX`.
    pub(in crate::compile) is_const: bool,
}

/// An `impl Trait for Type`.
pub(in crate::compile) struct ImplInfo {
    pub(in crate::compile) trait_idx: usize,
    /// The kind of the values it applies to (see [`type_key`]).
    pub(in crate::compile) key: String,
    pub(in crate::compile) type_params: Vec<TypeParam>,
    /// The `fn` for each method of the trait (its own, or the trait's default body).
    pub(in crate::compile) methods: HashMap<String, u32>,
    /// The type it is for (with the `impl`'s type parameters).
    pub(in crate::compile) target: Ty,
    /// The associated types (`type Item = int;`).
    pub(in crate::compile) assoc_types: HashMap<String, Ty>,
    /// For an `impl` of a trait with type parameters whose arguments hold the `impl`'s own (`impl<T> Convert<T> for
    /// Wrap<T>`): those arguments. It is kept for the trait (`trait_idx`) and serves each instance they fit.
    pub(in crate::compile) trait_args: Option<Vec<Ty>>,
}

/// The copy of a trait's default body for one instance (`Convert<int>`), compiled with the type arguments put in.
pub(in crate::compile) struct InstanceDefault {
    /// The `fn` of the default body as written.
    pub(in crate::compile) written: u32,
    /// The copy's index in `Program::fns`.
    pub(in crate::compile) flat: u32,
    pub(in crate::compile) instance: usize,
    pub(in crate::compile) done: bool,
}

/// The kind of values of `ty` that implementations are chosen by (the same as [`crate::program::dispatch_key`] of its
/// values). `None` for types that cannot have implementations.
pub(in crate::compile) fn type_key(ty: &Ty) -> Option<String> {
    Some(match ty {
        Ty::Int => "int".to_string(),
        Ty::Float => "float".to_string(),
        Ty::Fixed => "fixed".to_string(),
        Ty::Bool => "bool".to_string(),
        Ty::Char => "char".to_string(),
        Ty::Str => "str".to_string(),
        Ty::Identity => "Identity".to_string(),
        Ty::Struct(n, _) | Ty::Enum(n, _) => n.to_string(),
        Ty::List(_) => "list".to_string(),
        Ty::Map(..) => "map".to_string(),
        Ty::Option(_) => "Option".to_string(),
        Ty::Result(..) => "Result".to_string(),
        _ => return None,
    })
}

/// The type arguments of a built-in type that can have an `impl` written with type parameters (`list<T>`).
fn builtin_args(ty: &Ty) -> Option<Vec<Ty>> {
    Some(match ty {
        Ty::List(e) | Ty::Option(e) => vec![(**e).clone()],
        Ty::Map(a, b) | Ty::Result(a, b) => vec![(**a).clone(), (**b).clone()],
        _ => return None,
    })
}

/// Whether values of `ty` are `Display` without an `impl`: those of the built-in types, whatever is inside them.
/// (`Program::implements_kind` says the same of values.)
pub(in crate::compile) fn always_displayed(ty: &Ty) -> bool {
    match ty {
        Ty::Enum(name, _) => **name == *ORDERING,
        Ty::Struct(name, _) => **name == *RANGE,
        Ty::Unit
        | Ty::Int
        | Ty::Float
        | Ty::Fixed
        | Ty::Bool
        | Ty::Char
        | Ty::Str
        | Ty::Identity
        | Ty::List(_)
        | Ty::Map(..)
        | Ty::Option(_)
        | Ty::Result(..)
        | Ty::Tuple(_) => true,
        _ => false,
    }
}

fn mentions_self(t: &TyName) -> bool {
    t.name == "Self" || t.args.iter().any(mentions_self)
}

/// The name of the built-in `enum` that `cmp` returns.
pub(in crate::compile) const ORDERING: &str = "Ordering";

/// The name of the built-in `struct` of ranges (`a..b`).
pub(in crate::compile) const RANGE: &str = "Range";
/// The type name of the struct literal a range `a..b` is compiled as: always the built-in `Range`, even where a script type
/// hides the name (it cannot be written in scripts).
pub(in crate::compile) const BUILTIN_RANGE_REF: &str = "$Range";

impl Compiler<'_> {
    /// Registers the names of the traits of a module (their methods are read after the `fn` signatures).
    pub(in crate::compile) fn declare_trait_names(&mut self, ast: &Module) {
        for d in &ast.traits {
            // A built-in trait or type name is hidden in this module
            if self.declared_here(&d.name) || self.md().trait_map.contains_key(&d.name) {
                self.name_error(d.pos, DiagCode::DuplicateName, &d.name);
                continue;
            }
            let idx = self.traits.len();
            let name = self.decl_name(&d.name);
            // Associated types are given where the trait is written (`dyn Bag<Item = int>`)
            let dyn_ok = !d.methods.iter().any(|m| {
                !m.has_self
                    || !m.type_params.is_empty()
                    || m.params.iter().any(|p| mentions_self(&p.ty))
                    || m.ret.as_ref().is_some_and(mentions_self)
            });
            self.traits.push(TraitInfo {
                name,
                module: self.cur_mod,
                methods: Vec::new(),
                dyn_ok,
                assoc: d.methods.iter().any(|m| !m.has_self),
                params: d.type_params.iter().map(|(n, _)| n.clone()).collect(),
                base: None,
                supers: Vec::new(),
                param_bounds: Vec::new(),
                bound: None,
                generic: d.methods.iter().any(|m| !m.type_params.is_empty()),
                assoc_types: Vec::new(),
            });
            self.modules[self.cur_mod]
                .trait_map
                .insert(d.name.clone(), idx);
            self.note_attrs(
                crate::syntax::ast::AttrTarget::Item(d.name.clone()),
                crate::compile::attrs::DepKey::Trait(idx),
            );
        }
    }

    /// Looks up a trait written in a script (`Trait` or `module.Trait`). Reports an unknown name.
    pub(in crate::compile) fn resolve_trait(&mut self, written: &str, pos: Pos) -> Option<usize> {
        if let Some((m, written)) = crate::compile::delegate::seen_from(written) {
            let here = core::mem::replace(&mut self.cur_mod, m);
            let n = self.diags.len();
            let found = self.resolve_trait(written, pos);
            self.diags.truncate(n);
            self.cur_mod = here;
            if found.is_none() {
                self.name_error(pos, DiagCode::UnknownType, written);
            }
            return found;
        }
        let found = match written.rsplit_once("::") {
            None if matches!(written, FROM | INTO) && !self.hides_builtin_trait(written) => {
                self.trait_index(written)
            }
            None => self.md().trait_map.get(written).copied(),
            Some((m, name)) => match self.resolve_target(m, pos)? {
                Target::Module(midx) if self.private_use(midx, name, pos) => return None,
                Target::Module(midx) => self.modules[midx].trait_map.get(name).copied(),
                Target::Package => match self.pkg_source(m) {
                    Some(midx) if self.private_use(midx, name, pos) => return None,
                    Some(midx) => self.modules[midx].trait_map.get(name).copied(),
                    None => None,
                },
            },
        };
        if found.is_none()
            && !self.md().poisoned.contains(written)
            && !self.ambiguous_glob(written, pos)
        {
            self.name_error(pos, DiagCode::UnknownType, written);
        }
        if let Some(idx) = found {
            self.deprecated_use(&crate::compile::attrs::DepKey::Trait(idx), pos);
        }
        found
    }

    /// The built-in trait that Rust's name `name` stands for (`PartialEq` is `Eq`, `PartialOrd` is `Ord`, `Hash` is
    /// `Key`), unless a trait of this module has that name.
    pub(in crate::compile) fn std_trait_alias<'n>(&self, name: &'n str) -> &'n str {
        if self.hides_builtin_trait(name) {
            return name;
        }
        crate::value::Constraint::std_alias(name).unwrap_or(name)
    }

    /// Whether a trait declared in this module hides the built-in trait `name` (`Eq`, `Ord`, `Key`, `Lerp` or an operator
    /// trait).
    pub(in crate::compile) fn hides_builtin_trait(&self, name: &str) -> bool {
        self.md().trait_map.contains_key(name)
    }

    pub(in crate::compile) fn trait_index(&self, full: &str) -> Option<usize> {
        self.traits.iter().position(|t| t.name == full)
    }

    /// A trait's name for diagnostics (without the module when it is this module's).
    pub(in crate::compile) fn trait_shown(&self, full: &str) -> String {
        let own = |i: usize| self.traits[i].module == self.cur_mod;
        if full.contains("::") && self.trait_index(full).is_some_and(own) {
            return last_segment(full).to_string();
        }
        full.to_string()
    }

    /// Whether values of `ty` implement the trait `full` (a type parameter through its constraints).
    pub(in crate::compile) fn implements(&self, ty: &Ty, full: &str) -> bool {
        // `Bag<Item = int>` of `dyn`: the trait, with those associated types
        if !matches!(ty, Ty::Dyn(_))
            && let Some(i) = self.trait_index(full)
            && let Some((of, binds)) = &self.traits[i].bound
        {
            return self.implements(ty, &self.traits[*of].name)
                && binds
                    .iter()
                    .all(|(n, want)| self.assoc_of(ty, *of, n).as_ref() == Some(want));
        }
        if let Ty::Param(n) = ty {
            let c = Constraint::Trait(full.to_string());
            return self
                .type_params
                .iter()
                .any(|p| *p.name == n[..] && p.meets(&c));
        }
        if let Ty::Dyn(t) = ty {
            return self.dyn_implements(t, full);
        }
        if full == LERP && matches!(ty, Ty::Int | Ty::Float | Ty::Fixed) {
            return true;
        }
        if full == LERP_FIXED && matches!(ty, Ty::Int | Ty::Fixed) {
            return true;
        }
        if full == DISPLAY && always_displayed(ty) {
            return true;
        }
        if full == DEFAULT {
            match ty {
                Ty::Unit
                | Ty::Int
                | Ty::Float
                | Ty::Fixed
                | Ty::Bool
                | Ty::Char
                | Ty::Str
                | Ty::List(_)
                | Ty::Map(..)
                | Ty::Option(_) => return true,
                Ty::Tuple(ts) => return ts.iter().all(|t| self.implements(t, full)),
                _ if self.auto_default(ty) => return true,
                _ => {}
            }
        }
        let (Some(t), Some(key)) = (self.trait_index(full), type_key(ty)) else {
            return false;
        };
        let Some(i) = self.impl_for(t, &key) else {
            return false;
        };
        let im = &self.impls[i];
        // A template serves the instances of its trait, not the trait with type parameters itself
        if im.trait_args.is_some() && self.traits[t].base.is_none() {
            return false;
        }
        let names: Vec<&str> = im.type_params.iter().map(|p| p.name.as_ref()).collect();
        let mut s = HashMap::default();
        // A type named without its type arguments (`Pair` in `Pair::<One>::size()`) takes them later
        let bare = matches!(ty, Ty::Struct(_, a) | Ty::Enum(_, a) if a.is_empty());
        if !bare
            && !crate::compile::decl::generic::unify(
                &crate::compile::decl::generic::fresh(&im.target, &names),
                ty,
                &mut s,
            )
        {
            return false;
        }
        if let (Some(targs), Some((_, args))) = (&im.trait_args, &self.traits[t].base) {
            let fits = targs.iter().zip(args).all(|(p, a)| {
                crate::compile::decl::generic::unify(
                    &crate::compile::decl::generic::fresh(p, &names),
                    a,
                    &mut s,
                )
            });
            if !fits {
                return false;
            }
        }
        im.type_params.iter().all(|p| {
            let Some(a) = crate::compile::decl::generic::bound(
                &Ty::Param(crate::compile::decl::generic::fresh_name(&p.name).into()),
                &s,
            ) else {
                return true;
            };
            p.constraints
                .iter()
                .all(|c| self.meets_put(&a, c, &names, &s))
        })
    }

    /// Whether `ty` meets the constraint `c` of a type parameter whose list is `names`, with the types decided for them in
    /// `s` put in the types that `c` names (`T: Add<Output = T>`). One with a type not decided counts as met.
    pub(in crate::compile) fn meets_put(
        &self,
        ty: &Ty,
        c: &Constraint,
        names: &[&str],
        s: &crate::compile::decl::generic::Bindings,
    ) -> bool {
        use crate::compile::decl::generic::{bound, fresh};
        let put = |t: &Ty| bound(&fresh(t, names), s);
        match c {
            Constraint::Op { name, rhs, output } => {
                let rhs = match rhs.as_ref().map(put) {
                    Some(None) => return true,
                    rhs => rhs.flatten(),
                };
                put(output).is_none_or(|out| self.op_meets(ty, name, rhs.as_ref(), &out))
            }
            Constraint::Assoc {
                trait_name,
                name,
                ty: want,
            } => put(want).is_none_or(|want| {
                let c = Constraint::Assoc {
                    trait_name: trait_name.clone(),
                    name: name.clone(),
                    ty: want,
                };
                self.meets(ty, &c)
            }),
            // `T: Convert<U>`
            Constraint::Trait(full) => match self.trait_index(full) {
                Some(t) if self.is_open_instance(t) => {
                    let Some((base, args)) = &self.traits[t].base else {
                        return false;
                    };
                    let args: Option<Vec<Ty>> = args.iter().map(put).collect();
                    args.is_none_or(|args| self.implements_instance(ty, *base, &args))
                }
                _ => self.implements(ty, full),
            },
            _ => self.meets(ty, c),
        }
    }

    /// Whether `ty` implements the trait `base` with the type arguments `args`, which may not have an instance yet.
    fn implements_instance(&self, ty: &Ty, base: usize, args: &[Ty]) -> bool {
        if let Some(i) = self.instance_of(base, args) {
            return self.implements(ty, &self.traits[i].name);
        }
        // Without an instance no `impl` names these arguments; one with type parameters can fit them
        type_key(ty)
            .and_then(|key| self.template_for(base, &key, args))
            .is_some()
    }

    /// Whether `ty` is a `struct` whose fields all have default values (it implements `Default` without an `impl`).
    pub(in crate::compile) fn auto_default(&self, ty: &Ty) -> bool {
        let Ty::Struct(n, _) = ty else {
            return false;
        };
        let Some(decl) = crate::value::find_type(&self.types, &n[..]) else {
            return false;
        };
        let TypeKind::Struct { fields } = &decl.kind else {
            return false;
        };
        // A type of the registry: the defaults it was registered with
        if self.types[..self.registry_types]
            .iter()
            .any(|d| d.name == decl.name)
        {
            return fields.iter().all(|(f, _)| decl.field_default(f).is_some());
        }
        let Some(m) = self.type_modules.get(&n[..]).map(|&i| &self.modules[i]) else {
            return false;
        };
        let short = last_segment(n);
        fields.iter().all(|(f, _)| {
            m.consts
                .contains_key(&crate::compile::decl::consts::field_default_name(short, f))
        })
    }
}
