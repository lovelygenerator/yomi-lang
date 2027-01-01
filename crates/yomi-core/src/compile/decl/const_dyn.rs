//! `dyn` values in constant expressions: checking that they implement the trait, and giving them the tables of their
//! methods.

use crate::compile::decl::consts::ConstState;
use crate::compile::decl::generic::{Bindings, bound, fresh_kind, fresh_name, unify};
use crate::compile::*;

/// A constant `dyn` value whose type arguments its contents do not tell (`B { v: [] }`).
#[derive(Clone)]
pub(in crate::compile) struct UntypedDyn {
    module: usize,
    pos: Pos,
    trait_name: String,
}

impl Compiler<'_> {
    /// Checks that the constant `v` implements the trait `full` of the `dyn` type expected where it is. `false` after a
    /// diagnostic.
    #[inline(never)]
    pub(in crate::compile) fn const_dyn(&mut self, v: &Value, full: &str, pos: Pos) -> bool {
        // (some value stands in for a `const fn` call that this pass has not run)
        if self.const_stand_in || v.has_table() {
            return true;
        }
        let known = self.const_ty(v);
        let ok = match &known {
            Some(ty) => self.implements(ty, full),
            None => self.kind_implements(&v.ty(), full),
        };
        if !ok {
            let got = known.unwrap_or_else(|| v.ty());
            self.type_mismatch(pos, &Ty::Dyn(full.into()).name(), &got.name());
        } else if known.is_none() {
            self.untyped_dyns.push(UntypedDyn {
                module: self.cur_mod,
                pos,
                trait_name: full.to_string(),
            });
        }
        ok
    }

    /// Whether the trait `full` has an `impl` for the kind of values of `ty`, whatever their type arguments.
    fn kind_implements(&self, ty: &Ty, full: &str) -> bool {
        if full == crate::compile::decl::traits::DISPLAY
            && crate::compile::decl::traits::always_displayed(ty)
        {
            return true;
        }
        let t = self.trait_index(full).map(|t| match &self.traits[t].bound {
            Some((of, _)) => *of,
            None => t,
        });
        let key = crate::compile::decl::traits::type_key(ty);
        t.zip(key)
            .is_some_and(|(t, key)| self.impl_for(t, &key).is_some())
    }

    /// The type of the constant `v` with its type arguments, as far as its contents tell them (`None` if they do not).
    fn const_ty(&self, v: &Value) -> Option<Ty> {
        Some(match v {
            Value::List(xs) => Ty::list(xs.as_slice().iter().find_map(|x| self.const_ty(x))?),
            Value::Map(m) => m
                .entries()
                .find_map(|(k, x)| Some(Ty::map(self.const_ty(k)?, self.const_ty(x)?)))?,
            Value::Option(x) => Ty::option(self.const_ty(x.get()?)?),
            Value::Tuple(st) => {
                let ts = st.values().iter().map(|x| self.const_ty(x));
                Ty::Tuple(ts.collect::<Option<_>>()?)
            }
            Value::Struct(st) => self.const_args(st.ty(), None, st.values())?,
            Value::Enum(e) => self.const_args(e.ty(), Some(e.variant()), e.args())?,
            Value::Result(_) | Value::Fn(_) | Value::Label(_) => return None,
            _ => v.ty(),
        })
    }

    /// The type `name` with the type arguments that the values of its fields (those of `variant` for an `enum`) tell.
    fn const_args(&self, name: &str, variant: Option<&str>, values: &[Value]) -> Option<Ty> {
        let decl = crate::value::find_type(&self.types, name)?;
        let mut s = Bindings::default();
        if !decl.params.is_empty() {
            let wants: Vec<Ty> = match fresh_kind(decl) {
                TypeKind::Struct { fields } => fields.into_iter().map(|(_, t)| t).collect(),
                TypeKind::Enum { variants } => {
                    let of = variants.into_iter().find(|x| Some(&*x.name) == variant)?;
                    of.args
                }
            };
            for (want, v) in wants.iter().zip(values) {
                if let Some(got) = self.const_ty(v) {
                    unify(want, &got, &mut s);
                }
            }
        }
        let args = decl.params.iter();
        let args = args.map(|p| bound(&Ty::Param(fresh_name(&p.name).into()), &s));
        Some(decl.ty_with(args.collect::<Option<Vec<_>>>()?.into()))
    }

    /// Gives the `dyn` values of the constants, the default values and the initial values the tables of their methods. They
    /// are computed before it is known which traits have tables.
    pub(in crate::compile) fn give_const_tables(&mut self) {
        let untyped = core::mem::take(&mut self.untyped_dyns);
        if self.table_traits.is_empty() {
            return;
        }
        let here = self.cur_mod;
        for u in untyped {
            if self.table_dyn(&u.trait_name).is_some() {
                self.cur_mod = u.module;
                self.error(u.pos, DiagCode::CannotInferType, vec![]);
            }
        }
        for m in 0..self.modules.len() {
            self.cur_mod = m;
            let mut consts = core::mem::take(&mut self.modules[m].consts);
            for c in consts.values_mut() {
                if let ConstState::Done(Some((v, ty))) = &mut c.state {
                    self.give_tables(v, ty);
                }
            }
            self.modules[m].consts = consts;
        }
        self.cur_mod = here;
        let mut globals = core::mem::take(&mut self.globals);
        for g in &mut globals {
            self.give_tables(&mut g.init, &g.ty);
        }
        self.globals = globals;
        let mut sigs = core::mem::take(&mut self.sigs);
        sigs.iter_mut().for_each(|s| self.give_default_tables(s));
        self.sigs = sigs;
        // The signatures are read while the tables are made
        for i in 0..self.fn_sigs.len() {
            let mut sig = self.fn_sigs[i].clone();
            self.give_default_tables(&mut sig);
            self.fn_sigs[i].defaults = sig.defaults;
        }
        for t in 0..self.traits.len() {
            for m in 0..self.traits[t].methods.len() {
                let mut sig = self.traits[t].methods[m].sig.clone();
                self.give_default_tables(&mut sig);
                self.traits[t].methods[m].sig.defaults = sig.defaults;
            }
        }
        // (the defaults kept in the declarations are only for loading, which gives the tables itself)
    }

    fn give_default_tables(&mut self, sig: &mut Sig) {
        for (v, ty) in sig.defaults.iter_mut().zip(&sig.params) {
            if let (Some(v), Some(ty)) = (v, ty) {
                self.give_tables(v, ty);
            }
        }
    }

    fn give_tables(&mut self, v: &mut Value, ty: &Ty) {
        if !self.reaches_dyn(ty) {
            return;
        }
        let types = self.types.clone();
        let old = core::mem::replace(v, Value::Unit);
        *v = old.map_dyn(ty, &types, &mut |v, t| self.const_with_table(v, t));
    }

    fn const_with_table(&mut self, v: Value, full: &str) -> Value {
        let (Some(t), Some(ty)) = (self.table_dyn(full), self.const_ty(&v)) else {
            return v;
        };
        if v.has_table() {
            return v;
        }
        let outer = self
            .cur
            .replace(LabelCtx::lambda(Vec::new(), HashMap::default()));
        let table = self.table_fns(&ty, t, Pos::default());
        let fns = table.iter().map(|&id| match &self.ctx().ir.exprs[id].kind {
            ExprKind::Const(v @ Value::Fn(_)) => Some(v.clone()),
            _ => None,
        });
        let fns: Option<Vec<Value>> = fns.collect();
        self.cur = outer;
        let decl = crate::value::type_index(&self.types, crate::value::DYN_TABLE_TYPE);
        let decl = self.types[decl.expect("a built-in type")].clone();
        match fns {
            Some(fns) => Value::Struct(Shared::new(crate::value::StructValue::new_typed(
                self.names.shape(&decl),
                vec![v, Value::List(fns.into())],
            ))),
            None => v,
        }
    }
}
