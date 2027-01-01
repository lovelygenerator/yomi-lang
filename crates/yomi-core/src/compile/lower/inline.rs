//! Expands calls of small `fn`s that call nothing else into the code of their callers (`spec/host/01-execution/`, 1.7a).
//!
//! The body of the `fn` is copied after the code of the caller, with its registers placed after those of the caller. The
//! call becomes `InlineCall` (which jumps into the copy) and each return `InlineReturn` (which jumps back). The positions of
//! the caller's own instructions do not move, so jump targets, stop points and `call` positions stay as they are.

use crate::prelude::*;

use alloc::sync::Arc;

use crate::backend::register::MAX_REGS;
use crate::base::pool::{Idx, Pool};
use crate::program::{InlineSite, PlaceRef, Program, Reg, RegCode, RegOp};

/// The largest body (in instructions) that is expanded.
const MAX_OPS: usize = 32;

/// Expands the calls of every label and `fn` of `program`.
///
/// A `fn` with a loop that has a typed form ([`crate::program::typed`]) is expanded only into code that has one too: in
/// other code its loop would run in the ordinary, slower form.
pub(in crate::compile) fn expand(program: &mut Program) {
    let fns: Vec<Arc<crate::program::FnCode>> = program.fns.clone();
    let small: Vec<bool> = fns.iter().map(|f| expandable(f)).collect();
    if !small.contains(&true) {
        return;
    }
    let loops = |f: usize| small[f] && fns[f].reg.has_loop();
    let typed = if (0..fns.len()).any(loops) {
        program.make_typed()
    } else {
        Vec::new()
    };
    let is_typed = |f: usize| typed.get(f).is_some_and(Option::is_some);
    let apart: Vec<bool> = (0..fns.len())
        .map(|f| small[f] && !(loops(f) && is_typed(f)))
        .collect();
    let wanted = |code: &RegCode| {
        code.ops
            .iter()
            .any(|op| matches!(op, RegOp::CallFn { f, .. } if small[*f as usize]))
    };
    for label in &mut program.labels {
        if wanted(&label.reg) {
            let l = Arc::make_mut(label);
            expand_into((&mut l.reg, &mut l.lines, 0), &fns, &apart);
        }
    }
    for (i, f) in program.fns.iter_mut().enumerate() {
        let small = if is_typed(i) { &small } else { &apart };
        if wanted(&f.reg) {
            let c = Arc::make_mut(f);
            let own = c.refs.len() as u32;
            expand_into((&mut c.reg, &mut c.lines, own), &fns, small);
        }
    }
}

/// Whether calls of `f` are expanded: a short body that calls no script code and has no `defer`.
fn expandable(f: &crate::program::FnCode) -> bool {
    f.captures == 0
        && f.reg.defers.is_empty()
        && f.reg.ops.len() <= MAX_OPS
        && f.reg.ops.iter().all(allowed)
}

