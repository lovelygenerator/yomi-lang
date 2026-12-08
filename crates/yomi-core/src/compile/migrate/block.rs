//! The `migrations` module: checking and compiling the statements of one `migrate N` block.

use super::*;

/// The variables a statement of a `migrate` block names, as found on each side (key and variable).
type Targets<'s> = (
    Option<(String, &'s SchemaVar)>,
    Option<(String, &'s SchemaVar)>,
);

impl BlockPlanner<'_, '_, '_> {
    /// Checks one `migrate N` block: its statements become operations, and type changes it does not handle are warned.
    pub(super) fn block(
        &mut self,
        block: &MigrateAst,
        (old, new): (&Side<'_>, &Side<'_>),
        new_frozen: bool,
    ) {
        let n = block.version as u32;
        let mut ops: Vec<MigrateOp> = Vec::new();
        let mut handled_old: BTreeSet<String> = BTreeSet::new();
        let mut created: BTreeSet<String> = BTreeSet::new();
        for (pos, stmt) in &block.stmts {
            let first = self.found.len();
            let (found_old, found_new) =
                self.check_stmt(stmt, *pos, (old, new), n, (&mut handled_old, &mut created));
            if self.found[first..]
                .iter()
                .any(|d| d.severity == Severity::Error)
            {
                continue;
            }
            let Some((old_key, old_var)) = found_old else {
                continue;
            };
            let persistent = old_var.persistent;
            let new_key = found_new.map(|(k, _)| k);
            match (stmt, new_key) {
                (MigrateStmt::Drop { .. }, _) => ops.push(MigrateOp::Drop {
                    old: old_key,
                    persistent,
                }),
                (MigrateStmt::Rename { .. }, Some(new_key)) => ops.push(MigrateOp::Rename {
                    old: old_key,
                    new: new_key,
                    persistent,
                }),
                (
                    MigrateStmt::Convert {
                        old_ty,
                        new_ty,
                        lambda,
                        ..
                    },
                    Some(new_key),
                ) => {
                    let Some(label) = compile_convert(
                        self.c,
                        self.migrate_idx,
                        &format!("$migrate.{n}.{}", self.label_no),
                        (old_ty, new_ty),
                        lambda,
                        *pos,
                    ) else {
                        continue;
                    };
                    self.label_no += 1;
                    ops.push(MigrateOp::Convert {
                        old: old_key,
                        new: new_key,
                        persistent,
                        old_ty: old.ty(old_ty).0,
                        new_ty: new.ty(new_ty).0,
                        label: self.base_label + self.out.labels.len(),
                        new_frozen,
                    });
                    self.out.labels.push(label);
                }
                _ => {}
            }
        }
        self.out.code.blocks.push(MigrateBlock { version: n, ops });
        self.warn_unhandled(block, (old, new), &handled_old);
    }

    /// Finds the variables a statement names on each side and reports what is wrong with them (unknown names, a name
    /// handled twice, written types that do not match, a `rename` between kinds or types that differ).
    fn check_stmt<'s>(
        &mut self,
        stmt: &MigrateStmt,
        pos: Pos,
        (old, new): (&Side<'s>, &Side<'s>),
        n: u32,
        (handled_old, created): (&mut BTreeSet<String>, &mut BTreeSet<String>),
    ) -> Targets<'s> {
        let m = MIGRATIONS_MODULE;
        let found = &mut *self.found;
        let (old_ref, new_ref, old_ty, new_ty) = match stmt {
            MigrateStmt::Rename { old, new } => (old, Some(new), None, None),
            MigrateStmt::Convert {
                old,
                old_ty,
                new,
                new_ty,
                ..
            } => (old, new.as_ref(), Some(old_ty), Some(new_ty)),
            MigrateStmt::Drop { old } => (old, None, None, None),
        };
        let found_old = old.find(old_ref);
        if found_old.is_none() {
            found.push(unknown_name(m, old_ref, old, n - 1, old_ref.pos));
        }
        // `convert` without a new name keeps the name
        let same_name;
        let new_ref = match (new_ref, stmt) {
            (Some(r), _) => Some(r),
            (None, MigrateStmt::Convert { old, .. }) => {
                same_name = VarRef {
                    version: new.prefix,
                    ..old.clone()
                };
                Some(&same_name)
            }
            (None, _) => None,
        };
        let found_new = new_ref.and_then(|r| {
            let f = new.find(r);
            if f.is_none() {
                found.push(unknown_name(m, r, new, n, r.pos));
            }
            f
        });
        let duplicate = |r: &VarRef| {
            error(
                m,
                r.pos.line,
                r.pos.col,
                DiagCode::DuplicateMigrateTarget,
                vec![("name", DiagArg::Str(written(r)))],
            )
        };
        if let Some((key, _)) = &found_old
            && !handled_old.insert(key.clone())
        {
            found.push(duplicate(old_ref));
        }
        if let (Some((key, _)), Some(r)) = (&found_new, new_ref)
            && !created.insert(key.clone())
        {
            found.push(duplicate(r));
        }
        if let (Some((_, old_var)), Some((_, new_var))) = (&found_old, &found_new) {
            if old_var.persistent != new_var.persistent {
                found.push(error(
                    m,
                    pos.line,
                    pos.col,
                    DiagCode::MigrateKindMismatch,
                    vec![("name", DiagArg::Str(written(old_ref)))],
                ));
            }
            if let MigrateStmt::Rename { new: new_r, .. } = stmt {
                let shapes = Shapes {
                    types: &self.c.types,
                };
                if !shapes.same(old_var.ty.as_ref(), new_var.ty.as_ref()) {
                    found.push(error(
                        m,
                        pos.line,
                        pos.col,
                        DiagCode::MigrateTypeMismatch,
                        vec![
                            ("name", DiagArg::Str(written(new_r))),
                            ("expected", DiagArg::Str(shapes.text(old_var.ty.as_ref()))),
                            ("found", DiagArg::Str(shapes.text(new_var.ty.as_ref()))),
                        ],
                    ));
                }
            }
        }
        if let (Some((_, v)), Some(t)) = (&found_old, old_ty) {
            self.type_check(pos, old_ref, v, t);
        }
        if let (Some((_, v)), Some(t), Some(r)) = (&found_new, new_ty, new_ref) {
            self.type_check(pos, r, v, t);
        }
        (found_old, found_new)
    }

    /// Compares a type written in a `convert` (resolved in the `migrations` module, where `vN::` names are the frozen
    /// versions and names without a prefix the current scripts) with the schema's type of the variable.
    fn type_check(&mut self, pos: Pos, r: &VarRef, var: &SchemaVar, written_ty: &TyName) {
        let c = &mut *self.c;
        c.cur_mod = self.migrate_idx;
        c.unit = None;
        let got = c.ty_from_name(written_ty);
        if got.is_some() && got != var.ty {
            self.found.push(error(
                MIGRATIONS_MODULE,
                pos.line,
                pos.col,
                DiagCode::MigrateTypeMismatch,
                vec![
                    ("name", DiagArg::Str(written(r))),
                    ("expected", DiagArg::Str(ty_text(var.ty.as_ref()))),
                    ("found", DiagArg::Str(ty_text(got.as_ref()))),
                ],
            ));
        }
    }

    /// Warns about variables whose type changed between the sides and that the block does not handle.
    fn warn_unhandled(
        &mut self,
        block: &MigrateAst,
        (old, new): (&Side<'_>, &Side<'_>),
        handled_old: &BTreeSet<String>,
    ) {
        for (key, old_var) in &old.model.vars {
            let Some(new_var) = new.model.vars.get(key) else {
                continue;
            };
            let shapes = Shapes {
                types: &self.c.types,
            };
            if !handled_old.contains(key) && !shapes.same(old_var.ty.as_ref(), new_var.ty.as_ref())
            {
                let mut d = error(
                    MIGRATIONS_MODULE,
                    block.pos.line,
                    block.pos.col,
                    DiagCode::UnhandledTypeChange,
                    vec![
                        ("name", DiagArg::Str(key.clone())),
                        ("version", DiagArg::Int(i64::from(block.version as u32))),
                    ],
                );
                d.severity = Severity::Warning;
                self.found.push(d);
            }
        }
    }
}

