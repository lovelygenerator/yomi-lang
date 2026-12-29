//! Compilation: the type of a `let` whose value alone does not decide it (an empty `[]`, `None`), decided by the first
//! later use that tells it.
//!
//! The undecided part is an *open* type: a [`Ty::Param`] with a name no script can write, numbered in `Compiler::open`.
//! Values carry their kind at run time, so what is compiled before the type is decided works for every type, as the body
//! of a `fn` with type parameters does. A use decides it where an expression meets the type expected there
//! ([`Compiler::settle_expr`]); what still holds the open type then reads the decided one from the table.

use crate::compile::*;

/// The marks around the number of an open type in its name (private use characters, which identifiers cannot have).
const OPEN: char = '\u{E000}';
const CLOSE: char = '\u{E001}';

/// A part of a type that is not decided yet, or was decided by a use.
pub(in crate::compile) struct OpenTy {
    decided: Option<Ty>,
    /// It is the key of a `map`, so it must be decided as a type that can be one.
    key: bool,
    /// Where the value that needs it is (module, position).
    at: (usize, Pos),
    /// Where it was reported as undecided.
    reported: Option<Pos>,
}

fn open_index(name: &str) -> Option<usize> {
    name.strip_prefix(OPEN)?.strip_suffix(CLOSE)?.parse().ok()
}

fn has_open(t: &Ty) -> bool {
    match t {
        Ty::Param(n) => n.starts_with(OPEN),
        Ty::List(t) | Ty::Option(t) | Ty::MutRef(t) => has_open(t),
        Ty::Map(k, v) | Ty::Result(k, v) => has_open(k) || has_open(v),
        Ty::Struct(_, a) | Ty::Enum(_, a) | Ty::Tuple(a) => a.iter().any(has_open),
        Ty::Fn(ps, r) | Ty::Label(ps, r) => ps.iter().any(has_open) || has_open(r),
        _ => false,
    }
}

/// The open type that `t` is, if it is nothing else.
fn bare_open(t: &Ty) -> Option<usize> {
    match t {
        Ty::Param(n) => open_index(n),
        _ => None,
    }
}

