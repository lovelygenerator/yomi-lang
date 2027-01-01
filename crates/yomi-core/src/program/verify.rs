//! Checks that a program read from bytes holds together: the indices, jump targets and registers of its code are in range,
//! and the instructions that build `struct`s and `enum`s fit their declarations. It does not check the types of values in
//! registers (the VM reports a value of the wrong shape as `corrupt_program` while running).

use crate::value::OptionValue;
use core::ops::Range;

use super::*;
use crate::base::ops::SiteLocals;
use crate::value::{MAX_TUPLE, MIN_TUPLE, TypeKind};

/// Whether the program holds together.
pub(crate) fn verify(p: &Program) -> bool {
    let fns = p.fns.len();
    let modules = p.modules.len();
    let in_fns = |f: u32| (f as usize) < fns;
    p.globals
        .iter()
        .all(|g| (g.module as usize) < modules && value_ok(&g.init, p))
        && p.labels.iter().all(|l| {
            let slots_ok = |s: &SiteLocals| s.iter().all(|(x, _)| (x as usize) < l.locals.len());
            (l.module as usize) < modules
                && body_ok(p, &l.reg, &l.lines, &l.locals, l.params, 0, None)
                && l.calls.iter().all(|c| {
                    (c.pc as usize) < l.reg.ops.len()
                        && slots_ok(&c.locals)
                        && (c.target == YIELD_SITE
                            || c.target == VALUE_SITE
                            || c.target == JOIN_SITE
                            || (c.target as usize) < p.labels.len())
                })
                && l.stops.iter().all(|s| {
                    (s.pc as usize) < l.reg.ops.len()
                        && (s.args_pc as usize) <= l.reg.ops.len()
                        && slots_ok(&s.locals)
                })
        })
        && p.fns.iter().all(|f| {
            (f.module as usize) < modules
                && f.params as usize + f.captures as usize <= f.locals.len()
                && f.refs.iter().all(|&r| r < f.params)
                && body_ok(p, &f.reg, &f.lines, &f.locals, f.params, f.refs.len(), None)
        })
        && p.label_entries.len() <= p.labels.len()
        && p.fn_entries.len() <= fns
        && p.label_entries
            .iter()
            .chain(&p.fn_entries)
            .all(|e| e.defaults.iter().flatten().all(|v| value_ok(v, p)))
        && (p.units.iter().flat_map(|u| &u.params))
            .filter_map(|x| x.default.as_ref())
            .chain(
                (p.command_calls.iter().flat_map(|c| &c.args))
                    .chain(p.unit_calls.iter().flat_map(|c| &c.args))
                    .filter_map(|a| a.value.as_ref()),
            )
            .all(|v| value_ok(v, p))
        && p.trait_dispatch
            .iter()
            .all(|m| m.values().all(|&f| in_fns(f)))
        && p.eq_impls
            .values()
            .chain(p.ord_impls.values())
            .chain(p.display_impls.values())
            .all(|&f| in_fns(f))
        && p.op_dispatch.values().flatten().all(|(_, e)| match e {
            OpEntry::Fn(f) => in_fns(*f),
            OpEntry::Native(n) => (*n as usize) < p.natives.len(),
        })
        && p.shared_fns.hofs.values().all(|&f| in_fns(f))
        && p.shared_fns.options.values().all(|&f| in_fns(f))
        && p.shared_fns.results.values().all(|&f| in_fns(f))
        && p.migrate
            .blocks
            .iter()
            .flat_map(|b| &b.ops)
            .all(|op| match op {
                MigrateOp::Convert { label, .. } => *label < p.labels.len(),
                _ => true,
            })
        && p.package_modules.iter().all(|&m| (m as usize) < modules)
        && p.package_modules.len() <= modules
        && p.identities.iter().all(|i| (i.module as usize) < modules)
        && p.id_sites.iter().all(|s| (s.module as usize) < modules)
}

