//! Compilation: block arguments (`f(…) { … }`). A collecting block becomes a hidden `list` that its expression lines push
//! to; a function block becomes a lambda whose body is a value block.

use crate::compile::*;
use crate::syntax::ast::{
    BlockArg, ExprArm, IfCond, IfExpr, Lambda, LambdaParam, MatchExpr, ValueBlock,
};

/// The block argument of a call written as the expression `e`, or of the call `e` is reached from through `.`, `[ ]` and
/// `?` (where its stop points can be hoisted into statements).
pub(in crate::compile) fn head_block(mut e: &Expr) -> Option<&BlockArg> {
    loop {
        let args = match e {
            Expr::Call(_, a, _)
            | Expr::Method(_, _, a, _, _)
            | Expr::CallValue(_, a, _)
            | Expr::QueryCall(_, _, a, ..) => Some(a),
            Expr::Command(c) => Some(&c.args),
            _ => None,
        };
        if let Some(Expr::Block(b)) = args.and_then(|a| a.last()) {
            return Some(b);
        }
        e = match e {
            Expr::Field(x, ..) | Expr::Index(x, ..) | Expr::Try(x, ..) | Expr::Method(x, ..) => x,
            _ => return None,
        };
    }
}

/// Whether the statements contain a statement that can stop (or move away): such a block is hoisted so that no temporary
/// is in use at its stop points.
fn can_stop(body: &[Stmt]) -> bool {
    body.iter().any(|st| match st {
        Stmt::Choice { .. }
        | Stmt::Sugar(_)
        | Stmt::Jump { .. }
        | Stmt::End(_)
        | Stmt::Call(_)
        | Stmt::Command(_)
        | Stmt::Yield { .. } => true,
        Stmt::MethodCall(..) => false,
        Stmt::Let { init: e, .. } | Stmt::Assign { value: e, .. } | Stmt::Collect(e, _) => {
            matches!(e, Expr::Command(_) | Expr::LabelCall(_))
                || head_block(e).is_some_and(|b| can_stop(&b.body))
        }
        Stmt::If {
            arms, else_body, ..
        } => arms.iter().any(|(_, b)| can_stop(b)) || can_stop(else_body),
        Stmt::IfChain {
            body, else_body, ..
        } => can_stop(body) || can_stop(else_body),
        Stmt::While { body, .. } | Stmt::WhileLet { body, .. } | Stmt::For { body, .. } => {
            can_stop(body)
        }
        Stmt::Match { arms, .. } => arms.iter().any(|a| can_stop(&a.body)),
        Stmt::LetElse {
            init, else_body, ..
        } => matches!(init, Expr::Command(_) | Expr::LabelCall(_)) || can_stop(else_body),
        Stmt::LetStruct { init, .. } | Stmt::LetTuple { init, .. } => {
            matches!(init, Expr::Command(_) | Expr::LabelCall(_))
        }
        Stmt::ListMethod { .. } | Stmt::Break(_) | Stmt::Continue(_) | Stmt::Return { .. } => false,
    })
}

/// The items of a function block as a value block: the last item is an expression line, or an `if` with `else` or a
/// `match` whose every branch ends in such a value (read as an `if` / `match` expression).
fn value_block_of(body: &[Stmt], pos: Pos) -> Option<ValueBlock> {
    let (last, stmts) = body.split_last()?;
    let value = match last {
        Stmt::Collect(e, false) => e.clone(),
        other => value_stmt(other)?,
    };
    Some(ValueBlock {
        stmts: stmts.to_vec(),
        value,
        pos,
        src: Default::default(),
    })
}

