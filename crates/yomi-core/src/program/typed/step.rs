//! Turns the register-based code of a `fn` into its typed form, one instruction at a time, following the kinds of the
//! registers.

use core::cell::{Cell, RefCell};

use super::*;

/// The typed form of an instruction.
pub(crate) enum Made {
    Op(TypedOp),
    Make(u8, Make),
    Load(u8, Load),
    Store(Store),
    PushRef(TakenPlace),
    CallValue(ValueCall),
    RowMake(RowMake),
    Call {
        dst: u8,
        start: u8,
        f: u32,
        rows: CallRows,
    },
    Other(Other),
}

/// Turns the instructions of one `fn` into typed ones, following the kinds of the registers.
pub(super) struct TypedStep<'p> {
    pub(super) program: &'p Program,
    pub(super) fc: &'p FnCode,
    /// The types that `Kind::Val` numbers. The first stands for one that is not known.
    pub(super) types: RefCell<Vec<Ty>>,
    /// The kind of each register that is a local variable, also of an expanded `fn`.
    pub(super) declared: Vec<Option<Kind>>,
    use_rows: Rows,
    row_types: RefCell<Vec<RowType>>,
    slots: RefCell<Vec<RowAt>>,
    /// The types of the rows that the `MakeSome`s made, by position.
    somes: RefCell<Vec<(u32, u8)>>,
    /// The number of registers in use, with those of the rows.
    used: Cell<usize>,
    /// The instruction without a typed form that [`Self::flow`] gave up at.
    pub(super) stuck: Cell<Option<usize>>,
}

impl<'p> TypedStep<'p> {
    /// `None` if the variables do not fit in a frame.
    pub(super) fn new(program: &'p Program, fc: &'p FnCode, use_rows: Rows) -> Option<Self> {
        let mut step = Self {
            program,
            fc,
            types: RefCell::new(alloc::vec![Ty::Unit]),
            declared: Vec::new(),
            use_rows,
            row_types: RefCell::default(),
            slots: RefCell::default(),
            somes: RefCell::default(),
            used: Cell::new(fc.reg.regs as usize),
            stuck: Cell::new(None),
        };
        // A variable that is changed through a `&mut` parameter stays in the ordinary frame
        let mut shared = alloc::vec![false; fc.reg.regs as usize];
        let pushed = fc.reg.ops.iter().filter_map(|op| match op {
            RegOp::PushRef { place, .. } => Some(place),
            _ => None,
        });
        for place in pushed.chain(fc.reg.inlines.iter().flat_map(|s| &s.places)) {
            if let PlaceRef::Local(r) = place {
                *shared.get_mut(*r as usize)? = true;
            }
        }
        let mut declared = alloc::vec![None; fc.reg.regs as usize];
        let inner = fc.reg.inlines.iter().map(|s| {
            let inner = &*program.fns[s.f as usize];
            (s.base as usize, inner)
        });
        for (base, fc) in inner.chain([(0, fc)]) {
            // An `Option` that a call starts with would have to be counted there, as `Some` or as `None`
            let given = (fc.params + fc.captures) as usize;
            let counted =
                (0..given.min(fc.locals.len())).filter(|i| !FnCode::is_fixed(fc.fixed, *i));
            if use_rows == Rows::All
                && counted
                    .into_iter()
                    .any(|i| option_kind(&fc.locals[i].ty).is_some())
            {
                return None;
            }
            for (i, slot) in declared
                .iter_mut()
                .skip(base)
                .take(fc.locals.len())
                .enumerate()
            {
                let k = step.local_kind(fc, i);
                *slot = Some(match k {
                    Kind::Row(_) if shared[base + i] => step.val_kind(&fc.locals[i].ty),
                    k => k,
                });
            }
        }
        for (r, k) in declared.iter().enumerate() {
            if let Some(Kind::Row(t)) = k {
                step.slot(r as Reg, *t)?;
            }
        }
        step.declared = declared;
        Some(step)
    }