/// Whether the function and label values in a constant name `fn`s and labels of the program.
fn value_ok(v: &Value, p: &Program) -> bool {
    match v {
        Value::Fn(fv) => {
            (fv.f as usize) < p.fns.len() && fv.captures.iter().all(|c| value_ok(c, p))
        }
        Value::Label(l) => (l.0 as usize) < p.labels.len(),
        Value::List(items) => items.as_slice().iter().all(|i| value_ok(i, p)),
        Value::Map(entries) => entries
            .iter()
            .all(|(k, v)| value_ok(k, p) && value_ok(v, p)),
        Value::Option(OptionValue(Some(inner))) => value_ok(inner, p),
        Value::Result(r) => match r.get() {
            Ok(v) | Err(v) => value_ok(v, p),
        },
        Value::Struct(st) | Value::Tuple(st) => st.values().iter().all(|v| value_ok(v, p)),
        Value::Enum(e) => e.args().iter().all(|v| value_ok(v, p)),
        // Handles are made while running, never by the compiler
        Value::Fiber(_) | Value::Sender(_) | Value::Receiver(_) | Value::Iter(_) => false,
        _ => true,
    }
}

/// Whether an instruction of `ops` names the register `r` (`code` is that of a program that holds together).
pub(crate) fn names_register(p: &Program, code: &RegCode, ops: Range<usize>, r: Reg) -> bool {
    let without = Some((ops, r));
    let lines = vec![0; code.ops.len()];
    // The places of `&mut` parameters are not looked at
    !body_ok(p, code, &lines, &[], 0, usize::MAX / 2, without)
}

