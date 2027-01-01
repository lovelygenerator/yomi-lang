//! Compilation: `&mut place` as the whole of what `for` goes over, or `if let`, `while let` or `match` tests. The names bound
//! there are the elements or contents of the place themselves, not copies.
//!
//! Such a name has a local variable of its own while the body is compiled. When the body is done, [`Compiler::settle_places`]
//! checks the writes (the same analysis finds changes to copies that nothing reads), and turns the uses of these variables
//! into the places they stand for.

use super::*;
use crate::backend::Write;
use crate::ir::Ir;

/// An index in the path of a name. It is evaluated where the name is bound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum HeadIndex {
    /// In a hidden local variable.
    Slot(u32),
    Lit(i64),
    /// From the end of the `list` (1: the last element). It is at `min` or after it.
    Back {
        from_end: i64,
        min: i64,
    },
}

/// A place with its indices evaluated.
#[derive(Debug, Clone)]
pub(super) struct HeadPlace {
    pub(super) place: PlaceRef,
    pub(super) steps: Vec<PathStep>,
    pub(super) indices: Vec<HeadIndex>,
}

/// A step of a place, to tell whether two places overlap.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum PlaceKey {
    Field(u32),
    Lit(i64),
    /// From the end of the `list`, at `min` or after it (the pattern has matched, so the `list` is long enough).
    Back {
        from_end: i64,
        min: i64,
    },
    /// Any other index or key (may be any position).
    Any,
}

pub(super) fn overlap(a: &[PlaceKey], b: &[PlaceKey]) -> bool {
    a.iter().zip(b).all(|(a, b)| match (a, b) {
        (PlaceKey::Field(x), PlaceKey::Field(y)) => x == y,
        (PlaceKey::Lit(x), PlaceKey::Lit(y)) => x == y,
        (PlaceKey::Lit(x), PlaceKey::Back { min, .. })
        | (PlaceKey::Back { min, .. }, PlaceKey::Lit(x)) => x >= min,
        (PlaceKey::Back { from_end: x, .. }, PlaceKey::Back { from_end: y, .. }) => x == y,
        _ => true,
    })
}

/// A write as written, for diagnostics.
struct Written {
    place: PlaceRef,
    keys: Vec<PlaceKey>,
    pos: Pos,
    name: String,
    /// Whether it was reported where it is written.
    reported: bool,
}

/// The names of a body that stand for places, and the copies whose changes are followed.
#[derive(Default)]
pub(super) struct Places {
    /// Local variable → the place it stands for, in the order they are bound.
    names: Vec<(u32, HeadPlace)>,
    /// The `for`s whose body is being compiled: the place gone over, and the variable of the element.
    open: Vec<(PlaceRef, Vec<PlaceKey>, u32)>,
    /// Variables declared with `mut` that hold a copy of a place, with the place as written.
    copies: Vec<(u32, String)>,
    by_expr: HashMap<ExprId, Vec<u32>>,
    by_var: HashMap<u32, Vec<u32>>,
    writes: Vec<Written>,
}

impl Places {
    fn is_empty(&self) -> bool {
        self.names.is_empty() && self.copies.is_empty()
    }

    fn of(&self, slot: u32) -> Option<&HeadPlace> {
        self.names.iter().find(|(s, _)| *s == slot).map(|(_, p)| p)
    }

    /// The place from the variable it really starts from, and the names it goes through.
    pub(super) fn resolve(
        &self,
        mut place: PlaceRef,
        mut keys: Vec<PlaceKey>,
    ) -> (PlaceRef, Vec<PlaceKey>, Vec<u32>) {
        let mut through = Vec::new();
        while let PlaceRef::Local(slot) = place
            && let Some(p) = self.of(slot)
        {
            through.push(slot);
            let mut all = p.keys();
            all.append(&mut keys);
            (place, keys) = (p.place, all);
        }
        (place, keys, through)
    }

    /// The number of steps from the variable it really starts from to `place`.
    pub(super) fn depth(&self, place: PlaceRef) -> u32 {
        if self.names.is_empty() {
            return 0;
        }
        self.resolve(place, Vec::new()).1.len() as u32
    }