    pub(super) fn kind_of(&self, ty: &Ty) -> Kind {
        Kind::of_type(ty)
            .or_else(|| self.row_kind(ty))
            .unwrap_or_else(|| self.val_kind(ty))
    }

    fn val_kind(&self, ty: &Ty) -> Kind {
        let mut types = self.types.borrow_mut();
        let known = types.iter().skip(1).position(|t| t == ty);
        Kind::Val(match known {
            Some(i) => i as u32 + 1,
            None => {
                types.push(ty.clone());
                types.len() as u32 - 1
            }
        })
    }

    /// The kind of a type whose values are rows.
    fn row_kind(&self, ty: &Ty) -> Option<Kind> {
        if self.use_rows == Rows::None {
            return None;
        }
        let known = self.row_types.borrow().iter().position(|r| r.ty == *ty);
        if let Some(t) = known {
            return Some(Kind::Row(t as u8));
        }
        if let Some(k) = option_kind(ty).filter(|_| self.use_rows == Rows::All) {
            let mut rows = self.row_types.borrow_mut();
            let t = u8::try_from(rows.len()).ok()?;
            rows.push(RowType {
                ty: ty.clone(),
                decl: u32::MAX,
                kinds: [k].into(),
                // `Some`, as the rows that take its place
                zero: Value::Option(OptionValue(Some(crate::prelude::Shared::new(
                    k.kind().decode(0),
                )))),
                opt: true,
            });
            return Some(Kind::Row(t));
        }
        let Ty::Struct(name, args) = ty else {
            return None;
        };
        let decl = self.program.types.iter().position(|d| d.name == *name)?;
        let d = &self.program.types[decl];
        let TypeKind::Struct { fields } = &d.kind else {
            return None;
        };
        if fields.is_empty() || fields.len() > RowType::MAX_FIELDS {
            return None;
        }
        let kinds = fields
            .iter()
            .map(|(_, t)| {
                Kind8::of(Kind::of_type(&crate::value::subst(t, d, args))?)
                    .filter(|k| *k != Kind8::Unit)
            })
            .collect::<Option<_>>()?;
        let mut rows = self.row_types.borrow_mut();
        let t = u8::try_from(rows.len()).ok()?;
        rows.push(RowType {
            ty: ty.clone(),
            decl: decl as u32,
            kinds,
            zero: self.program.default_value(ty),
            opt: false,
        });
        Some(Kind::Row(t))
    }

    pub(super) fn row_len(&self, t: u8) -> u8 {
        self.row_types.borrow()[t as usize].kinds.len() as u8
    }

    pub(super) fn is_opt(&self, t: u8) -> bool {
        self.row_types.borrow()[t as usize].opt
    }

    /// [`Self::row_len`] for an instruction that counts the size of the row, or moves it out.
    pub(super) fn row_n(&self, t: u8) -> u8 {
        match self.is_opt(t) {
            true => self.row_len(t) | OPT,
            false => self.row_len(t),
        }
    }

    pub(super) fn row_field(&self, t: u8, f: u32) -> Option<Kind> {
        let rows = self.row_types.borrow();
        rows[t as usize].kinds.get(f as usize).map(|k| k.kind())
    }

    /// Where the row of type `t` in the register is. `None` if no register is left for it.
    pub(super) fn row_at(&self, r: Reg, t: u8) -> Option<RowAt> {
        let reg = u8::try_from(r).ok()?;
        let mut slots = self.slots.borrow_mut();
        if let Some(row) = slots.iter().find(|s| s.reg == reg && s.slot.t == t) {
            return Some(*row);
        }
        let at = self.used.get();
        let used = at + 1 + self.row_len(t) as usize;
        if used > FRAME {
            return None;
        }
        self.used.set(used);
        let row = RowAt {
            reg,
            slot: Slot { at: at as u8, t },
        };
        slots.push(row);
        Some(row)
    }

    /// Notes the type of the row that the `MakeSome` at `pc` makes.
    pub(super) fn note_some(&self, pc: usize, t: u8) {
        let mut made = self.somes.borrow_mut();
        if !made.contains(&(pc as u32, t)) {
            made.push((pc as u32, t));
        }
    }