/// `own_refs` is the number of `&mut` parameters of the code (`0` for a label): the places of an expanded call follow
/// them.
fn expand_into(
    (code, lines, own_refs): (&mut RegCode, &mut Vec<u32>, u32),
    fns: &[Arc<crate::program::FnCode>],
    small: &[bool],
) {
    for pc in 0..code.own_len() {
        let RegOp::CallFn { dst, start, n, f } = code.ops[pc] else {
            continue;
        };
        if !small[f as usize] {
            continue;
        }
        let callee = &fns[f as usize];
        // The places passed with `&mut` are recorded just before the call
        let refs = callee.refs.len();
        let pushed = code.ops[..pc]
            .iter()
            .rev()
            .take_while(|op| matches!(op, RegOp::PushRef { .. }))
            .count();
        if pushed != refs {
            continue;
        }
        // A whole variable of the caller (or a whole place of its own `&mut` parameter) is used in place; other places
        // are taken by the expanded body as by a call, after those of the caller
        let mut places = Vec::with_capacity(refs);
        let mut taken = own_refs;
        for at in pc - refs..pc {
            let RegOp::PushRef { place, plan, .. } = code.ops[at] else {
                unreachable!("数えた PushRef");
            };
            if matches!(place, PlaceRef::Local(_) | PlaceRef::Ref(_))
                && code.plans[plan].0.is_empty()
            {
                places.push(place);
                code.ops[at] = RegOp::Jump { to: at as u32 + 1 };
            } else {
                places.push(PlaceRef::Ref(taken));
                taken += 1;
            }
        }
        let base = code.regs;
        if base + callee.reg.regs > MAX_REGS {
            continue;
        }
        let site = code.inlines.len() as u32;
        let at = code.ops.len() as u32;
        let mut copy = Copy {
            base: base as Reg,
            places: &places,
            at,
            site,
            from: &callee.reg,
            to: code,
        };
        let ops: Vec<RegOp> = callee.reg.ops.iter().map(|op| copy.op(op)).collect();
        code.ops.extend(ops);
        lines.extend_from_slice(&callee.lines);
        code.regs = base + callee.reg.regs;
        code.inlines.push(InlineSite {
            call: pc as u32,
            start: at,
            end: code.ops.len() as u32,
            f,
            base,
            dst,
            args: start,
            n,
            refs: own_refs,
            places,
        });
        code.ops[pc] = RegOp::InlineCall { site };
    }
}

/// Copies instructions of `from` into `to`: registers moved by `base`, jump targets by `at`, and the tables they refer to
/// added to those of `to`.
struct Copy<'a> {
    base: Reg,
    /// Where the place of each `&mut` parameter is in the caller.
    places: &'a [PlaceRef],
    at: u32,
    site: u32,
    from: &'a RegCode,
    to: &'a mut RegCode,
}