/// Compiles the lambda of a `convert` into a hidden label. The label's parameter 0 is the old value; running it leaves the new
/// value on the stack. `None` if the types or the expression have errors (diagnostics were emitted).
fn compile_convert(
    c: &mut Compiler<'_>,
    module: usize,
    name: &str,
    (old_ast, new_ast): (&TyName, &TyName),
    lambda: &Expr,
    pos: Pos,
) -> Option<LabelCode> {
    c.cur_mod = module;
    c.unit = None;
    let (old_ty, new_ty) = (c.ty_from_name(old_ast), c.ty_from_name(new_ast));
    let (old_ty, new_ty) = (old_ty?, new_ty?);
    let Expr::Lambda(l) = lambda else {
        return None;
    };
    let errors_before = c
        .diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    c.cur = Some(LabelCtx::new(name.to_string(), RetTy::None, false));
    let ctx = c.ctx();
    ctx.locals.push(LocalInfo {
        name: "$arg".to_string(),
        ty: old_ty.clone(),
    });
    ctx.scopes[0].insert("$arg".to_string(), (0, Some(old_ty.clone())));
    c.migrate_expr = true;
    let (got, callee) = c.lambda_expr(l, Some(std::slice::from_ref(&old_ty)), Some(&new_ty));
    c.migrate_expr = false;
    let line = l.pos.line;
    let arg = c.node(ExprKind::Var(PlaceRef::Local(0)), line);
    let call = c.node(
        ExprKind::CallValue {
            callee,
            args: vec![arg],
        },
        line,
    );
    let ctx = c.cur.take().expect("ラベルの途中");
    let errors_after = c
        .diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    if got.is_none() || errors_after > errors_before {
        return None;
    }
    Some(c.expr_label(ctx, call, name.to_string(), pos, 1))
}
