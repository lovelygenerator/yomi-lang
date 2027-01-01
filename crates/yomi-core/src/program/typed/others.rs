//! The instructions run as in the ordinary form ([`TypedOp::Other`]).

use super::step::item;
use super::*;

impl TypedStep<'_> {
    /// An instruction run as in the ordinary form ([`TypedOp::Other`]).
    pub(super) fn other_step(&self, pc: usize, s: &mut State) -> Option<(Other, Next)> {
        let vars = self.vars_at(pc);
        let reg = &self.fc.reg;
        // What a temporary holds is not known after the instruction took it
        let base = match reg.ops[pc] {
            RegOp::Index { base: r, .. }
            | RegOp::MapGet { map: r, .. }
            | RegOp::MapHas { map: r, .. } => s.get(r as usize).copied(),
            _ => None,
        };
        let mut o = OtherUse {
            step: self,
            s,
            vars,
            spill: Vec::new(),
            load: Vec::new(),
            spill_rows: Vec::new(),
            load_rows: Vec::new(),
        };
        let mut next = FALL;
        let to = |to: u32| Next {
            fall: true,
            to: Some(to),
        };
        match &reg.ops[pc] {
            RegOp::Const { dst, .. } => o.put(*dst, None)?,
            // Reached where a temporary still holds a value, which a word would not replace
            RegOp::Int { dst, .. } => o.put(*dst, Some(Ty::Int))?,
            RegOp::AddI { dst, a, b }
            | RegOp::SubI { dst, a, b }
            | RegOp::MulI { dst, a, b }
            | RegOp::DivI { dst, a, b }
            | RegOp::RemI { dst, a, b } => {
                o.read(*a)?;
                o.read(*b)?;
                o.put(*dst, Some(Ty::Int))?;
            }
            RegOp::AddIK { dst, a, .. }
            | RegOp::SubIK { dst, a, .. }
            | RegOp::MulIK { dst, a, .. }
            | RegOp::DivIK { dst, a, .. }
            | RegOp::RemIK { dst, a, .. } => {
                o.read(*a)?;
                o.put(*dst, Some(Ty::Int))?;
            }
            RegOp::Dup { dst, src } => {
                let t = o.read(*src)?;
                o.put(*dst, t)?;
            }
            RegOp::Move { dst, src } => {
                let t = o.own(*src)?;
                o.put(*dst, t)?;
            }
            RegOp::Take { dst, src, .. } => {
                let t = o.take(*src)?;
                o.put(*dst, t)?;
            }
            RegOp::SetMove { dst, src } => {
                let t = o.take(*src)?;
                o.replace_row(*dst)?;
                o.put(*dst, t)?;
            }
            RegOp::Set { dst, src } => {
                let t = o.read(*src)?;
                o.replace_row(*dst)?;
                o.put(*dst, t)?;
            }
            RegOp::Clear { r } => {
                o.take(*r)?;
            }
            RegOp::KeyBetter { dst, key, best, .. } => {
                o.own(*key)?;
                o.own(*best)?;
                o.put(*dst, Some(Ty::Bool))?;
            }
            RegOp::CheckDepth { a, .. } => {
                o.read(*a)?;
            }
            RegOp::LoadGlobal { dst, g } => {
                let t = self.program.globals[*g as usize].ty.clone();
                o.put(*dst, Some(t))?;
            }
            RegOp::LoadRef { dst, k } => {
                let t = self.ref_type(pc, *k)?;
                o.put(*dst, Some(t))?;
            }
            RegOp::StoreRef { src, .. } => {
                o.own(*src)?;
            }
            RegOp::PushRef { place, plan, start } => {
                // The callee would change the variable where the word is not seen
                if let PlaceRef::Local(r) = place
                    && !matches!(o.s.get(*r as usize)?, Kind::Val(_))
                {
                    return None;
                }
                let n = reg.plans[*plan]
                    .0
                    .iter()
                    .filter(|p| matches!(p, PathStep::Index | PathStep::Key))
                    .count();
                o.take_all(*start, n)?;
            }
            RegOp::LoadField { dst, place, path } => {
                if let PlaceRef::Local(r) = place {
                    o.read(*r as Reg)?;
                }
                let t = self.place_type(o.s, pc, *place);
                o.put(*dst, self.walk_type(t, &reg.paths[*path]))?;
            }
            RegOp::GetField { dst, src, field } => {
                let t = o.own(*src)?;
                o.put(*dst, self.walk_type(t, &[*field]))?;
            }
            RegOp::Index { dst, base, index } => {
                let t = match o.own(*base)? {
                    Some(Ty::List(t) | Ty::Map(_, t)) => Some((*t).clone()),
                    _ => None,
                };
                o.own(*index)?;
                o.put(*dst, t)?;
            }
            RegOp::IndexConst {
                dst,
                k,
                index,
                path,
            } => {
                let path = &reg.paths[*path];
                let t = const_item_type(&reg.consts[*k], path);
                let more = path.iter().filter(|&&s| s == NEXT_INDEX).count();
                for r in *index..=*index + more as Reg {
                    o.own(r)?;
                }
                o.put(*dst, t)?;
            }
            RegOp::IndexField {
                dst,
                list,
                index,
                path,
            }
            | RegOp::LoadIndexField {
                dst,
                list,
                index,
                path,
            } => {
                let t = item(o.read(*list)?);
                o.read(*index)?;
                o.put(*dst, self.walk_type(t, &reg.paths[*path]))?;
            }
            RegOp::Len { dst, a } => {
                o.own(*a)?;
                o.put(*dst, Some(Ty::Int))?;
            }
            RegOp::IsEmpty { dst, a } => {
                o.own(*a)?;
                o.put(*dst, Some(Ty::Bool))?;
            }
            RegOp::MatchLit { src, next: end, .. }
            | RegOp::MatchSome { src, next: end }
            | RegOp::MatchNone { src, next: end }
            | RegOp::MatchResult { src, next: end, .. }
            | RegOp::MatchVariant { src, next: end, .. } => {
                o.read(*src)?;
                next = to(*end);
            }
            RegOp::Payload { dst, src, i } => {
                let t = o.read(*src)?;
                o.put(*dst, t.and_then(|t| self.payload_type(pc, *src, *i, &t)))?;
            }
            RegOp::ForNext {
                list,
                idx,
                var,
                end,
            }
            | RegOp::ForNextBack {
                list,
                idx,
                var,
                body: end,
            } => {
                let t = item(o.read(*list)?);
                o.update(*idx)?;
                o.update(*var)?;
                o.put(*var, t)?;
                next = to(*end);
            }
            RegOp::ForNextAt {
                list,
                idx,
                var,
                key,
                end,
            } => {
                let t = item(o.read(*list)?);
                for r in [idx, key, var] {
                    o.update(*r)?;
                }
                o.put(*var, t)?;
                next = to(*end);
            }
            RegOp::MapCompact { map } => {
                o.read(*map)?;
            }
            RegOp::ForMapNext {
                map,
                idx,
                key,
                var,
                end,
            } => {
                o.read(*map)?;
                for r in [idx, key, var] {
                    o.update(*r)?;
                }
                next = to(*end);
            }
            RegOp::Mutate { place, plan, start } => {
                let (path, action) = &reg.plans[*plan];
                let n = path
                    .iter()
                    .filter(|p| matches!(p, PathStep::Index | PathStep::Key))
                    .count()
                    + match action {
                        Action::Clear | Action::Shuffle | Action::Pop => 0,
                        Action::Insert | Action::Swap | Action::Drain => 2,
                        _ => 1,
                    };
                o.take_all(*start, n)?;
                if let PlaceRef::Local(r) = place {
                    o.update(*r as Reg)?;
                }
            }
            RegOp::Taken { dst } => o.put(*dst, None)?,
            RegOp::MakeSome { dst, a } => {
                let t = o.own(*a)?.map(|t| Ty::Option(Shared::new(t)));
                o.put(*dst, t)?;
            }
            RegOp::MakeResult { dst, a, .. } => {
                o.own(*a)?;
                o.put(*dst, None)?;
            }
            RegOp::MakeList { dst, start, n } => {
                let first = (*n > 0).then(|| o.take_all(*start, *n as usize));
                let t = match first {
                    Some(ts) => ts?.swap_remove(0).map(|t| Ty::List(Shared::new(t))),
                    None => None,
                };
                o.put(*dst, t)?;
            }
            RegOp::MakeTuple { dst, start, n } => {
                let ts: Option<Vec<Ty>> = o.take_all(*start, *n as usize)?.into_iter().collect();
                o.put(*dst, ts.map(|ts| Ty::Tuple(ts.into())))?;
            }
            RegOp::MakeStruct {
                dst,
                start,
                ty,
                order,
            } => {
                o.take_all(*start, reg.orders[*order].len())?;
                o.put(*dst, self.plain_struct(*ty))?;
            }
            RegOp::MakeStructAt { dst, ty, regs, .. } => {
                for r in &reg.paths[*regs] {
                    o.own(*r as Reg)?;
                }
                o.put(*dst, self.plain_struct(*ty))?;
            }
            RegOp::UpdateStruct {
                dst,
                base,
                start,
                order,
            } => {
                o.take_all(*start, reg.orders[*order].len())?;
                let t = o.own(*base)?;
                o.put(*dst, t)?;
            }
            RegOp::MakeEnum { dst, start, n, .. } => {
                o.take_all(*start, *n as usize)?;
                o.put(*dst, None)?;
            }
            RegOp::MapGet { dst, map, key } => {
                let t = match o.own(*map)? {
                    Some(Ty::Map(_, t)) => Some(Ty::Option(t)),
                    _ => None,
                };
                o.own(*key)?;
                o.put(*dst, t)?;
            }
            RegOp::MapHas { dst, map, key } => {
                o.own(*map)?;
                o.own(*key)?;
                o.put(*dst, Some(Ty::Bool))?;
            }
            RegOp::Num { op, dst, args } => {
                use crate::value::numeric::{arity, result_type};
                let mut types: [Option<Ty>; 5] = Default::default();
                let n = arity(*op) + 1;
                for (r, t) in args[..n].iter().zip(&mut types) {
                    let k = *o.s.get(*r as usize)?;
                    if !k.is_word() {
                        return None;
                    }
                    *t = o.read(*r)?;
                }
                o.put(*dst, result_type(*op, &types[..n]))?;
            }
            RegOp::Str { op, dst, args } => {
                use crate::value::strops::{STR_METHODS, arity};
                for r in &args[..=arity(*op)] {
                    o.read(*r)?;
                }
                let sig = STR_METHODS.iter().find(|(_, m, ..)| m == op);
                o.put(*dst, sig.map(|(.., ret)| ret()))?;
            }
            RegOp::ListOp { op, dst, a, b } => {
                let t = o.own(*a)?;
                if op.has_arg() && a != b {
                    o.own(*b)?;
                }
                let t = match (op, t) {
                    (ListOp::First | ListOp::Last | ListOp::Get, Some(Ty::List(t))) => {
                        Some(Ty::Option(t))
                    }
                    _ => None,
                };
                o.put(*dst, t)?;
            }
            RegOp::Eq { dst, a, b } | RegOp::Ne { dst, a, b } => {
                o.own(*a)?;
                o.own(*b)?;
                o.put(*dst, Some(Ty::Bool))?;
            }
            RegOp::Ord { op, dst, args } => {
                o.own(args[0])?;
                let is_order = matches!(op, OrdOp::Cmp | OrdOp::Then | OrdOp::Reverse);
                if matches!(op, OrdOp::Cmp | OrdOp::Then) {
                    o.own(args[1])?;
                }
                o.put(*dst, if is_order { None } else { Some(Ty::Bool) })?;
            }
            RegOp::ToStr { dst, a } => {
                o.own(*a)?;
                o.put(*dst, Some(Ty::Str))?;
            }
            RegOp::Concat { dst, start, n } => {
                o.take_all(*start, *n as usize)?;
                o.put(*dst, Some(Ty::Str))?;
            }
            RegOp::IdField { dst, src, .. } => {
                o.own(*src)?;
                o.put(*dst, Some(Ty::Str))?;
            }
            RegOp::Range { dst, a, b } => {
                o.read(*a)?;
                o.read(*b)?;
                o.put(*dst, Some(Ty::List(Shared::new(Ty::Int))))?;
            }
            RegOp::Random { dst, a, b } => {
                o.read(*a)?;
                o.read(*b)?;
                o.put(*dst, Some(Ty::Int))?;
            }
            RegOp::RandomFloat { dst } => o.put(*dst, Some(Ty::Float))?,
            RegOp::ArithFieldsI { dst, src, .. } => {
                o.read(*src)?;
                o.put(*dst, Some(Ty::Int))?;
            }
            RegOp::MakeFn { dst, start, n, .. } => {
                o.take_all(*start, *n as usize)?;
                o.put(*dst, None)?;
            }
            RegOp::Iter { op, dst, args } => {
                // It also reads the arguments it does not use, which are register 0
                if args[1..].contains(&0) && vars == 0 {
                    return None;
                }
                o.own(args[0])?;
                let mut given = [None, None];
                for (t, r) in given.iter_mut().zip(&args[1..]) {
                    // One that is not used may hold nothing to read
                    let empty = matches!(o.s.first(), Some(Kind::Unknown | Kind::Stale));
                    if *r != 0 || !empty {
                        *t = o.own(*r)?;
                    }
                }
                let t = match op {
                    IterOp::Count => Some(Ty::Int),
                    IterOp::Any | IterOp::All => Some(Ty::Bool),
                    IterOp::Position => Some(Ty::option(Ty::Int)),
                    IterOp::Fold => given[0].take(),
                    _ => None,
                };
                o.put(*dst, t)?;
            }
            RegOp::ForIter {
                it,
                idx,
                var,
                key,
                end,
            } => {
                for r in [it, idx, var, key] {
                    o.update(*r)?;
                }
                next = to(*end);
            }
            RegOp::CallQuery { dst, start, n, .. } => {
                o.take_all(*start, *n as usize)?;
                o.put(*dst, None)?;
            }
            RegOp::CallValue {
                dst,
                callee,
                start,
                n,
            } => {
                let Some(Ty::Fn(_, ret)) = o.take(*callee)? else {
                    return None;
                };
                o.take_all(*start, *n as usize)?;
                o.put(*dst, Some((*ret).clone()))?;
            }
            RegOp::MakeMap { dst, start, n } => {
                let ts = o.take_all(*start, *n as usize * 2)?;
                let t = match &ts[..] {
                    [Some(k), Some(v), ..] => {
                        Some(Ty::Map(Shared::new(k.clone()), Shared::new(v.clone())))
                    }
                    _ => None,
                };
                o.put(*dst, t)?;
            }
            RegOp::MapKeys { dst, map } | RegOp::MapValues { dst, map } => {
                let t = match (o.own(*map)?, &reg.ops[pc]) {
                    (Some(Ty::Map(k, _)), RegOp::MapKeys { .. }) => Some(Ty::List(k)),
                    (Some(Ty::Map(_, v)), _) => Some(Ty::List(v)),
                    _ => None,
                };
                o.put(*dst, t)?;
            }
            RegOp::MapField { dst, list, path } => {
                let t = self.walk_type(item(o.own(*list)?), &reg.paths[*path]);
                o.put(*dst, t.map(|t| Ty::List(Shared::new(t))))?;
            }
            RegOp::ListContains { dst, list, item } => {
                o.own(*list)?;
                o.own(*item)?;
                o.put(*dst, Some(Ty::Bool))?;
            }
            RegOp::ListDedup { dst, list } => {
                let t = o.own(*list)?;
                o.put(*dst, t)?;
            }
            RegOp::ListReverse { dst, list } => {
                let t = o.own(*list)?;
                o.put(*dst, t)?;
            }
            RegOp::ListChoose { dst, list } => {
                let t = item(o.own(*list)?);
                o.put(*dst, t.map(|t| Ty::Option(Shared::new(t))))?;
            }
            RegOp::ListSum { dst, list, kind } => {
                o.own(*list)?;
                let t = match kind {
                    0 => Ty::Int,
                    1 => Ty::Float,
                    2 => Ty::Fixed,
                    _ => return None,
                };
                o.put(*dst, Some(t))?;
            }
            RegOp::ListSortBy { dst, list, keys } => {
                let t = o.own(*list)?;
                if keys != list {
                    o.own(*keys)?;
                }
                o.put(*dst, t)?;
            }
            RegOp::ListExtreme {
                dst, list, keys, ..
            } => {
                let t = item(o.own(*list)?);
                if keys != list {
                    o.own(*keys)?;
                }
                o.put(*dst, t.map(|t| Ty::Option(Shared::new(t))))?;
            }
            RegOp::InlineCall { site } => {
                let at = &reg.inlines[*site as usize];
                let fc = &*self.program.fns[at.f as usize];
                if !self.program.zero_defaults(at.f as usize) {
                    return None;
                }
                self.args_fit(o.s, fc, at.args, at.n)?;
                for i in 0..at.n as usize {
                    let from = at.args + i as Reg;
                    if fc.refs.contains(&(i as u32)) {
                        // What is left over in the ordinary frame is counted, and has to be as small as a word
                        o.spill.push((from.try_into().ok()?, Kind::Unit));
                    } else {
                        o.take(from)?;
                    }
                }
                for (i, l) in fc.locals.iter().enumerate() {
                    let to = (at.base as usize + i) as Reg;
                    if fc.refs.contains(&(i as u32)) {
                        *o.s.get_mut(to as usize)? = Kind::Unknown;
                    } else {
                        o.put(to, Some(l.ty.clone()))?;
                    }
                }
                next = Next {
                    fall: false,
                    to: Some(at.start),
                };
            }
            RegOp::InlineReturn { site, src } => {
                let at = &reg.inlines[*site as usize];
                let fc = &*self.program.fns[at.f as usize];
                if let Some(src) = src {
                    o.take(*src)?;
                }
                for i in 0..fc.locals.len() as Reg {
                    // The ordinary instruction reads their sizes
                    if matches!(o.s.get((at.base as Reg + i) as usize)?, Kind::Row(_)) {
                        o.read(at.base as Reg + i)?;
                    }
                }
                let end = (at.base + fc.reg.regs) as usize;
                for k in o.s.get_mut(at.base as usize..end)? {
                    *k = Kind::Unit;
                }
                if src.is_some() {
                    o.put(at.dst, Some(fc.ret.clone()?))?;
                }
                next = Next {
                    fall: false,
                    to: Some(at.call + 1),
                };
            }
            _ => return None,
        }
        let mut other = Other {
            spill: o.spill.into(),
            load: o.load.into(),
            spill_rows: o.spill_rows.into(),
            load_rows: o.load_rows.into(),
            vars: vars as u16,
            quick: None,
        };
        other.quick = self.quick(pc, (s, base), &other);
        Some((other, next))
    }

    /// The type of the content `i` of the value of type `t` in `src`, which the nearest instruction before `pc` that
    /// matches `src` has tested.
    fn payload_type(&self, pc: usize, src: Reg, i: u32, t: &Ty) -> Option<Ty> {
        let tested = || self.fc.reg.ops[..pc].iter().rev();
        match t {
            Ty::Option(t) if i == 0 => Some((**t).clone()),
            Ty::Result(t, e) if i == 0 => {
                let ok = tested().find_map(|op| match op {
                    RegOp::MatchResult { src: s, ok, .. } if *s == src => Some(*ok),
                    _ => None,
                })?;
                Some(if ok { (**t).clone() } else { (**e).clone() })
            }
            Ty::Enum(name, args) => {
                let variant = tested().find_map(|op| match op {
                    RegOp::MatchVariant { src: s, name, .. } if *s == src => Some(name),
                    _ => None,
                })?;
                let variant = &self.fc.reg.names[*variant];
                let d = self.program.types.iter().find(|d| d.name == *name)?;
                let TypeKind::Enum { variants } = &d.kind else {
                    return None;
                };
                let v = variants.iter().find(|v| *v.name == **variant)?;
                Some(crate::value::subst(v.args.get(i as usize)?, d, args))
            }
            _ => None,
        }
    }

    pub(super) fn plain_struct(&self, ty: u32) -> Option<Ty> {
        let d = self.program.types.get(ty as usize)?;
        d.params
            .is_empty()
            .then(|| Ty::Struct(d.name.clone(), Vec::new().into()))
    }
}

