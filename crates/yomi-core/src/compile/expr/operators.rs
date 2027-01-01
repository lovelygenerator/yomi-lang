//! Compilation: operators of user and host types (`impl Add for Vec2`, `impl Mul<float> for Vec2`; operators that the
//! host registered). An operator is resolved statically from the types of its operands and becomes a call of the `fn` of
//! the `impl` (or of the host's query).

use crate::compile::decl::assoc_types::written_params;
use crate::compile::*;

/// An operator trait: its name, method and operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::compile) enum OpTrait {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Neg,
    Pos,
    Not,
}

impl OpTrait {
    pub(in crate::compile) const ALL: [OpTrait; 13] = [
        OpTrait::Add,
        OpTrait::Sub,
        OpTrait::Mul,
        OpTrait::Div,
        OpTrait::Rem,
        OpTrait::BitAnd,
        OpTrait::BitOr,
        OpTrait::BitXor,
        OpTrait::Shl,
        OpTrait::Shr,
        OpTrait::Neg,
        OpTrait::Pos,
        OpTrait::Not,
    ];

    /// Whether it is a unary operator (no right-hand side).
    pub(in crate::compile) fn is_unary(self) -> bool {
        matches!(self, OpTrait::Neg | OpTrait::Pos | OpTrait::Not)
    }

    pub(in crate::compile) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    pub(in crate::compile) fn name(self) -> &'static str {
        match self {
            OpTrait::Add => "Add",
            OpTrait::Sub => "Sub",
            OpTrait::Mul => "Mul",
            OpTrait::Div => "Div",
            OpTrait::Rem => "Rem",
            OpTrait::BitAnd => "BitAnd",
            OpTrait::BitOr => "BitOr",
            OpTrait::BitXor => "BitXor",
            OpTrait::Shl => "Shl",
            OpTrait::Shr => "Shr",
            OpTrait::Neg => "Neg",
            OpTrait::Pos => "Pos",
            OpTrait::Not => "Not",
        }
    }

    /// The method (`add`, …, `neg`; also the name of the operator in declaration files).
    pub(in crate::compile) fn method(self) -> &'static str {
        match self {
            OpTrait::Add => "add",
            OpTrait::Sub => "sub",
            OpTrait::Mul => "mul",
            OpTrait::Div => "div",
            OpTrait::Rem => "rem",
            OpTrait::BitAnd => "bitand",
            OpTrait::BitOr => "bitor",
            OpTrait::BitXor => "bitxor",
            OpTrait::Shl => "shl",
            OpTrait::Shr => "shr",
            OpTrait::Neg => "neg",
            OpTrait::Pos => "pos",
            OpTrait::Not => "not",
        }
    }

    pub(in crate::compile) fn of_binary(op: BinOp) -> Option<Self> {
        Some(match op {
            BinOp::Add => OpTrait::Add,
            BinOp::Sub => OpTrait::Sub,
            BinOp::Mul => OpTrait::Mul,
            BinOp::Div => OpTrait::Div,
            BinOp::Rem => OpTrait::Rem,
            BinOp::BitAnd => OpTrait::BitAnd,
            BinOp::BitOr => OpTrait::BitOr,
            BinOp::BitXor => OpTrait::BitXor,
            BinOp::Shl => OpTrait::Shl,
            BinOp::Shr => OpTrait::Shr,
            _ => return None,
        })
    }
}

/// Whether `name` is the name of an operator trait (a built-in name: no type or trait can be declared with it).
pub(in crate::compile) fn is_operator_trait(name: &str) -> bool {
    OpTrait::from_name(name).is_some()
}

/// `t` with the type parameters of its `impl` named by their order (the arguments of the type an `impl` is for are its own
/// parameters in order, so those of two `impl`s for one type correspond).
fn by_index(t: &Ty, params: &[TypeParam]) -> Ty {
    let named: Vec<Ty> = (0..params.len())
        .map(|i| Ty::Param(format!("#{i}").into()))
        .collect();
    let pairs: Vec<(&str, &Ty)> = params.iter().map(|p| &*p.name).zip(&named).collect();
    t.put_params(&pairs)
}