    pub(super) fn some_at(&self, pc: usize) -> Option<u8> {
        let made = self.somes.borrow();
        made.iter()
            .find(|(at, _)| *at as usize == pc)
            .map(|(_, t)| *t)
    }

    /// The type of the rows of `Option`s that the register has held, if they are of one type.
    pub(super) fn opt_in(&self, r: Reg) -> Option<u8> {
        let slots = self.slots.borrow();
        let mut held = (slots.iter()).filter(|s| Reg::from(s.reg) == r && self.is_opt(s.slot.t));
        let t = held.next()?.slot.t;
        held.next().is_none().then_some(t)
    }

    /// One more word of the frame. `None` if there is no room.
    pub(super) fn word(&self) -> Option<u8> {
        let at = u8::try_from(self.used.get()).ok()?;
        self.used.set(self.used.get() + 1);
        Some(at)
    }

    pub(super) fn slot(&self, r: Reg, t: u8) -> Option<Slot> {
        self.row_at(r, t).map(|row| row.slot)
    }

    /// Where the row of a variable is, if it is one.
    pub(super) fn var_slot(&self, r: Reg) -> Option<Slot> {
        match self.declared.get(r as usize)? {
            Some(Kind::Row(t)) => self.slot(r, *t),
            _ => None,
        }
    }

    /// The variables of a `fn` with its registers from `base` that are rows.
    pub(super) fn row_vars(&self, fc: &FnCode, base: u32) -> Vec<RowVar> {
        (0..fc.locals.len())
            .filter_map(|i| {
                let reg = base as Reg + i as Reg;
                let slot = self.var_slot(reg)?;
                Some(RowVar {
                    reg: reg as u8,
                    slot,
                    n: self.row_len(slot.t),
                    counted: !FnCode::is_fixed(fc.fixed, i),
                    opt: self.is_opt(slot.t),
                })
            })
            .collect()
    }

    pub(super) fn regs(&self) -> u16 {
        self.used.get() as u16
    }

    /// The kind of a local variable. That of a `&mut` parameter is not used ([`PlaceRef::Ref`] is), and what it holds is
    /// left over from the caller.
    pub(super) fn local_kind(&self, fc: &FnCode, i: usize) -> Kind {
        if fc.refs.contains(&(i as u32)) {
            Kind::Unknown
        } else {
            self.kind_of(&fc.locals[i].ty)
        }
    }

    /// The type of the values of a kind, if known.
    pub(super) fn type_of(&self, k: Kind) -> Option<Ty> {
        Some(match k {
            Kind::Unit => Ty::Unit,
            Kind::Int => Ty::Int,
            Kind::Float => Ty::Float,
            Kind::Fixed => Ty::Fixed,
            Kind::Bool => Ty::Bool,
            Kind::Char => Ty::Char,
            Kind::Val(0) | Kind::Unknown | Kind::Stale => return None,
            Kind::Val(i) => self.types.borrow()[i as usize].clone(),
            Kind::Row(t) => self.row_types.borrow()[t as usize].ty.clone(),
        })
    }

    pub(super) fn ret_kind(&self, fc: &FnCode) -> Kind {
        fc.ret.as_ref().map_or(Kind::Unit, |t| self.kind_of(t))
    }

    /// The type of the field `f` of a `struct` or tuple.
    pub(super) fn field_type(&self, ty: &Ty, f: u32) -> Option<Ty> {
        match ty {
            Ty::Tuple(ts) => ts.get(f as usize).cloned(),
            Ty::Struct(name, args) => {
                let d = self.program.types.iter().find(|d| d.name == *name)?;
                let TypeKind::Struct { fields } = &d.kind else {
                    return None;
                };
                let (_, t) = fields.get(f as usize)?;
                Some(crate::value::subst(t, d, args))
            }
            _ => None,
        }
    }

