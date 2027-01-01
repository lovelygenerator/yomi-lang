//! The constraints of the `impl`s as a running program tells them from values (`Program::implements_bound`): for each
//! constraint that some `impl` writes, the kinds of values that meet it.

use super::*;
use crate::compile::decl::generic::{Bindings, fresh, fresh_name, unify};
use crate::compile::expr::operators::OpTrait;
use crate::program::DynImpls;

/// The type parameter that a [`Fact`] is about, in the types it names.
const SELF: &str = "Self";

/// The type parameters of an `impl`, each with the names of the facts that its type must meet.
type Params = Vec<(String, Vec<String>)>;

/// What a constraint asks of the type of a value.
#[derive(Clone)]
enum Fact {
    /// The constraint itself, with `Self` for the type parameter it is on.
    Is(Constraint),
    /// To be this type (`impl<A> Bag for G<A> { type Item = A }` meets `Bag<Item = int>` when `A` is `int`).
    Same(Ty),
}

/// Collects the facts that the `impl`s ask for, and which kinds of values meet them.
pub(super) struct Bounds<'c, 'r> {
    c: &'c Compiler<'r>,
    out: DynImpls,
    /// Facts whose kinds are not collected yet, with their names.
    todo: Vec<(String, Fact)>,
}

impl<'c, 'r> Bounds<'c, 'r> {
    pub(super) fn new(c: &'c Compiler<'r>) -> Self {
        Self {
            c,
            out: DynImpls::default(),
            todo: Vec::new(),
        }
    }

    /// Adds the `impl` `im` as an implementation of the trait `t` (one of those it serves).
    pub(super) fn add_impl(&mut self, t: usize, im: &ImplInfo) {
        let mut same = Bindings::default();
        if let (Some(targs), Some((_, args))) = (&im.trait_args, &self.c.traits[t].base) {
            let names = names(&im.type_params);
            for (p, a) in targs.iter().zip(args) {
                unify(&fresh(p, &names), a, &mut same);
            }
        }
        let params = self.params(&im.type_params, &same);
        let name = self.c.traits[t].name.clone();
        self.out.insert((name, im.key.clone()), params);
    }

    /// The implementations added, with the kinds that meet each fact they ask for.
    pub(super) fn finish(mut self) -> DynImpls {
        let mut done: Vec<String> = Vec::new();
        while let Some((name, fact)) = self.todo.pop() {
            if done.contains(&name) {
                continue;
            }
            match fact {
                Fact::Same(ty) => {
                    if let Some(kind) = type_key(&ty) {
                        self.out.insert((name.clone(), kind), Vec::new());
                    }
                }
                Fact::Is(Constraint::Op {
                    name: op,
                    rhs,
                    output,
                }) => self.op_kinds(&name, &op, rhs.as_ref(), &output),
                Fact::Is(Constraint::Assoc {
                    trait_name,
                    name: part,
                    ty,
                }) => self.part_kinds(&name, &trait_name, &part, &ty),
                Fact::Is(c) => self.plain_kinds(&name, &c),
            }
            done.push(name);
        }
        self.out
    }

    /// The type parameters `ps` with the names of what their constraints ask, and of the types that `same` gives them (by
    /// their fresh names). A constraint that names another type parameter is left out: it counts as met.
    fn params(&mut self, ps: &[TypeParam], same: &Bindings) -> Params {
        let own = ps.iter().filter(|p| !p.name.contains("::"));
        let mut out: Params = own.map(|p| (p.name.to_string(), Vec::new())).collect();
        for p in ps {
            for c in &p.constraints {
                if let Some((name, fact)) = self.fact(c, &p.name) {
                    self.need(&mut out, &p.name, name, fact);
                }
            }
            if let Some(ty) = same.get(&fresh_name(&p.name))
                && type_key(ty).is_some()
                && !ty.contains_param()
            {
                let fact = Fact::Same(ty.clone());
                self.need(&mut out, &p.name, format!("= {}", ty.name()), fact);
            }
        }
        out
    }

    /// Asks `fact` of the type parameter `of`.
    fn need(&mut self, params: &mut Params, of: &str, name: String, fact: Fact) {
        if let Some((_, asked)) = params.iter_mut().find(|(n, _)| n == of)
            && !asked.contains(&name)
        {
            asked.push(name.clone());
            self.todo.push((name, fact));
        }
    }