/// The key that the values of `ty` have as a right operand ([`crate::program::Program::op_entry`]). `None` for a type
/// parameter (any value).
fn operand_type_key(ty: &Ty) -> Option<String> {
    match ty {
        Ty::Tuple(ts) => crate::program::TUPLE_KEYS
            .get(ts.len().checked_sub(1)?)
            .map(|k| k.to_string()),
        Ty::Unit => Some("()".to_string()),
        _ => crate::compile::decl::traits::type_key(ty),
    }
}

/// Whether some right operand fits both `a` and `b`, or they are of one kind: an operator on a type parameter chooses the
/// implementation by the kind of the operand's value.
fn overlaps(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        _ if a == b => true,
        (Ty::Param(p), t) | (t, Ty::Param(p)) => !t.mentions_param(p),
        _ => operand_type_key(a) == operand_type_key(b),
    }
}

/// The result type of `op` on built-in types (`None` if they do not have it).
pub(in crate::compile) fn builtin_op_type(op: OpTrait, lhs: &Ty, rhs: Option<&Ty>) -> Option<Ty> {
    let num = matches!(lhs, Ty::Int | Ty::Float | Ty::Fixed);
    let same = rhs == Some(lhs);
    let ok = match op {
        OpTrait::Add => (num || *lhs == Ty::Str) && same,
        OpTrait::Sub | OpTrait::Mul | OpTrait::Div | OpTrait::Rem => num && same,
        OpTrait::BitAnd | OpTrait::BitOr | OpTrait::BitXor => {
            matches!(lhs, Ty::Int | Ty::Bool) && same
        }
        OpTrait::Shl | OpTrait::Shr => *lhs == Ty::Int && same,
        OpTrait::Neg | OpTrait::Pos => num && rhs.is_none(),
        OpTrait::Not => matches!(lhs, Ty::Int | Ty::Bool) && rhs.is_none(),
    };
    ok.then(|| lhs.clone())
}

/// What computes an operator.
#[derive(Debug, Clone)]
pub(in crate::compile) enum OpTarget {
    /// The `fn` of a script's `impl` (decided when the `impl`'s methods are checked).
    Fn(Option<u32>),
    /// The hidden name of a host's query.
    Native(String),
    /// Chosen at run time by the kinds of the operands (an operand whose type is a type parameter with an operator trait
    /// constraint).
    Dyn(OpTrait),
}

/// An operator implementation (a script's `impl` or a host's registration).
#[derive(Debug, Clone)]
pub(in crate::compile) struct OpImpl {
    pub(in crate::compile) op: OpTrait,
    /// The type of the left operand (`Self`; with the `impl`'s type parameters).
    pub(in crate::compile) lhs: Ty,
    /// The type of the right operand (`None` for `Neg`).
    pub(in crate::compile) rhs: Option<Ty>,
    pub(in crate::compile) out: Ty,
    pub(in crate::compile) type_params: Vec<TypeParam>,
    pub(in crate::compile) target: OpTarget,
    /// For a script's `impl`: its module and its index in the module's `impls`.
    pub(in crate::compile) decl: Option<(usize, usize)>,
}

/// A type parameter with an operator constraint given a type whose operator takes tables (see
/// [`Compiler::note_op_tables`]): the module and position, and the `fn` of the operator.
pub(in crate::compile) struct OpTableUse {
    at: (usize, Pos),
    f: u32,
    param: String,
    ty: Ty,
    constraint: Constraint,
}