    pub(super) fn walk_type(&self, ty: Option<Ty>, path: &[u32]) -> Option<Ty> {
        path.iter().try_fold(ty?, |t, &f| self.field_type(&t, f))
    }

    /// The type of the place of a `&mut` parameter where `pc` is.
    pub(super) fn ref_type(&self, pc: usize, k: u32) -> Option<Ty> {
        let own = &self.fc.refs;
        if let Some(&r) = own.get(k as usize) {
            return Some(self.fc.locals[r as usize].ty.clone());
        }
        let site = self.fc.reg.inline_at(pc)?;
        let i = site
            .places
            .iter()
            .position(|p| matches!(p, PlaceRef::Ref(t) if *t == k))?;
        let inner = &self.program.fns[site.f as usize];
        Some(inner.locals[*inner.refs.get(i)? as usize].ty.clone())
    }

    pub(super) fn place_type(&self, s: &State, pc: usize, place: PlaceRef) -> Option<Ty> {
        match place {
            PlaceRef::Local(r) => self.type_of(*s.get(r as usize)?),
            PlaceRef::Global(g) => Some(self.program.globals[g as usize].ty.clone()),
            PlaceRef::Host(_) => None,
            PlaceRef::Ref(k) => self.ref_type(pc, k),
        }
    }

    pub(super) fn states(&self, f: usize) -> Option<States> {
        if !self.program.zero_defaults(f) {
            return None;
        }
        let mut states = self.blank(Kind::Unit)?;
        let locals = self.fc.locals.len();
        for (i, slot) in states.kinds.iter_mut().take(locals).enumerate() {
            *slot = self.declared[i]?;
        }
        self.flow(states, &[0], None)
    }

    /// The states of a label whose typed form is entered at loops, each given as the ranges of its instructions, from the
    /// first of which it is entered. With them, the loops that are worth it: those whose instructions all have a typed
    /// form of their own, or are done without the ordinary form. One that runs an instruction as the ordinary form does
    /// is slower than that form.
    pub(super) fn loop_states(
        &self,
        mut sites: Vec<Vec<core::ops::Range<usize>>>,
        label: &InLabel<'_>,
    ) -> Option<(States, Vec<Vec<core::ops::Range<usize>>>)> {
        let locals = self.fc.locals.len();
        loop {
            if sites.is_empty() {
                return None;
            }
            let mut states = self.blank(Kind::Unknown)?;
            let heads: Vec<usize> = sites.iter().map(|s| s[0].start).collect();
            for &head in &heads {
                let free = label.free_at[head] as usize;
                let range = states.range(head);
                for (r, slot) in states.kinds[range].iter_mut().enumerate() {
                    *slot = match r {
                        r if r < locals => self.declared[r]?,
                        // A temporary in use holds a value that typed code does not know
                        r if r < free => ANY,
                        _ => Kind::Unknown,
                    };
                }
            }
            let mut inside = alloc::vec![false; self.fc.reg.ops.len()];
            for range in sites.iter().flatten() {
                inside.get_mut(range.clone())?.fill(true);
            }
            let label = InLabel {
                inside: &inside,
                ..*label
            };
            let states = self.flow(states, &heads, Some(&label))?;
            let own = |pc: usize| {
                !states.lost[pc]
                    && match &states.made[pc] {
                        Some(Made::Other(o)) => o.quick.is_some(),
                        Some(Made::CallValue(_)) => false,
                        _ => true,
                    }
            };
            let whole = |site: &Vec<core::ops::Range<usize>>| {
                let head = site[0].start;
                let in_use = states.at(head)?.get(locals..label.free_at[head] as usize)?;
                let typed = site.iter().all(|r| r.clone().all(own));
                Some(typed && in_use.iter().all(|k| *k == ANY) && self.is_worth(site, &states))
            };
            let n = sites.len();
            sites.retain(|s| whole(s) == Some(true));
            if sites.len() == n {
                return Some((states, sites));
            }
        }
    }