/// An `if` / `match` statement as an expression, when every branch ends in a value.
fn value_stmt(st: &Stmt) -> Option<Expr> {
    match st {
        Stmt::IfChain {
            terms,
            body,
            else_body,
            pos,
        } if !else_body.is_empty() => Some(Expr::If(Box::new(IfExpr {
            cond: IfCond::Chain(terms.clone()),
            then: value_block_of(body, *pos)?,
            otherwise: value_block_of(else_body, *pos)?,
            pos: *pos,
        }))),
        Stmt::If {
            arms,
            else_body,
            pos,
        } if !else_body.is_empty() => {
            let mut otherwise = value_block_of(else_body, *pos)?;
            for (cond, body) in arms.iter().rev() {
                let then = value_block_of(body, cond.pos())?;
                let ie = IfExpr {
                    cond: IfCond::Expr(cond.clone()),
                    then,
                    otherwise,
                    pos: cond.pos(),
                };
                otherwise = ValueBlock {
                    stmts: Vec::new(),
                    value: Expr::If(Box::new(ie)),
                    pos: cond.pos(),
                    src: Default::default(),
                };
            }
            Some(otherwise.value)
        }
        Stmt::Match {
            scrutinee,
            arms,
            pos,
        } => {
            let arms = arms
                .iter()
                .map(|a| {
                    Some(ExprArm {
                        pattern: a.pattern.clone(),
                        guard: a.guard.clone(),
                        body: value_block_of(&a.body, a.pos)?,
                        pos: a.pos,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Expr::Match(Box::new(MatchExpr {
                scrutinee: scrutinee.clone(),
                arms,
                pos: *pos,
                src: Default::default(),
            })))
        }
        _ => None,
    }
}

impl Compiler<'_> {
    /// Compiles a statement whose expression is a call with a collecting block that can stop: the arguments are stored in
    /// hidden local variables and the block runs as statements, before the statement itself. Returns false (compiling
    /// nothing) for other statements.
    pub(in crate::compile) fn hoisted_stmt(&mut self, st: &Stmt, out: &mut Vec<StmtId>) -> bool {
        let head = match st {
            Stmt::Let { init: e, .. }
            | Stmt::LetStruct { init: e, .. }
            | Stmt::Assign { value: e, .. }
            | Stmt::Collect(e, false) => head_block(e),
            Stmt::Command(c) => match c.args.last() {
                Some(Expr::Block(b)) => Some(&**b),
                _ => None,
            },
            _ => None,
        };
        let Some(b) = head else {
            return false;
        };
        if self.restricted() || !can_stop(&b.body) {
            return false;
        }
        let saved_hoist = self.ctx().hoist.replace(b.pos);
        let saved_pre = std::mem::take(&mut self.ctx().pre);
        let mut tmp = Vec::new();
        self.stmt_in_place(st, &mut tmp);
        let pre = std::mem::replace(&mut self.ctx().pre, saved_pre);
        self.ctx().hoist = saved_hoist;
        out.extend(pre);
        out.extend(tmp);
        true
    }

    /// While hoisting the call whose arguments are `args`: stores the value of the `i`-th argument (not the block) in a
    /// hidden local variable and gives an expression that reads it, so that it is evaluated before the block. Otherwise
    /// returns `id` as is.
    pub(in crate::compile) fn hoist_arg(
        &mut self,
        args: &[Expr],
        i: usize,
        ty: Option<&Ty>,
        id: ExprId,
    ) -> ExprId {
        let hoisting = match (self.cur.as_ref().and_then(|c| c.hoist), args.last()) {
            (Some(at), Some(Expr::Block(b))) => b.pos == at && i + 1 < args.len(),
            _ => false,
        };
        if !hoisting {
            return id;
        }
        let line = args[i].pos().line;
        let slot = self.hidden_local("arg", ty.cloned().unwrap_or(Ty::Int));
        let st = self.ctx().ir.stmt(
            StmtKind::Store {
                place: PlaceRef::Local(slot),
                value: id,
            },
            line,
        );
        self.ctx().pre.push(st);
        self.node(ExprKind::Var(PlaceRef::Local(slot)), line)
    }

    /// A hidden local variable (`$blk<number>.<what>`; it cannot collide with script names).
    pub(in crate::compile) fn hidden_local(&mut self, what: &str, ty: Ty) -> u32 {
        let c = self.ctx();
        let n = c
            .locals
            .iter()
            .filter(|l| l.name.starts_with("$blk"))
            .count();
        c.locals.push(LocalInfo {
            name: format!("$blk{n}.{what}"),
            ty,
        });
        c.locals.len() as u32 - 1
    }

    /// A block argument in the place of a parameter of type `hint`.
    pub(in crate::compile) fn block_arg(&mut self, b: &BlockArg, hint: Option<&Ty>) -> Typed {
        match hint {
            Some(Ty::List(elem)) => self.collect_block(b, Some(elem)),
            Some(Ty::Fn(ps, r)) => self.fn_block(b, Some(ps), Some(r)),
            Some(other) => {
                let t = other.name();
                self.error(
                    b.pos,
                    DiagCode::BlockArgumentType,
                    vec![("name", s(&b.callee)), ("type", s(&t))],
                );
                self.failed()
            }
            None => {
                self.error(b.pos, DiagCode::CannotInferType, vec![]);
                self.failed()
            }
        }
    }

    /// The built-in `collect(items)`: gives `items` as is (with a block argument, collects values of any type).
    pub(in crate::compile) fn collect_call(
        &mut self,
        args: &[Expr],
        hint: Option<&Ty>,
        p: Pos,
    ) -> Typed {
        if args.len() != 1 || matches!(args[0], Expr::Named(..)) {
            self.discard_exprs(args);
            self.arg_count_error("collect", 1, args.len(), p);
            return self.failed();
        }
        let (t, id) = match (&args[0], hint) {
            (Expr::Block(b), Some(Ty::List(elem))) => self.collect_block(b, Some(elem)),
            (Expr::Block(b), _) => self.collect_block(b, None),
            (a, _) => self.expr_ir(a, hint),
        };
        match t {
            Some(Ty::List(_)) | None => (t, id),
            Some(other) => {
                self.type_mismatch(args[0].pos(), "list<_>", &other.name());
                self.failed()
            }
        }
    }

    /// A function block: a lambda whose body is the block as a value block.
    pub(in crate::compile) fn fn_block(
        &mut self,
        b: &BlockArg,
        params: Option<&[Ty]>,
        ret: Option<&Ty>,
    ) -> Typed {
        let mut body = b.clone();
        body.params.clear();
        body.value = true;
        let l = Lambda {
            params: b
                .params
                .iter()
                .map(|(name, pos)| LambdaParam {
                    name: name.clone(),
                    pos: *pos,
                    ty: None,
                    pat: None,
                })
                .collect(),
            body: Expr::Block(Box::new(body)),
            pos: b.pos,
        };
        self.lambda_expr(&l, params, ret)
    }

    /// The body of a function block: its items as a value block (the last item is the value).
    pub(in crate::compile) fn block_value(&mut self, b: &BlockArg, hint: Option<&Ty>) -> Typed {
        if let Some(Stmt::Collect(e, true)) = b.body.last() {
            self.expr(e);
            self.error(e.pos(), DiagCode::UnusedBlockValue, vec![]);
            return self.failed();
        }
        let Some(vb) = value_block_of(&b.body, b.pos) else {
            let at = match b.body.last() {
                Some(Stmt::Let { pos, .. }) => *pos,
                _ => b.pos,
            };
            self.error(at, DiagCode::ValueBlockWithoutValue, vec![]);
            return self.failed();
        };
        self.value_block(&vb, hint)
    }

    /// A collecting block: runs its items and gives the `list` of the values of its expression lines. `elem` is the element
    /// type (`None` while a type parameter is still open: decided by the first item).
    pub(in crate::compile) fn collect_block(&mut self, b: &BlockArg, elem: Option<&Ty>) -> Typed {
        if !b.params.is_empty() {
            self.name_error(b.pos, DiagCode::BlockParamsNotAllowed, &b.callee);
        }
        let hoisted = self.cur.as_ref().and_then(|c| c.hoist) == Some(b.pos);
        let line = b.pos.line;
        let slot = self.hidden_local("list", Ty::List(Box::new(elem.cloned().unwrap_or(Ty::Int))));
        let empty = self.node(ExprKind::List(Vec::new()), line);
        let mut stmts = Vec::new();
        self.push_stmt(
            &mut stmts,
            StmtKind::Store {
                place: PlaceRef::Local(slot),
                value: empty,
            },
            line,
        );
        let module = elem.and_then(|t| self.omit_module(t));
        self.block_modules
            .push((self.cur_mod, b.pos, module.clone()));
        self.omit.push(module);
        self.ctx().collect.push(Some(Collecting {
            slot,
            elem: elem.cloned(),
        }));
        if !hoisted {
            self.value_depth += 1;
            self.value_kinds.push(true);
        }
        let ids = self.block(&b.body);
        stmts.extend(ids);
        if !hoisted {
            self.value_depth -= 1;
            self.value_kinds.pop();
        }
        let done = self.ctx().collect.pop().flatten();
        self.omit.pop();
        let elem = done.and_then(|c| c.elem);
        let Some(elem) = elem else {
            self.error(b.pos, DiagCode::CannotInferType, vec![]);
            return self.failed();
        };
        let ty = Ty::List(Box::new(elem));
        self.ctx().locals[slot as usize].ty = ty.clone();
        let value = self.node(ExprKind::Var(PlaceRef::Local(slot)), line);
        if hoisted {
            self.ctx().pre.extend(stmts);
            return (Some(ty), value);
        }
        (Some(ty), self.node(ExprKind::Block { stmts, value }, line))
    }

    /// An expression line of a block argument: pushed to the innermost collecting block's `list`.
    pub(in crate::compile) fn collect_stmt(&mut self, e: &Expr, out: &mut Vec<StmtId>) {
        let target = self.ctx().collect.last().cloned().flatten();
        let Some(c) = target else {
            self.expr(e);
            self.error(e.pos(), DiagCode::UnusedBlockValue, vec![]);
            return;
        };
        let (got, id) = self.expr_ir(e, c.elem.as_ref());
        let want = match &c.elem {
            Some(w) => w.clone(),
            None => {
                let Some(g) = got.clone() else {
                    return;
                };
                if let Some(Some(top)) = self.ctx().collect.last_mut() {
                    top.elem = Some(g.clone());
                }
                g
            }
        };
        self.expect_ty(e, got, want.clone());
        let (_, id) = self.depth_checked((Some(want), id), 1);
        let kind = StmtKind::Mutate {
            place: PlaceRef::Local(c.slot),
            path: Vec::new(),
            indices: Vec::new(),
            operands: vec![id],
            action: Action::Push,
        };
        self.push_stmt(out, kind, e.pos().line);
    }

    /// A `..expr` line of a collecting block: collects every element, as `for x in expr { x }`.
    pub(in crate::compile) fn spread_stmt(&mut self, e: &Expr, out: &mut Vec<StmtId>) {
        let pos = e.pos();
        let each = Stmt::For {
            key: None,
            var: "$spread".to_string(),
            var_pos: pos,
            pat: None,
            iter: e.clone(),
            body: vec![Stmt::Collect(Expr::Name("$spread".to_string(), pos), false)],
            pos,
        };
        self.stmt(&each, out);
    }

    /// The script name of the module (or package) that declares `elem`, when its names can be written without `module.` in
    /// a collecting block (it is `use`d, and it is not this module).
    fn omit_module(&self, elem: &Ty) -> Option<String> {
        let (Ty::Struct(name, _) | Ty::Enum(name, _)) = elem else {
            return None;
        };
        let (real, _) = name.rsplit_once("::")?;
        if real == self.md().name {
            return None;
        }
        if let Some((script, _)) = self
            .md()
            .imports
            .iter()
            .find(|(_, i)| self.modules[**i].name == real)
        {
            return Some(script.clone());
        }
        self.md()
            .pkg_imports
            .contains(real)
            .then(|| real.to_string())
    }

    /// The module (script name) whose `fn` or query command `name` a call `name(…)` refers to without `module.` inside a
    /// collecting block.
    pub(in crate::compile) fn omitted_fn(&self, name: &str) -> Option<String> {
        let m = self.omit.last()?.as_ref()?;
        let found = match self.md().imports.get(m) {
            Some(&i) => self.modules[i].fn_map.contains_key(name),
            None => self
                .registry
                .find_command(&format!("{m}::{name}"))
                .is_some_and(|c| c.kind == CommandKind::Query),
        };
        found.then(|| m.clone())
    }

    /// The same for a `const` `name`.
    pub(in crate::compile) fn omitted_const(&mut self, name: &str) -> Option<String> {
        let m = self.omit.last()?.clone()?;
        let &i = self.md().imports.get(&m)?;
        self.const_get(i, name).is_some().then_some(m)
    }
}
