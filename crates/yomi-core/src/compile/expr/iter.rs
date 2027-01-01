//! Compilation: iterators (`Iter<T>`), the methods that make them and the methods they have.

use crate::base::ops::IterOp;
use crate::compile::*;
use crate::value::ITER_TYPE;

/// The methods of `Iter<T>`.
pub(in crate::compile) const ITER_METHODS: &[&str] = &[
    "map",
    "filter",
    "filter_map",
    "flat_map",
    "take",
    "skip",
    "take_while",
    "skip_while",
    "enumerate",
    "zip",
    "chain",
    "step_by",
    "rev",
    "collect",
    "count",
    "sum",
    "product",
    "min",
    "max",
    "min_by",
    "max_by",
    "min_by_key",
    "max_by_key",
    "reduce",
    "scan",
    "fold",
    "any",
    "all",
    "find",
    "position",
    "first",
    "last",
    "nth",
    "next",
];

/// `Iter<t>`.
pub(in crate::compile) fn iter_ty(t: Ty) -> Ty {
    Ty::Struct(ITER_TYPE.into(), vec![t].into())
}

/// The element type of `Iter<T>`.
pub(in crate::compile) fn iter_elem(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::Struct(n, args) if &n[..] == ITER_TYPE => args.first(),
        _ => None,
    }
}

/// Whether `name` is a method that makes or uses an iterator, for a receiver of type `ty`.
pub(in crate::compile) fn is_iter_method(ty: &Ty, name: &str) -> bool {
    match ty {
        Ty::List(_) | Ty::Map(..) => name == "iter",
        Ty::Struct(n, _) if &n[..] == crate::compile::decl::traits::RANGE => {
            // A range is a value, not an iterator: it has no `next()`, which would not advance it
            matches!(name, "iter" | "rev") || (ITER_METHODS.contains(&name) && name != "next")
        }
        _ => iter_elem(ty).is_some() && ITER_METHODS.contains(&name),
    }
}