    /// Whether the loop is faster in the typed form. The loop of the label also runs the `fn`s it calls, and the one for
    /// values is slower than that of a `fn` on words. A call still gains more than that loses, unless the `fn` runs for long.
    fn is_worth(&self, site: &[core::ops::Range<usize>], states: &States) -> bool {
        let made = || site.iter().flat_map(|r| states.made[r.clone()].iter());
        let runs_long = |f: u32| self.program.fns[f as usize].reg.runs_long();
        let on_words = made().flatten().all(|m| match m {
            Made::Op(op) => super::on_words(op),
            Made::Call { .. } => true,
            _ => false,
        });
        on_words || !made().any(|m| matches!(m, Some(Made::Call { f, .. }) if runs_long(*f)))
    }

    /// Whether the `fn` has a typed form that needs no ordinary frame and no values.
    fn is_on_words(&self, f: u32) -> bool {
        let code = self.program.typed[f as usize].as_deref();
        code.is_some_and(|c| !c.real && !c.full && c.row_vars.is_empty() && c.ret.is_word())
    }

    /// States with nothing known. `None` if the code cannot have a typed form.
    fn blank(&self, kind: Kind) -> Option<States> {
        let fc = self.fc;
        let regs = fc.reg.regs as usize;
        let n = fc.reg.ops.len();
        if regs > FRAME || n == 0 || !fc.reg.defers.is_empty() {
            return None;
        }
        Some(States {
            regs,
            kinds: alloc::vec![kind; regs * n],
            made: (0..n).map(|_| None).collect(),
            nexts: alloc::vec![ENDS; n],
            slots: Vec::new(),
            rows: Vec::new(),
            lost: Vec::new(),
            wrote: Vec::new(),
        })
    }

    /// Follows the instructions from `starts`, whose states are given. In a label, an instruction without a typed form is
    /// one where typed code leaves, noted in [`States::lost`]; in a `fn`, the result is `None` then.
    fn flow(
        &self,
        mut states: States,
        starts: &[usize],
        label: Option<&InLabel<'_>>,
    ) -> Option<States> {
        let fc = self.fc;
        let regs = states.regs;
        let n = fc.reg.ops.len();
        if label.is_some() {
            states.lost = alloc::vec![false; n];
            states.wrote = alloc::vec![0; n];
        }
        // In a label: the instructions before which typed code leaves, since they go to an instruction that another way
        // reaches with other kinds ([`join`])
        let mut cut = alloc::vec![false; if label.is_some() { n } else { 0 }];
        let mut reached = alloc::vec![false; n];
        for &pc in starts {
            *reached.get_mut(pc)? = true;
        }
        // The instructions to look at (again). The first one is next, so that the ways to an instruction are mostly known
        // before it
        let mut due = reached.clone();
        let mut pc = starts.iter().copied().min()?;
        let (mut state, mut spare) = (alloc::vec![Kind::Unit; regs], Vec::with_capacity(regs));
        while pc < n {
            if !core::mem::take(&mut due[pc]) {
                pc += 1;
                continue;
            }
            state.copy_from_slice(&states.kinds[states.range(pc)]);
            let outside = label.is_some_and(|l| l.inside.get(pc) == Some(&false));
            let stepped = match cut.get(pc) {
                Some(true) => None,
                _ if outside => None,
                _ => self.step(pc, &mut state, &mut spare),
            };
            if let Some(lost) = states.lost.get_mut(pc) {
                *lost = false;
            }
            let (made, next) = match (stepped, label) {
                // Only a `fn` on words alone runs in the loop of the label as fast as in its own
                (Some((Made::Call { f, .. }, _)), Some(_)) if !self.is_on_words(f) => {
                    states.lost[pc] = true;
                    (Made::Op(TypedOp::Leave), ENDS)
                }
                (Some(step), _) => step,
                (None, Some(_)) => {
                    states.lost[pc] = true;
                    (Made::Op(TypedOp::Leave), ENDS)
                }
                (None, None) => {
                    self.stuck.set(Some(pc));
                    return None;
                }
            };
            states.made[pc] = Some(made);
            states.nexts[pc] = next;
            if let Some(wrote) = states.wrote.get_mut(pc) {
                let known = state.iter().rposition(|k| *k != Kind::Unknown);
                *wrote = known.map_or(0, |r| r as Reg + 1);
            }
            let fall = next.fall.then_some(pc + 1);
            let mut pc_next = pc + 1;
            for to in fall.into_iter().chain(next.to.map(|t| t as usize)) {
                let first = !core::mem::replace(reached.get_mut(to)?, true);
                let range = states.range(to);
                let slot = &mut states.kinds[range];
                let changed = match label {
                    None => {
                        if first {
                            slot.copy_from_slice(&state);
                        }
                        first || merge(slot, &state)
                    }
                    Some(label) => {
                        // What the temporaries that are free there hold is not read
                        let free = label
                            .free_at
                            .get(to)
                            .map_or(regs, |f| regs.min(*f as usize));
                        spare.clear();
                        spare.extend_from_slice(&state);
                        for k in &mut spare[free..] {
                            *k = if k.is_off_frame() {
                                Kind::Unknown
                            } else {
                                Kind::Stale
                            };
                        }
                        if first {
                            slot.copy_from_slice(&spare);
                        }
                        match merge_kept(slot, &spare).filter(|_| !first) {
                            _ if first => true,
                            Some(changed) => changed,
                            None => {
                                cut[pc] = true;
                                states.lost[pc] = true;
                                states.made[pc] = Some(Made::Op(TypedOp::Leave));
                                states.nexts[pc] = ENDS;
                                break;
                            }
                        }
                    }
                };
                if changed {
                    due[to] = true;
                    pc_next = pc_next.min(to);
                }
            }
            pc = pc_next;
        }
        states.slots = self.slots.borrow().clone();
        states.rows = self.row_types.borrow().clone();
        Some(states)
    }