    /// What the constraint `c` on the type parameter `on` asks, with its name. `None` when it names another type parameter.
    fn fact(&self, c: &Constraint, on: &str) -> Option<(String, Fact)> {
        let me = Ty::Param(SELF.into());
        let put = |t: &Ty| {
            let t = t.put_params(&[(on, &me)]);
            let others = t.put_params(&[(SELF, &Ty::Int)]).contains_param();
            (!others).then_some(t)
        };
        let (name, c) = match c {
            Constraint::Trait(t) => {
                let open = self.c.trait_index(t);
                if open.is_some_and(|t| self.c.is_open_instance(t)) {
                    return None;
                }
                (t.clone(), c.clone())
            }
            Constraint::Op { name, rhs, output } => {
                let rhs = match rhs {
                    Some(r) => Some(put(r)?),
                    None => None,
                };
                let output = put(output)?;
                let shown = rhs.as_ref().map(Ty::name).unwrap_or_default();
                let c = Constraint::Op {
                    name: name.clone(),
                    rhs,
                    output: output.clone(),
                };
                (format!("{name}<{shown}, Output = {}>", output.name()), c)
            }
            Constraint::Assoc {
                trait_name,
                name,
                ty,
            } => {
                let ty = put(ty)?;
                let shown = format!("{trait_name}<{name} = {}>", ty.name());
                let c = Constraint::Assoc {
                    trait_name: trait_name.clone(),
                    name: name.clone(),
                    ty,
                };
                (shown, c)
            }
            _ => (c.name().to_string(), c.clone()),
        };
        Some((name, Fact::Is(c)))
    }

    /// The `struct`s and `enum`s that meet `Eq` by their contents (the name `==`), `Key` or `Serializable`, when their
    /// type arguments do.
    fn plain_kinds(&mut self, name: &str, c: &Constraint) {
        if !matches!(
            c,
            Constraint::Eq | Constraint::Key | Constraint::Serializable
        ) {
            return;
        }
        let name = if *c == Constraint::Eq { "==" } else { name };
        for d in &self.c.types {
            let ints: Vec<(&str, &Ty)> = d.params.iter().map(|p| (&p.name[..], &Ty::Int)).collect();
            if self.c.plain_meets(&d.own_ty().put_params(&ints), c) {
                let params = d.params.iter();
                let params = params.map(|p| (p.name.to_string(), vec![name.to_string()]));
                self.out
                    .insert((name.to_string(), d.name.to_string()), params.collect());
            }
        }
    }

    /// The kinds that have the operator `op` with this right-hand side and result.
    fn op_kinds(&mut self, name: &str, op: &str, rhs: Option<&Ty>, output: &Ty) {
        for ty in [Ty::Int, Ty::Float, Ty::Fixed, Ty::Bool, Ty::Char, Ty::Str] {
            let put = |t: &Ty| t.put_params(&[(SELF, &ty)]);
            if self
                .c
                .op_meets(&ty, op, rhs.map(put).as_ref(), &put(output))
                && let Some(kind) = type_key(&ty)
            {
                self.out.insert((name.to_string(), kind), Vec::new());
            }
        }
        for o in &self.c.op_impls {
            let same_form =
                OpTrait::from_name(op) == Some(o.op) && o.rhs.is_some() == rhs.is_some();
            let Some(kind) = type_key(&o.lhs).filter(|_| same_form) else {
                continue;
            };
            let pairs: Vec<(&Ty, &Ty)> = o.rhs.iter().zip(rhs).chain([(&o.out, output)]).collect();
            if let Some(params) = self.same_type(&o.type_params, &o.lhs, &pairs) {
                self.out.insert((name.to_string(), kind), params);
            }
        }
    }

    /// The kinds whose `impl` of the trait `of` gives `ty` for the associated type `part`.
    fn part_kinds(&mut self, name: &str, of: &str, part: &str, ty: &Ty) {
        let c = self.c;
        let Some(t) = c.trait_index(of).and_then(|t| c.trait_with_assoc(t, part)) else {
            return;
        };
        for (i, im) in c.impls.iter().enumerate() {
            if c.served_traits(i).contains(&t)
                && let Some(found) = im.assoc_types.get(part)
                && let Some(params) = self.same_type(&im.type_params, &im.target, &[(found, ty)])
            {
                self.out.insert((name.to_string(), im.key.clone()), params);
            }
        }
    }

    /// What the type parameters `ps` of an `impl` for `target` must meet for each type of `pairs` that the `impl` gives to
    /// be the one asked (in which `Self` is `target`). `None` when no types of theirs make them the same.
    fn same_type(&mut self, ps: &[TypeParam], target: &Ty, pairs: &[(&Ty, &Ty)]) -> Option<Params> {
        let names = names(ps);
        let mut same = Bindings::default();
        for (given, asked) in pairs {
            if !asked.contains_param() && !unify(&fresh(given, &names), asked, &mut same) {
                return None;
            }
        }
        let decided: Vec<(&str, &Ty)> = names
            .iter()
            .filter_map(|n| Some((*n, same.get(&fresh_name(n))?)))
            .collect();
        let target = target.put_params(&decided);
        pairs
            .iter()
            .all(|(given, asked)| {
                given.put_params(&decided) == asked.put_params(&[(SELF, &target)])
            })
            .then(|| self.params(ps, &same))
    }
}

fn names(ps: &[TypeParam]) -> Vec<&str> {
    ps.iter().map(|p| p.name.as_ref()).collect()
}