impl Compiler<'_> {
    /// Adds the operators that the host registered.
    pub(in crate::compile) fn declare_host_operators(&mut self) {
        for o in self.registry.operators() {
            let op = OpTrait::ALL
                .into_iter()
                .find(|t| t.method() == o.op)
                .expect("登録できる演算子");
            self.op_impls.push(OpImpl {
                op,
                lhs: o.lhs.clone(),
                rhs: o.rhs.clone(),
                out: o.ret.clone(),
                type_params: Vec::new(),
                target: OpTarget::Native(o.native.clone()),
                decl: None,
            });
        }
    }

    /// Reads `impl Add<R> for T { type Output = O … }` (checked like other `impl`s; the method is attached later).
    pub(in crate::compile) fn declare_op_impl(&mut self, d: &ImplDecl, index: usize, op: OpTrait) {
        let target_text = crate::syntax::canon::ty(&d.target);
        let outer = self.enter_type_params(&d.type_params, true);
        let lhs = self.ty_from_name(&d.target);
        let own_params: Vec<Ty> = written_params(&self.type_params)
            .iter()
            .map(|p| Ty::Param(p.name.clone()))
            .collect();
        let resolve = |this: &mut Self, t: &TyName, lhs: &Ty| -> Option<Ty> {
            if t.name == "Self" && t.args.is_empty() {
                Some(lhs.clone())
            } else {
                this.ty_from_name(t)
            }
        };
        let (rhs, out) = match &lhs {
            Some(l) => {
                let rhs = match (&d.trait_arg, op) {
                    (Some(t), op) if op.is_unary() => {
                        self.arg_count_error(op.name(), 0, 1, t.pos);
                        None
                    }
                    (Some(t), _) => resolve(self, t, l).map(Some),
                    (None, op) if op.is_unary() => Some(None),
                    (None, _) => Some(Some(l.clone())),
                };
                for (n, t, _) in d.outputs.iter().filter(|(n, ..)| n != "Output") {
                    self.error(t.pos, DiagCode::UnexpectedToken, vec![("found", s(n))]);
                }
                let outputs: Vec<(&TyName, &Pos)> = d
                    .outputs
                    .iter()
                    .filter(|(n, ..)| n == "Output")
                    .map(|(_, t, p)| (t, p))
                    .collect();
                let out = match outputs.as_slice() {
                    [] => {
                        self.error(
                            d.pos,
                            DiagCode::MissingImplMethod,
                            vec![
                                ("trait", s(op.name())),
                                ("name", s("Output")),
                                ("type", s(&target_text)),
                            ],
                        );
                        None
                    }
                    [(t, _), rest @ ..] => {
                        for (_, p) in rest {
                            self.name_error(**p, DiagCode::DuplicateName, "Output");
                        }
                        resolve(self, t, l)
                    }
                };
                (rhs, out)
            }
            None => (None, None),
        };
        let type_params = core::mem::replace(&mut self.type_params, outer);
        let (Some(lhs), Some(rhs), Some(out)) = (lhs, rhs, out) else {
            return;
        };
        let invalid = |t: &Ty| {
            matches!(t, Ty::Fn(..) | Ty::Label(..) | Ty::Dyn(_)) || t.holds_handle(&self.types)
        };
        for t in rhs.iter().chain(core::iter::once(&out)) {
            if invalid(t) {
                self.error(
                    d.target.pos,
                    DiagCode::InvalidOperatorType,
                    vec![("type", s(&t.name()))],
                );
                return;
            }
        }
        // The `impl` of a type parameterized type lists its parameters as they are (`impl<A> Add for Pair<A>`)
        if let Ty::Struct(_, args) | Ty::Enum(_, args) = &lhs
            && !(args.is_empty() && type_params.is_empty())
            && **args != *own_params
        {
            self.error(
                d.target.pos,
                DiagCode::InvalidImplTarget,
                vec![("type", s(&target_text)), ("reason", s("type_args"))],
            );
            return;
        }
        let mine = |this: &Self, t: &Ty| {
            matches!(t, Ty::Struct(n, _) | Ty::Enum(n, _)
                if this.own_type(n))
        };
        let builtin = |t: &Ty| {
            matches!(
                t,
                Ty::Int | Ty::Float | Ty::Fixed | Ty::Bool | Ty::Char | Ty::Str | Ty::Identity
            )
        };
        // `Pos` of a built-in type (not a number) goes with the user type it makes (`impl Pos for str { type Output = Item }`)
        let numeric = matches!(lhs, Ty::Int | Ty::Float | Ty::Fixed);
        let placed = mine(self, &lhs)
            || (builtin(&lhs) && rhs.as_ref().is_some_and(|r| mine(self, r)))
            || (op == OpTrait::Pos && builtin(&lhs) && !numeric && mine(self, &out))
            || self.repl.is_some();
        if !placed {
            self.error(
                d.pos,
                DiagCode::OrphanImpl,
                vec![("trait", s(op.name())), ("type", s(&target_text))],
            );
            return;
        }
        let same = |o: &OpImpl| {
            o.op == op
                && crate::compile::decl::traits::type_key(&o.lhs)
                    == crate::compile::decl::traits::type_key(&lhs)
                && match (&o.rhs, &rhs) {
                    (Some(a), Some(b)) => {
                        overlaps(&by_index(a, &o.type_params), &by_index(b, &type_params))
                    }
                    (a, b) => a == b,
                }
        };
        if self.op_impls.iter().any(same) {
            self.error(
                d.pos,
                DiagCode::DuplicateImpl,
                vec![("trait", s(op.name())), ("type", s(&target_text))],
            );
            return;
        }
        self.op_impls.push(OpImpl {
            op,
            lhs,
            rhs,
            out,
            type_params,
            target: OpTarget::Fn(None),
            decl: Some((self.cur_mod, index)),
        });
    }

    /// Checks the methods of this module's operator `impl`s and records the `fn` each calls.
    pub(in crate::compile) fn check_op_impls(&mut self, ast: &Module, fn_base: usize) {
        for i in 0..self.op_impls.len() {
            let Some((m, index)) = self.op_impls[i].decl else {
                continue;
            };
            if m != self.cur_mod {
                continue;
            }
            let d = &ast.impls[index];
            let OpImpl {
                op, lhs, rhs, out, ..
            } = self.op_impls[i].clone();
            let target_text = crate::syntax::canon::ty(&d.target);
            let mut found = None;
            for meth in &d.methods {
                if meth.name != op.method() {
                    self.error(
                        meth.pos,
                        DiagCode::UnknownImplMethod,
                        vec![("trait", s(op.name())), ("name", s(&meth.name))],
                    );
                    continue;
                }
                if found.is_some() {
                    self.name_error(meth.pos, DiagCode::DuplicateName, &meth.name);
                    continue;
                }
                let Some(flat) = meth.body.map(|b| (fn_base + b) as u32) else {
                    continue;
                };
                if let Ty::Struct(n, _) | Ty::Enum(n, _) = &lhs {
                    self.trait_impl_self.insert(flat, n.to_string());
                }
                self.impl_targets.insert(flat, lhs.clone());
                let sig = &self.fn_sigs[flat as usize];
                let want: Vec<Option<Ty>> = core::iter::once(Some(lhs.clone()))
                    .chain(rhs.clone().map(Some))
                    .collect();
                let same_params = sig.params.len() == want.len()
                    && !sig.has_mut()
                    && sig
                        .params
                        .iter()
                        .zip(&want)
                        .all(|(a, b)| a.is_none() || a == b);
                let same_ret = match &sig.ret {
                    RetTy::Ty(t) => *t == out,
                    RetTy::Bad => true,
                    RetTy::None | RetTy::Never => false,
                };
                if !same_params || !same_ret {
                    self.name_error(meth.pos, DiagCode::ImplSignatureMismatch, &meth.name);
                }
                found = Some(flat);
            }
            match found {
                Some(f) => self.op_impls[i].target = OpTarget::Fn(Some(f)),
                None => self.error(
                    d.pos,
                    DiagCode::MissingImplMethod,
                    vec![
                        ("trait", s(op.name())),
                        ("name", s(op.method())),
                        ("type", s(&target_text)),
                    ],
                ),
            }
        }
    }

    /// The implementations of operators by the kinds of their operands, for operators on type parameters.
    pub(in crate::compile) fn op_dispatch(&mut self) -> crate::program::OpDispatch {
        let mut out = crate::program::OpDispatch::default();
        let impls: Vec<(OpTrait, Ty, Option<Ty>, OpTarget)> = self
            .op_impls
            .iter()
            .map(|o| (o.op, o.lhs.clone(), o.rhs.clone(), o.target.clone()))
            .collect();
        for (op, lhs, rhs, target) in impls {
            let Some(key) = crate::compile::decl::traits::type_key(&lhs) else {
                continue;
            };
            let entry = match target {
                OpTarget::Fn(Some(f)) => crate::program::OpEntry::Fn(f),
                OpTarget::Native(name) => crate::program::OpEntry::Native(self.native_index(&name)),
                OpTarget::Fn(None) | OpTarget::Dyn(_) => continue,
            };
            let rk = rhs.as_ref().and_then(operand_type_key);
            out.entry((op as u8, key)).or_default().push((rk, entry));
        }
        out
    }

    /// Whether `ty` meets the constraint `name<rhs, Output = output>` of an operator trait.
    pub(in crate::compile) fn op_meets(
        &self,
        ty: &Ty,
        name: &str,
        rhs: Option<&Ty>,
        output: &Ty,
    ) -> bool {
        let Some(op) = OpTrait::from_name(name) else {
            return false;
        };
        if let Some(out) = builtin_op_type(op, ty, rhs) {
            return out == *output;
        }
        self.find_op(op, ty, rhs)
            .is_some_and(|(out, _)| out == *output)
    }

    /// Notes that the type parameter `param` with the operator constraint `c` gets the type `ty` at `pos`, when the `fn` of
    /// its operator takes tables. An operator on a type parameter chooses the `fn` by the kinds of the operands and has no
    /// tables to pass, so the constraint is met only if the body does not use them (see `check_op_tables`).
    pub(in crate::compile) fn note_op_tables(
        &mut self,
        param: &str,
        ty: &Ty,
        c: &Constraint,
        pos: Pos,
    ) {
        let Constraint::Op { name, rhs, .. } = c else {
            return;
        };
        let op = OpTrait::from_name(name);
        let found = op.and_then(|op| self.find_op(op, ty, rhs.as_ref()));
        if let Some((_, OpTarget::Fn(Some(f)))) = found
            && self.dicts.contains_key(&f)
        {
            self.op_table_uses.push(OpTableUse {
                at: (self.cur_mod, pos),
                f,
                param: param.to_string(),
                ty: ty.clone(),
                constraint: c.clone(),
            });
        }
    }

    /// Reports the constraints of [`Self::note_op_tables`] that are not met, once every body is compiled.
    pub(in crate::compile) fn check_op_tables(&mut self) {
        for u in core::mem::take(&mut self.op_table_uses) {
            if self.uses_tables.contains(&u.f) {
                self.cur_mod = u.at.0;
                self.constraint_error(u.at.1, Some(&u.param), &u.ty, &u.constraint);
            }
        }
    }

    /// The operator constraint `op` of the type parameter `ty` whose right-hand side is `rhs`: its result.
    fn param_op(&self, op: OpTrait, ty: &Ty, rhs: Option<&Ty>) -> Option<Ty> {
        let Ty::Param(n) = ty else {
            return None;
        };
        let p = self.type_params.iter().find(|p| *p.name == n[..])?;
        p.constraints.iter().find_map(|c| match c {
            Constraint::Op {
                name,
                rhs: r,
                output,
            } if name == op.name() && r.as_ref() == rhs => Some(output.clone()),
            _ => None,
        })
    }

    /// The right-hand sides of the operator constraints `op` of the type parameter `ty`.
    fn param_op_rhs(&self, op: OpTrait, ty: &Ty) -> Vec<Ty> {
        let Ty::Param(n) = ty else {
            return Vec::new();
        };
        self.type_params
            .iter()
            .filter(|p| *p.name == n[..])
            .flat_map(|p| &p.constraints)
            .filter_map(|c| match c {
                Constraint::Op {
                    name, rhs: Some(r), ..
                } if name == op.name() => Some(r.clone()),
                _ => None,
            })
            .collect()
    }

    /// The result type and the implementation of `op` on operands of types `lhs` and `rhs` (`None` for `Neg`).
    pub(in crate::compile) fn find_op(
        &self,
        op: OpTrait,
        lhs: &Ty,
        rhs: Option<&Ty>,
    ) -> Option<(Ty, OpTarget)> {
        if let Some(out) = self.param_op(op, lhs, rhs) {
            return Some((out, OpTarget::Dyn(op)));
        }
        self.op_impls.iter().find_map(|o| {
            if o.op != op {
                return None;
            }
            let map = self.op_binding(o, lhs)?;
            let pairs: Vec<(&str, &Ty)> = map.iter().map(|(n, t)| (n.as_str(), t)).collect();
            let want = o.rhs.as_ref().map(|t| t.put_params(&pairs));
            if want.as_ref() != rhs {
                return None;
            }
            Some((o.out.put_params(&pairs), o.target.clone()))
        })
    }

    /// The types given to the type parameters of `o` when its left operand is `lhs` (`None` if `lhs` is not its type, or
    /// they do not meet the constraints).
    pub(in crate::compile) fn op_binding(&self, o: &OpImpl, lhs: &Ty) -> Option<Vec<(String, Ty)>> {
        let map: Vec<(String, Ty)> = match (&o.lhs, lhs) {
            (Ty::Struct(a, pa), Ty::Struct(b, pb)) | (Ty::Enum(a, pa), Ty::Enum(b, pb))
                if a == b && pa.len() == pb.len() =>
            {
                pa.iter()
                    .zip(pb.iter())
                    .filter_map(|(p, t)| match p {
                        Ty::Param(n) => Some((n.to_string(), t.clone())),
                        _ => None,
                    })
                    .collect()
            }
            (a, b) if a == b => Vec::new(),
            _ => return None,
        };
        let names: Vec<&str> = o.type_params.iter().map(|p| p.name.as_ref()).collect();
        let decided = map.iter();
        let decided = decided
            .map(|(n, t)| (crate::compile::decl::generic::fresh_name(n), t.clone()))
            .collect();
        let ok = o.type_params.iter().all(|p| {
            map.iter()
                .find(|(n, _)| **n == *p.name)
                .is_none_or(|(_, t)| {
                    p.constraints
                        .iter()
                        .all(|c| self.meets_put(t, c, &names, &decided))
                })
        });
        ok.then_some(map)
    }

    /// Whether some implementation of `op` takes `lhs` on the left or `rhs` on the right (otherwise the operation is checked
    /// as one of built-in types).
    pub(in crate::compile) fn has_op_for(&self, op: OpTrait, lhs: &Ty, rhs: &Ty) -> bool {
        if !self.param_op_rhs(op, lhs).is_empty() {
            return true;
        }
        self.op_impls.iter().any(|o| {
            o.op == op && (self.op_binding(o, lhs).is_some() || o.rhs.as_ref() == Some(rhs))
        })
    }

    /// The single implementation of `op` whose other operand fits (for typing a numeric literal on one side: `v * 2`).
    /// `left` tells which side is known. Returns the type the literal side should have.
    pub(in crate::compile) fn op_literal_side(
        &self,
        op: OpTrait,
        known: &Ty,
        left: bool,
        decimal: bool,
    ) -> Option<Ty> {
        let mut found: Vec<Ty> = Vec::new();
        if left {
            found.extend(
                self.param_op_rhs(op, known)
                    .into_iter()
                    .filter(|t| matches!(t, Ty::Int | Ty::Float | Ty::Fixed)),
            );
        }
        for o in self.op_impls.iter().filter(|o| o.op == op) {
            let side = if left {
                let Some(map) = self.op_binding(o, known) else {
                    continue;
                };
                let pairs: Vec<(&str, &Ty)> = map.iter().map(|(n, t)| (n.as_str(), t)).collect();
                o.rhs.as_ref().map(|t| t.put_params(&pairs))
            } else if o.rhs.as_ref() == Some(known) {
                Some(o.lhs.clone())
            } else {
                None
            };
            if let Some(t) = side
                && matches!(t, Ty::Int | Ty::Float | Ty::Fixed)
                && !found.contains(&t)
            {
                found.push(t);
            }
        }
        // a decimal literal cannot be an `int`
        if decimal {
            found.retain(|t| *t != Ty::Int);
        }
        (found.len() == 1).then(|| found.remove(0))
    }

    /// The tables that the `fn` `f` of an operator's `impl` takes for the type parameters of the `impl`, when its left
    /// operand is of the type `lhs`.
    fn op_tables(&mut self, f: u32, lhs: &Ty, pos: Pos) -> Vec<ExprId> {
        if !self.dicts.contains_key(&f) {
            return Vec::new();
        }
        let of = |o: &&OpImpl| matches!(o.target, OpTarget::Fn(Some(g)) if g == f);
        let map = self.op_impls.iter().find(of);
        let map = map
            .and_then(|o| self.op_binding(o, lhs))
            .unwrap_or_default();
        let fresh = crate::compile::decl::generic::fresh_name;
        let s = map.into_iter().map(|(n, t)| (fresh(&n), t)).collect();
        self.dict_args(f, &s, pos)
    }

    /// The call node of an operator implementation, whose left operand is of the type `lhs`.
    pub(in crate::compile) fn op_call(
        &mut self,
        target: OpTarget,
        (lhs, pos): (&Ty, Pos),
        mut args: Vec<ExprId>,
    ) -> ExprId {
        let line = pos.line;
        if let OpTarget::Fn(Some(f)) = target {
            args.extend(self.op_tables(f, lhs, pos));
        }
        match target {
            OpTarget::Fn(Some(f)) => self.node(ExprKind::CallFn { f, args }, line),
            OpTarget::Fn(None) => self.error_node(),
            OpTarget::Native(name) => {
                let native = self.native_index(&name);
                self.node(ExprKind::CallQuery { native, args }, line)
            }
            OpTarget::Dyn(op) => self.node(ExprKind::CallOp { op: op as u8, args }, line),
        }
    }

    /// Checks an `infix fn` (two parameters without defaults, a return type, a name that is not a contextual word) and
    /// records it.
    pub(in crate::compile) fn declare_infix(&mut self, f: &LabelDecl, flat: u32) {
        let ok = f.params.len() == 2
            && f.params.iter().all(|p| p.default.is_none())
            && f.ret.is_some()
            && f.yields.is_none()
            && !crate::syntax::keywords::is_contextual(&f.name);
        if !ok {
            self.name_error(f.pos, DiagCode::InvalidInfixFn, &f.name);
            return;
        }
        self.infix_fns.insert(flat);
    }

    /// `left name right`: resolved like `name(left, right)` (including names brought in by `use … ::*`), and the
    /// function found must be marked infix.
    pub(in crate::compile) fn infix_call(
        &mut self,
        name: &str,
        l: &Expr,
        r: &Expr,
        p: Pos,
    ) -> Typed {
        let args = [l.clone(), r.clone()];
        let marked = self.infix_marked(name, p);
        if marked == Ok(Some(true)) {
            return self.call(name, &args, p, None);
        }
        self.discard_exprs(&args);
        match marked {
            Ok(Some(_)) => self.name_error(p, DiagCode::NotInfix, name),
            Ok(None) => {
                if let Some(found) = crate::syntax::parser::foreign::logic(name) {
                    let args = crate::syntax::parser::foreign::args(found);
                    self.error(p, DiagCode::ForeignSyntax, args);
                } else if !self.md().poisoned.contains(name) {
                    self.name_error(p, DiagCode::UnknownFunction, name);
                }
            }
            Err(()) => {}
        }
        self.failed()
    }

    /// Whether `name` is something marked `infix` (`None`: nothing has that name). `Err` if it is ambiguous (reported).
    #[inline(never)]
    fn infix_marked(&mut self, name: &str, p: Pos) -> Result<Option<bool>, ()> {
        Ok(if let Some(&flat) = self.md().fn_map.get(name) {
            Some(self.infix_fns.contains(&flat))
        } else if self.lookup(name).is_none()
            && let Some(m) = self.omitted_fn(name)
        {
            if self.omitted_clash(&m, name, p) {
                return Err(());
            }
            // The module of the collected type, or the source of its package (`spec/host/03-packages.md` 3.1a).
            let module = match self.import_or_path(&m) {
                Some(i) => Some(i),
                None => self.pkg_modules.get(&m).copied(),
            };
            Some(match module {
                Some(i) if self.modules[i].fn_map.contains_key(name) => self.modules[i]
                    .fn_map
                    .get(name)
                    .is_some_and(|f| self.infix_fns.contains(f)),
                _ => self.registry.is_infix(&format!("{m}::{name}")),
            })
        } else if self.lookup(name).is_none()
            && let Some((pkg, cmd)) = self.glob_command(name, p)
        {
            // A command brought in by `use package::*` or `use package::name`. An empty name: ambiguous,
            // already reported.
            if pkg.is_empty() {
                return Err(());
            }
            Some(self.registry.is_infix(&format!("{pkg}::{cmd}")))
        } else if self.lookup(name).is_some()
            || Builtin::from_name(name).is_some()
            || self.registry.command_id(name).is_some()
        {
            Some(false)
        } else {
            None
        })
    }
}