impl Compiler<'_> {
    /// For a type that implements the built-in `Iterator` (a script's type, or a type parameter with the constraint):
    /// the slot of its `next` and the type of its elements (`Item`).
    pub(in crate::compile) fn user_iter(&self, ty: &Ty) -> Option<(u32, Ty)> {
        let iterator = crate::compile::decl::traits::ITERATOR;
        if self.hides_builtin_trait(iterator) {
            return None;
        }
        let t = self.trait_index(iterator)?;
        let has = match ty {
            Ty::Param(p) => self.type_params.iter().any(|tp| {
                *tp.name == **p
                    && tp
                        .constraints
                        .iter()
                        .any(|c| matches!(c, Constraint::Trait(n) if n == iterator))
            }),
            Ty::Dyn(d) => self.dyn_implements(d, iterator),
            _ => crate::compile::decl::traits::type_key(ty)
                .is_some_and(|k| self.impl_index.contains_key(&(t, k))),
        };
        if !has {
            return None;
        }
        let item = self.assoc_of(ty, t, "Item")?;
        Some((self.traits[t].methods[0].slot, item))
    }

    /// `Iter<Item>` of a value of the type `ty`, for which [`Self::user_iter`] gives `slot`.
    pub(in crate::compile) fn user_iter_node(
        &mut self,
        (ty, b): (&Ty, ExprId),
        slot: u32,
        pos: Pos,
    ) -> ExprId {
        let next = self
            .trait_index(crate::compile::decl::traits::ITERATOR)
            .and_then(|t| self.next_with_tables(ty, t, pos));
        let next = next
            .unwrap_or_else(|| self.node(ExprKind::Const(Value::Int(i64::from(slot))), pos.line));
        self.iter_node(IterOp::FromUser, vec![b, next], pos)
    }

    /// The `next` of `ty` for [`IterOp::FromUser`] when the VM cannot find it by the kind of the value alone, as it takes
    /// tables: its function value, or its place in the table of a `dyn` value.
    fn next_with_tables(&mut self, ty: &Ty, t: usize, pos: Pos) -> Option<ExprId> {
        match ty {
            Ty::Dyn(d) => {
                let at = Value::Int(self.table_index(d, (t, 0))? as i64);
                Some(self.node(ExprKind::Const(Value::tuple(vec![at])), pos.line))
            }
            _ if !self.passes_methods(t) => None,
            Ty::Param(p) => self.hidden_method(p, (t, 0), pos),
            _ => {
                self.impl_tables((t, 0), ty, pos)?;
                self.table_fns(ty, t, pos).into_iter().next()
            }
        }
    }

    pub(in crate::compile) fn iter_node(
        &mut self,
        op: IterOp,
        ids: Vec<ExprId>,
        pos: Pos,
    ) -> ExprId {
        let mut ids = ids.into_iter();
        let base = ids.next().expect("受け手");
        self.node(
            ExprKind::Method {
                method: Method::Iter(op),
                base,
                args: ids.collect(),
            },
            pos.line,
        )
    }

    /// A method that makes or uses an iterator (see [`is_iter_method`]). The receiver is compiled already.
    pub(in crate::compile) fn iter_method(
        &mut self,
        (bt, b): (&Ty, ExprId),
        name: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        let from = match (bt, name) {
            (Ty::List(t), "iter") => Some((IterOp::FromList, (**t).clone())),
            (Ty::Map(k, v), "iter") => Some((
                IterOp::FromMap,
                Ty::Tuple(vec![(**k).clone(), (**v).clone()].into()),
            )),
            (Ty::Struct(n, _), _) if &n[..] == crate::compile::decl::traits::RANGE => {
                let op = if name == "rev" {
                    IterOp::FromRangeRev
                } else {
                    IterOp::FromRange
                };
                Some((op, Ty::Int))
            }
            _ => None,
        };
        let (b, elem) = match from {
            Some((op, elem)) => {
                let id = self.iter_node(op, vec![b], pos);
                if matches!(name, "iter" | "rev") {
                    if !args.is_empty() {
                        self.discard_exprs(args);
                        self.arg_count_error(name, 0, args.len(), pos);
                    }
                    return (Some(iter_ty(elem)), id);
                }
                (id, elem)
            }
            None => (b, iter_elem(bt).expect("反復子").clone()),
        };
        self.iter_use(name, (b, elem), args, pos)
    }

    /// A method of `Iter<elem>`.
    fn iter_use(&mut self, name: &str, (b, elem): (ExprId, Ty), args: &[Expr], pos: Pos) -> Typed {
        let want = match name {
            "enumerate" | "rev" | "collect" | "count" | "sum" | "product" | "min" | "max"
            | "first" | "last" | "next" => 0,
            "fold" => 2,
            _ => 1,
        };
        if args.len() != want {
            self.discard_exprs(args);
            self.arg_count_error(name, want, args.len(), pos);
            return self.failed();
        }
        let one = core::slice::from_ref(&elem);
        let (op, ty, extra): (IterOp, Option<Ty>, Vec<ExprId>) = match name {
            "map" => {
                let (r, f) = self.fn_arg(&args[0], one, None);
                (IterOp::Map, r.map(iter_ty), vec![f])
            }
            "filter" | "take_while" | "skip_while" | "any" | "all" | "find" | "position" => {
                let (_, f) = self.fn_arg(&args[0], one, Some(&Ty::Bool));
                let (op, ty) = match name {
                    "filter" => (IterOp::Filter, iter_ty(elem.clone())),
                    "take_while" => (IterOp::TakeWhile, iter_ty(elem.clone())),
                    "skip_while" => (IterOp::SkipWhile, iter_ty(elem.clone())),
                    "any" => (IterOp::Any, Ty::Bool),
                    "all" => (IterOp::All, Ty::Bool),
                    "find" => (IterOp::Find, Ty::option(elem.clone())),
                    _ => (IterOp::Position, Ty::option(Ty::Int)),
                };
                (op, Some(ty), vec![f])
            }
            "filter_map" | "flat_map" => {
                let (r, f) = self.fn_arg(&args[0], one, None);
                let out = match (name, r) {
                    ("filter_map", Some(Ty::Option(u))) => {
                        Some(iter_ty(Shared::unwrap_or_clone(u)))
                    }
                    ("flat_map", Some(Ty::List(u))) => Some(iter_ty(Shared::unwrap_or_clone(u))),
                    ("flat_map", Some(t)) if iter_elem(&t).is_some() => Some(t),
                    (_, Some(r)) => {
                        let want = if name == "filter_map" {
                            "Option<_>"
                        } else {
                            "list<_> | Iter<_>"
                        };
                        self.type_mismatch(args[0].pos(), want, &r.name());
                        None
                    }
                    (_, None) => None,
                };
                let op = if name == "filter_map" {
                    IterOp::FilterMap
                } else {
                    IterOp::FlatMap
                };
                (op, out, vec![f])
            }
            "take" | "skip" | "step_by" | "nth" => {
                let (got, n) = self.expr_ir(&args[0], Some(&Ty::Int));
                self.expect_ty(&args[0], got, Ty::Int);
                let (op, ty) = match name {
                    "take" => (IterOp::Take, iter_ty(elem)),
                    "skip" => (IterOp::Skip, iter_ty(elem)),
                    "nth" => (IterOp::Nth, Ty::option(elem)),
                    _ => (IterOp::StepBy, iter_ty(elem)),
                };
                (op, Some(ty), vec![n])
            }
            "enumerate" => (
                IterOp::Enumerate,
                Some(iter_ty(Ty::Tuple(vec![Ty::Int, elem].into()))),
                Vec::new(),
            ),
            "zip" | "chain" => {
                let (got, mut other) = self.expr_ir(&args[0], None);
                let u = match &got {
                    Some(Ty::List(u)) => Some((**u).clone()),
                    Some(Ty::Struct(n, _)) if &n[..] == crate::compile::decl::traits::RANGE => {
                        other = self.iter_node(IterOp::FromRange, vec![other], pos);
                        Some(Ty::Int)
                    }
                    Some(t) if iter_elem(t).is_some() => iter_elem(t).cloned(),
                    Some(t) => {
                        self.type_mismatch(args[0].pos(), "list<_> | Range | Iter<_>", &t.name());
                        None
                    }
                    None => None,
                };
                let ty = match (name, u) {
                    ("zip", Some(u)) => Some(iter_ty(Ty::Tuple(vec![elem, u].into()))),
                    (_, Some(u)) if u == elem => Some(iter_ty(elem)),
                    (_, Some(u)) => {
                        let want = iter_ty(elem.clone()).name();
                        self.type_mismatch(args[0].pos(), &want, &iter_ty(u).name());
                        None
                    }
                    (_, None) => None,
                };
                let op = if name == "zip" {
                    IterOp::Zip
                } else {
                    IterOp::Chain
                };
                (op, ty, vec![other])
            }
            "collect" => {
                let hint = self
                    .call_hints
                    .iter()
                    .rev()
                    .find(|(q, _)| *q == pos)
                    .map(|(_, h)| h.clone());
                match (&hint, &elem) {
                    (Some(Ty::Map(..)), Ty::Tuple(kv)) if kv.len() == 2 => {
                        let (k, v) = (kv[0].clone(), kv[1].clone());
                        if !self.meets(&k, &Constraint::Key) {
                            self.error(pos, DiagCode::InvalidMapKey, vec![("type", s(&k.name()))]);
                        }
                        let ty = Ty::map(k, v);
                        (IterOp::CollectMap, Some(ty), Vec::new())
                    }
                    _ => (IterOp::CollectList, Some(Ty::list(elem)), Vec::new()),
                }
            }
            "count" => (IterOp::Count, Some(Ty::Int), Vec::new()),
            // `next()` of an iterator that is not a place (`xs.iter().next()`): nothing to advance
            "first" | "last" | "next" => {
                let op = if name != "last" {
                    IterOp::First
                } else {
                    IterOp::Last
                };
                (op, Some(Ty::option(elem)), Vec::new())
            }
            // The rest of the elements, collected and reversed
            "rev" => {
                let list = self.iter_node(IterOp::CollectList, vec![b], pos);
                let (_, reversed) = self.list_plain_method("reversed", (list, &elem), &[], pos);
                let id = self.iter_node(IterOp::FromList, vec![reversed], pos);
                return (Some(iter_ty(elem)), id);
            }
            // These go through every element, so they are the methods of the collected `list`
            "sum" | "product" | "min" | "max" => {
                let list = self.iter_node(IterOp::CollectList, vec![b], pos);
                return self.list_plain_method(name, (list, &elem), args, pos);
            }
            "min_by" | "max_by" | "min_by_key" | "max_by_key" => {
                let (r, f) = self.fn_arg(&args[0], one, None);
                if let Some(k) = &r
                    && !self.meets(k, &Constraint::Ord)
                {
                    self.constraint_error(args[0].pos(), None, k, &Constraint::Ord);
                }
                let op = if name.starts_with("min_by") {
                    IterOp::MinBy
                } else {
                    IterOp::MaxBy
                };
                (op, Some(Ty::option(elem)), vec![f])
            }
            "fold" => {
                let (acc, init) = self.expr_ir(&args[0], None);
                let Some(acc) = acc else {
                    self.discard_exprs(&args[1..]);
                    return self.failed();
                };
                let (_, f) = self.fn_arg(&args[1], &[acc.clone(), elem], Some(&acc));
                (IterOp::Fold, Some(acc), vec![init, f])
            }
            _ => unreachable!("is_iter_method で確かめた"),
        };
        let mut ids = vec![b];
        ids.extend(extra);
        let id = self.iter_node(op, ids, pos);
        (ty, id)
    }
}
