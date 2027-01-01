//! `dyn Trait`: its types, tables and calls.

use super::*;

impl Compiler<'_> {
    /// `dyn Trait` written in a script.
    pub(in crate::compile) fn dyn_type(&mut self, inner: &TyName) -> Option<Ty> {
        let name = self.std_trait_alias(&inner.name);
        if (matches!(name, "Eq" | "Ord" | "Key" | "Serializable" | LERP | DEFAULT)
            || crate::compile::expr::operators::is_operator_trait(name))
            && !self.hides_builtin_trait(name)
        {
            let reason = match name {
                DEFAULT => "associated_fn",
                "Key" | "Serializable" => "structural",
                _ if crate::compile::expr::operators::is_operator_trait(name) => "operator",
                _ => "self_type",
            };
            self.error(
                inner.pos,
                DiagCode::InvalidDyn,
                vec![("trait", s(&inner.name)), ("reason", s(reason))],
            );
            return None;
        }
        // `Item = int` gives an associated type, not a type argument
        let (named, args): (Vec<&TyName>, Vec<&TyName>) =
            inner.args.iter().partition(|a| a.name.starts_with('='));
        let args: Vec<TyName> = args.into_iter().cloned().collect();
        let t = if (inner.name == DISPLAY || inner.name == ITERATOR)
            && !self.hides_builtin_trait(&inner.name)
        {
            self.trait_index(&inner.name)?
        } else {
            self.resolve_trait_args(&inner.name, &args, (inner.pos, true))?
        };
        let from_supers = self.supers_block_dyn(&self.traits[t].name.clone());
        if !self.traits[t].dyn_ok || from_supers.is_some() {
            let reason = match from_supers {
                _ if !self.traits[t].dyn_ok && self.traits[t].assoc => "associated_fn",
                _ if !self.traits[t].dyn_ok && self.traits[t].generic => "generic_method",
                _ if !self.traits[t].dyn_ok => "self_type",
                Some(r) => r,
                None => "self_type",
            };
            self.error(
                inner.pos,
                DiagCode::InvalidDyn,
                vec![("trait", s(&inner.name)), ("reason", s(reason))],
            );
            return None;
        }
        let t = self.dyn_bound(t, &named, inner)?;
        Some(Ty::Dyn(self.traits[t].name.clone().into()))
    }

    /// The trait of `dyn Trait<Item = int>`: `t` itself when it has no associated types, or the trait made for the
    /// types given to them. Every associated type of the trait and of its supertraits must be given.
    fn dyn_bound(&mut self, t: usize, named: &[&TyName], inner: &TyName) -> Option<usize> {
        let full = self.traits[t].name.clone();
        let mut wanted: Vec<String> = self.traits[t]
            .assoc_types
            .iter()
            .map(|(n, _)| n.clone())
            .collect();
        for c in self.super_constraints(&full) {
            if let Constraint::Trait(sup) = c
                && let Some(i) = self.trait_index(&sup)
            {
                for (n, _) in &self.traits[i].assoc_types {
                    if !wanted.contains(n) {
                        wanted.push(n.clone());
                    }
                }
            }
        }
        let mut binds: Vec<(String, Ty)> = Vec::new();
        let mut ok = true;
        for a in named {
            let name = &a.name[1..];
            if !wanted.iter().any(|w| w == name) || binds.iter().any(|(n, _)| n == name) {
                let code = if wanted.iter().any(|w| w == name) {
                    DiagCode::DuplicateName
                } else {
                    DiagCode::UnknownImplMethod
                };
                if code == DiagCode::DuplicateName {
                    self.name_error(a.pos, code, name);
                } else {
                    self.error(
                        a.pos,
                        code,
                        vec![("trait", s(&self.trait_shown(&full))), ("name", s(name))],
                    );
                }
                ok = false;
                continue;
            }
            match a.args.first().and_then(|ty| self.ty_from_name(ty)) {
                Some(ty) => binds.push((name.to_string(), ty)),
                None => ok = false,
            }
        }
        if !ok {
            return None;
        }
        if let Some(missing) = wanted.iter().find(|w| !binds.iter().any(|(n, _)| n == *w)) {
            self.error(
                inner.pos,
                DiagCode::InvalidDyn,
                vec![
                    ("trait", s(&inner.name)),
                    ("reason", s("associated_type")),
                    ("name", s(missing)),
                ],
            );
            return None;
        }
        if binds.is_empty() {
            return Some(t);
        }
        // The bounds of the associated types hold for the types given
        for (name, ty) in &binds {
            let owner = self.trait_with_assoc(t, name).unwrap_or(t);
            let bounds = self.traits[owner]
                .assoc_types
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, b)| b.clone())
                .unwrap_or_default();
            let hidden = TypeParam {
                name: format!("Self::{name}").into(),
                constraints: bounds,
            };
            self.check_bounds(&hidden, ty, inner.pos, &[]);
        }
        // In the order of the trait's declaration, so that each set of types has one name
        binds.sort_by_key(|(n, _)| wanted.iter().position(|w| w == n));
        let given: Vec<String> = binds
            .iter()
            .map(|(n, ty)| format!("{n} = {}", ty.name()))
            .collect();
        let name = match full.strip_suffix('>') {
            Some(head) => format!("{head}, {}>", given.join(", ")),
            None => format!("{full}<{}>", given.join(", ")),
        };
        if let Some(i) = self.trait_index(&name) {
            return Some(i);
        }
        let b = &self.traits[t];
        let info = TraitInfo {
            name,
            module: b.module,
            methods: Vec::new(),
            dyn_ok: true,
            assoc: false,
            params: Vec::new(),
            base: None,
            supers: vec![Constraint::Trait(full)],
            param_bounds: Vec::new(),
            generic: false,
            assoc_types: Vec::new(),
            bound: Some((t, binds)),
        };
        self.traits.push(info);
        // `Holder<dyn Bag<Item = int>>` reads its `B::Item` from here
        if self.types_ready {
            self.fill_projections();
        }
        Some(self.traits.len() - 1)
    }

    /// For each trait and kind of values with an `impl`, the type parameters with what they must meet (for choosing
    /// `impl Display` and `impl Eq` by a value, and for checking `dyn` values from outside), and the kinds that meet it.
    pub(in crate::compile) fn dyn_impls(&self) -> crate::program::DynImpls {
        let mut bounds = super::bounds::Bounds::new(self);
        for (i, im) in self.impls.iter().enumerate() {
            for t in self.served_traits(i) {
                bounds.add_impl(t, im);
            }
        }
        self.bound_dyn_impls(&mut bounds);
        let mut out = bounds.finish();
        for tr in &self.traits {
            if let Some(of) = self.table_dyn(&tr.name) {
                let key = (tr.name.clone(), crate::value::DYN_TABLE_TYPE.to_string());
                out.insert(key, vec![self.table_entry(of)]);
            }
        }
        out
    }

    /// The number of methods in the table of the `dyn` values of the trait `t`, with their names (a save made by an older
    /// version can have a value without some of them: `Program::with_tables`).
    fn table_entry(&self, t: usize) -> (String, Vec<String>) {
        let names: Vec<String> = self
            .table_methods(t)
            .into_iter()
            .map(|(t, m)| {
                let tr = &self.traits[t];
                crate::program::table_method_name(&tr.name, &tr.methods[m].name)
            })
            .collect();
        (names.len().to_string(), names)
    }

    /// The entries of [`Self::dyn_impls`] for `dyn Bag<Item = int>`: those of `Bag` whose `impl` gives the associated
    /// types (or may give them, by its type parameters).
    fn bound_dyn_impls(&self, bounds: &mut super::bounds::Bounds<'_, '_>) {
        for (t, tr) in self.traits.iter().enumerate() {
            let Some((of, binds)) = &tr.bound else {
                continue;
            };
            for (i, im) in self.impls.iter().enumerate() {
                let fits = |(n, want): &(String, Ty)| {
                    self.assoc_of(&im.target, *of, n)
                        .is_some_and(|got| got == *want || got.contains_param())
                };
                if self.served_traits(i).contains(of) && binds.iter().all(fits) {
                    bounds.add_impl(t, im);
                }
            }
        }
    }

    /// For each method slot, the `fn` to call for each kind of value.
    pub(in crate::compile) fn trait_dispatch(&self) -> Vec<HashMap<String, u32>> {
        let mut out = vec![HashMap::default(); self.trait_slots as usize];
        for (slot, table) in &self.self_dispatch {
            out[*slot as usize] = table.clone();
        }
        for (i, im) in self.impls.iter().enumerate() {
            for t in self.served_traits(i) {
                for tm in &self.traits[t].methods {
                    let f = im.methods.get(&tm.name).copied();
                    // A template's missing methods are the instance's own copies of the default bodies
                    let f = f.or_else(|| im.trait_args.as_ref().and(tm.default));
                    if let Some(f) = f {
                        out[tm.slot as usize].insert(im.key.clone(), f);
                    }
                }
            }
        }
        out
    }

    /// A call through the table of a `dyn` value (see `dyn_with_table`): the function value of the method, with the value
    /// in place of the receiver.
    pub(super) fn dyn_table_call(
        &mut self,
        method: usize,
        mut ids: Vec<ExprId>,
        ty: Ty,
    ) -> ExprKind {
        let line = self.ctx().ir.exprs[ids[0]].line;
        let mut stmts = Vec::new();
        // The place of the value in a receiver that the method rewrites
        let mut value_place = None;
        let recv = if let ExprKind::RefArg {
            place,
            path,
            indices,
        } = &self.ctx().ir.exprs[ids[0]].kind
        {
            let (place, mut path, indices) = (*place, path.clone(), indices.clone());
            let read = self.read_place(place, &path, &indices, line);
            path.push(PathStep::Field(0));
            value_place = Some(ExprKind::RefArg {
                place,
                path,
                indices,
            });
            read
        } else if matches!(self.ctx().ir.exprs[ids[0]].kind, ExprKind::Var(_)) {
            ids[0]
        } else {
            let slot = self.hidden_local("dyn", ty);
            stmts.push(self.ctx().ir.stmt(
                StmtKind::Store {
                    place: PlaceRef::Local(slot),
                    value: ids[0],
                },
                line,
            ));
            self.node(ExprKind::Var(PlaceRef::Local(slot)), line)
        };
        let table = self.node(
            ExprKind::Field {
                base: recv,
                field: 1,
            },
            line,
        );
        let index = self.node(ExprKind::Const(Value::Int(method as i64)), line);
        let callee = self.node(ExprKind::Index { base: table, index }, line);
        let value = value_place.unwrap_or(ExprKind::Field {
            base: recv,
            field: 0,
        });
        ids[0] = self.node(value, line);
        let call = ExprKind::CallValue { callee, args: ids };
        if stmts.is_empty() {
            return call;
        }
        let value = self.node(call, line);
        ExprKind::Block { stmts, value }
    }

    /// The expression that reads the place of a `&mut` argument.
    fn read_place(
        &mut self,
        place: PlaceRef,
        path: &[PathStep],
        indices: &[ExprId],
        line: u32,
    ) -> ExprId {
        let mut indices = indices.iter();
        let mut read = self.node(ExprKind::Var(place), line);
        for step in path {
            let base = read;
            let kind = match step {
                PathStep::Field(field) => ExprKind::Field {
                    base,
                    field: *field,
                },
                PathStep::Payload(index) => ExprKind::Payload {
                    base,
                    index: *index,
                },
                PathStep::Index | PathStep::Key => ExprKind::Index {
                    base,
                    index: *indices
                        .next()
                        .expect("one index for each step that takes one"),
                },
            };
            read = self.node(kind, line);
        }
        read
    }
}