/// Collects what an instruction run as in the ordinary form uses.
struct OtherUse<'a, 'p> {
    step: &'a TypedStep<'p>,
    s: &'a mut State,
    vars: u32,
    spill: Vec<(u8, Kind)>,
    load: Vec<(u8, Kind)>,
    spill_rows: Vec<RowAt>,
    load_rows: Vec<RowAt>,
}

/// The type of what `path` reaches from an element of a constant `list` or `map`, if it is a number, a `bool` or a `char`
/// (all elements have the type of the first).
fn const_item_type(base: &Value, path: &[u32]) -> Option<Ty> {
    let first = |v: &Value| match v {
        Value::List(items) => items.at(0).cloned(),
        Value::Map(entries) => Some(entries.iter().next()?.1.clone()),
        _ => None,
    };
    let v = path.iter().try_fold(first(base)?, |v, &f| match &v {
        v if f == NEXT_INDEX => first(v),
        Value::Struct(st) | Value::Tuple(st) => st.values().get(f as usize).cloned(),
        _ => None,
    })?;
    match v {
        Value::Int(_) => Some(Ty::Int),
        Value::Float(_) => Some(Ty::Float),
        Value::Fixed(_) => Some(Ty::Fixed),
        Value::Bool(_) => Some(Ty::Bool),
        Value::Char(_) => Some(Ty::Char),
        _ => None,
    }
}