    /// The typed form of the instruction at `pc` for registers of the kinds `s`, which are changed to those after it.
    /// `spare` is only room to work in.
    pub(super) fn step(
        &self,
        pc: usize,
        s: &mut State,
        spare: &mut Vec<Kind>,
    ) -> Option<(Made, Next)> {
        spare.clear();
        spare.extend_from_slice(s);
        if let Some((op, next)) = self.word_step(pc, spare) {
            s.copy_from_slice(spare);
            return Some((Made::Op(op), next));
        }
        if let Some((made, next)) = self.row_step(pc, s)? {
            return Some((made, next));
        }
        if let Some((dst, load)) = self.load(pc, s) {
            *s.get_mut(usize::from(dst))? = load.kind.kind();
            return Some((Made::Load(dst, load), FALL));
        }
        if let Some(store) = self.store(pc, s) {
            return Some((Made::Store(store), FALL));
        }
        if let Some(place) = self.taken_place(pc, s) {
            return Some((Made::PushRef(place), FALL));
        }
        if let Some(push) = self.push(pc, s) {
            self.other_step(pc, s)?;
            return Some((Made::Op(push), FALL));
        }
        if let RegOp::MakeStructAt {
            dst,
            ty,
            order,
            regs,
        } = &self.fc.reg.ops[pc]
            && !self.fc.reg.paths[*regs]
                .iter()
                .any(|&r| matches!(s.get(r as usize), Some(Kind::Row(_))))
        {
            let vars = self.vars_at(pc);
            let items = self.fc.reg.paths[*regs]
                .iter()
                .map(|&r| {
                    let k = *s.get(r as usize)?;
                    let known = !matches!(k, Kind::Unknown | Kind::Stale);
                    known.then_some((u8::try_from(r).ok()?, k, r >= vars))
                })
                .collect::<Option<_>>()?;
            // Also follows what the instruction does to the registers
            self.other_step(pc, s)?;
            let make = Make {
                ty: *ty,
                order: *order,
                items,
            };
            return Some((Made::Make((*dst).try_into().ok()?, make), FALL));
        }
        let call = self.value_call(pc, s);
        let (other, next) = self.other_step(pc, s)?;
        if other.is_on_frame()
            && let Some((dst, src)) = match self.fc.reg.ops[pc] {
                RegOp::Dup { dst, src } => Some((dst, src)),
                // One of a variable leaves the value there
                RegOp::Move { dst, src } if u32::from(src) < self.vars_at(pc) => Some((dst, src)),
                _ => None,
            }
        {
            let (dst, src) = (dst.try_into().ok()?, src.try_into().ok()?);
            return Some((Made::Op(TypedOp::Dup { dst, src }), next));
        }
        Some(match call {
            Some(mut call) => {
                call.kinds = call.kinds.map(|(args, _)| (args, s[usize::from(call.dst)]));
                call.kinds = call.kinds.filter(|(_, ret)| ret.is_off_frame());
                call.rows = CallRows {
                    args: other.spill_rows.clone(),
                    ret: other.load_rows.first().map(|row| row.slot),
                };
                call.other = other;
                (Made::CallValue(call), next)
            }
            None => (Made::Other(other), next),
        })
    }