impl Compiler<'_> {
    fn new_open(&mut self, at: Pos, key: bool) -> Ty {
        self.open.push(OpenTy {
            decided: None,
            key,
            at: (self.cur_mod, at),
            reported: None,
        });
        Ty::Param(format!("{OPEN}{}{CLOSE}", self.open.len() - 1).into())
    }

    /// The type to expect of the value of a `let` without a type, when the value alone does not decide it. For a call, the
    /// type parameters it leaves undecided become open ones ([`Self::open_call_params`]).
    pub(in crate::compile) fn open_let_hint(&mut self, init: &Expr) -> Option<Ty> {
        match init {
            Expr::Call(_, _, p, _) | Expr::QueryCall(_, _, _, p, _) => {
                self.open_call = Some(*p);
                None
            }
            _ => self.empty_value_hint(init),
        }
    }

    /// Makes the type parameters that the call at `pos` leaves undecided open ones, when it is the value of a `let`
    /// without a type. Those with constraints stay undecided: the call may need to know their type to run.
    pub(in crate::compile) fn open_call_params(
        &mut self,
        params: &[TypeParam],
        s: &mut crate::compile::decl::generic::Bindings,
        pos: Pos,
    ) {
        if self.open_call != Some(pos) {
            return;
        }
        for p in params {
            let key = crate::compile::decl::generic::fresh_name(&p.name);
            if p.constraints.is_empty() && !p.name.contains("::") && !s.contains_key(&key) {
                let open = self.new_open(pos, false);
                s.insert(key, open);
            }
        }
    }

    /// `t` with the open types decided so far put in.
    pub(in crate::compile) fn settled(&self, t: &Ty) -> Ty {
        if self.open.is_empty() || !has_open(t) {
            return t.clone();
        }
        match t {
            Ty::Param(n) => match open_index(n).and_then(|i| self.open[i].decided.as_ref()) {
                Some(d) => self.settled(d),
                None => t.clone(),
            },
            Ty::List(t) => Ty::list(self.settled(t)),
            Ty::Option(t) => Ty::option(self.settled(t)),
            Ty::MutRef(t) => Ty::MutRef(Shared::new(self.settled(t))),
            Ty::Map(k, v) => Ty::map(self.settled(k), self.settled(v)),
            Ty::Result(k, v) => Ty::result(self.settled(k), self.settled(v)),
            Ty::Struct(n, a) => Ty::Struct(n.clone(), a.iter().map(|t| self.settled(t)).collect()),
            Ty::Enum(n, a) => Ty::Enum(n.clone(), a.iter().map(|t| self.settled(t)).collect()),
            Ty::Tuple(a) => Ty::Tuple(a.iter().map(|t| self.settled(t)).collect()),
            Ty::Fn(ps, r) => Ty::Fn(
                ps.iter().map(|t| self.settled(t)).collect(),
                Shared::new(self.settled(r)),
            ),
            Ty::Label(ps, r) => Ty::Label(
                ps.iter().map(|t| self.settled(t)).collect(),
                Shared::new(self.settled(r)),
            ),
            other => other.clone(),
        }
    }

    pub(in crate::compile) fn settled_opt(&self, t: Option<Ty>) -> Option<Ty> {
        if self.open.is_empty() {
            return t;
        }
        t.map(|t| self.settled(&t))
    }

    /// The type of a local variable of the body being compiled.
    pub(in crate::compile) fn local_ty(&mut self, slot: u32) -> Ty {
        let t = self.ctx().locals[slot as usize].ty.clone();
        self.settled(&t)
    }

    /// Whether `a` and `b` can be the same type, deciding the open types in them (`made` lists those decided).
    fn same_open(&mut self, a: &Ty, b: &Ty, made: &mut Vec<usize>) -> bool {
        let (a, b) = (self.settled(a), self.settled(b));
        if a == b {
            return true;
        }
        let all = |c: &mut Self, xs: &[Ty], ys: &[Ty], made: &mut Vec<usize>| {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| c.same_open(x, y, made))
        };
        match (&a, &b) {
            (open, other) | (other, open) if bare_open(open).is_some() => {
                let i = bare_open(open).expect("決まっていない型");
                if matches!(other, Ty::MutRef(_)) || (has_open(other) && self.holds_open(other, i))
                {
                    return false;
                }
                if let (true, Some(j)) = (self.open[i].key, bare_open(other)) {
                    self.open[j].key = true;
                }
                self.open[i].decided = Some(other.clone());
                made.push(i);
                true
            }
            (Ty::List(x), Ty::List(y)) | (Ty::Option(x), Ty::Option(y)) => {
                self.same_open(x, y, made)
            }
            (Ty::Map(k, v), Ty::Map(l, w)) | (Ty::Result(k, v), Ty::Result(l, w)) => {
                self.same_open(k, l, made) && self.same_open(v, w, made)
            }
            (Ty::Struct(n, xs), Ty::Struct(m, ys)) | (Ty::Enum(n, xs), Ty::Enum(m, ys)) => {
                n == m && all(self, xs, ys, made)
            }
            (Ty::Tuple(xs), Ty::Tuple(ys)) => all(self, xs, ys, made),
            (Ty::Fn(ps, r), Ty::Fn(qs, q)) | (Ty::Label(ps, r), Ty::Label(qs, q)) => {
                all(self, ps, qs, made) && self.same_open(r, q, made)
            }
            _ => false,
        }
    }

    fn holds_open(&self, t: &Ty, i: usize) -> bool {
        let name = format!("{OPEN}{i}{CLOSE}");
        self.settled(t).mentions_param(&name)
    }

    /// Lets the place where an expression of type `ty` is, which expects `hint`, decide the open types of either. When they
    /// agree, the type is `hint` as the caller wrote it, so that the caller sees them agree too. A value whose whole type is
    /// open can only be where the type is known: otherwise it is reported at `pos`.
    #[inline(never)]
    pub(in crate::compile) fn settle_expr(
        &mut self,
        (ty, id): Typed,
        hint: Option<&Ty>,
        pos: Pos,
    ) -> Typed {
        let Some(ty) = ty else {
            return (None, id);
        };
        let ty = self.settled(&ty);
        let Some(hint) = hint else {
            if let Some(i) = bare_open(&ty) {
                self.report_open(i, pos);
                return (None, id);
            }
            return (Some(ty), id);
        };
        if !has_open(&ty) && !has_open(hint) {
            return (Some(ty), id);
        }
        let mut made = Vec::new();
        if !self.same_open(hint, &ty, &mut made) {
            for i in made {
                self.open[i].decided = None;
            }
            return (Some(ty), id);
        }
        for i in made {
            let t = self.settled(&self.open[i].decided.clone().expect("決めた型"));
            if self.open[i].key && !has_open(&t) && !self.meets(&t, &Constraint::Key) {
                self.error(pos, DiagCode::InvalidMapKey, vec![("type", s(&t.name()))]);
            }
        }
        (Some(hint.clone()), id)
    }

    /// What to expect of the expression `e` where `hint` is expected: the types decided so far. Where the whole type is
    /// not decided, nothing, except for an empty value (`[]`, `None`, `map {}`): it decides the outside of the type, and a
    /// later use decides the rest.
    #[inline(never)]
    pub(in crate::compile) fn settled_hint(&mut self, hint: &Ty, e: &Expr) -> Option<Ty> {
        let t = self.settled(hint);
        let Some(i) = bare_open(&t) else {
            return Some(t);
        };
        let from = self.open.len();
        let shape = self.empty_value_hint(e);
        // What stays undecided is reported at the value of the `let`, as the rest of its type is
        let at = self.open[i].at;
        for o in &mut self.open[from..] {
            o.at = at;
        }
        shape
    }

    /// The type of an empty value, with what it does not tell left open.
    fn empty_value_hint(&mut self, e: &Expr) -> Option<Ty> {
        match e {
            Expr::List(items, p) if items.is_empty() => Some(Ty::list(self.new_open(*p, false))),
            Expr::None(p) => Some(Ty::option(self.new_open(*p, false))),
            Expr::Map(entries, p) if entries.is_empty() => {
                let k = self.new_open(*p, true);
                Some(Ty::map(k, self.new_open(*p, false)))
            }
            _ => None,
        }
    }

    fn report_open(&mut self, i: usize, pos: Pos) {
        if !self.open_reported(i) {
            self.open[i].reported = Some(pos);
            self.diag(Severity::Error, pos, DiagCode::CannotInferType, vec![]);
        }
    }

    /// Whether the report that the open type is not decided is still there (an expression tried first drops its own).
    fn open_reported(&self, i: usize) -> bool {
        self.open[i].reported.is_some_and(|p| {
            self.diags
                .iter()
                .any(|d| d.code == DiagCode::CannotInferType && (d.line, d.col) == (p.line, p.col))
        })
    }

    /// The first open type named in `text` that is not decided, and `text` with the decided ones written out and `_` for
    /// the others.
    fn settled_text(&self, text: &str) -> (Option<usize>, String) {
        let mut undecided = None;
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once(OPEN) {
            out.push_str(before);
            let Some((n, tail)) = after.split_once(CLOSE) else {
                break;
            };
            rest = tail;
            let Some(i) = n.parse::<usize>().ok().filter(|i| *i < self.open.len()) else {
                continue;
            };
            let t = self.settled(&Ty::Param(format!("{OPEN}{i}{CLOSE}").into()));
            if has_open(&t) {
                undecided = undecided.or(bare_open(&t)).or(Some(i));
                out.push('_');
            } else {
                out.push_str(&t.name());
            }
        }
        out.push_str(rest);
        (undecided, out)
    }

    /// Writes the decided types in the arguments of a diagnostic. An error about a type that is not decided yet is an error
    /// that it is not: true when that was reported instead.
    pub(in crate::compile) fn settle_diag(
        &mut self,
        severity: Severity,
        pos: Pos,
        args: &mut [(&'static str, DiagArg)],
    ) -> bool {
        for (_, a) in args {
            let DiagArg::Str(text) = a else {
                continue;
            };
            if !text.contains(OPEN) {
                continue;
            }
            let (undecided, settled) = self.settled_text(text);
            if let (Severity::Error, Some(i)) = (severity, undecided) {
                self.report_open(i, pos);
                return true;
            }
            *text = settled;
        }
        false
    }

    /// Whether `op` (`==` or `!=`) on `ty` can only be checked once `ty` is decided (`best == None`).
    pub(in crate::compile) fn compare_later(&mut self, op: BinOp, ty: &Ty, pos: Pos) -> bool {
        if !has_open(ty) {
            return false;
        }
        self.open_eqs.push((op, pos, ty.clone()));
        true
    }

    /// Checks the comparisons kept from the `from`-th on, at the end of their body.
    pub(in crate::compile) fn check_open_eqs(&mut self, from: usize) {
        for (op, pos, ty) in self.open_eqs.split_off(from) {
            let ty = self.settled(&ty);
            // A type that no use decided is reported where its value is
            if !has_open(&ty) && !self.meets(&ty, &Constraint::Eq) {
                self.error(
                    pos,
                    DiagCode::InvalidOperation,
                    vec![("op", s(bin_op_name(op))), ("type", s(&ty.name()))],
                );
            }
        }
    }

    /// Once every body is compiled: reports the types no use decided, and puts the decided ones where open ones were kept.
    pub(in crate::compile) fn finish_open(
        &mut self,
        labels: &mut [Arc<LabelCode>],
        fns: &mut [Arc<FnCode>],
    ) {
        if self.open.is_empty() {
            return;
        }
        let here = self.cur_mod;
        for i in 0..self.open.len() {
            if self.open[i].decided.is_some() {
                continue;
            }
            let (m, pos) = self.open[i].at;
            // One value can leave more than one type open
            let again = (0..i).any(|j| self.open[j].at == (m, pos) && self.open_reported(j));
            if !again {
                self.cur_mod = m;
                self.report_open(i, pos);
            }
        }
        self.cur_mod = here;
        let kept = |locals: &[LocalInfo], ret: &Option<Ty>| {
            locals.iter().any(|l| has_open(&l.ty)) || ret.as_ref().is_some_and(has_open)
        };
        for l in labels {
            if kept(&l.locals, &l.ret) {
                let l = Arc::make_mut(l);
                self.settle_locals(&mut l.locals);
                l.ret = self.settled_opt(l.ret.take());
            }
        }
        for f in fns {
            if kept(&f.locals, &f.ret) {
                let f = Arc::make_mut(f);
                self.settle_locals(&mut f.locals);
                f.ret = self.settled_opt(f.ret.take());
            }
        }
        let mut sigs = core::mem::take(&mut self.sigs);
        for sig in &mut sigs {
            for p in sig
                .params
                .iter_mut()
                .filter(|p| p.as_ref().is_some_and(has_open))
            {
                *p = self.settled_opt(p.take());
            }
            if let RetTy::Ty(t) = &mut sig.ret {
                *t = self.settled(t);
            }
        }
        self.sigs = sigs;
        let mut types = core::mem::take(&mut self.local_types);
        for (_, _, t) in &mut types {
            if t.contains(OPEN) {
                *t = self.settled_text(t).1;
            }
        }
        self.local_types = types;
    }

    /// Puts the decided types in the local variables of a body.
    pub(in crate::compile) fn settle_locals(&self, locals: &mut [LocalInfo]) {
        if self.open.is_empty() {
            return;
        }
        for l in locals {
            if has_open(&l.ty) {
                l.ty = self.settled(&l.ty);
            }
        }
    }
}