    /// Follows the changes to `slot`, a copy of the place written as `place`.
    pub(super) fn watch_copy(&mut self, slot: u32, place: String) {
        self.copies.push((slot, place));
    }
}

impl HeadPlace {
    fn keys(&self) -> Vec<PlaceKey> {
        let mut indices = self.indices.iter();
        self.steps
            .iter()
            .map(|s| match s {
                PathStep::Field(i) | PathStep::Payload(i) => PlaceKey::Field(*i),
                PathStep::Index | PathStep::Key => match indices.next() {
                    Some(HeadIndex::Lit(n)) => PlaceKey::Lit(*n),
                    Some(HeadIndex::Back { from_end, min }) => PlaceKey::Back {
                        from_end: *from_end,
                        min: *min,
                    },
                    _ => PlaceKey::Any,
                },
            })
            .collect()
    }

    fn same(&self, other: &HeadPlace) -> bool {
        let same_index = |(a, b): (&HeadIndex, &HeadIndex)| match (a, b) {
            (HeadIndex::Back { from_end: x, .. }, HeadIndex::Back { from_end: y, .. }) => x == y,
            _ => a == b,
        };
        self.steps == other.steps && self.indices.iter().zip(&other.indices).all(same_index)
    }

    fn with(&self, step: PathStep, index: Option<HeadIndex>) -> HeadPlace {
        let mut p = self.clone();
        p.steps.push(step);
        p.indices.extend(index);
        p
    }

    /// The nodes of the indices, in order.
    fn index_nodes(&self, ir: &mut Ir, line: u32) -> Vec<ExprId> {
        let mut out = Vec::new();
        for (n, step) in self.steps.iter().enumerate() {
            if !matches!(step, PathStep::Index | PathStep::Key) {
                continue;
            }
            let kind = match self.indices[out.len()] {
                HeadIndex::Slot(x) => ExprKind::Var(PlaceRef::Local(x)),
                HeadIndex::Lit(i) => ExprKind::Const(Value::Int(i)),
                HeadIndex::Back { from_end: k, .. } => {
                    let list = HeadPlace {
                        place: self.place,
                        steps: self.steps[..n].to_vec(),
                        indices: self.indices[..out.len()].to_vec(),
                    };
                    let base = list.read(ir, line);
                    let len = ir.expr(
                        ExprKind::Method {
                            method: Method::Len,
                            base,
                            args: Vec::new(),
                        },
                        line,
                    );
                    let k = ir.expr(ExprKind::Const(Value::Int(k)), line);
                    ExprKind::Binary {
                        op: BinOp::Sub,
                        ty: Operand::Int,
                        lhs: len,
                        rhs: k,
                    }
                }
            };
            out.push(ir.expr(kind, line));
        }
        out
    }

    /// The expression that reads the place.
    fn read_kind(&self, ir: &mut Ir, line: u32) -> ExprKind {
        let mut indices = self.index_nodes(ir, line).into_iter();
        let mut kind = ExprKind::Var(self.place);
        for step in &self.steps {
            let base = ir.expr(kind, line);
            kind = match step {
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
                    index: indices.next().expect("添字"),
                },
            };
        }
        kind
    }

    fn read(&self, ir: &mut Ir, line: u32) -> ExprId {
        let kind = self.read_kind(ir, line);
        ir.expr(kind, line)
    }
}

/// Whether a pattern without names matches every value, so that nothing has to be taken out to test it.
fn matches_all(p: &Pat) -> bool {
    match p {
        Pat::Wild => true,
        Pat::Struct(fields, _) => fields.iter().all(|(_, p)| matches_all(p)),
        _ => false,
    }
}

