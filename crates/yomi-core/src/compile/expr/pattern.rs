//! Compilation: `match`, `let … else` and patterns (types, bindings, exhaustiveness and unreachable arms).

use crate::compile::expr::exhaust::{Ctor, Sp, missing, useful};
use crate::compile::*;
use crate::syntax::ast::FieldPat;

/// Where the names a pattern binds go.
pub(in crate::compile) struct Binder {
    /// For the 2nd and later alternatives of `|`: the names (with slots and types) the first one bound.
    reuse: Option<Vec<(String, u32, Option<Ty>)>>,
    /// The names bound so far: name, slot, type.
    pub(in crate::compile) bound: Vec<(String, u32, Option<Ty>)>,
}

impl Binder {
    pub(in crate::compile) fn new() -> Self {
        Self {
            reuse: None,
            bound: Vec::new(),
        }
    }
}

/// A checked arm: the pattern for the backend, its shape, and whether it has a condition.
pub(in crate::compile) struct Lowered {
    pub(in crate::compile) pat: Pat,
    pub(in crate::compile) sp: Sp,
}

impl Compiler<'_> {
    /// The `match` statement. Tests the arms from top to bottom, binds the names of the matching arm, and runs its body.
    pub(in crate::compile) fn match_stmt(
        &mut self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let (sty, sid) = self.expr(scrutinee);
        let mut rows: Vec<Vec<Sp>> = Vec::new();
        let mut ir_arms = Vec::new();
        for arm in arms {
            self.ctx().scopes.push(HashMap::new());
            let mut b = Binder::new();
            let low = self.lower_pattern(&arm.pattern, sty.as_ref(), true, &mut b);
            // The `_` arm that `if let` adds at its own position is not written by the user, so it is not reported
            let added = matches!(arm.pattern, Pattern::Wild(p) if p == pos);
            if !added {
                self.check_reachable(&arm.pattern, &low.sp, &rows, sty.as_ref());
            }
            let guard = arm.guard.as_ref().map(|g| self.guard(g));
            if arm.guard.is_none() {
                rows.push(vec![low.sp]);
            }
            let body = self.block(&arm.body);
            self.ctx().scopes.pop();
            ir_arms.push(IrArm {
                pat: low.pat,
                guard,
                body,
                line: arm.pos.line,
            });
        }
        self.push_stmt(
            out,
            StmtKind::Match {
                scrutinee: sid,
                arms: ir_arms,
            },
            pos.line,
        );
        self.check_exhaustive(&rows, sty.as_ref(), pos);
    }

    /// The condition of an arm (`pattern if cond`).
    pub(in crate::compile) fn guard(&mut self, g: &Expr) -> ExprId {
        let (t, id) = self.expr(g);
        if let Some(t) = t
            && t != Ty::Bool
        {
            self.error(
                g.pos(),
                DiagCode::ConditionNotBool,
                vec![("found", s(&t.name()))],
            );
        }
        id
    }

    /// Reports an arm (or an alternative of it) that the arms before it already cover.
    pub(in crate::compile) fn check_reachable(
        &mut self,
        pat: &Pattern,
        sp: &Sp,
        rows: &[Vec<Sp>],
        ty: Option<&Ty>,
    ) {
        let Some(ty) = ty else {
            return;
        };
        let tys = std::slice::from_ref(ty);
        if !useful(rows, std::slice::from_ref(sp), tys, &self.types) {
            self.warn(pat.pos(), DiagCode::UnreachablePattern, vec![]);
            return;
        }
        if let (Pattern::Or(alts, _), Sp::Or(sps)) = (pat, sp) {
            let mut seen: Vec<Vec<Sp>> = rows.to_vec();
            for (a, s) in alts.iter().zip(sps) {
                if !useful(&seen, std::slice::from_ref(s), tys, &self.types) {
                    self.warn(a.pos(), DiagCode::UnreachablePattern, vec![]);
                }
                seen.push(vec![s.clone()]);
            }
        }
    }

    /// `non_exhaustive_match` when the rows (arms without conditions) do not cover every value of the type.
    pub(in crate::compile) fn check_exhaustive(
        &mut self,
        rows: &[Vec<Sp>],
        ty: Option<&Ty>,
        pos: Pos,
    ) {
        let Some(t) = ty else {
            return;
        };
        let missing = missing(rows, t, &self.types);
        if !missing.is_empty() {
            self.error(
                pos,
                DiagCode::NonExhaustiveMatch,
                vec![("missing", DiagArg::List(missing))],
            );
        }
    }

    /// `let pattern = expr else { ... }`. The bindings go to the enclosing scope; the `else` block cannot see them and must
    /// not complete.
    pub(in crate::compile) fn let_else_stmt(
        &mut self,
        pattern: &Pattern,
        init: &Expr,
        else_body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let (sty, sid) = self.rhs(init, None);
        self.ctx().scopes.push(HashMap::new());
        let mut b = Binder::new();
        let low = self.lower_pattern(pattern, sty.as_ref(), true, &mut b);
        let names = self.ctx().scopes.pop().unwrap_or_default();
        let else_ir = self.block(else_body);
        if crate::compile::stmt::shape::completes(else_body) {
            self.error(pos, DiagCode::LetElseNotDiverging, vec![]);
        }
        if let Some(scope) = self.ctx().scopes.last_mut() {
            scope.extend(names);
        }
        let matched = IrArm {
            pat: low.pat,
            guard: None,
            body: self.block(&[]),
            line: pos.line,
        };
        let otherwise = IrArm {
            pat: Pat::Wild,
            guard: None,
            body: else_ir,
            line: pos.line,
        };
        self.push_stmt(
            out,
            StmtKind::Match {
                scrutinee: sid,
                arms: vec![matched, otherwise],
            },
            pos.line,
        );
    }

    /// `let (a, b) [: type] = expr`: the pattern always matches, so it is a `match` with one arm whose names stay in scope.
    pub(in crate::compile) fn let_tuple_stmt(
        &mut self,
        pattern: &Pattern,
        ty: Option<&TyName>,
        init: &Expr,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let declared = ty.and_then(|t| self.ty_from_name(t));
        let (found, sid) = self.rhs(init, declared.as_ref());
        let sty = match (declared, found) {
            (Some(d), Some(f)) => {
                if d != f {
                    self.expect_ty(init, Some(f), d.clone());
                }
                Some(d)
            }
            (d, f) => d.or(f),
        };
        let mut b = Binder::new();
        let low = self.lower_pattern(pattern, sty.as_ref(), true, &mut b);
        let arm = IrArm {
            pat: low.pat,
            guard: None,
            body: self.block(&[]),
            line: pos.line,
        };
        self.push_stmt(
            out,
            StmtKind::Match {
                scrutinee: sid,
                arms: vec![arm],
            },
            pos.line,
        );
    }

    /// Checks a pattern against type `ty` (`None` when unknown), declares the names it binds in the current scope, and
    /// makes the pattern for the backend and its shape. `top` is the pattern of the subject itself.
    pub(in crate::compile) fn lower_pattern(
        &mut self,
        p: &Pattern,
        ty: Option<&Ty>,
        top: bool,
        b: &mut Binder,
    ) -> Lowered {
        let line = p.pos().line;
        let lowered = |pat, sp| Lowered { pat, sp };
        // A pattern with an error neither matches nor covers anything (so later arms are not reported)
        let any = || Lowered {
            pat: Pat::Wild,
            sp: Sp::Lit(String::new()),
        };
        match p {
            Pattern::Wild(_) => lowered(Pat::Wild, Sp::Any),
            Pattern::Int(n, _, _) => {
                if !self.pattern_type(p, ty, "int", |t| *t == Ty::Int) {
                    return any();
                }
                lowered(Pat::Lit(Value::Int(*n), line), Sp::Lit(format!("i{n}")))
            }
            Pattern::Str(t, _) => {
                if !self.pattern_type(p, ty, "str", |t| *t == Ty::Str) {
                    return any();
                }
                lowered(
                    Pat::Lit(Value::Str(t.clone().into()), line),
                    Sp::Lit(format!("s{t}")),
                )
            }
            Pattern::Bool(v, _) => {
                if !self.pattern_type(p, ty, "bool", |t| *t == Ty::Bool) {
                    return any();
                }
                lowered(
                    Pat::Lit(Value::Bool(*v), line),
                    Sp::Ctor(Ctor::Bool(*v), Vec::new()),
                )
            }
            Pattern::None(_) => {
                if !self.pattern_type(p, ty, "Option<_>", |t| matches!(t, Ty::Option(_))) {
                    return any();
                }
                lowered(Pat::None(line), Sp::Ctor(Ctor::None, Vec::new()))
            }
            Pattern::Some(inner, _) => {
                let ok = self.pattern_type(p, ty, "Option<_>", |t| matches!(t, Ty::Option(_)));
                let inner_ty = match ty {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                let sub = self.lower_pattern(inner, inner_ty.as_ref(), false, b);
                if !ok {
                    return any();
                }
                lowered(
                    Pat::Some(Box::new(sub.pat), line),
                    Sp::Ctor(Ctor::Some, vec![sub.sp]),
                )
            }
            Pattern::Name(name, pos) => {
                if let Some(t @ Ty::Enum(..)) = ty {
                    let m = self.cur_mod;
                    self.variant_hints.push((m, *pos, t.name()));
                }
                if let Some((decl, vi)) = self.enum_variant(ty, name) {
                    let arity = enum_variants(&decl)[vi].args.len();
                    if arity != 0 {
                        self.arg_count_error(&format!("{}::{name}", decl.name), arity, 0, *pos);
                        return any();
                    }
                    return lowered(
                        Pat::Variant(name.clone(), Vec::new(), line),
                        Sp::Ctor(Ctor::Variant(vi), Vec::new()),
                    );
                }
                if top && let Some(Ty::Enum(n, _)) = ty {
                    self.unknown_variant_error(n, name, *pos);
                    return any();
                }
                self.bind(b, name, *pos, ty.cloned())
            }
            Pattern::Bind(name, pos) => self.bind(b, name, *pos, ty.cloned()),
            Pattern::Type { name, ty: tn, pos } => {
                let shown = crate::syntax::canon::ty(tn);
                // A type with type parameters (written without them) cannot be told apart at run time
                let quiet = match tn.name.rsplit_once("::") {
                    None => self.md().type_map.get(&tn.name).copied(),
                    Some((m, n)) => self
                        .peek_module(m)
                        .and_then(|i| self.modules[i].type_map.get(n).copied()),
                };
                if quiet.is_some_and(|i| !self.types[i as usize].params.is_empty()) {
                    self.error(*pos, DiagCode::DynPatternType, vec![("type", s(&shown))]);
                    return any();
                }
                let target = self.ty_from_name(tn);
                let Some(target) = target else {
                    return any();
                };
                let ok = match (ty, top) {
                    (Some(Ty::Dyn(t)), true) => {
                        let generic = matches!(&target, Ty::Struct(n, _) | Ty::Enum(n, _)
                            if find_type(&self.types, n).is_some_and(|d| !d.params.is_empty()));
                        !generic && self.implements(&target, t)
                    }
                    _ => false,
                };
                let key = crate::compile::decl::traits::type_key(&target);
                let (true, Some(key)) = (ok, key) else {
                    self.error(*pos, DiagCode::DynPatternType, vec![("type", s(&shown))]);
                    return any();
                };
                let inner = match name {
                    Some(n) => self.bind(b, n, *pos, Some(target)).pat,
                    None => Pat::Wild,
                };
                lowered(
                    Pat::Kind(key.clone(), Box::new(inner), line),
                    Sp::Lit(format!("k{key}")),
                )
            }
            Pattern::Variant { name, args, pos } => self.lower_variant(p, name, args, *pos, ty, b),
            Pattern::Struct {
                ty: tref,
                fields,
                pos,
            } => self.lower_struct(p, tref.as_ref(), fields, *pos, ty, b),
            Pattern::Tuple(elems, pos) => self.lower_tuple(elems, *pos, ty, b),
            Pattern::Or(alts, _) => {
                let mut pats = Vec::new();
                let mut sps = Vec::new();
                let outer_reuse = b.reuse.take();
                let start = b.bound.len();
                for (i, a) in alts.iter().enumerate() {
                    if i == 0 {
                        b.reuse = outer_reuse.clone();
                    } else {
                        // The later alternatives bind the names of the first one
                        let first: Vec<_> = b.bound[start..].to_vec();
                        b.bound.truncate(start);
                        b.reuse = Some(match &outer_reuse {
                            Some(r) => r.iter().cloned().chain(first.iter().cloned()).collect(),
                            None => first.clone(),
                        });
                        let low = self.lower_pattern(a, ty, top, b);
                        for (n, _, _) in &first {
                            if !b.bound[start..].iter().any(|(m, _, _)| m == n) {
                                self.name_error(a.pos(), DiagCode::OrPatternBindings, n);
                            }
                        }
                        b.bound.truncate(start);
                        b.bound.extend(first);
                        pats.push(low.pat);
                        sps.push(low.sp);
                        continue;
                    }
                    let low = self.lower_pattern(a, ty, top, b);
                    pats.push(low.pat);
                    sps.push(low.sp);
                }
                b.reuse = outer_reuse;
                lowered(Pat::Or(pats, line), Sp::Or(sps))
            }
        }
    }

    /// Whether the type of the position allows the pattern (`type_mismatch` if not; an unknown type allows it).
    fn pattern_type(
        &mut self,
        p: &Pattern,
        ty: Option<&Ty>,
        found: &str,
        ok: impl Fn(&Ty) -> bool,
    ) -> bool {
        match ty {
            None => true,
            Some(t) if ok(t) => true,
            Some(t) => {
                self.type_mismatch(p.pos(), &t.name(), found);
                false
            }
        }
    }

    /// Binds a name (in the 2nd and later alternatives of `|`, the slot of the first one).
    fn bind(&mut self, b: &mut Binder, name: &str, pos: Pos, ty: Option<Ty>) -> Lowered {
        let slot = match &b.reuse {
            Some(prev) => match prev.iter().find(|(n, _, _)| n == name) {
                Some((_, slot, pty)) => {
                    if pty.is_some() && ty.is_some() && *pty != ty {
                        self.name_error(pos, DiagCode::OrPatternBindings, name);
                    }
                    *slot
                }
                None => {
                    self.name_error(pos, DiagCode::OrPatternBindings, name);
                    self.declare_local(name, pos, ty.clone())
                }
            },
            None => self.declare_local(name, pos, ty.clone()),
        };
        b.bound.push((name.to_string(), slot, ty));
        Lowered {
            pat: Pat::Bind(slot, pos.line),
            sp: Sp::Any,
        }
    }

    /// The declaration of the `enum` at the position and the index of its variant `name`, if it has one.
    fn enum_variant(&self, ty: Option<&Ty>, name: &str) -> Option<(TypeDecl, usize)> {
        let Some(Ty::Enum(n, targs)) = ty else {
            return None;
        };
        let found = find_type(&self.types, n)?;
        let decl = TypeDecl {
            kind: found.kind_with(targs).into_owned(),
            ..found.clone()
        };
        let vi = enum_variants(&decl).iter().position(|v| v.name == name)?;
        Some((decl, vi))
    }

    fn unknown_variant_error(&mut self, ty: &str, name: &str, pos: Pos) {
        let names: Vec<String> = find_type(&self.types, ty)
            .map(|d| enum_variants(d).iter().map(|v| v.name.clone()).collect())
            .unwrap_or_default();
        let found = suggest(name, names.iter().map(String::as_str));
        let mut args = vec![("name", s(name)), ("type", s(ty))];
        if !found.is_empty() {
            args.push(("suggestions", DiagArg::List(found)));
        }
        self.error(pos, DiagCode::UnknownVariant, args);
    }

    fn lower_variant(
        &mut self,
        p: &Pattern,
        name: &str,
        args: &[Pattern],
        pos: Pos,
        ty: Option<&Ty>,
        b: &mut Binder,
    ) -> Lowered {
        let line = pos.line;
        let unknown_args = |this: &mut Self, b: &mut Binder| {
            for a in args {
                this.lower_pattern(a, None, false, b);
            }
            Lowered {
                pat: Pat::Wild,
                sp: Sp::Lit(String::new()),
            }
        };
        let Some(t) = ty else {
            return unknown_args(self, b);
        };
        if let Ty::Result(ok_ty, err_ty) = t
            && matches!(name, "Ok" | "Err")
        {
            let ok = name == "Ok";
            if args.len() != 1 {
                self.arg_count_error(name, 1, args.len(), pos);
                return unknown_args(self, b);
            }
            let inner = if ok { ok_ty } else { err_ty };
            let low = self.lower_pattern(&args[0], Some(inner), false, b);
            return Lowered {
                pat: Pat::Result(ok, Box::new(low.pat), line),
                sp: Sp::Ctor(Ctor::Result(ok), vec![low.sp]),
            };
        }
        let Ty::Enum(n, _) = t else {
            self.type_mismatch(p.pos(), &t.name(), "enum");
            return unknown_args(self, b);
        };
        let Some((decl, vi)) = self.enum_variant(ty, name) else {
            self.unknown_variant_error(n, name, pos);
            return unknown_args(self, b);
        };
        let want = enum_variants(&decl)[vi].args.clone();
        if want.len() != args.len() {
            self.arg_count_error(
                &format!("{}::{name}", decl.name),
                want.len(),
                args.len(),
                pos,
            );
            return unknown_args(self, b);
        }
        let mut pats = Vec::new();
        let mut sps = Vec::new();
        for (a, t) in args.iter().zip(&want) {
            let low = self.lower_pattern(a, Some(t), false, b);
            pats.push(low.pat);
            sps.push(low.sp);
        }
        Lowered {
            pat: Pat::Variant(name.to_string(), pats, line),
            sp: Sp::Ctor(Ctor::Variant(vi), sps),
        }
    }

    /// A tuple pattern `(p, q, ...)`: the elements are checked against the element types (the number must be the same).
    fn lower_tuple(
        &mut self,
        elems: &[Pattern],
        pos: Pos,
        ty: Option<&Ty>,
        b: &mut Binder,
    ) -> Lowered {
        let unknown = |this: &mut Self, b: &mut Binder| {
            for e in elems {
                this.lower_pattern(e, None, false, b);
            }
            Lowered {
                pat: Pat::Wild,
                sp: Sp::Lit(String::new()),
            }
        };
        if !(crate::value::MIN_TUPLE..=crate::value::MAX_TUPLE).contains(&elems.len()) {
            self.error(
                pos,
                DiagCode::InvalidTuple,
                vec![("len", DiagArg::Int(elems.len() as i64))],
            );
            return unknown(self, b);
        }
        let tys = match ty {
            None => return unknown(self, b),
            Some(Ty::Tuple(ts)) if ts.len() == elems.len() => ts.clone(),
            Some(t) => {
                let shape = vec!["_"; elems.len()].join(", ");
                self.type_mismatch(pos, &t.name(), &format!("({shape})"));
                return unknown(self, b);
            }
        };
        let mut sps = Vec::new();
        let mut pats = Vec::new();
        for (i, (e, t)) in elems.iter().zip(&tys).enumerate() {
            let low = self.lower_pattern(e, Some(t), false, b);
            sps.push(low.sp);
            if !matches!(low.pat, Pat::Wild) {
                pats.push((i as u32, low.pat));
            }
        }
        Lowered {
            pat: Pat::Struct(pats, pos.line),
            sp: Sp::Ctor(Ctor::Struct, sps),
        }
    }

    fn lower_struct(
        &mut self,
        p: &Pattern,
        tref: Option<&TypeRef>,
        fields: &[FieldPat],
        pos: Pos,
        ty: Option<&Ty>,
        b: &mut Binder,
    ) -> Lowered {
        let unknown = |this: &mut Self, b: &mut Binder| {
            for f in fields {
                this.lower_pattern(&f.pattern, None, false, b);
            }
            Lowered {
                pat: Pat::Wild,
                sp: Sp::Lit(String::new()),
            }
        };
        let decl = match ty {
            None => return unknown(self, b),
            Some(Ty::Struct(n, targs)) => {
                if let Some(idx) = self.types.iter().position(|t| t.name == *n)
                    && self.private_type_use(idx as u32, p.pos())
                {
                    return unknown(self, b);
                }
                find_type(&self.types, n).map(|d| TypeDecl {
                    kind: d.kind_with(targs).into_owned(),
                    ..d.clone()
                })
            }
            Some(t) => {
                self.type_mismatch(p.pos(), &t.name(), "struct");
                return unknown(self, b);
            }
        };
        let Some(decl) = decl else {
            return unknown(self, b);
        };
        if let Some(r) = tref {
            let Some(idx) = self.find_type_named(&r.written(), r.pos) else {
                return unknown(self, b);
            };
            if self.types[idx as usize].name != decl.name {
                let written = self.types[idx as usize].name.clone();
                self.type_mismatch(r.pos, &decl.name, &written);
                return unknown(self, b);
            }
        }
        let TypeKind::Struct { fields: decls } = &decl.kind else {
            return unknown(self, b);
        };
        let mut sps = vec![Sp::Any; decls.len()];
        let mut pats = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for f in fields {
            if seen.contains(&f.field.as_str()) {
                self.name_error(f.field_pos, DiagCode::DuplicateField, &f.field);
                continue;
            }
            seen.push(&f.field);
            let Some(fi) = decls.iter().position(|(n, _)| *n == f.field) else {
                let found = suggest(&f.field, decls.iter().map(|(n, _)| n.as_str()));
                let mut args = vec![("name", s(&f.field)), ("type", s(&decl.name))];
                if !found.is_empty() {
                    args.push(("suggestions", DiagArg::List(found)));
                }
                self.error(f.field_pos, DiagCode::UnknownField, args);
                self.lower_pattern(&f.pattern, None, false, b);
                continue;
            };
            let low = self.lower_pattern(&f.pattern, Some(&decls[fi].1), false, b);
            sps[fi] = low.sp;
            pats.push((fi as u32, low.pat));
        }
        Lowered {
            pat: Pat::Struct(pats, pos.line),
            sp: Sp::Ctor(Ctor::Struct, sps),
        }
    }
}

/// The variants of an `enum` declaration (none for a `struct`).
fn enum_variants(d: &TypeDecl) -> &[VariantDecl] {
    match &d.kind {
        TypeKind::Enum { variants } => variants,
        TypeKind::Struct { .. } => &[],
    }
}