impl OtherUse<'_, '_> {
    /// Reads a register, and gives its type (`None` if not known). `None` if what it holds is not known.
    #[allow(clippy::option_option)]
    fn read(&mut self, r: Reg) -> Option<Option<Ty>> {
        let k = *self.s.get(r as usize)?;
        match k {
            Kind::Stale | Kind::Unknown => return None,
            Kind::Val(_) => {}
            Kind::Row(t) => {
                let row = self.step.row_at(r, t)?;
                self.spill_rows.push(row);
            }
            k => self.spill.push((r.try_into().ok()?, k)),
        }
        Some(self.step.type_of(k))
    }

    /// Reads a register that is left empty.
    #[allow(clippy::option_option)]
    fn take(&mut self, r: Reg) -> Option<Option<Ty>> {
        let t = self.read(r)?;
        match self.s[r as usize] {
            // The mark of a variable tells that it is left empty
            Kind::Row(row) if self.step.var_slot(r).is_some() => {
                let row = self.step.row_at(r, row)?;
                self.load_rows.push(row);
            }
            _ => self.s[r as usize] = Kind::Unit,
        }
        Some(t)
    }

    /// Reads an operand that is left empty if it is a temporary.
    #[allow(clippy::option_option)]
    fn own(&mut self, r: Reg) -> Option<Option<Ty>> {
        if u32::from(r) < self.vars {
            self.read(r)
        } else {
            self.take(r)
        }
    }