impl Compiler<'_> {
    /// Whether `jump` and `end` can be written here: anywhere in a label but in a block argument and in `defer`.
    pub(super) fn can_leave_label(&self) -> bool {
        !self.in_fn()
            && !self.value_kinds.contains(&true)
            && self.cur.as_ref().is_none_or(|c| c.defer_at.is_none())
    }

    /// Compiles the body of a statement over a `&mut` place: nothing in it can stop.
    pub(super) fn in_head<R>(&mut self, on: bool, f: impl FnOnce(&mut Self) -> R) -> R {
        if !on {
            return f(self);
        }
        self.value_depth += 1;
        self.value_kinds.push(false);
        self.head_depths.push(self.value_depth);
        let r = f(self);
        self.head_depths.pop();
        self.value_kinds.pop();
        self.value_depth -= 1;
        r
    }

    /// `&mut place` written as the subject: the place and its type. The indices are stored in hidden variables by `out`.
    pub(super) fn head_place(
        &mut self,
        inner: &Expr,
        what: &str,
        out: &mut Vec<StmtId>,
    ) -> Option<(HeadPlace, Option<Ty>)> {
        let Some((module, name, path)) = stmt::place_of(inner) else {
            self.name_error(inner.pos(), DiagCode::MutRefNotPlace, what);
            self.expr(inner);
            return None;
        };
        let t = self.target(module.as_ref(), &name, &path, inner.pos())?;
        if let PlaceRef::Local(slot) = t.place {
            self.mark_read(slot);
            self.ctx().lets.assigned.insert(slot);
        }
        let mut indices = Vec::new();
        for (id, ty) in t.indices.iter().zip(&t.index_tys) {
            if let ExprKind::Const(Value::Int(n)) = self.ctx().ir.exprs[*id].kind
                && *ty == Ty::Int
            {
                indices.push(HeadIndex::Lit(n));
                continue;
            }
            let slot = self.hidden_local("at", ty.clone());
            self.push_stmt(
                out,
                StmtKind::Store {
                    place: PlaceRef::Local(slot),
                    value: *id,
                },
                inner.pos().line,
            );
            indices.push(HeadIndex::Slot(slot));
        }
        let place = HeadPlace {
            place: t.place,
            steps: t.steps,
            indices,
        };
        Some((place, t.ty))
    }

    /// The subject of `if let`, `while let` or `match`: `&mut place` or another expression. Gives its type, its value and,
    /// for a place, what the names of the patterns are taken from.
    pub(super) fn subject(
        &mut self,
        e: &Expr,
        what: &str,
        head: bool,
    ) -> (Option<Ty>, ExprId, Subject) {
        // An `if` that gives a value (`what` is empty) does not take a place
        let (Expr::MutRef(inner, at), false) = (e, what.is_empty()) else {
            let (ty, id) = if head { self.head(e) } else { self.expr(e) };
            let copy = stmt::place_of(e)
                .filter(|(m, n, _)| m.is_some() || self.var_exists(n))
                .map(|_| crate::syntax::canon::expr(e));
            return (ty, id, Subject::Value(copy));
        };
        let mut stmts = Vec::new();
        let Some((place, ty)) = self.head_place(inner, what, &mut stmts) else {
            let (_, id) = self.failed();
            return (None, id, Subject::Failed);
        };
        let line = at.line;
        let mut id = place.read(&mut self.ctx().ir, line);
        if !stmts.is_empty() {
            id = self.node(ExprKind::Block { stmts, value: id }, line);
        }
        (ty, id, Subject::Place(place, id))
    }

    /// The names a pattern has bound, for its subject: names of places for a `&mut` place, watched copies when declared with
    /// `mut` from another place.
    pub(super) fn bind_subject(&mut self, subject: &Subject, pat: &mut Pat, b: &Binding<'_>) {
        match subject {
            Subject::Failed | Subject::Value(None) => {}
            Subject::Value(Some(place)) => {
                for (_, slot, ty) in &b.0[b.1..] {
                    let c = self.cur.as_ref().expect("ラベルの中");
                    if matches!(c.muts.get(slot), Some(Some(_))) {
                        self.watch_copy(*slot, ty, place.clone());
                    }
                }
            }
            Subject::Place(place, id) => {
                let mut slots = Vec::new();
                self.name_places(pat, place, &mut slots);
                self.ctx()
                    .places
                    .by_expr
                    .entry(*id)
                    .or_default()
                    .extend(slots);
            }
        }
    }

    pub(super) fn watch_copy(&mut self, slot: u32, ty: &Option<Ty>, place: String) {
        if ty.as_ref().is_some_and(|t| !self.holds_iter(t)) {
            self.ctx().places.watch_copy(slot, place);
        }
    }

    /// Makes the names in `pat` stand for the parts of `place`, and leaves only the tests in `pat`.
    fn name_places(&mut self, pat: &mut Pat, place: &HeadPlace, slots: &mut Vec<u32>) {
        match pat {
            Pat::Bind(slot, _) => {
                self.name_place(*slot, place, slots);
                *pat = Pat::Wild;
            }
            Pat::At(slot, inner, _) => {
                self.name_place(*slot, place, slots);
                self.name_places(inner, place, slots);
                *pat = core::mem::replace(inner, Pat::Wild);
            }
            Pat::Some(p, _) | Pat::Result(_, p, _) => {
                self.name_places(p, &place.with(PathStep::Payload(0), None), slots);
            }
            Pat::Variant(_, args, _) => {
                for (i, p) in args.iter_mut().enumerate() {
                    self.name_places(p, &place.with(PathStep::Payload(i as u32), None), slots);
                }
            }
            Pat::Struct(fields, _) => {
                for (i, p) in fields.iter_mut() {
                    self.name_places(p, &place.with(PathStep::Field(*i), None), slots);
                }
            }
            Pat::List {
                pre, rest, post, ..
            } => {
                for (i, p) in pre.iter_mut().enumerate() {
                    let at = HeadIndex::Lit(i as i64);
                    self.name_places(p, &place.with(PathStep::Index, Some(at)), slots);
                }
                if let Some(rest) = rest {
                    let mut names = Vec::new();
                    rest.binds(&mut names);
                    for slot in names {
                        self.not_a_place(slot);
                    }
                }
                let (first, n) = (pre.len(), post.len());
                for (i, p) in post.iter_mut().enumerate() {
                    let at = HeadIndex::Back {
                        from_end: (n - i) as i64,
                        min: (first + i) as i64,
                    };
                    self.name_places(p, &place.with(PathStep::Index, Some(at)), slots);
                }
            }
            Pat::Or(alts, _) => {
                for p in alts {
                    self.name_places(p, place, slots);
                }
            }
            Pat::Kind(_, p, _) => self.name_places(p, place, slots),
            Pat::Wild | Pat::Lit(..) | Pat::IntRange(..) | Pat::None(_) => {}
        }
        if matches_all(pat) {
            *pat = Pat::Wild;
        }
    }

    fn not_a_place(&mut self, slot: u32) {
        let c = self.ctx();
        let name = c.locals[slot as usize].name.clone();
        let pos = c.decl_at.get(&slot).copied().unwrap_or_default();
        self.name_error(pos, DiagCode::MutRefNotPlace, &name);
    }

    pub(super) fn name_place(&mut self, slot: u32, place: &HeadPlace, slots: &mut Vec<u32>) {
        let c = self.ctx();
        if let Some(p) = c.places.of(slot) {
            // Bound by an earlier alternative of `|`, from another part of the value
            if !p.same(place) {
                let c = self.ctx();
                let name = c.locals[slot as usize].name.clone();
                let pos = c.decl_at.get(&slot).copied().unwrap_or_default();
                self.error(
                    pos,
                    DiagCode::MutRefConflict,
                    vec![("name", s(&name)), ("what", s("alternatives"))],
                );
            }
            return;
        }
        // The name can be written without `mut`
        if let Some(Some(at)) = c.muts.insert(slot, None) {
            let name = c.locals[slot as usize].name.clone();
            self.warn(at, DiagCode::UnusedMut, vec![("name", s(&name))]);
        }
        self.ctx().places.names.push((slot, place.clone()));
        slots.push(slot);
    }

    /// Records a write to a place, and reports one in the body of a `for` over the place.
    pub(super) fn note_place_write(
        &mut self,
        t: &TargetInfo,
        path: &[PathElem],
        (name, pos): (&str, Pos),
    ) {
        let places = &self.ctx().places;
        if places.is_empty() {
            return;
        }
        let keys: Vec<PlaceKey> = t
            .steps
            .iter()
            .zip(path)
            .map(|(step, p)| match (step, p) {
                (PathStep::Field(i) | PathStep::Payload(i), _) => PlaceKey::Field(*i),
                (_, PathElem::Index(Expr::Int(n, ..), _)) => PlaceKey::Lit(*n),
                _ => PlaceKey::Any,
            })
            .collect();
        let (root, full, through) = places.resolve(t.place, keys.clone());
        let clash = places.open.iter().any(|(place, over, elem)| {
            *place == root && !through.contains(elem) && overlap(over, &full)
        });
        if clash {
            self.head_conflict(pos, name);
        }
        self.ctx().places.writes.push(Written {
            place: t.place,
            keys,
            pos,
            name: name.to_string(),
            reported: clash,
        });
    }

    fn head_conflict(&mut self, pos: Pos, name: &str) {
        self.error(
            pos,
            DiagCode::MutRefConflict,
            vec![("name", s(name)), ("what", s("head"))],
        );
    }

    /// `for x in &mut xs`, `for i, x in &mut xs`, `for (k, v) in &mut m` (or `for k, v in &mut m`).
    #[inline(never)]
    pub(super) fn for_mut_stmt(
        &mut self,
        key: Option<&(String, Pos)>,
        (var, pat): ((&str, Pos), Option<&Pattern>),
        inner: &Expr,
        (body, label): (&[Stmt], Option<&LoopLabel>),
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let [key_mut, var_mut] = core::mem::take(&mut self.ctx().loop_muts);
        let head = self.head_place(inner, "for", out);
        let (place, ty) = match head {
            Some((p, t)) => (Some(p), t),
            None => (None, None),
        };
        // (index or key type, element type, whether it is a `map`)
        let (key_ty, elem, is_map) = match &ty {
            Some(Ty::List(t)) => (Some(Ty::Int), Some((**t).clone()), false),
            Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone()), true),
            Some(t) => {
                self.type_mismatch(inner.pos(), "list<_> | map<_, _>", &t.name());
                (None, None, false)
            }
            None => (None, None, false),
        };
        // Over a `map`, the pair is written as `(k, v)`
        let (key_pat, val_pat) = match (is_map && key.is_none(), pat) {
            (true, Some(Pattern::Tuple(pair, _))) if pair.len() == 2 => {
                (Some(&pair[0]), Some(&pair[1]))
            }
            (true, _) => {
                let shown = ty.as_ref().map(Ty::name).unwrap_or_default();
                self.type_mismatch(inner.pos(), "list<_>", &shown);
                (None, None)
            }
            (false, p) => (None, p),
        };
        let line = pos.line;
        let list = self.hidden_local(
            "over",
            match (&key_ty, is_map) {
                (Some(k), true) => Ty::list(k.clone()),
                _ => Ty::Int,
            },
        );
        let idx = self.hidden_local("next", Ty::Int);
        let at = self.hidden_local("at", key_ty.clone().unwrap_or(Ty::Int));
        let (iter, kind) = match &place {
            Some(p) => {
                let whole = p.read(&mut self.ctx().ir, line);
                let method = if is_map { Method::MapKeys } else { Method::Len };
                let size = self.node(
                    ExprKind::Method {
                        method,
                        base: whole,
                        args: Vec::new(),
                    },
                    line,
                );
                if is_map {
                    (size, ForKind::List)
                } else {
                    let zero = self.node(ExprKind::Const(Value::Int(0)), line);
                    (zero, ForKind::Range { end: size })
                }
            }
            None => (self.failed().1, ForKind::List),
        };

        self.ctx().scopes.push(HashMap::default());
        let mut first = Vec::new();
        if let Some((name, kpos)) = key {
            self.ctx().bind_mut = key_mut;
            let slot = self.declare_loop_var(name, *kpos, key_ty.clone());
            self.ctx().bind_mut = None;
            if name == var.0 && name != "_" {
                self.name_error(var.1, DiagCode::DuplicateName, var.0);
            }
            self.copy_index(slot, at, line, &mut first);
        }
        let mut b = crate::compile::expr::pattern::Binder::new();
        if let Some(p) = key_pat {
            let low = self.lower_pattern(p, key_ty.as_ref(), true, &mut b);
            self.bind_index(low.pat, at, line, &mut first);
        }
        let step = if is_map {
            PathStep::Key
        } else {
            PathStep::Index
        };
        let elem_place = place
            .as_ref()
            .map(|p| p.with(step, Some(HeadIndex::Slot(at))));
        self.ctx().bind_mut = if pat.is_none() { var_mut } else { None };
        let elem_slot =
            self.declare_loop_var(if pat.is_some() { "_" } else { var.0 }, var.1, elem.clone());
        self.ctx().bind_mut = None;
        let mut names = Vec::new();
        if let Some(p) = &elem_place {
            self.name_place(elem_slot, p, &mut names);
        }
        if let Some(p) = val_pat {
            let mut low = self.lower_pattern(p, elem.as_ref(), true, &mut b);
            let whole = HeadPlace {
                place: PlaceRef::Local(elem_slot),
                steps: Vec::new(),
                indices: Vec::new(),
            };
            self.name_places(&mut low.pat, &whole, &mut names);
        }
        self.ctx().places.by_var.insert(at, names);

        if let Some(p) = &place {
            let places = &mut self.ctx().places;
            let (root, keys, _) = places.resolve(p.place, p.keys());
            places.open.push((root, keys, elem_slot));
        }
        self.fn_loop_enter();
        self.ctx().next_loop = Some(LoopKind::For);
        let body = self.in_head(true, |c| c.loop_block(body, label));
        self.fn_loop_exit();
        if place.is_some() {
            self.ctx().places.open.pop();
        }
        self.ctx().scopes.pop();
        first.extend(body);
        self.push_stmt(
            out,
            StmtKind::For {
                iter,
                list,
                idx,
                var: at,
                key: None,
                kind,
                body: first,
            },
            line,
        );
    }

    /// Stores the index or key of the round in a variable the body can see.
    fn copy_index(&mut self, slot: u32, at: u32, line: u32, out: &mut Vec<StmtId>) {
        let value = self.node(ExprKind::Var(PlaceRef::Local(at)), line);
        let place = PlaceRef::Local(slot);
        self.push_stmt(out, StmtKind::Store { place, value }, line);
    }

    /// Binds the names of a pattern of a key (which holds only names, `_` and tuples).
    fn bind_index(&mut self, pat: Pat, at: u32, line: u32, out: &mut Vec<StmtId>) {
        match pat {
            Pat::Wild => {}
            Pat::Bind(slot, _) => self.copy_index(slot, at, line, out),
            pat => {
                let scrutinee = self.node(ExprKind::Var(PlaceRef::Local(at)), line);
                let arms = vec![crate::ir::MatchArm {
                    pat,
                    guard: None,
                    body: Vec::new(),
                    line,
                }];
                self.push_stmt(out, StmtKind::Match { scrutinee, arms }, line);
            }
        }
    }

    /// The end of a body: reports the writes that clash with a name used after them and the changes to copies that nothing
    /// reads, then turns the names of places into the places.
    pub(super) fn settle_places(&mut self, stmts: &[StmtId], last: Option<ExprId>) {
        let c = self.ctx();
        let places = core::mem::take(&mut c.places);
        if places.is_empty() {
            return;
        }
        if !places.writes.is_empty() {
            let mut among: Vec<u32> = places.names.iter().map(|(s, _)| *s).collect();
            among.extend(places.copies.iter().map(|(s, _)| *s));
            let copies: HashSet<u32> = places.copies.iter().map(|(s, _)| *s).collect();
            let found = crate::backend::live_after_writes(
                &c.ir,
                (stmts, last),
                c.locals.len() as u32,
                &among,
                &copies,
                crate::backend::Renewed {
                    by_expr: &places.by_expr,
                    by_var: &places.by_var,
                },
            );
            self.check_writes(&places, &found);
        }
        let ir = &mut self.ctx().ir;
        // A name can stand for a part of one bound before it, so the later ones go first
        for (slot, place) in places.names.iter().rev() {
            replace_name(ir, *slot, place);
        }
        // The variables themselves hold nothing
        for (slot, _) in &places.names {
            let name = self.ctx().hidden_name("$ref");
            self.ctx().locals[*slot as usize] = LocalInfo { name, ty: Ty::Unit };
        }
    }

    fn check_writes(&mut self, places: &Places, found: &[(Write, Vec<u32>)]) {
        let mut clashes: Vec<(Pos, &str)> = Vec::new();
        let mut lost: Vec<(Pos, &str, &str)> = Vec::new();
        let calls = self.dropped_calls();
        for (w, live) in found {
            let c = self.cur.as_ref().expect("ラベルの中");
            let (place, line, path, indices, action) = match w {
                Write::Stmt(id) => {
                    let st = &c.ir.stmts[*id];
                    match &st.kind {
                        StmtKind::Store { place, .. } => (*place, st.line, &[][..], &[][..], None),
                        StmtKind::Compound { place, .. } => {
                            (*place, st.line, &[][..], &[][..], None)
                        }
                        StmtKind::Mutate {
                            place,
                            path,
                            indices,
                            action,
                            ..
                        } => (*place, st.line, &path[..], &indices[..], Some(*action)),
                        _ => continue,
                    }
                }
                Write::Arg(id) => {
                    let e = &c.ir.exprs[*id];
                    let ExprKind::RefArg {
                        place,
                        path,
                        indices,
                    } = &e.kind
                    else {
                        continue;
                    };
                    (*place, e.line, &path[..], &indices[..], None)
                }
            };
            let mut at = indices.iter();
            let keys: Vec<PlaceKey> = path
                .iter()
                .map(|step| match step {
                    PathStep::Field(i) | PathStep::Payload(i) => PlaceKey::Field(*i),
                    PathStep::Index | PathStep::Key => {
                        match at.next().map(|id| &c.ir.exprs[*id].kind) {
                            Some(ExprKind::Const(Value::Int(n))) => PlaceKey::Lit(*n),
                            _ => PlaceKey::Any,
                        }
                    }
                })
                .collect();
            // Writes the compiler makes (the `let` itself, hidden variables) were not recorded
            let Some(written) = places
                .writes
                .iter()
                .find(|x| x.place == place && x.pos.line == line && x.keys.len() == keys.len())
            else {
                continue;
            };
            let (root, full, through) = places.resolve(place, keys);
            let clash = live.iter().any(|slot| {
                places.of(*slot).is_some_and(|p| {
                    let (r, k, _) = places.resolve(p.place, p.keys());
                    r == root && !through.contains(slot) && overlap(&k, &full)
                })
            });
            if clash && !written.reported {
                clashes.push((written.pos, &written.name));
            }
            if let PlaceRef::Local(slot) = place
                && let Some((_, from)) = places.copies.iter().find(|(s, _)| *s == slot)
                && !live.contains(&slot)
            {
                let gives_value = matches!(
                    action,
                    Some(Action::Pop | Action::Remove | Action::SwapRemove | Action::Drain)
                );
                let dropped = match w {
                    Write::Stmt(_) => !gives_value,
                    Write::Arg(id) => calls.contains(id),
                };
                if dropped {
                    lost.push((written.pos, &written.name, from));
                }
            }
        }
        clashes.sort_by_key(|(p, _)| (p.line, p.col));
        clashes.dedup_by_key(|(p, _)| *p);
        for (pos, name) in clashes {
            self.head_conflict(pos, name);
        }
        lost.sort_by_key(|(p, ..)| (p.line, p.col));
        lost.dedup_by_key(|(p, ..)| *p);
        for (pos, name, place) in lost {
            self.warn(
                pos,
                DiagCode::LostUpdate,
                vec![("name", s(name)), ("place", s(place))],
            );
        }
    }

    /// The only `&mut` argument of each call written as a statement (whose value is not used).
    fn dropped_calls(&self) -> HashSet<ExprId> {
        let ir = &self.cur.as_ref().expect("ラベルの中").ir;
        ir.stmts
            .iter_enumerated()
            .filter_map(|(_, st)| {
                let StmtKind::Eval(e) = st.kind else {
                    return None;
                };
                let (ExprKind::CallFn { args, .. } | ExprKind::CallTrait { args, .. }) =
                    &ir.exprs[e].kind
                else {
                    return None;
                };
                let mut refs = args
                    .iter()
                    .filter(|a| matches!(ir.exprs[**a].kind, ExprKind::RefArg { .. }));
                refs.next().copied().filter(|_| refs.next().is_none())
            })
            .collect()
    }
}