impl Copy<'_> {
    fn target(&self, x: u32) -> u32 {
        x + self.at
    }

    fn place(&self, p: PlaceRef) -> PlaceRef {
        match p {
            PlaceRef::Local(i) => PlaceRef::Local(i + u32::from(self.base)),
            PlaceRef::Ref(k) => self.places[k as usize],
            other => other,
        }
    }

    fn path(&mut self, p: Idx<Box<[u32]>>) -> Idx<Box<[u32]>> {
        self.to.paths.push(self.from.paths[p].clone())
    }

    fn order(&mut self, o: Idx<Vec<u32>>) -> Idx<Vec<u32>> {
        self.to.orders.push(self.from.orders[o].clone())
    }

    fn konst(&mut self, k: Idx<crate::value::Value>) -> Idx<crate::value::Value> {
        self.to.consts.push(self.from.consts[k].clone())
    }

    fn name(&mut self, n: Idx<String>) -> Idx<String> {
        self.to.names.push(self.from.names[n].clone())
    }

    fn plan<T: Clone>(to: &mut Pool<T>, from: &Pool<T>, p: Idx<T>) -> Idx<T> {
        to.push(from[p].clone())
    }

    /// The copy of one instruction (only those [`allowed`] in an expanded body).
    fn op(&mut self, op: &RegOp) -> RegOp {
        use RegOp::*;
        let b = self.base;
        let r = |x: Reg| x + b;
        match *op {
            Int { dst, n } => Int { dst: r(dst), n },
            Const { dst, k } => Const {
                dst: r(dst),
                k: self.konst(k),
            },
            Move { dst, src } => Move {
                dst: r(dst),
                src: r(src),
            },
            Dup { dst, src } => Dup {
                dst: r(dst),
                src: r(src),
            },
            Take { dst, src, counted } => Take {
                dst: r(dst),
                src: r(src),
                counted,
            },
            Set { dst, src } => Set {
                dst: r(dst),
                src: r(src),
            },
            SetMove { dst, src } => SetMove {
                dst: r(dst),
                src: r(src),
            },
            LoadGlobal { dst, g } => LoadGlobal { dst: r(dst), g },
            StoreGlobal { g, src } => StoreGlobal { g, src: r(src) },
            LoadHost { dst, h } => LoadHost { dst: r(dst), h },
            LoadRef { dst, k } => match self.places[k as usize] {
                PlaceRef::Local(x) => Move {
                    dst: r(dst),
                    src: x as Reg,
                },
                PlaceRef::Ref(k) => LoadRef { dst: r(dst), k },
                other => unreachable!("&mut の引数の場所: {other:?}"),
            },
            StoreRef { k, src } => match self.places[k as usize] {
                PlaceRef::Local(x) => Set {
                    dst: x as Reg,
                    src: r(src),
                },
                PlaceRef::Ref(k) => StoreRef { k, src: r(src) },
                other => unreachable!("&mut の引数の場所: {other:?}"),
            },
            StoreHost { h, src } => StoreHost { h, src: r(src) },
            LoadField { dst, place, path } => LoadField {
                dst: r(dst),
                place: self.place(place),
                path: self.path(path),
            },
            ArithFieldsI { op, dst, src, a, b } => ArithFieldsI {
                op,
                dst: r(dst),
                src: r(src),
                a: self.path(a),
                b: self.path(b),
            },
            ArithIndexFieldsI {
                op,
                dst,
                list,
                i,
                j,
                a,
                b,
            } => ArithIndexFieldsI {
                op,
                dst: r(dst),
                list: r(list),
                i: r(i),
                j: r(j),
                a,
                b,
            },
            CheckedArithIndexFieldsI {
                op,
                dst,
                list,
                i,
                j,
                a,
                b,
            } => CheckedArithIndexFieldsI {
                op,
                dst: r(dst),
                list: r(list),
                i: r(i),
                j: r(j),
                a,
                b,
            },
            MakeStructAt {
                dst,
                ty,
                order,
                regs,
            } => {
                let moved: Box<[u32]> = self.from.paths[regs]
                    .iter()
                    .map(|&x| x + u32::from(self.base))
                    .collect();
                MakeStructAt {
                    dst: r(dst),
                    ty,
                    order: self.order(order),
                    regs: self.to.paths.push(moved),
                }
            }
            MapField { dst, list, path } => MapField {
                dst: r(dst),
                list: r(list),
                path: self.path(path),
            },
            CheckIndex { list, index } => CheckIndex {
                list: r(list),
                index: r(index),
            },
            LoadIndexField {
                dst,
                list,
                index,
                path,
            } => LoadIndexField {
                dst: r(dst),
                list: r(list),
                index: r(index),
                path: self.path(path),
            },
            IndexField {
                dst,
                list,
                index,
                path,
            } => IndexField {
                dst: r(dst),
                list: r(list),
                index: r(index),
                path: self.path(path),
            },
            IndexConst {
                dst,
                k,
                index,
                path,
            } => IndexConst {
                dst: r(dst),
                k: self.konst(k),
                index: r(index),
                path: self.path(path),
            },
            GetField { dst, src, field } => GetField {
                dst: r(dst),
                src: r(src),
                field,
            },
            IdField { dst, src, name } => IdField {
                dst: r(dst),
                src: r(src),
                name,
            },
            AddI { dst, a, b } => AddI {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            SubI { dst, a, b } => SubI {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            MulI { dst, a, b } => MulI {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            DivI { dst, a, b } => DivI {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            RemI { dst, a, b } => RemI {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            AddIK { dst, a, k } => AddIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            SubIK { dst, a, k } => SubIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            MulIK { dst, a, k } => MulIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            DivIK { dst, a, k } => DivIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            RemIK { dst, a, k } => RemIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            LtI { dst, a, b } => LtI {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            LeI { dst, a, b } => LeI {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            LtIK { dst, a, k } => LtIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            LeIK { dst, a, k } => LeIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            GtIK { dst, a, k } => GtIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            GeIK { dst, a, k } => GeIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            EqIK { dst, a, k } => EqIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            NeIK { dst, a, k } => NeIK {
                dst: r(dst),
                a: r(a),
                k,
            },
            ArithF { op, dst, a, b } => ArithF {
                op,
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            ArithX { op, dst, a, b } => ArithX {
                op,
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            LtX { dst, a, b } => LtX {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            LeX { dst, a, b } => LeX {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            LtF { dst, a, b } => LtF {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            LeF { dst, a, b } => LeF {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            Neg { dst, a } => Neg {
                dst: r(dst),
                a: r(a),
            },
            Not { dst, a } => Not {
                dst: r(dst),
                a: r(a),
            },
            ToInt { dst, a } => ToInt {
                dst: r(dst),
                a: r(a),
            },
            ToFloat { dst, a } => ToFloat {
                dst: r(dst),
                a: r(a),
            },
            ToFixed { dst, a } => ToFixed {
                dst: r(dst),
                a: r(a),
            },
            ToStr { dst, a } => ToStr {
                dst: r(dst),
                a: r(a),
            },
            Concat { dst, start, n } => Concat {
                dst: r(dst),
                start: r(start),
                n,
            },
            Range { dst, a, b } => Range {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            Random { dst, a, b } => Random {
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            RandomFloat { dst } => RandomFloat { dst: r(dst) },
            Jump { to } => Jump {
                to: self.target(to),
            },
            JumpIfFalse { cond, to } => JumpIfFalse {
                cond: r(cond),
                to: self.target(to),
            },
            JumpIfTrue { cond, to } => JumpIfTrue {
                cond: r(cond),
                to: self.target(to),
            },
            JumpUnlessLtI { a, b, to } => JumpUnlessLtI {
                a: r(a),
                b: r(b),
                to: self.target(to),
            },
            JumpUnlessLeI { a, b, to } => JumpUnlessLeI {
                a: r(a),
                b: r(b),
                to: self.target(to),
            },
            JumpUnlessLtIK { a, k, to } => JumpUnlessLtIK {
                a: r(a),
                k,
                to: self.target(to),
            },
            JumpUnlessLeIK { a, k, to } => JumpUnlessLeIK {
                a: r(a),
                k,
                to: self.target(to),
            },
            JumpUnlessGtIK { a, k, to } => JumpUnlessGtIK {
                a: r(a),
                k,
                to: self.target(to),
            },
            JumpUnlessGeIK { a, k, to } => JumpUnlessGeIK {
                a: r(a),
                k,
                to: self.target(to),
            },
            JumpUnlessEqIK { a, k, to } => JumpUnlessEqIK {
                a: r(a),
                k,
                to: self.target(to),
            },
            JumpUnlessNeIK { a, k, to } => JumpUnlessNeIK {
                a: r(a),
                k,
                to: self.target(to),
            },
            MakeList { dst, start, n } => MakeList {
                dst: r(dst),
                start: r(start),
                n,
            },
            MakeSome { dst, a } => MakeSome {
                dst: r(dst),
                a: r(a),
            },
            MakeResult { dst, a, ok } => MakeResult {
                dst: r(dst),
                a: r(a),
                ok,
            },
            CheckDepth { a, limit } => CheckDepth { a: r(a), limit },
            MakeStruct {
                dst,
                start,
                ty,
                order,
            } => MakeStruct {
                dst: r(dst),
                start: r(start),
                ty,
                order: self.order(order),
            },
            UpdateStruct {
                dst,
                base,
                start,
                order,
            } => UpdateStruct {
                dst: r(dst),
                base: r(base),
                start: r(start),
                order: self.order(order),
            },
            MakeEnum {
                dst,
                start,
                n,
                ty,
                variant,
            } => MakeEnum {
                dst: r(dst),
                start: r(start),
                n,
                ty,
                variant,
            },
            MakeMap { dst, start, n } => MakeMap {
                dst: r(dst),
                start: r(start),
                n,
            },
            MakeTuple { dst, start, n } => MakeTuple {
                dst: r(dst),
                start: r(start),
                n,
            },
            ListOp { op, dst, a, b } => ListOp {
                op,
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            ListDedup { dst, list } => ListDedup {
                dst: r(dst),
                list: r(list),
            },
            Taken { dst } => Taken { dst: r(dst) },
            Bits { op, dst, a, b } => Bits {
                op,
                dst: r(dst),
                a: r(a),
                b: r(b),
            },
            BitNot { dst, a } => BitNot {
                dst: r(dst),
                a: r(a),
            },
            Index { dst, base, index } => Index {
                dst: r(dst),
                base: r(base),
                index: r(index),
            },
            MapGet { dst, map, key } => MapGet {
                dst: r(dst),
                map: r(map),
                key: r(key),
            },
            MapHas { dst, map, key } => MapHas {
                dst: r(dst),
                map: r(map),
                key: r(key),
            },
            MapKeys { dst, map } => MapKeys {
                dst: r(dst),
                map: r(map),
            },
            MapValues { dst, map } => MapValues {
                dst: r(dst),
                map: r(map),
            },
            Len { dst, a } => Len {
                dst: r(dst),
                a: r(a),
            },
            IsEmpty { dst, a } => IsEmpty {
                dst: r(dst),
                a: r(a),
            },
            ListReverse { dst, list } => ListReverse {
                dst: r(dst),
                list: r(list),
            },
            ListChoose { dst, list } => ListChoose {
                dst: r(dst),
                list: r(list),
            },
            ListSum { dst, list, kind } => ListSum {
                dst: r(dst),
                list: r(list),
                kind,
            },
            MatchLit { src, k, next } => MatchLit {
                src: r(src),
                k: self.konst(k),
                next: self.target(next),
            },
            MatchSome { src, next } => MatchSome {
                src: r(src),
                next: self.target(next),
            },
            MatchNone { src, next } => MatchNone {
                src: r(src),
                next: self.target(next),
            },
            MatchResult { src, ok, next } => MatchResult {
                src: r(src),
                ok,
                next: self.target(next),
            },
            MatchVariant { src, name, next } => MatchVariant {
                src: r(src),
                name: self.name(name),
                next: self.target(next),
            },
            MatchKind { src, name, next } => MatchKind {
                src: r(src),
                name: self.name(name),
                next: self.target(next),
            },
            Clear { r: x } => Clear { r: r(x) },
            Payload { dst, src, i } => Payload {
                dst: r(dst),
                src: r(src),
                i,
            },
            ForNext {
                list,
                idx,
                var,
                end,
            } => ForNext {
                list: r(list),
                idx: r(idx),
                var: r(var),
                end: self.target(end),
            },
            ForNextAt {
                list,
                idx,
                var,
                key,
                end,
            } => ForNextAt {
                list: r(list),
                idx: r(idx),
                var: r(var),
                key: r(key),
                end: self.target(end),
            },
            MapCompact { map } => MapCompact { map: r(map) },
            ForMapNext {
                map,
                idx,
                key,
                var,
                end,
            } => ForMapNext {
                map: r(map),
                idx: r(idx),
                key: r(key),
                var: r(var),
                end: self.target(end),
            },
            ForRange {
                idx,
                limit,
                var,
                end,
            } => ForRange {
                idx: r(idx),
                limit: r(limit),
                var: r(var),
                end: self.target(end),
            },
            ForRangeBack {
                idx,
                limit,
                var,
                body,
            } => ForRangeBack {
                idx: r(idx),
                limit: r(limit),
                var: r(var),
                body: self.target(body),
            },
            ForNextBack {
                list,
                idx,
                var,
                body,
            } => ForNextBack {
                list: r(list),
                idx: r(idx),
                var: r(var),
                body: self.target(body),
            },
            Mutate { place, plan, start } => Mutate {
                place: self.place(place),
                plan: Self::plan(&mut self.to.plans, &self.from.plans, plan),
                start: r(start),
            },
            ReturnFn { src } => InlineReturn {
                site: self.site,
                src: src.map(r),
            },
            ref other => unreachable!("展開しない命令: {other:?}"),
        }
    }
}

/// Whether an instruction may be in an expanded body: it calls no script code (no calls, no comparisons that may run `eq`
/// or `cmp` of an `impl`, no commands) and belongs to `fn` code.
fn allowed(op: &RegOp) -> bool {
    use RegOp::*;
    matches!(
        op,
        Int { .. }
            | Const { .. }
            | Move { .. }
            | Dup { .. }
            | Take { .. }
            | Set { .. }
            | SetMove { .. }
            | LoadGlobal { .. }
            | StoreGlobal { .. }
            | LoadHost { .. }
            | StoreHost { .. }
            | LoadRef { .. }
            | StoreRef { .. }
            | LoadField { .. }
            | ArithFieldsI { .. }
            | ArithIndexFieldsI { .. }
            | CheckedArithIndexFieldsI { .. }
            | MakeStructAt { .. }
            | MapField { .. }
            | CheckIndex { .. }
            | LoadIndexField { .. }
            | IndexField { .. }
            | IndexConst { .. }
            | GetField { .. }
            | IdField { .. }
            | AddI { .. }
            | SubI { .. }
            | MulI { .. }
            | DivI { .. }
            | RemI { .. }
            | AddIK { .. }
            | SubIK { .. }
            | MulIK { .. }
            | DivIK { .. }
            | RemIK { .. }
            | LtI { .. }
            | LeI { .. }
            | LtIK { .. }
            | LeIK { .. }
            | GtIK { .. }
            | GeIK { .. }
            | EqIK { .. }
            | NeIK { .. }
            | ArithF { .. }
            | ArithX { .. }
            | LtX { .. }
            | LeX { .. }
            | LtF { .. }
            | LeF { .. }
            | Neg { .. }
            | Not { .. }
            | ToInt { .. }
            | ToFloat { .. }
            | ToFixed { .. }
            | ToStr { .. }
            | Concat { .. }
            | Range { .. }
            | Random { .. }
            | RandomFloat { .. }
            | Jump { .. }
            | JumpIfFalse { .. }
            | JumpIfTrue { .. }
            | JumpUnlessLtI { .. }
            | JumpUnlessLeI { .. }
            | JumpUnlessLtIK { .. }
            | JumpUnlessLeIK { .. }
            | JumpUnlessGtIK { .. }
            | JumpUnlessGeIK { .. }
            | JumpUnlessEqIK { .. }
            | JumpUnlessNeIK { .. }
            | MakeList { .. }
            | MakeSome { .. }
            | MakeResult { .. }
            | CheckDepth { .. }
            | MakeStruct { .. }
            | MakeTuple { .. }
            | ListOp { .. }
            | Taken { .. }
            | Bits { .. }
            | BitNot { .. }
            | UpdateStruct { .. }
            | MakeEnum { .. }
            | MakeMap { .. }
            | Index { .. }
            | MapGet { .. }
            | MapHas { .. }
            | MapKeys { .. }
            | MapValues { .. }
            | Len { .. }
            | IsEmpty { .. }
            | ListReverse { .. }
            | ListChoose { .. }
            | ListSum { .. }
            | MatchLit { .. }
            | MatchSome { .. }
            | MatchNone { .. }
            | MatchResult { .. }
            | MatchVariant { .. }
            | MatchKind { .. }
            | Clear { .. }
            | Payload { .. }
            | ForNext { .. }
            | ForNextAt { .. }
            | MapCompact { .. }
            | ForMapNext { .. }
            | ForRange { .. }
            | ForRangeBack { .. }
            | ForNextBack { .. }
            | Mutate { .. }
            | ReturnFn { .. }
    )
}