    /// The call of a function value, but for what [`Self::other_step`] finds.
    fn value_call(&self, pc: usize, s: &State) -> Option<ValueCall> {
        let RegOp::CallValue {
            dst,
            callee,
            start,
            n,
        } = self.fc.reg.ops[pc]
        else {
            return None;
        };
        let args = s.get(start as usize..(start + n) as usize)?;
        let off_frame = args.iter().all(|k| k.is_off_frame() && *k != Kind::Unknown);
        Some(ValueCall {
            dst: dst.try_into().ok()?,
            callee: callee.try_into().ok()?,
            start: start.try_into().ok()?,
            n: n.try_into().ok()?,
            kinds: off_frame.then(|| (args.into(), Kind::Unknown)),
            rows: CallRows::default(),
            other: Other::default(),
        })
    }

    fn push(&self, pc: usize, s: &State) -> Option<TypedOp> {
        let RegOp::Mutate {
            place: PlaceRef::Local(list),
            plan,
            start,
        } = &self.fc.reg.ops[pc]
        else {
            return None;
        };
        let (path, Action::Push) = &self.fc.reg.plans[*plan] else {
            return None;
        };
        let kind = match *s.get(*start as usize)? {
            Kind::Unknown | Kind::Stale | Kind::Row(_) => return None,
            k => Kind8::of(k),
        };
        let is_list = matches!(s.get(*list as usize)?, Kind::Val(_));
        (path.is_empty() && is_list).then_some(TypedOp::Push {
            list: (*list).try_into().ok()?,
            src: (*start).try_into().ok()?,
            kind,
        })
    }

    pub(super) fn load(&self, pc: usize, s: &State) -> Option<(u8, Load)> {
        let (dst, place, path): (_, _, &[u32]) = match &self.fc.reg.ops[pc] {
            RegOp::LoadField { dst, place, path } => (*dst, *place, &self.fc.reg.paths[*path]),
            RegOp::LoadGlobal { dst, g } => (*dst, PlaceRef::Global(*g), &[]),
            RegOp::LoadRef { dst, k } => (*dst, PlaceRef::Ref(*k), &[]),
            _ => return None,
        };
        if self.is_row(s, place) {
            return None;
        }
        let t = self.walk_type(self.place_type(s, pc, place), path)?;
        let kind = Kind8::of(Kind::of_type(&t)?)?;
        // The ordinary frame must not keep a value where the word is written
        s.get(dst as usize).filter(|k| k.is_off_frame())?;
        let load = Load {
            place,
            path: path.into(),
            kind,
            keep: None,
        };
        Some((dst.try_into().ok()?, load))
    }