    fn take_all(&mut self, start: Reg, n: usize) -> Option<Vec<Option<Ty>>> {
        (0..n).map(|i| self.take(start + i as Reg)).collect()
    }

    /// The size of what the variable holds is read when it is replaced.
    fn replace_row(&mut self, r: Reg) -> Option<()> {
        if self.step.var_slot(r).is_some() {
            self.read(r)?;
        }
        Some(())
    }

    /// The register may be written, with a value of the same kind.
    fn update(&mut self, r: Reg) -> Option<()> {
        let k = *self.s.get(r as usize)?;
        match self.step.declared.get(r as usize).copied().flatten() {
            Some(d) if d.is_word() => {
                self.spill.push((
                    r.try_into().ok()?,
                    if k.is_word() { k } else { return None },
                ));
                self.load.push((r.try_into().ok()?, d));
                self.s[r as usize] = d;
            }
            Some(d @ Kind::Row(t)) => {
                let row = self.step.row_at(r, t)?;
                self.spill_rows.push(row);
                self.load_rows.push(row);
                self.s[r as usize] = d;
            }
            Some(d) => self.s[r as usize] = d,
            None => return None,
        }
        Some(())
    }

    /// Writes a register with a value of type `t`, or of the type of the variable that it is.
    fn put(&mut self, r: Reg, t: Option<Ty>) -> Option<()> {
        let k = match self.step.declared.get(r as usize).copied().flatten() {
            Some(d) => d,
            None => t.map_or(ANY, |t| self.step.kind_of(&t)),
        };
        let at = u8::try_from(r).ok()?;
        self.load.retain(|(r, _)| *r != at);
        self.load_rows.retain(|row| row.reg != at);
        if let Kind::Row(t) = k {
            let row = self.step.row_at(r, t)?;
            self.load_rows.push(row);
        }
        if k.is_word() {
            self.load.push((at, k));
        }
        *self.s.get_mut(r as usize)? = k;
        Some(())
    }
}