/// Whether the code of a label or `fn` holds together. For `without`, only those instructions, which must not name the
/// register.
fn body_ok(
    p: &Program,
    code: &RegCode,
    lines: &[u32],
    locals: &[LocalInfo],
    params: u32,
    refs: usize,
    without: Option<(Range<usize>, Reg)>,
) -> bool {
    // The places an inlined body takes follow those of the caller
    let refs = code
        .inlines
        .iter()
        .map(|s| s.refs as usize + s.places.len())
        .fold(refs, usize::max);
    let len = code.ops.len();
    let regs = code.regs as usize;
    let (looked, without) = match without {
        Some((ops, r)) => (ops, Some(r)),
        None => (0..len, None),
    };
    let reg = |r: Reg| (r as usize) < regs && without != Some(r);
    let span = |start: Reg, n: u16| {
        let (from, to) = (start as usize, start as usize + n as usize);
        to <= regs && without.is_none_or(|r| !(from..to).contains(&(r as usize)))
    };
    let jump = |to: u32| (to as usize) < len;
    let place = |pl: &PlaceRef| match *pl {
        PlaceRef::Local(i) => (i as usize) < regs && without.map(u32::from) != Some(i),
        PlaceRef::Global(g) => (g as usize) < p.globals.len(),
        PlaceRef::Host(h) => (h as usize) < p.host_vars.len(),
        PlaceRef::Ref(k) => (k as usize) < refs,
    };
    let path = |i: crate::base::pool::Idx<Box<[u32]>>| i.index() < code.paths.len();
    let order = |i: crate::base::pool::Idx<Vec<u32>>| i.index() < code.orders.len();
    let name = |i: crate::base::pool::Idx<String>| i.index() < code.names.len();
    let plan = |i: crate::base::pool::Idx<(Vec<PathStep>, Action)>| i.index() < code.plans.len();
    let ty = |t: u32| p.decl(t).is_some();
    let label = |l: u32| (l as usize) < p.labels.len();
    let f = |f: u32| (f as usize) < p.fns.len();
    let native = |n: u32| (n as usize) < p.natives.len();
    let cmd = |c: u32| (c as usize) < p.commands.len();
    let inline = |s: u32| (s as usize) < code.inlines.len();
    // The fields an `order` names are fields of the `struct` type `t`
    let fields = |t: u32, o: crate::base::pool::Idx<Vec<u32>>| match p.decl(t).map(|d| &d.kind) {
        Some(TypeKind::Struct { fields }) => {
            let o = &code.orders[o];
            o.len() <= fields.len() && o.iter().all(|&f| (f as usize) < fields.len())
        }
        _ => false,
    };
    let ok = |op: &RegOp| -> bool {
        use RegOp::*;
        match op {
            Int { dst, .. } | RandomFloat { dst } | Taken { dst } => reg(*dst),
            Const { dst, k } => reg(*dst) && k.index() < code.consts.len(),
            Move { dst, src }
            | Dup { dst, src }
            | Take { dst, src, .. }
            | Set { dst, src }
            | SetMove { dst, src } => reg(*dst) && reg(*src),
            LoadGlobal { dst, g } => reg(*dst) && (*g as usize) < p.globals.len(),
            StoreGlobal { g, src } => reg(*src) && (*g as usize) < p.globals.len(),
            LoadHost { dst, h } => reg(*dst) && (*h as usize) < p.host_vars.len(),
            StoreHost { h, src } => reg(*src) && (*h as usize) < p.host_vars.len(),
            LoadRef { dst, k } => reg(*dst) && (*k as usize) < refs,
            StoreRef { k, src } => reg(*src) && (*k as usize) < refs,
            PushRef {
                place: pl,
                plan: pn,
                start,
            }
            | Mutate {
                place: pl,
                plan: pn,
                start,
            } => {
                // The indices and keys of the path are in the registers from `start`, then what the action works on
                place(pl) && plan(*pn) && {
                    let (steps, action) = &code.plans[*pn];
                    let keys = steps
                        .iter()
                        .filter(|s| matches!(s, PathStep::Index | PathStep::Key))
                        .count();
                    let operands = match op {
                        Mutate { .. } => action.operands(),
                        _ => 0,
                    };
                    span(*start, (keys + operands).min(u16::MAX as usize) as u16)
                }
            }
            LoadField {
                dst,
                place: pl,
                path: pa,
            } => reg(*dst) && place(pl) && path(*pa),
            ArithFieldsI { dst, src, a, b, .. } => reg(*dst) && reg(*src) && path(*a) && path(*b),
            ArithIndexFieldsI {
                dst, list, i, j, ..
            }
            | CheckedArithIndexFieldsI {
                dst, list, i, j, ..
            } => reg(*dst) && reg(*list) && reg(*i) && reg(*j),
            MakeStructAt {
                dst,
                ty: t,
                order: o,
                regs: rs,
            } => {
                reg(*dst)
                    && ty(*t)
                    && order(*o)
                    && fields(*t, *o)
                    && path(*rs)
                    && code.paths[*rs].len() == code.orders[*o].len()
                    && code.paths[*rs].iter().all(|&r| (r as usize) < regs)
            }
            MapField {
                dst,
                list,
                path: pa,
            } => reg(*dst) && reg(*list) && path(*pa),
            CheckIndex { list, index } => reg(*list) && reg(*index),
            LoadIndexField {
                dst,
                list,
                index,
                path: pa,
            }
            | IndexField {
                dst,
                list,
                index,
                path: pa,
            } => reg(*dst) && reg(*list) && reg(*index) && path(*pa),
            IndexConst {
                dst,
                k,
                index,
                path: pa,
            } => {
                reg(*dst)
                    && k.index() < code.consts.len()
                    && path(*pa)
                    && span(
                        *index,
                        1 + code.paths[*pa]
                            .iter()
                            .filter(|&&s| s == regop::NEXT_INDEX)
                            .count() as u16,
                    )
            }
            GetField { dst, src, .. } | IdField { dst, src, .. } => reg(*dst) && reg(*src),
            AddI { dst, a, b }
            | SubI { dst, a, b }
            | MulI { dst, a, b }
            | DivI { dst, a, b }
            | RemI { dst, a, b }
            | LtI { dst, a, b }
            | LeI { dst, a, b }
            | ArithF { dst, a, b, .. }
            | ArithX { dst, a, b, .. }
            | LtX { dst, a, b }
            | LeX { dst, a, b }
            | LtF { dst, a, b }
            | LeF { dst, a, b }
            | Eq { dst, a, b }
            | Ne { dst, a, b }
            | Bits { dst, a, b, .. }
            | Range { dst, a, b }
            | Random { dst, a, b }
            | ListOp { dst, a, b, .. } => reg(*dst) && reg(*a) && reg(*b),
            AddIK { dst, a, .. }
            | SubIK { dst, a, .. }
            | MulIK { dst, a, .. }
            | DivIK { dst, a, .. }
            | RemIK { dst, a, .. }
            | LtIK { dst, a, .. }
            | LeIK { dst, a, .. }
            | GtIK { dst, a, .. }
            | GeIK { dst, a, .. }
            | EqIK { dst, a, .. }
            | NeIK { dst, a, .. }
            | Neg { dst, a }
            | BitNot { dst, a }
            | Not { dst, a }
            | ToInt { dst, a }
            | ToFloat { dst, a }
            | ToFixed { dst, a }
            | ToStr { dst, a }
            | MakeSome { dst, a }
            | MakeResult { dst, a, .. }
            | Len { dst, a }
            | IsEmpty { dst, a }
            | Seen { dst, a }
            | Visited { dst, a } => reg(*dst) && reg(*a),
            Concat { dst, start, n } | MakeList { dst, start, n } => reg(*dst) && span(*start, *n),
            MakeTuple { dst, start, n } => {
                reg(*dst) && span(*start, *n) && (MIN_TUPLE..=MAX_TUPLE).contains(&usize::from(*n))
            }
            MakeMap { dst, start, n } => {
                reg(*dst) && n.checked_mul(2).is_some_and(|n| span(*start, n))
            }
            Jump { to } => jump(*to),
            JumpIfFalse { cond, to } | JumpIfTrue { cond, to } => reg(*cond) && jump(*to),
            JumpUnlessLtI { a, b, to } | JumpUnlessLeI { a, b, to } => {
                reg(*a) && reg(*b) && jump(*to)
            }
            JumpUnlessLtIK { a, to, .. }
            | JumpUnlessLeIK { a, to, .. }
            | JumpUnlessGtIK { a, to, .. }
            | JumpUnlessGeIK { a, to, .. }
            | JumpUnlessEqIK { a, to, .. }
            | JumpUnlessNeIK { a, to, .. } => reg(*a) && jump(*to),
            CheckDepth { a, .. } => reg(*a),
            MakeStruct {
                dst,
                start,
                ty: t,
                order: o,
            } => {
                reg(*dst)
                    && ty(*t)
                    && order(*o)
                    && fields(*t, *o)
                    && span(*start, code.orders[*o].len().min(u16::MAX as usize) as u16)
            }
            UpdateStruct {
                dst,
                base,
                start,
                order: o,
            } => {
                reg(*dst)
                    && reg(*base)
                    && order(*o)
                    && span(*start, code.orders[*o].len().min(u16::MAX as usize) as u16)
            }
            MakeEnum {
                dst,
                start,
                n,
                ty: t,
                variant,
            } => {
                reg(*dst)
                    && span(*start, *n)
                    && ty(*t)
                    && match p.decl(*t).map(|d| &d.kind) {
                        Some(TypeKind::Enum { variants }) => variants
                            .get(*variant as usize)
                            .is_some_and(|v| v.args.len() == *n as usize),
                        _ => false,
                    }
            }
            Index { dst, base, index } => reg(*dst) && reg(*base) && reg(*index),
            MapGet { dst, map, key } | MapHas { dst, map, key } => {
                reg(*dst) && reg(*map) && reg(*key)
            }
            MapKeys { dst, map } | MapValues { dst, map } => reg(*dst) && reg(*map),
            ListContains { dst, list, item } => reg(*dst) && reg(*list) && reg(*item),
            ListSortBy { dst, list, keys } => reg(*dst) && reg(*list) && reg(*keys),
            ListReverse { dst, list }
            | ListDedup { dst, list }
            | ListChoose { dst, list }
            | ListSum { dst, list, .. } => reg(*dst) && reg(*list),
            ListExtreme {
                dst, list, keys, ..
            } => reg(*dst) && reg(*list) && reg(*keys),
            Iter { dst, args, .. } => reg(*dst) && args.iter().all(|r| reg(*r)),
            Num { dst, args, .. } => reg(*dst) && args.iter().all(|r| reg(*r)),
            Str { dst, args, .. } => reg(*dst) && args.iter().all(|r| reg(*r)),
            Ord { dst, args, .. } => reg(*dst) && args.iter().all(|r| reg(*r)),
            KeyBetter { dst, key, best, .. } => reg(*dst) && reg(*key) && reg(*best),
            MatchLit { src, k, next } => reg(*src) && k.index() < code.consts.len() && jump(*next),
            MatchSome { src, next } | MatchNone { src, next } | MatchResult { src, next, .. } => {
                reg(*src) && jump(*next)
            }
            MatchVariant {
                src,
                name: nm,
                next,
            }
            | MatchKind {
                src,
                name: nm,
                next,
            } => reg(*src) && name(*nm) && jump(*next),
            Clear { r } => reg(*r),
            Payload { dst, src, .. } => reg(*dst) && reg(*src),
            ForNext {
                list,
                idx,
                var,
                end,
            } => reg(*list) && reg(*idx) && reg(*var) && jump(*end),
            ForIter {
                it,
                idx,
                var,
                key,
                end,
            } => reg(*it) && reg(*idx) && reg(*var) && reg(*key) && jump(*end),
            ForNextAt {
                list,
                idx,
                var,
                key,
                end,
            } => reg(*list) && reg(*idx) && reg(*var) && reg(*key) && jump(*end),
            MapCompact { map } => reg(*map),
            ForMapNext {
                map,
                idx,
                key,
                var,
                end,
            } => reg(*map) && reg(*idx) && reg(*key) && reg(*var) && jump(*end),
            ForRange {
                idx,
                limit,
                var,
                end,
            } => reg(*idx) && reg(*limit) && reg(*var) && jump(*end),
            ForRangeBack {
                idx,
                limit,
                var,
                body,
            } => reg(*idx) && reg(*limit) && reg(*var) && jump(*body),
            ForNextBack {
                list,
                idx,
                var,
                body,
            } => reg(*list) && reg(*idx) && reg(*var) && jump(*body),
            ArgsBegin | TextBegin | ChoiceBegin | BlockEnd | End => true,
            Capture { src } => reg(*src),
            CallEffect {
                dst,
                start,
                n,
                native: nt,
            }
            | CallQuery {
                dst,
                start,
                n,
                native: nt,
            } => reg(*dst) && span(*start, *n) && native(*nt),
            OnceAvailable { dst, key } => reg(*dst) && name(*key),
            MarkSeen { key, .. } => name(*key),
            MarkRead { .. } => true,
            MarkOnce { key } => name(*key),
            ChoiceItem { text, id, .. } => reg(*text) && reg(*id),
            JumpLabel { label: l } => label(*l),
            Yield { start, n, .. } => span(*start, *n),
            BlockEnter { first, n } => span(*first, *n),
            Call {
                dst,
                start,
                n,
                label: l,
                ..
            } => reg(*dst) && span(*start, *n) && label(*l),
            CallFn {
                dst,
                start,
                n,
                f: fi,
            } => {
                reg(*dst)
                    && span(*start, *n)
                    && f(*fi)
                    && u32::from(*n) == p.fns[*fi as usize].params
            }
            MakeFn {
                dst,
                start,
                n,
                f: fi,
            } => {
                reg(*dst)
                    && span(*start, *n)
                    && f(*fi)
                    && u32::from(*n) == p.fns[*fi as usize].captures
            }
            Spawn {
                dst,
                start,
                n,
                label: l,
            } => reg(*dst) && span(*start, *n) && label(*l),
            Join { dst, src, .. } | FiberDone { dst, src } => reg(*dst) && reg(*src),
            Select {
                dst_idx,
                dst_val,
                start,
                n,
                ..
            } => {
                reg(*dst_idx)
                    && reg(*dst_val)
                    && n.checked_mul(2).is_some_and(|cnt| span(*start, cnt))
            }
            ScopeEnter | ScopeExit => true,
            FiberCancel { src } => reg(*src),
            FiberSelf { dst: r, .. } | DropOk { r } => reg(*r),
            ChannelNew { dst, cap, .. } => reg(*dst) && cap.is_none_or(reg),
            ChannelSend {
                dst, src, value, ..
            } => reg(*dst) && reg(*src) && reg(*value),
            Todo { src } => src.is_none_or(reg),
            AssertFail(site) => site.values.is_none_or(reg) && site.message.is_none_or(reg),
            ContractsOn { dst } => reg(*dst),
            ContractRng { .. } => true,
            ContractFail { src, .. } => src.is_none_or(reg),
            ChannelOp { dst, src, arg, .. } => reg(*dst) && reg(*src) && reg(*arg),
            InlineCall { site } => inline(*site),
            InlineReturn { site, src } => inline(*site) && src.is_none_or(reg),
            CallOp { dst, start, n, .. } => reg(*dst) && span(*start, *n),
            CallTrait {
                dst,
                start,
                n,
                slot,
            } => {
                let by_self = *slot & crate::program::BY_SELF != 0;
                reg(*dst)
                    && span(*start, *n)
                    && (!by_self || *n >= 1)
                    && ((*slot & !crate::program::BY_SELF) as usize) < p.trait_dispatch.len()
            }
            CallValue {
                dst,
                callee,
                start,
                n,
            }
            | CallLabelValue {
                dst,
                callee,
                start,
                n,
            }
            | SpawnValue {
                dst,
                callee,
                start,
                n,
            } => reg(*dst) && reg(*callee) && span(*start, *n),
            ReturnFn { src } | Return { src } | ReplDone { src } => src.is_none_or(reg),
            DeferEnd => true,
            Stop {
                dst,
                start,
                n,
                cmd: c,
                ..
            } => reg(*dst) && span(*start, *n) && cmd(*c),
            ChoiceStop { dst, cmd: c, .. } => reg(*dst) && cmd(*c),
            JumpTable { src, table } => {
                reg(*src)
                    && table.index() < code.tables.len()
                    && code.tables[*table].iter().all(|&t| jump(t))
            }
        }
    };
    len > 0
        && lines.len() == len
        && locals.len() <= regs
        && (params as usize) <= locals.len()
        && code.vars as usize <= regs
        && code.ops[looked.clone()].iter().all(ok)
        && code.ops.iter().enumerate().all(|(pc, op)| match op {
            RegOp::ForRangeBack { body, .. } | RegOp::ForNextBack { body, .. } => {
                *body as usize <= pc
            }
            _ => true,
        })
        && code.consts.items().iter().all(|v| value_ok(v, p))
        && (code.frees.iter()).all(|at| (at.pc as usize) <= len && at.free as usize <= regs)
        && code.inlines.iter().all(|s| {
            f(s.f)
                && {
                    let fc = &p.fns[s.f as usize];
                    s.base as usize + fc.reg.regs as usize <= regs
                        && u32::from(s.n) == fc.params
                        && fc.locals.len() <= fc.reg.regs as usize
                }
                && s.start <= s.end
                && (s.end as usize) <= len
                && (s.call as usize) < len
                && (!looked.contains(&(s.call as usize)) || reg(s.dst) && span(s.args, s.n))
                && s.places.iter().all(place)
        })
        && code
            .defers
            .iter()
            .all(|d| d.start <= d.end && (d.end as usize) <= len && (d.pad as usize) < len)
}