    pub(super) fn store(&self, pc: usize, s: &State) -> Option<Store> {
        let mut path = Vec::new();
        let (place, src, op, charged) = match &self.fc.reg.ops[pc] {
            RegOp::StoreRef { k, src } => (PlaceRef::Ref(*k), *src, None, false),
            RegOp::StoreGlobal { g, src } => (PlaceRef::Global(*g), *src, None, false),
            RegOp::Mutate { place, plan, start } => {
                let (steps, action) = &self.fc.reg.plans[*plan];
                let op = match action {
                    Action::Set => None,
                    Action::Arith(op) => Some(*op),
                    _ => return None,
                };
                let next;
                (path, next) = self.word_path(s, steps, *start)?;
                (*place, next, op, true)
            }
            _ => return None,
        };
        if self.is_row(s, place) {
            return None;
        }
        let t =
            path.iter()
                .try_fold(self.place_type(s, pc, place)?, |t, (step, _)| match step {
                    PathStep::Field(i) => self.field_type(&t, *i),
                    _ => item(Some(t)),
                })?;
        let kind = Kind::of_type(&t)?;
        (*s.get(src as usize)? == kind).then_some(Store {
            place,
            path: path.into(),
            op,
            src: src.try_into().ok()?,
            kind,
            charged,
            keep: None,
        })
    }

    /// The steps with the registers of their indices, which are words from `start`, and the register after them.
    fn word_path(
        &self,
        s: &State,
        steps: &[PathStep],
        start: Reg,
    ) -> Option<(Vec<(PathStep, u8)>, Reg)> {
        let mut next = start;
        let path = steps.iter().map(|step| {
            let index = match step {
                PathStep::Field(_) => 0,
                PathStep::Index if s.get(next as usize)? == &Kind::Int => {
                    next += 1;
                    u8::try_from(next - 1).ok()?
                }
                _ => return None,
            };
            Some((*step, index))
        });
        let path = path.collect::<Option<_>>()?;
        Some((path, next))
    }

    fn taken_place(&self, pc: usize, s: &State) -> Option<TakenPlace> {
        let RegOp::PushRef { place, plan, start } = &self.fc.reg.ops[pc] else {
            return None;
        };
        // The callee would change the variable where the word is not seen
        if let PlaceRef::Local(r) = place
            && !matches!(s.get(*r as usize)?, Kind::Val(_))
        {
            return None;
        }
        let (path, _) = self.word_path(s, &self.fc.reg.plans[*plan].0, *start)?;
        Some(TakenPlace {
            place: *place,
            path: path.into(),
        })
    }

    /// Whether the place is a variable that is a row.
    fn is_row(&self, s: &State, place: PlaceRef) -> bool {
        matches!(place, PlaceRef::Local(r) if matches!(s.get(r as usize), Some(Kind::Row(_))))
    }

    /// See [`crate::vm::Vm::vars_of`].
    pub(super) fn vars_at(&self, pc: usize) -> u32 {
        match self.fc.reg.inline_at(pc) {
            Some(site) => site.base + self.program.fns[site.f as usize].reg.vars,
            None => self.fc.reg.vars,
        }
    }

    /// Whether the call of an expanded `fn`, and its `return`, are on words and arguments alone.
    pub(super) fn typed_call(&self, at: &InlineSite) -> bool {
        let fc = &self.program.fns[at.f as usize];
        self.program.zero_defaults(at.f as usize)
            && (at.n as usize..fc.locals.len()).all(|i| {
                let k = self.declared.get(at.base as usize + i).copied().flatten();
                k.is_some_and(|k| k.is_word() || matches!(k, Kind::Row(_)))
            })
    }
}

/// The type of the elements of a `list`.
pub(super) fn item(list: Option<Ty>) -> Option<Ty> {
    match list {
        Some(Ty::List(t)) => Some((*t).clone()),
        _ => None,
    }
}

/// Whether the variables are all words.
pub(super) fn all_words(locals: &[LocalInfo]) -> bool {
    locals.iter().all(|l| Kind::of_type(&l.ty).is_some())
}

/// The kind of the number in an `Option` that is a row.
pub(super) fn option_kind(ty: &Ty) -> Option<Kind8> {
    let Ty::Option(inner) = ty else {
        return None;
    };
    Kind8::of(Kind::of_type(inner)?).filter(|k| *k != Kind8::Unit)
}
