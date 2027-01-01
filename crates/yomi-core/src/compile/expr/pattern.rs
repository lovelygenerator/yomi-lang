//! Compilation: `match`, `let … else` and patterns (types, bindings, exhaustiveness and unreachable arms).

use crate::compile::expr::exhaust::{
    Ctor, Sp, char_slot, missing, missing_written, slot_char, useful,
};
use crate::compile::heads::Binding;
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
        let what = if matches!(arms, [_, MatchArm { pattern: Pattern::Wild(p), .. }] if *p == pos) {
            "if let"
        } else {
            "match"
        };
        let (sty, sid, subject) = self.subject(scrutinee, what, true);
        let mut rows: Vec<Vec<Sp>> = Vec::new();
        let mut ir_arms = Vec::new();
        let mut broken = false;
        for arm in arms {
            if matches!(arm.pattern, Pattern::Error(_)) {
                broken = true;
                continue;
            }
            self.ctx().scopes.push(HashMap::default());
            let mut b = Binder::new();
            let mut low = self.lower_pattern(&arm.pattern, sty.as_ref(), true, &mut b);
            self.bind_subject(&subject, &mut low.pat, &Binding(&b.bound, 0));
            // The `_` arm that `if let` adds at its own position is not written by the user, so it is not reported
            let added = matches!(arm.pattern, Pattern::Wild(p) if p == pos);
            let failed = has_error(&low.sp);
            broken |= failed;
            if !added && !failed {
                self.check_reachable(&arm.pattern, &low.sp, &rows, sty.as_ref());
            }
            let guard = arm.guard.as_ref().map(|g| self.guard(g));
            if arm.guard.is_none() && !failed {
                rows.push(vec![low.sp]);
            }
            let body = self.in_head(subject.is_mut() && !added, |c| c.block(&arm.body));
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
        if !broken {
            self.check_exhaustive(&rows, sty.as_ref(), pos);
        }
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
        let tys = core::slice::from_ref(ty);
        let types = self.exhaust_types();
        if !useful(rows, core::slice::from_ref(sp), tys, &types) {
            drop(types);
            self.warn(pat.pos(), DiagCode::UnreachablePattern, vec![]);
            return;
        }
        if let (Pattern::Or(alts, _), Sp::Or(sps)) = (pat, sp) {
            let mut seen: Vec<Vec<Sp>> = rows.to_vec();
            let mut unreachable = Vec::new();
            for (a, s) in alts.iter().zip(sps) {
                if !useful(&seen, core::slice::from_ref(s), tys, &types) {
                    unreachable.push(a.pos());
                }
                seen.push(vec![s.clone()]);
            }
            drop(types);
            for at in unreachable {
                self.warn(at, DiagCode::UnreachablePattern, vec![]);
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
        let types = self.exhaust_types();
        let missing: Vec<String> = missing(rows, t, &types)
            .into_iter()
            .map(crate::compile::attrs::hide_variant)
            .collect();
        if !missing.is_empty() {
            // The same values, written as patterns of this place (for the quick fix that adds them as arms)
            let arms: Vec<String> =
                missing_written(rows, t, &types, &|n, v| self.qualified_type(n, v, pos))
                    .into_iter()
                    .map(crate::compile::attrs::hide_variant)
                    .collect();
            drop(types);
            self.error(
                pos,
                DiagCode::NonExhaustiveMatch,
                vec![
                    ("missing", DiagArg::List(missing)),
                    ("arms", DiagArg::List(arms)),
                ],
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
        self.ctx().scopes.push(HashMap::default());
        let mut b = Binder::new();
        let low = self.lower_pattern(pattern, sty.as_ref(), true, &mut b);
        let names = self.ctx().scopes.pop().unwrap_or_default();
        let else_ir = self.block(else_body);
        if crate::compile::stmt::shape::completes(else_body, &|n| self.diverging_call(n)) {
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
        let before = self.diags.len();
        let low = self.lower_pattern(pattern, sty.as_ref(), true, &mut b);
        if let Some(t) = &sty
            && self.diags.len() == before
            && !missing(&[vec![low.sp.clone()]], t, &self.types).is_empty()
        {
            self.error(
                pattern.pos(),
                DiagCode::RefutablePattern,
                vec![("reason", s("no_match"))],
            );
        }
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

    /// Lowers a pattern that must always match `ty` (emits `refutable_pattern` otherwise).
    pub(in crate::compile) fn lower_irrefutable(
        &mut self,
        pattern: &Pattern,
        ty: Option<&Ty>,
    ) -> Pat {
        let mut b = Binder::new();
        let before = self.diags.len();
        let low = self.lower_pattern(pattern, ty, true, &mut b);
        if let Some(t) = ty
            && self.diags.len() == before
            && !missing(&[vec![low.sp]], t, &self.types).is_empty()
        {
            self.error(
                pattern.pos(),
                DiagCode::RefutablePattern,
                vec![("reason", s("no_match"))],
            );
        }
        low.pat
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
            Pattern::Error(_) => any(),
            Pattern::Int(n, _, _) => {
                if !self.pattern_type(p, ty, "int", |t| *t == Ty::Int) {
                    return any();
                }
                lowered(Pat::Lit(Value::Int(*n), line), Sp::Int(*n, *n))
            }
            Pattern::Char(c, _) => {
                if !self.pattern_type(p, ty, "char", |t| *t == Ty::Char) {
                    return any();
                }
                let n = char_slot(*c);
                lowered(Pat::Lit(Value::Char(*c), line), Sp::Int(n, n))
            }
            Pattern::IntRange(a, b, inclusive, _) => {
                // A range of `char`s is checked for coverage by the places of its `char`s (see `char_slot`), and matched by
                // their code points
                let chars = [a, b]
                    .iter()
                    .any(|q| matches!(q.as_deref(), Some(Pattern::Char(..))));
                let (name, want) = if chars {
                    ("char", Ty::Char)
                } else {
                    ("int", Ty::Int)
                };
                if !self.pattern_type(p, ty, name, |t| *t == want) {
                    return any();
                }
                let mut mixed = None;
                let mut end_of = |q: &Option<Box<Pattern>>| match q.as_deref() {
                    None => Some(None),
                    Some(Pattern::Int(n, _, _)) if !chars => Some(Some(*n)),
                    Some(Pattern::Char(c, _)) if chars => Some(Some(char_slot(*c))),
                    Some(other) => {
                        mixed = Some(other.pos());
                        None
                    }
                };
                let (start, end) = (end_of(a), end_of(b));
                if let Some(at) = mixed {
                    self.type_mismatch(at, "char", "int");
                }
                let (Some(start), Some(end)) = (start, end) else {
                    return any();
                };
                let (min, max) = if chars {
                    (0, char_slot(char::MAX))
                } else {
                    (i64::MIN, i64::MAX)
                };
                let lo = start.unwrap_or(min);
                let hi = match end {
                    None => Some(max),
                    Some(e) if *inclusive => Some(e),
                    Some(e) => e.checked_sub(1),
                };
                let code = |n: i64| {
                    if chars {
                        i64::from(u32::from(slot_char(n)))
                    } else {
                        n
                    }
                };
                match hi {
                    Some(hi) if lo <= hi => {
                        lowered(Pat::IntRange(code(lo), code(hi), line), Sp::Int(lo, hi))
                    }
                    _ => {
                        let text = |q: &Option<Box<Pattern>>| {
                            q.as_deref()
                                .map(crate::syntax::canon::pattern)
                                .unwrap_or_default()
                        };
                        self.error(
                            p.pos(),
                            DiagCode::EmptyRangePattern,
                            vec![("start", s(&text(a))), ("end", s(&text(b)))],
                        );
                        // Unique, so that another wrong range is not reported as covered by this one
                        let at = p.pos();
                        lowered(Pat::Wild, Sp::Lit(format!("r!{}:{}", at.line, at.col)))
                    }
                }
            }
            Pattern::Str(t, ..) => {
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
                if let Some(t @ Ty::Enum(n, _)) = ty {
                    let m = self.cur_mod;
                    let qualify = self.qualified_type(n, None, *pos);
                    self.variant_hints.push((m, *pos, t.name(), qualify));
                }
                if let Some((decl, vi)) = self.bare_variant(ty, name) {
                    self.warn_unqualified(&decl.name, name, *pos);
                    return self.unit_variant(&decl, vi, *pos);
                }
                if top && let Some(Ty::Enum(n, _)) = ty {
                    self.unknown_variant_error(n, name, *pos);
                    return any();
                }
                // A struct with no fields named alone, where the value is of that type
                if let Some(Ty::Struct(full, _)) = ty
                    && let Some(Expr::StructLit(tref, ..)) =
                        self.fieldless_struct(self.cur_mod, None, name, *pos)
                    && self
                        .md()
                        .type_map
                        .get(name)
                        .map(|&i| self.types[i as usize].name.as_ref())
                        == Some(&**full)
                {
                    return self.lower_struct(p, Some(&tref), &[], *pos, ty, b);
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
                let mut pat = Pat::Kind(key.clone(), Box::new(inner), line);
                // A `dyn` value with a table is the value and its table (`dyn_with_table`)
                if let Some(Ty::Dyn(t)) = ty
                    && self.table_dyn(t).is_some()
                {
                    pat = Pat::Struct(vec![(0, pat)], line);
                }
                lowered(pat, Sp::Lit(format!("k{key}")))
            }
            Pattern::Variant {
                head: None,
                name,
                args,
                pos,
            } => self.lower_variant(p, name, args, *pos, ty, b),
            Pattern::Variant {
                head: Some(head),
                name,
                args,
                pos,
            } => {
                let tref = TypeRef {
                    module: Some(head.clone()),
                    name: name.clone(),
                    pos: *pos,
                };
                if let Some(low) = self.lower_tuple_struct(p, &tref, args, ty, b) {
                    return low;
                }
                match self.module_variant_name(&head.0, name, *pos) {
                    Some(Some(own)) => {
                        return self.lower_variant_checked(p, &own, args, *pos, ty, b, false);
                    }
                    Some(None) => {
                        for a in args {
                            self.lower_pattern(a, None, false, b);
                        }
                        return any();
                    }
                    None => {}
                }
                if !self.pattern_head_fits(head, name, *pos, ty) {
                    for a in args {
                        self.lower_pattern(a, None, false, b);
                    }
                    return any();
                }
                self.lower_variant_checked(p, name, args, *pos, ty, b, false)
            }
            Pattern::Path { head, name, pos } => {
                let own = match self.module_variant_name(&head.0, name, *pos) {
                    Some(Some(own)) => own,
                    Some(None) => return any(),
                    None if !self.pattern_head_fits(head, name, *pos, ty) => return any(),
                    None => name.clone(),
                };
                let name = &own;
                if let Some((decl, vi)) = self.enum_variant(ty, name) {
                    return self.unit_variant(&decl, vi, *pos);
                }
                if let Some(Ty::Enum(n, _)) = ty {
                    let n = n.clone();
                    self.unknown_variant_error(&n, name, *pos);
                }
                any()
            }
            Pattern::Struct {
                ty: tref,
                fields,
                pos,
            } => self.lower_struct(p, tref.as_ref(), fields, *pos, ty, b),
            Pattern::Tuple(elems, pos) => self.lower_tuple(elems, *pos, ty, b),
            Pattern::List(elems, pos) => self.lower_list(elems, *pos, ty, b),
            Pattern::Rest(pos) => {
                self.error(*pos, DiagCode::UnexpectedToken, vec![("found", s(".."))]);
                any()
            }
            Pattern::Mut(inner, mp) => {
                self.ctx().bind_mut = Some(*mp);
                let low = self.lower_pattern(inner, ty, top, b);
                self.ctx().bind_mut = None;
                low
            }
            Pattern::At(name, inner, pos) => {
                let Pat::Bind(slot, _) = self.bind(b, name, *pos, ty.cloned()).pat else {
                    unreachable!("bind makes Pat::Bind")
                };
                let low = self.lower_pattern(inner, ty, top, b);
                lowered(Pat::At(slot, Box::new(low.pat), line), low.sp)
            }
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

    /// `[a, .., z]` (at most one `..`, which `name @ ..` binds as a `list`).
    fn lower_list(
        &mut self,
        elems: &[Pattern],
        pos: Pos,
        ty: Option<&Ty>,
        b: &mut Binder,
    ) -> Lowered {
        let line = pos.line;
        let ok = match ty {
            None | Some(Ty::List(_)) => true,
            Some(t) => {
                self.type_mismatch(pos, &t.name(), "list<_>");
                false
            }
        };
        let elem = match ty {
            Some(Ty::List(t)) => Some((**t).clone()),
            _ => None,
        };
        let is_rest = |p: &Pattern| {
            matches!(p, Pattern::Rest(_))
                || matches!(p, Pattern::At(_, x, _) if matches!(**x, Pattern::Rest(_)))
        };
        let mut split: Option<usize> = None;
        let mut fine = ok;
        for (i, e) in elems.iter().enumerate() {
            if is_rest(e) {
                if split.is_some() {
                    self.error(e.pos(), DiagCode::UnexpectedToken, vec![("found", s(".."))]);
                    fine = false;
                } else {
                    split = Some(i);
                }
            }
        }
        let (pre, post, rest) = match split {
            Some(i) => (&elems[..i], &elems[i + 1..], Some(&elems[i])),
            None => (elems, &elems[..0], None),
        };
        let lower_all = |this: &mut Self, ps: &[Pattern], b: &mut Binder| {
            ps.iter()
                .filter(|p| !is_rest(p))
                .map(|p| this.lower_pattern(p, elem.as_ref(), false, b))
                .collect::<Vec<_>>()
        };
        let pre_low = lower_all(self, pre, b);
        let rest_pat = rest.map(|r| match r {
            Pattern::At(name, _, p) => self.bind(b, name, *p, ty.cloned()).pat,
            _ => Pat::Wild,
        });
        let post_low = lower_all(self, post, b);
        if !fine {
            return Lowered {
                pat: Pat::Wild,
                sp: Sp::Lit(String::new()),
            };
        }
        let (pre_pats, pre_sps): (Vec<_>, Vec<_>) =
            pre_low.into_iter().map(|l| (l.pat, l.sp)).unzip();
        let (post_pats, post_sps): (Vec<_>, Vec<_>) =
            post_low.into_iter().map(|l| (l.pat, l.sp)).unzip();
        Lowered {
            pat: Pat::List {
                pre: pre_pats,
                rest: rest_pat.map(Box::new),
                post: post_pats,
                line,
            },
            sp: Sp::List(pre_sps, rest.map(|_| post_sps)),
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
        let mutable = self.ctx().bind_mut;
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
            None => {
                // One pattern binds a name once
                if b.bound.iter().any(|(n, _, _)| n == name) {
                    self.name_error(pos, DiagCode::DuplicateName, name);
                }
                self.declare_local(name, pos, ty.clone())
            }
        };
        // The later alternatives of `|` share the slot of the first one, and with it its `mut`
        let c = self.ctx();
        c.bind_mut = None;
        if let Some(m) = mutable {
            c.muts.entry(slot).or_insert(Some(m));
        }
        b.bound.push((name.to_string(), slot, ty));
        Lowered {
            pat: Pat::Bind(slot, pos.line),
            sp: Sp::Any,
        }
    }

    /// Whether the type written before a variant (`Msg` of `Msg::Move { … }`; none written fits) is the `enum` `full`.
    fn variant_head_fits(&self, r: &TypeRef, full: &str) -> bool {
        let Some((m, mp)) = &r.module else {
            return true;
        };
        let head = match m.rsplit_once(crate::base::ident::PATH_SEP) {
            Some((a, t)) => Expr::Qualified(a.to_string(), t.to_string(), *mp),
            None => Expr::Name(m.clone(), *mp),
        };
        self.type_index_of(&head)
            .is_some_and(|i| *self.types[i as usize].name == *full)
    }

    /// `Variant { field, field: pattern }` of a variant with named fields: the fields not written are not looked at.
    fn lower_named_variant(
        &mut self,
        decl: &TypeDecl,
        vi: usize,
        r: &TypeRef,
        fields: &[FieldPat],
        pos: Pos,
        b: &mut Binder,
    ) -> Lowered {
        let v = &enum_variants(decl)[vi];
        let Some(names) = v.fields.clone() else {
            self.variant_kind_error(
                &format!("{}::{}", crate::value::short_type_name(&decl.name), v.name),
                false,
                r.pos,
            );
            for f in fields {
                self.lower_pattern(&f.pattern, None, false, b);
            }
            return Lowered {
                pat: Pat::Wild,
                sp: Sp::Lit(String::new()),
            };
        };
        let tys = v.args.clone();
        let mut sps = vec![Sp::Any; names.len()];
        let mut pats: Vec<Pat> = (0..names.len()).map(|_| Pat::Wild).collect();
        let mut seen: Vec<&str> = Vec::new();
        for f in fields {
            if seen.contains(&f.field.as_str()) {
                self.name_error(f.field_pos, DiagCode::DuplicateField, &f.field);
                continue;
            }
            seen.push(&f.field);
            let Some(fi) = names.iter().position(|n| **n == *f.field) else {
                let found = suggest(&f.field, names.iter().map(|n| &**n));
                let owner = format!("{}::{}", crate::value::short_type_name(&decl.name), v.name);
                let mut args = vec![("name", s(&f.field)), ("type", s(&owner))];
                if !found.is_empty() {
                    args.push(("suggestions", DiagArg::List(found)));
                }
                self.error(f.field_pos, DiagCode::UnknownField, args);
                self.lower_pattern(&f.pattern, None, false, b);
                continue;
            };
            let low = self.lower_pattern(&f.pattern, Some(&tys[fi]), false, b);
            sps[fi] = low.sp;
            pats[fi] = low.pat;
        }
        Lowered {
            pat: Pat::Variant(v.name.to_string(), pats, pos.line),
            sp: Sp::Ctor(Ctor::Variant(vi), sps),
        }
    }

    /// A variant without fields, found at the position's type.
    fn unit_variant(&mut self, decl: &TypeDecl, vi: usize, pos: Pos) -> Lowered {
        let v = &enum_variants(decl)[vi];
        let shown = format!("{}::{}", crate::value::short_type_name(&decl.name), v.name);
        if v.fields.is_some() {
            self.variant_kind_error(&shown, true, pos);
            return any_lowered();
        }
        if !v.args.is_empty() {
            let arity = v.args.len();
            self.arg_count_error(&format!("{}::{}", decl.name, v.name), arity, 0, pos);
            return any_lowered();
        }
        Lowered {
            pat: Pat::Variant(v.name.to_string(), Vec::new(), pos.line),
            sp: Sp::Ctor(Ctor::Variant(vi), Vec::new()),
        }
    }

    /// Whether the type written before a variant (`Type::` or `module::Type::`) is the `enum` at the position; reports
    /// `unknown_variant` for the position's own type that is not an `enum`, and `type_mismatch` for another type.
    fn pattern_head_fits(
        &mut self,
        head: &(String, Pos),
        name: &str,
        pos: Pos,
        ty: Option<&Ty>,
    ) -> bool {
        let Some(t) = ty else {
            return false;
        };
        let (written, hp) = head;
        let Some(idx) = self.find_type_named(written, *hp) else {
            return false;
        };
        let full = self.types[idx as usize].name.clone();
        match t {
            Ty::Enum(n, _) if **n == *full => return true,
            Ty::Struct(n, _) if **n == *full => self.unknown_variant_error(&full, name, pos),
            _ => self.type_mismatch(*hp, &t.name(), &full),
        }
        false
    }

    /// Warns about a variant written without its type, in a core language file where the variants are not brought in
    /// with `use Type::*`.
    fn warn_unqualified(&mut self, full: &str, name: &str, pos: Pos) {
        let Some(written) = self.qualified_type(full, Some(name), pos) else {
            return;
        };
        let expected = format!("{written}::{name}");
        self.warn(
            pos,
            DiagCode::UnqualifiedVariantPattern,
            vec![
                ("name", s(name)),
                ("type", s(&written)),
                ("expected", s(&expected)),
            ],
        );
    }

    /// How the `enum` `full` is written before its variant `name` (any variant if `None`) in a pattern of the current
    /// module: `None` in the script DSL and where `use Type::*` brings the variant in.
    /// For a pattern `module::name`, where `module` brought in the variant `name` with `use` and passes it on
    /// (`facade::Red`): the variant's own name, or `None` after `private_item` when the current module cannot use it.
    /// `None` (outside) when `head` is not such a module.
    fn module_variant_name(&mut self, head: &str, name: &str, pos: Pos) -> Option<Option<String>> {
        if head.contains("::") || self.md().type_map.contains_key(head) || self.var_exists(head) {
            return None;
        }
        let midx = self.peek_module(head)?;
        if midx == self.cur_mod || !self.modules[midx].globs.variants.contains_key(name) {
            return None;
        }
        if self.private_use(midx, name, pos) {
            return Some(None);
        }
        let globs = &self.modules[midx].globs;
        Some(Some(
            globs
                .renamed
                .get(name)
                .cloned()
                .unwrap_or_else(|| name.to_string()),
        ))
    }

    fn qualified_type(&self, full: &str, name: Option<&str>, pos: Pos) -> Option<String> {
        let idx = crate::value::type_index(&self.types, full)? as u32;
        let globs = &self.md().globs;
        let brought = match name {
            Some(n) => globs.variants.get(n) == Some(&idx),
            None => globs.variants.values().any(|&i| i == idx),
        };
        if let Some(n) = name
            && brought
            && globs.named.contains(n)
        {
            self.mark_import(n);
        }
        if brought || self.script_allowed(pos) {
            return None;
        }
        let short = crate::value::short_type_name(full);
        Some(if self.md().type_map.get(short) == Some(&idx) {
            short.to_string()
        } else if let Some(path) = full.strip_prefix("crate::") {
            // The module's name in this one: `crate::gfx::Style` is not how a script writes the type
            let owner = self.type_modules.get(full);
            let found = self.md().imports.iter().find(|(_, i)| Some(*i) == owner);
            found.map_or_else(
                || path.to_string(),
                |(script, _)| crate::base::ident::join(script, short),
            )
        } else {
            full.to_string()
        })
    }

    /// Like `enum_variant`, for a variant written by its name alone: a name that `use Type::Variant as name` gave stands
    /// for that variant.
    fn bare_variant(&self, ty: Option<&Ty>, name: &str) -> Option<(TypeDecl, usize)> {
        let globs = &self.md().globs;
        if let Some(Ty::Enum(n, _)) = ty
            && let Some(own) = globs.renamed.get(name)
            && globs
                .variants
                .get(name)
                .is_some_and(|&t| *self.types[t as usize].name == n[..])
        {
            return self.enum_variant(ty, own);
        }
        self.enum_variant(ty, name)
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
        let vi = enum_variants(&decl).iter().position(|v| *v.name == *name)?;
        Some((decl, vi))
    }

    pub(in crate::compile) fn unknown_variant_error(&mut self, ty: &str, name: &str, pos: Pos) {
        let names: Vec<String> = find_type(&self.types, ty)
            .map(|d| {
                enum_variants(d)
                    .iter()
                    .map(|v| v.name.to_string())
                    .collect()
            })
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
        self.lower_variant_checked(p, name, args, pos, ty, b, true)
    }

    /// `Variant(pattern, ...)`; `bare` when it is written without its type (warned in a core language file).
    #[expect(clippy::too_many_arguments)]
    fn lower_variant_checked(
        &mut self,
        p: &Pattern,
        name: &str,
        args: &[Pattern],
        pos: Pos,
        ty: Option<&Ty>,
        b: &mut Binder,
        bare: bool,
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
        if let Ty::Struct(full, _) = t
            && let Some(&idx) = self.md().type_map.get(name)
            && *self.types[idx as usize].name == full[..]
        {
            let tref = TypeRef {
                module: None,
                name: name.to_string(),
                pos,
            };
            if let Some(low) = self.lower_tuple_struct(p, &tref, args, ty, b) {
                return low;
            }
        }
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
        let found = if bare {
            self.bare_variant(ty, name)
        } else {
            self.enum_variant(ty, name)
        };
        let Some((decl, vi)) = found else {
            self.unknown_variant_error(n, name, pos);
            return unknown_args(self, b);
        };
        if enum_variants(&decl)[vi].fields.is_some() {
            self.variant_kind_error(
                &format!("{}::{name}", crate::value::short_type_name(&decl.name)),
                true,
                pos,
            );
            return unknown_args(self, b);
        }
        let want = enum_variants(&decl)[vi].args.clone();
        if bare {
            self.warn_unqualified(&decl.name, name, pos);
        }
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
            pat: Pat::Variant(enum_variants(&decl)[vi].name.to_string(), pats, line),
            sp: Sp::Ctor(Ctor::Variant(vi), sps),
        }
    }

    /// `Name(pattern, ...)` or `module::Name(pattern, ...)` of a tuple struct. `None` when `tref` does not name one
    /// (nothing was reported).
    #[inline(never)]
    fn lower_tuple_struct(
        &mut self,
        p: &Pattern,
        tref: &TypeRef,
        args: &[Pattern],
        ty: Option<&Ty>,
        b: &mut Binder,
    ) -> Option<Lowered> {
        let named = match &tref.module {
            Some((m, mp)) => Expr::Qualified(m.clone(), tref.name.clone(), *mp),
            None => Expr::Name(tref.name.clone(), tref.pos),
        };
        let idx = self.type_index_of(&named)?;
        let n = crate::compile::expr::names::tuple_arity(&self.types[idx as usize].kind)?;
        if args.len() != n {
            self.arg_count_error(&tref.written(), n, args.len(), tref.pos);
            for a in args {
                self.lower_pattern(a, None, false, b);
            }
            return Some(any_lowered());
        }
        let fields: Vec<FieldPat> = args
            .iter()
            .enumerate()
            .map(|(i, a)| FieldPat {
                field: i.to_string(),
                field_pos: a.pos(),
                pattern: a.clone(),
            })
            .collect();
        Some(self.lower_struct(p, Some(tref), &fields, tref.pos, ty, b))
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
        if elems.is_empty() {
            if let Some(t) = ty
                && *t != Ty::Unit
            {
                self.type_mismatch(pos, &t.name(), "()");
            }
            return Lowered {
                pat: Pat::Wild,
                sp: Sp::Any,
            };
        }
        if elems.len() > crate::value::MAX_TUPLE {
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
        for (i, (e, t)) in elems.iter().zip(tys.iter()).enumerate() {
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
        if let (Some(Ty::Enum(n, _)), Some(r)) = (ty, tref) {
            let n = n.clone();
            if !self.variant_head_fits(r, &n) {
                let written = r.module.as_ref().map_or(String::new(), |(m, _)| m.clone());
                self.type_mismatch(r.pos, &n, &written);
                return unknown(self, b);
            }
            let found = if r.module.is_none() {
                self.bare_variant(ty, &r.name)
            } else {
                self.enum_variant(ty, &r.name)
            };
            match found {
                Some((decl, vi)) => {
                    if r.module.is_none() {
                        self.warn_unqualified(&decl.name, &r.name, r.pos);
                    }
                    return self.lower_named_variant(&decl, vi, r, fields, pos, b);
                }
                None => {
                    self.unknown_variant_error(&n, &r.name, r.pos);
                    return unknown(self, b);
                }
            }
        }
        let decl = match ty {
            None => return unknown(self, b),
            Some(Ty::Struct(n, targs)) => {
                if let Some(idx) = crate::value::type_index(&self.types, &n[..])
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
            let Some(idx) = self.find_type_ref(r, &r.written()) else {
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
            let Some(fi) = decls.iter().position(|(n, _)| **n == *f.field) else {
                let found = suggest(&f.field, decls.iter().map(|(n, _)| n.as_ref()));
                let mut args = vec![("name", s(&f.field)), ("type", s(&decl.name))];
                if !found.is_empty() {
                    args.push(("suggestions", DiagArg::List(found)));
                }
                self.error(f.field_pos, DiagCode::UnknownField, args);
                self.lower_pattern(&f.pattern, None, false, b);
                continue;
            };
            if self.hidden_field(&decl.name, &f.field) {
                self.private_field_error(f.field_pos, &decl.name, &f.field);
            }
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

/// Whether a pattern's shape holds one that failed its checks (which is not compared with the other arms).
pub(in crate::compile) fn has_error(sp: &Sp) -> bool {
    match sp {
        Sp::Lit(l) => l.is_empty(),
        Sp::Ctor(_, v) | Sp::Or(v) => v.iter().any(has_error),
        Sp::List(a, b) => a.iter().chain(b.iter().flatten()).any(has_error),
        Sp::Any | Sp::Int(..) => false,
    }
}

/// A pattern that matches anything, after an error.
fn any_lowered() -> Lowered {
    Lowered {
        pat: Pat::Wild,
        sp: Sp::Lit(String::new()),
    }
}

/// The variants of an `enum` declaration (none for a `struct`).
fn enum_variants(d: &TypeDecl) -> &[VariantDecl] {
    match &d.kind {
        TypeKind::Enum { variants } => variants,
        TypeKind::Struct { .. } => &[],
    }
}