/// What the names of a pattern are taken from.
pub(super) enum Subject {
    /// A value; the place it was read from, as written.
    Value(Option<String>),
    /// A `&mut` place, and the expression that reads it to test the patterns.
    Place(HeadPlace, ExprId),
    /// A `&mut` that is not on a place (reported).
    Failed,
}

impl Subject {
    pub(super) fn is_mut(&self) -> bool {
        !matches!(self, Subject::Value(_))
    }
}

/// The names bound by a pattern: all of the binder, from this index on.
pub(super) struct Binding<'a>(pub(super) &'a [(String, u32, Option<Ty>)], pub(super) usize);

/// Turns the uses of the local variable `slot` into uses of `to`.
fn replace_name(ir: &mut Ir, slot: u32, to: &HeadPlace) {
    let this = PlaceRef::Local(slot);
    let reads: Vec<(ExprId, bool)> = ir
        .exprs
        .iter_enumerated()
        .filter_map(|(id, e)| match e.kind {
            ExprKind::Var(p) if p == this => Some((id, true)),
            ExprKind::RefArg { place, .. } if place == this => Some((id, false)),
            _ => None,
        })
        .collect();
    for (id, read) in reads {
        let line = ir.exprs[id].line;
        if read {
            let kind = to.read_kind(ir, line);
            ir.exprs[id].kind = kind;
            ir.movable.remove(&id);
            continue;
        }
        let mut first = to.index_nodes(ir, line);
        if let ExprKind::RefArg {
            place,
            path,
            indices,
        } = &mut ir.exprs[id].kind
        {
            *place = to.place;
            path.splice(0..0, to.steps.iter().copied());
            first.append(indices);
            *indices = first;
        }
    }
    let writes: Vec<StmtId> = ir
        .stmts
        .iter_enumerated()
        .filter_map(|(id, st)| match st.kind {
            StmtKind::Store { place, .. }
            | StmtKind::Compound { place, .. }
            | StmtKind::Mutate { place, .. }
                if place == this =>
            {
                Some(id)
            }
            _ => None,
        })
        .collect();
    for id in writes {
        let line = ir.stmts[id].line;
        let mut first = to.index_nodes(ir, line);
        let kind = core::mem::replace(&mut ir.stmts[id].kind, StmtKind::End);
        ir.stmts[id].kind = match kind {
            StmtKind::Store { value, .. } if to.steps.is_empty() => StmtKind::Store {
                place: to.place,
                value,
            },
            StmtKind::Compound { op, ty, value, .. } if to.steps.is_empty() => StmtKind::Compound {
                place: to.place,
                op,
                ty,
                value,
            },
            StmtKind::Store { value, .. } => StmtKind::Mutate {
                place: to.place,
                path: to.steps.clone(),
                indices: first,
                operands: vec![value],
                action: Action::Set,
            },
            StmtKind::Compound { op, value, .. } => StmtKind::Mutate {
                place: to.place,
                path: to.steps.clone(),
                indices: first,
                operands: vec![value],
                action: Action::Arith(op),
            },
            StmtKind::Mutate {
                path,
                mut indices,
                operands,
                action,
                ..
            } => {
                first.append(&mut indices);
                StmtKind::Mutate {
                    place: to.place,
                    path: to.steps.iter().copied().chain(path).collect(),
                    indices: first,
                    operands,
                    action,
                }
            }
            other => other,
        };
    }
}
