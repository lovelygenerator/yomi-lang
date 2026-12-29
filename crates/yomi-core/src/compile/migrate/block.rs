//! The `migrations` module: checking and compiling the statements of one `migrate N` block.

use super::*;

/// The variables a statement of a `migrate` block names, as found on each side (key and variable).
type Targets<'s> = (
    Option<(String, &'s SchemaVar)>,
    Option<(String, &'s SchemaVar)>,
);

/// The declarations of both sides of a block, without the version prefix, and the fitting of the old side to the new one
/// with the block's statements about types.
struct TypeSides {
    old: Vec<TypeDecl>,
    new: Vec<TypeDecl>,
}

impl BlockPlanner<'_, '_, '_> {
    /// Checks one `migrate N` block: its statements become operations, and type changes it does not handle are warned.
    pub(super) fn block(
        &mut self,
        block: &MigrateAst,
        (old, new): (&Side<'_>, &Side<'_>),
        new_frozen: bool,
    ) {
        let n = block.version as u32;
        let sides = self.type_sides(n, new_frozen);
        let mut types = TypeStatements::default();
        let mut converts: Vec<TypeConvert> = Vec::new();
        for (pos, stmt) in &block.stmts {
            if let MigrateStmt::ConvertType {
                old: o,
                new: t,
                lambda,
            } = stmt
            {
                self.convert_type(
                    *pos,
                    (o, t, lambda),
                    (old, new),
                    &sides,
                    (&mut types, &mut converts),
                    new_frozen,
                );
            }
        }
        let codes = self.rename_codes(block, (old, new));
        let mut members: BTreeSet<String> = BTreeSet::new();
        let mut var_stmts = Vec::new();
        for (pos, stmt) in &block.stmts {
            match stmt {
                MigrateStmt::ConvertType { .. } | MigrateStmt::RenameCode { .. } => {}
                MigrateStmt::Rename {
                    old: o,
                    old_field: Some(of),
                    new: t,
                    new_field,
                } => match new_field {
                    Some(nf) => self.rename_field(
                        (o, of),
                        (t, nf),
                        (old, new),
                        &sides,
                        &mut types,
                        &mut members,
                    ),
                    None => self.found.push(unknown_member(t, None, new, n)),
                },
                MigrateStmt::Drop {
                    old: o,
                    field: Some(f),
                } => self.drop_field((o, f), old, &sides, &mut types, &mut members),
                MigrateStmt::Rename {
                    old: o,
                    old_field: None,
                    new: t,
                    new_field,
                } if old.find(o).is_none() && variant_of(&sides.old, old, o).is_some() => {
                    if new_field.is_some() {
                        self.found
                            .push(unknown_member(t, new_field.as_ref(), new, n));
                    } else {
                        self.rename_variant(
                            *pos,
                            (o, t),
                            (old, new),
                            &sides,
                            &mut types,
                            &mut members,
                        );
                    }
                }
                _ => var_stmts.push((*pos, stmt)),
            }
        }
        let fitting = Fitting::new(&sides.old, &sides.new, &types, &|_| Some(String::new()));
        let mut ops: Vec<MigrateOp> = Vec::new();
        let mut handled_old: BTreeSet<String> = BTreeSet::new();
        let mut created: BTreeSet<String> = BTreeSet::new();
        for (pos, stmt) in var_stmts {
            let first = self.found.len();
            let (found_old, found_new) = self.check_stmt(
                stmt,
                pos,
                (old, new),
                n,
                (&mut handled_old, &mut created),
                &fitting,
            );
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
                    let Some(label) = self.compile_label(n, (old_ty, new_ty), lambda, pos) else {
                        continue;
                    };
                    ops.push(MigrateOp::Convert {
                        old: old_key,
                        new: new_key,
                        persistent,
                        old_ty: old.ty(old_ty).0,
                        new_ty: new.ty(new_ty).0,
                        label,
                        new_frozen,
                    });
                }
                _ => {}
            }
        }
        self.out.code.blocks.push(MigrateBlock {
            version: n,
            ops,
            types,
            converts,
            codes,
        });
        self.warn_unhandled(block, (old, new), &handled_old, &fitting);
    }

    /// The `rename fn`s and `rename label`s of a block. The old names are not checked: a frozen schema has no names of `fn`s
    /// and labels.
    fn rename_codes(
        &mut self,
        block: &MigrateAst,
        (old, new): (&Side<'_>, &Side<'_>),
    ) -> CodeRenames {
        let n = block.version as u32;
        let mut out = CodeRenames::default();
        for (_, stmt) in &block.stmts {
            let MigrateStmt::RenameCode {
                label,
                old: o,
                new: t,
            } = stmt
            else {
                continue;
            };
            let (Some(from), Some(to)) = (old.type_name(o), new.type_name(t)) else {
                let (r, side, version) = match old.type_name(o) {
                    None => (o, old, n - 1),
                    Some(_) => (t, new, n),
                };
                self.found.push(unknown_member(r, None, side, version));
                continue;
            };
            let list = if *label {
                &mut out.labels
            } else {
                &mut out.fns
            };
            let twice = if list.iter().any(|(x, _)| *x == from) {
                Some(o)
            } else {
                list.iter().any(|(_, x)| *x == to).then_some(t)
            };
            if let Some(r) = twice {
                self.found.push(name_error(
                    r.pos,
                    DiagCode::DuplicateMigrateTarget,
                    &written(r),
                ));
                continue;
            }
            self.new_codes.push(NewCode {
                label: *label,
                version: n,
                name: to.clone(),
                pos: t.pos,
            });
            list.push((from, to));
        }
        out
    }

    /// Checks that the name each `rename fn` and `rename label` ends up with is in the scripts.
    pub(super) fn check_new_codes(&mut self, names: &CodeNames) {
        self.out.code.blocks.sort_by_key(|b| b.version);
        for new in core::mem::take(&mut self.new_codes) {
            let renames = |b: &'_ MigrateBlock| {
                let c = if new.label {
                    &b.codes.labels
                } else {
                    &b.codes.fns
                };
                c.clone()
            };
            let later = self
                .out
                .code
                .blocks
                .iter()
                .filter(|b| b.version > new.version);
            let last = later.fold(new.name.clone(), |now, b| {
                renames(b)
                    .into_iter()
                    .find(|(o, _)| *o == now)
                    .map_or(now, |(_, n)| n)
            });
            // Reported at the statement that gives the last name
            if last != new.name {
                continue;
            }
            let (known, code) = if new.label {
                (&names.labels, DiagCode::UnknownLabel)
            } else {
                (&names.fns, DiagCode::UnknownFunction)
            };
            if !known.contains(&last) {
                let near = crate::diag::suggest::suggest(&last, known.iter().map(String::as_str));
                let args = super::super::model::name_args(&last, near);
                self.found.push(error(
                    MIGRATIONS_MODULE,
                    new.pos.line,
                    new.pos.col,
                    code,
                    args,
                ));
            }
        }
    }

    /// Compiles the expression of a `convert` or `convert type` into a hidden label and returns its number.
    fn compile_label(
        &mut self,
        n: u32,
        tys: (&TyName, &TyName),
        lambda: &Expr,
        pos: Pos,
    ) -> Option<usize> {
        let label = compile_convert(
            self.c,
            self.migrate_idx,
            &format!("$migrate.{n}.{}", self.label_no),
            tys,
            lambda,
            pos,
        )?;
        self.label_no += 1;
        let at = self.base_label + self.out.labels.len();
        self.out.labels.push(label);
        Some(at)
    }

    /// The declarations of the old side (version `n - 1`) and the new side, without the version prefix.
    fn type_sides(&self, n: u32, new_frozen: bool) -> TypeSides {
        let frozen = |k: u32| {
            self.out
                .code
                .schemas
                .get(&k)
                .map(|s| s.types.clone())
                .unwrap_or_default()
        };
        let new = if new_frozen {
            frozen(n)
        } else {
            self.c
                .types
                .iter()
                .filter(|t| {
                    !t.name
                        .split_once("::")
                        .is_some_and(|(v, _)| crate::syntax::expr::is_version_name(v))
                })
                .cloned()
                .collect()
        };
        TypeSides {
            old: frozen(n - 1),
            new,
        }
    }

    /// Checks a `convert type` and compiles its expression.
    fn convert_type(
        &mut self,
        pos: Pos,
        (o, t, lambda): (&TyName, &TyName, &Expr),
        (old, new): (&Side<'_>, &Side<'_>),
        sides: &TypeSides,
        (types, converts): (&mut TypeStatements, &mut Vec<TypeConvert>),
        new_frozen: bool,
    ) {
        let n = new.prefix.unwrap_or(old.prefix.unwrap_or(0) + 1);
        let (old_text, old_ok) = old.ty(o);
        let old_name = base_name(&old_text);
        let Some(decl) = crate::value::find_type(&sides.old, old_name).filter(|_| old_ok) else {
            self.found.push(unknown_type(o, n - 1));
            return;
        };
        let (new_text, new_ok) = new.ty(t);
        if !new_ok {
            self.found.push(unknown_type(t, n));
            return;
        }
        let name = ty_string(o);
        if !decl.params.is_empty() && o.args.is_empty() {
            self.found
                .push(name_error(pos, DiagCode::ConvertTypeNeedsArgs, &name));
            return;
        }
        if holds_itself(&sides.old, old_name) {
            self.found
                .push(name_error(pos, DiagCode::ConvertTypeRecursive, &name));
            return;
        }
        if converts.iter().any(|c| c.old == old_text) {
            self.found
                .push(name_error(pos, DiagCode::DuplicateMigrateTarget, &name));
            return;
        }
        let Some(label) = self.compile_label(n, (o, t), lambda, pos) else {
            return;
        };
        types
            .converted
            .push((old_name.to_string(), base_name(&new_text).to_string()));
        converts.push(TypeConvert {
            old: old_text.clone(),
            old_name: old_name.to_string(),
            label,
            new_frozen,
        });
    }

    /// Checks `rename T.a -> U.b`.
    fn rename_field(
        &mut self,
        (o, of): (&VarRef, &(String, Pos)),
        (t, nf): (&VarRef, &(String, Pos)),
        (old, new): (&Side<'_>, &Side<'_>),
        sides: &TypeSides,
        types: &mut TypeStatements,
        members: &mut BTreeSet<String>,
    ) {
        let n = new.prefix.unwrap_or(old.prefix.unwrap_or(0) + 1);
        let Some((old_name, old_ty)) = field_of(&sides.old, old, o, &of.0) else {
            self.found.push(unknown_member(o, Some(of), old, n - 1));
            return;
        };
        let Some((new_name, new_ty)) = field_of(&sides.new, new, t, &nf.0) else {
            self.found.push(unknown_member(t, Some(nf), new, n));
            return;
        };
        let pos = of.1;
        if !self.member_target(pos, (&old_name, &new_name), sides, types, o) {
            return;
        }
        if !members.insert(format!("{old_name}.{}", of.0)) {
            self.found.push(name_error(
                pos,
                DiagCode::DuplicateMigrateTarget,
                &member_text(o, Some(of)),
            ));
            return;
        }
        let check = Fitting::new(&sides.old, &sides.new, types, &|_| Some(String::new()));
        if !check.fits(&old_ty, &new_ty) {
            self.found.push(error(
                MIGRATIONS_MODULE,
                pos.line,
                pos.col,
                DiagCode::RenameTypeMismatch,
                vec![
                    ("name", DiagArg::Str(member_text(t, Some(nf)))),
                    ("expected", DiagArg::Str(old_ty.name())),
                    ("found", DiagArg::Str(new_ty.name())),
                ],
            ));
            return;
        }
        types
            .field_renames
            .push((old_name, of.0.clone(), nf.0.clone()));
    }

    /// Checks `drop T.a`: the new type's field of the same name needs a default value.
    fn drop_field(
        &mut self,
        (o, f): (&VarRef, &(String, Pos)),
        old: &Side<'_>,
        sides: &TypeSides,
        types: &mut TypeStatements,
        members: &mut BTreeSet<String>,
    ) {
        let n = old.prefix.unwrap_or(0);
        let Some((old_name, _)) = field_of(&sides.old, old, o, &f.0) else {
            self.found.push(unknown_member(o, Some(f), old, n));
            return;
        };
        let pos = f.1;
        let text = member_text(o, Some(f));
        if types.converted.iter().any(|(c, _)| *c == old_name) {
            self.found
                .push(name_error(pos, DiagCode::DuplicateMigrateTarget, &text));
            return;
        }
        if !members.insert(format!("{old_name}.{}", f.0)) {
            self.found
                .push(name_error(pos, DiagCode::DuplicateMigrateTarget, &text));
            return;
        }
        let target = sides
            .new
            .iter()
            .find(|d| *d.name == *old_name || d.aliases().contains(&old_name.as_str()));
        if let Some(d) = target
            && let TypeKind::Struct { fields } = &d.kind
            && fields.iter().any(|(x, _)| **x == *f.0)
            && d.field_default(&f.0).is_none()
        {
            self.found
                .push(name_error(pos, DiagCode::MissingFieldDefault, &text));
            return;
        }
        types.field_drops.push((old_name, f.0.clone()));
    }

    /// Checks `rename T::A -> U::B`: the arguments must be the same.
    fn rename_variant(
        &mut self,
        pos: Pos,
        (o, t): (&VarRef, &VarRef),
        (old, new): (&Side<'_>, &Side<'_>),
        sides: &TypeSides,
        types: &mut TypeStatements,
        members: &mut BTreeSet<String>,
    ) {
        let n = new.prefix.unwrap_or(old.prefix.unwrap_or(0) + 1);
        let Some((old_name, ov)) = variant_of(&sides.old, old, o) else {
            return;
        };
        let Some((new_name, nv)) = variant_of(&sides.new, new, t) else {
            self.found
                .push(unknown_name(MIGRATIONS_MODULE, t, new, n, t.pos));
            return;
        };
        if !self.member_target(pos, (&old_name, &new_name), sides, types, o) {
            return;
        }
        if !members.insert(format!("{old_name}::{}", ov.name)) {
            self.found.push(name_error(
                pos,
                DiagCode::DuplicateMigrateTarget,
                &written(o),
            ));
            return;
        }
        let check = Fitting::new(&sides.old, &sides.new, types, &|_| Some(String::new()));
        let same = ov.args.len() == nv.args.len()
            && ov.fields.is_some() == nv.fields.is_some()
            && ov.args.iter().zip(&nv.args).all(|(a, b)| check.fits(a, b));
        if !same {
            let args = |v: &VariantDecl| {
                let a: Vec<String> = v.args.iter().map(Ty::name).collect();
                format!("{}({})", v.name, a.join(", "))
            };
            self.found.push(error(
                MIGRATIONS_MODULE,
                pos.line,
                pos.col,
                DiagCode::RenameTypeMismatch,
                vec![
                    ("name", DiagArg::Str(written(t))),
                    ("expected", DiagArg::Str(args(&ov))),
                    ("found", DiagArg::Str(args(&nv))),
                ],
            ));
            return;
        }
        types
            .variant_renames
            .push((old_name, ov.name.to_string(), nv.name.to_string()));
    }

    /// Checks that the type of a field or variant statement is not converted and that the new type is where the old
    /// type's values go (the same name, or a name with the old one as an alias).
    fn member_target(
        &mut self,
        pos: Pos,
        (old_name, new_name): (&str, &str),
        sides: &TypeSides,
        types: &TypeStatements,
        o: &VarRef,
    ) -> bool {
        if types.converted.iter().any(|(c, _)| *c == *old_name) {
            self.found.push(name_error(
                pos,
                DiagCode::DuplicateMigrateTarget,
                &written(o),
            ));
            return false;
        }
        let goes = old_name == new_name
            || crate::value::find_type(&sides.new, new_name)
                .is_some_and(|d| d.aliases().contains(&old_name));
        if !goes {
            self.found.push(error(
                MIGRATIONS_MODULE,
                pos.line,
                pos.col,
                DiagCode::RenameTypeMismatch,
                vec![
                    ("name", DiagArg::Str(written(o))),
                    ("expected", DiagArg::Str(old_name.to_string())),
                    ("found", DiagArg::Str(new_name.to_string())),
                ],
            ));
        }
        goes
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
        fitting: &Fitting,
    ) -> Targets<'s> {
        let m = MIGRATIONS_MODULE;
        let found = &mut *self.found;
        let (old_ref, new_ref, old_ty, new_ty) = match stmt {
            MigrateStmt::Rename { old, new, .. } => (old, Some(new), None, None),
            MigrateStmt::Convert {
                old,
                old_ty,
                new,
                new_ty,
                ..
            } => (old, new.as_ref(), Some(old_ty), Some(new_ty)),
            MigrateStmt::Drop { old, .. } => (old, None, None, None),
            MigrateStmt::ConvertType { .. } | MigrateStmt::RenameCode { .. } => {
                return (None, None);
            }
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
                if !shapes.same(old_var.ty.as_ref(), new_var.ty.as_ref())
                    && !fits(fitting, (old_var, old.prefix), (new_var, new.prefix))
                {
                    found.push(error(
                        m,
                        pos.line,
                        pos.col,
                        DiagCode::RenameTypeMismatch,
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
        fitting: &Fitting,
    ) {
        for (key, old_var) in &old.model.vars {
            let Some(new_var) = new.model.vars.get(key) else {
                continue;
            };
            let shapes = Shapes {
                types: &self.c.types,
            };
            if !handled_old.contains(key)
                && !shapes.same(old_var.ty.as_ref(), new_var.ty.as_ref())
                && !fits(fitting, (old_var, old.prefix), (new_var, new.prefix))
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

/// Whether values of the old variable's type become values of the new variable's type, by the block's statements about
/// types and the changes that values are fitted to.
fn fits(
    fitting: &Fitting,
    (a, pa): (&SchemaVar, Option<u32>),
    (b, pb): (&SchemaVar, Option<u32>),
) -> bool {
    match (&a.ty, &b.ty) {
        (Some(x), Some(y)) => fitting.fits(&strip_version(x, pa), &strip_version(y, pb)),
        _ => false,
    }
}

/// The type with the version prefix `v{p}::` taken off its declared types' names.
fn strip_version(t: &Ty, p: Option<u32>) -> Ty {
    let Some(p) = p else {
        return t.clone();
    };
    let prefix = format!("v{p}::");
    let all = |ts: &[Ty]| -> crate::value::Shared<[Ty]> {
        ts.iter().map(|x| strip_version(x, Some(p))).collect()
    };
    let one = |x: &Ty| crate::value::Shared::new(strip_version(x, Some(p)));
    let name = |n: &crate::value::Shared<str>| -> crate::value::Shared<str> {
        n.strip_prefix(&prefix)
            .map_or_else(|| n.clone(), Into::into)
    };
    match t {
        Ty::List(x) => Ty::List(one(x)),
        Ty::Option(x) => Ty::Option(one(x)),
        Ty::Map(k, v) => Ty::Map(one(k), one(v)),
        Ty::Result(k, v) => Ty::Result(one(k), one(v)),
        Ty::Tuple(ts) => Ty::Tuple(all(ts)),
        Ty::Struct(n, ts) => Ty::Struct(name(n), all(ts)),
        Ty::Enum(n, ts) => Ty::Enum(name(n), all(ts)),
        Ty::Fn(ps, r) => Ty::Fn(all(ps), one(r)),
        Ty::Label(ps, r) => Ty::Label(all(ps), one(r)),
        Ty::MutRef(x) => Ty::MutRef(one(x)),
        other => other.clone(),
    }
}

/// The name of a type written as text, without its type arguments.
fn base_name(text: &str) -> &str {
    text.split('<').next().unwrap_or(text).trim()
}

/// The type `T` of `T.field` on a side (without the version), with the field's type.
fn field_of(decls: &[TypeDecl], side: &Side<'_>, r: &VarRef, field: &str) -> Option<(String, Ty)> {
    let name = side.type_name(r)?;
    let d = crate::value::find_type(decls, &name)?;
    let TypeKind::Struct { fields } = &d.kind else {
        return None;
    };
    let (_, t) = fields.iter().find(|(f, _)| **f == *field)?;
    Some((name, t.clone()))
}

/// The `enum` and its variant named by `T::A` on a side (without the version).
fn variant_of(decls: &[TypeDecl], side: &Side<'_>, r: &VarRef) -> Option<(String, VariantDecl)> {
    let (module, ty) = r.module.rsplit_once("::")?;
    let name = side.type_name(&VarRef {
        module: module.to_string(),
        name: ty.to_string(),
        ..r.clone()
    })?;
    let d = crate::value::find_type(decls, &name)?;
    let TypeKind::Enum { variants } = &d.kind else {
        return None;
    };
    let v = variants.iter().find(|v| *v.name == *r.name)?;
    Some((name, v.clone()))
}

/// Whether the declaration `name` holds itself, directly or through other declarations.
fn holds_itself(decls: &[TypeDecl], name: &str) -> bool {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut todo: Vec<String> = crate::value::find_type(decls, name)
        .map(|d| d.used_types().iter().map(|s| s.to_string()).collect())
        .unwrap_or_default();
    while let Some(t) = todo.pop() {
        if t == name {
            return true;
        }
        if seen.insert(t.clone())
            && let Some(d) = crate::value::find_type(decls, &t)
        {
            todo.extend(d.used_types().iter().map(|s| s.to_string()));
        }
    }
    false
}

fn name_error(pos: Pos, code: DiagCode, name: &str) -> Diagnostic {
    error(
        MIGRATIONS_MODULE,
        pos.line,
        pos.col,
        code,
        vec![("name", DiagArg::Str(name.to_string()))],
    )
}

/// `v2::game::Item.hp` as written.
fn member_text(r: &VarRef, field: Option<&(String, Pos)>) -> String {
    match field {
        Some((f, _)) => format!("{}.{f}", written(r)),
        None => written(r),
    }
}

/// A type, field or variant that is not in the schema of `version`.
fn unknown_member(
    r: &VarRef,
    field: Option<&(String, Pos)>,
    _side: &Side<'_>,
    version: u32,
) -> Diagnostic {
    let pos = field.map_or(r.pos, |(_, p)| *p);
    error(
        MIGRATIONS_MODULE,
        pos.line,
        pos.col,
        DiagCode::UnknownSchemaName,
        vec![
            ("name", DiagArg::Str(member_text(r, field))),
            ("version", DiagArg::Int(i64::from(version))),
        ],
    )
}

fn unknown_type(t: &TyName, version: u32) -> Diagnostic {
    error(
        MIGRATIONS_MODULE,
        t.pos.line,
        t.pos.col,
        DiagCode::UnknownSchemaName,
        vec![
            ("name", DiagArg::Str(ty_string(t))),
            ("version", DiagArg::Int(i64::from(version))),
        ],
    )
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
    let (got, callee) = c.lambda_expr(l, Some(core::slice::from_ref(&old_ty)), Some(&new_ty));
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
