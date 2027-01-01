//! Follows the code that can run from a `fn` or a stop point.

use crate::prelude::*;

use alloc::collections::BTreeSet;
use alloc::sync::Arc;
use core::cell::RefCell;

use super::{
    BY_SELF, FnCode, HIDDEN_ASSOC_NAME, LAMBDA_NAME, LabelCode, OpEntry, PlaceRef, Program, Reg,
    RegCode, RegOp, StopInfo, names_register,
};
use crate::base::hash::HashSet;
use crate::base::ops::IterOp;
use crate::value::{DYN_TABLE_TYPE, OptionValue, Shared, Ty, TypeKind, Value, find_type};

/// A line of a script.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Place {
    pub module: u32,
    pub line: u32,
    /// The `fn` or label it is written in (for a lambda, the one around it).
    pub unit: String,
}

/// What a [`Walk`] meets.
pub(crate) enum Met<'a> {
    /// An instruction and the code it is in.
    Op(&'a RegOp, &'a RegCode),
    /// A call of a host query or effect, by name.
    Native(&'a str),
}

/// Follows the code that can run from a start: the `fn`s, methods, operators and lambdas called. For a function value or a
/// `dyn` value, follows everything it can be, so nothing that can run is missed. Calls `found` on every instruction met.
pub(crate) struct Walk<'a, F> {
    program: &'a Program,
    found: F,
    /// The `fn`s that are made into values anywhere in the program (found when first needed).
    values: Option<Arc<[u32]>>,
    /// The `fn`s met, with the line of the script that calls them (only for code that has no lines of its own).
    seen: HashSet<(u32, Option<Place>)>,
    todo: Vec<(u32, Option<Place>)>,
}

impl<'a, F: FnMut(Met<'_>, Option<&Place>)> Walk<'a, F> {
    pub(crate) fn new(program: &'a Program, found: F) -> Self {
        Walk {
            program,
            found,
            values: None,
            seen: HashSet::default(),
            todo: Vec::new(),
        }
    }

    /// Follows the code added so far, to its end.
    pub(crate) fn run(&mut self) {
        while let Some((f, from)) = self.todo.pop() {
            self.code(f, from.as_ref());
        }
    }

    /// Adds the instructions that compute the arguments of a stop point.
    pub(crate) fn stop_args(&mut self, code: &LabelCode, stop: &StopInfo) {
        let ignored = self.ignored_values(&code.reg);
        for pc in stop.args_pc as usize..stop.pc as usize {
            if ignored.contains(&pc) {
                continue;
            }
            self.op(&code.reg.ops[pc], &code.reg, pc, None);
            // The body is after the code of the label
            if let RegOp::InlineCall { site } = &code.reg.ops[pc] {
                self.reach(code.reg.inlines[*site as usize].f, None);
            }
        }
        // A function value may come from before the stop point
        for l in &code.locals {
            self.values_of(&l.ty, None);
        }
    }

    /// Adds a `fn` called at `from`.
    pub(crate) fn reach(&mut self, f: u32, from: Option<&Place>) {
        let Some(code) = self.program.fns.get(f as usize) else {
            return;
        };
        let hidden = self.program.is_hidden_code(Some(f as usize), code.module);
        let key = (f, if hidden { from.cloned() } else { None });
        if self.seen.insert(key.clone()) {
            self.todo.push(key);
        }
    }

    /// Adds the function values in a constant.
    fn reach_value(&mut self, v: &Value, from: Option<&Place>) {
        for f in fns_in(v) {
            self.reach(f, from);
        }
    }

    /// Adds the function values that a value of type `ty` from elsewhere (an argument, a module variable) can hold.
    pub(crate) fn values_of(&mut self, ty: &Ty, from: Option<&Place>) {
        let program = self.program;
        let Some(types) = types_in(program, ty) else {
            let made = self.made_values();
            made.iter().for_each(|&f| self.reach(f, from));
            return;
        };
        if !types.iter().any(|t| t.holds_fn(&program.types)) {
            return;
        }
        for &f in self.made_values().iter() {
            let fits = |t: &Ty| t.holds_in(&program.types, |t| holds_type_of(program, f, t));
            if types.iter().any(fits) {
                self.reach(f, from);
            }
        }
    }

    fn made_values(&mut self) -> Arc<[u32]> {
        let program = self.program;
        (self.values.get_or_insert_with(|| made_values(program))).clone()
    }

    fn code(&mut self, f: u32, from: Option<&Place>) {
        let program = self.program;
        let code = &program.fns[f as usize];
        let ignored = self.ignored_values(&code.reg);
        for (pc, op) in code.reg.ops.iter().enumerate() {
            if ignored.contains(&pc) {
                continue;
            }
            let at = self.place(f, code, pc, from);
            self.op(op, &code.reg, pc, at.as_ref());
        }
    }

    /// The instructions that make the hidden function value of a type parameter's associated `fn` for a call that never
    /// uses it. A call hands over all those of the constraint (`T::uniform` and `T::uniform_from`), whichever it needs.
    fn ignored_values(&self, code: &RegCode) -> BTreeSet<usize> {
        let program = self.program;
        let hidden = |f: u32| program.fns[f as usize].name == HIDDEN_ASSOC_NAME;
        let mut out = BTreeSet::new();
        for (at, op) in code.ops.iter().enumerate() {
            let r = match op {
                RegOp::MakeFn { dst, f, .. } if hidden(*f) => *dst,
                RegOp::Const { dst, k } => match &code.consts[*k] {
                    Value::Fn(v) if hidden(v.f) => *dst,
                    _ => continue,
                },
                _ => continue,
            };
            // The first instruction that uses the value: nothing else may, or another call takes it
            let rest = at + 1..code.ops.len();
            let Some(pc) = rest
                .clone()
                .find(|&pc| names_register(program, code, pc..pc + 1, r))
            else {
                continue;
            };
            let (f, start) = match &code.ops[pc] {
                RegOp::CallFn { f, start, .. } => (*f, *start),
                RegOp::InlineCall { site } => {
                    let s = &code.inlines[*site as usize];
                    (s.f, s.args)
                }
                _ => continue,
            };
            let callee = &program.fns[f as usize].reg;
            if r >= start && !names_register(program, callee, 0..callee.ops.len(), r - start) {
                out.insert(at);
            }
        }
        out
    }

    /// The line of the script that instruction `pc` stands for: its own, or that of the nearest call from a script when
    /// it is in code without lines of its own.
    fn place(&self, f: u32, code: &FnCode, pc: usize, from: Option<&Place>) -> Option<Place> {
        let program = self.program;
        let mut pc = pc;
        while let Some(site) = code.reg.inline_at(pc) {
            let body = &program.fns[site.f as usize];
            if !program.is_hidden_code(Some(site.f as usize), body.module) {
                return Some(place_in(body, code, pc));
            }
            pc = site.call as usize;
        }
        if program.is_hidden_code(Some(f as usize), code.module) && from.is_some() {
            return from.cloned();
        }
        Some(place_in(code, code, pc))
    }

    fn op(&mut self, op: &RegOp, code: &RegCode, pc: usize, at: Option<&Place>) {
        let program = self.program;
        (self.found)(Met::Op(op, code), at);
        match op {
            RegOp::CallQuery { native, .. } | RegOp::CallEffect { native, .. } => {
                self.native(*native, at);
            }
            RegOp::CallFn { f, .. } | RegOp::MakeFn { f, .. } => self.reach(*f, at),
            RegOp::Const { k, .. } | RegOp::IndexConst { k, .. } => {
                self.reach_value(&code.consts[*k], at);
            }
            RegOp::CallTrait { slot, .. } => self.slot(slot & !BY_SELF, at),
            RegOp::CallOp { op, .. } => {
                for ((o, _), entries) in &program.op_dispatch {
                    for (_, e) in entries.iter().filter(|_| o == op) {
                        match e {
                            OpEntry::Fn(f) => self.reach(*f, at),
                            OpEntry::Native(n) => self.native(*n, at),
                        }
                    }
                }
            }
            RegOp::LoadGlobal { g, .. }
            | RegOp::LoadField {
                place: PlaceRef::Global(g),
                ..
            } => {
                self.values_of(&program.globals[*g as usize].ty, at);
            }
            RegOp::Iter {
                op: IterOp::FromUser,
                args,
                ..
            } => match int_before(code, pc, args[1]) {
                Some(slot) => self.slot(slot, at),
                None => (0..program.trait_dispatch.len() as u32).for_each(|s| self.slot(s, at)),
            },
            _ => {
                let hidden = hidden_calls(op);
                for (runs, impls) in [
                    (hidden.eq, &program.eq_impls),
                    (hidden.ord, &program.ord_impls),
                    (hidden.display, &program.display_impls),
                ] {
                    if runs {
                        impls.values().for_each(|f| self.reach(*f, at));
                    }
                }
            }
        }
    }

    fn slot(&mut self, slot: u32, at: Option<&Place>) {
        let program = self.program;
        if let Some(impls) = program.trait_dispatch.get(slot as usize) {
            impls.values().for_each(|f| self.reach(*f, at));
        }
    }

    fn native(&mut self, n: u32, at: Option<&Place>) {
        (self.found)(Met::Native(&self.program.natives[n as usize]), at);
    }
}

/// The place of instruction `pc` of `code`, written in `f`.
fn place_in(f: &FnCode, code: &FnCode, pc: usize) -> Place {
    let unit = match (&f.site, f.name == LAMBDA_NAME) {
        // `module::unit#hash:n`
        (Some(site), true) => {
            let unit = site.rsplit_once('#').map_or(&site[..], |(u, _)| u);
            unit.split_once("::").map_or(unit, |(_, u)| u).to_string()
        }
        _ => f.name.clone(),
    };
    Place {
        module: f.module,
        line: code.lines.get(pc).copied().unwrap_or(0),
        unit,
    }
}

/// The number that the nearest instruction before `pc` puts into register `r`.
fn int_before(code: &RegCode, pc: usize, r: Reg) -> Option<u32> {
    code.ops[..pc].iter().rev().find_map(|op| match op {
        RegOp::Int { dst, n } if *dst == r => u32::try_from(*n).ok(),
        _ => None,
    })
}

/// The `fn`s made into values in the code of the labels and `fn`s, and in constants.
fn made_values(program: &Program) -> Arc<[u32]> {
    let mut out = BTreeSet::new();
    let labels = program.labels.iter().map(|l| &l.reg);
    for code in labels.chain(program.fns.iter().map(|f| &f.reg)) {
        for op in &code.ops {
            if let RegOp::MakeFn { f, .. } = op {
                out.insert(*f);
            }
        }
        for (_, v) in code.consts.iter_enumerated() {
            out.extend(fns_in(v));
        }
    }
    for g in &program.globals {
        out.extend(fns_in(&g.init));
    }
    out.into_iter().collect()
}

/// The `fn`s of the function values in a value (also in their captured values).
fn fns_in(v: &Value) -> Vec<u32> {
    let mut out = Vec::new();
    let mut todo = vec![v];
    while let Some(v) = todo.pop() {
        match v {
            Value::Fn(fv) => {
                out.push(fv.f);
                todo.extend(fv.captures.iter());
            }
            Value::List(items) => todo.extend(items.as_slice().iter()),
            Value::Map(entries) => todo.extend(entries.entries().map(|(_, v)| v)),
            Value::Option(OptionValue(Some(inner))) => todo.push(inner),
            Value::Result(r) => todo.push(r.get().unwrap_or_else(|e| e)),
            Value::Struct(st) | Value::Tuple(st) => todo.extend(st.values().iter()),
            Value::Enum(e) => todo.extend(e.args().iter()),
            _ => {}
        }
    }
    out
}

/// `ty` and the types that its `dyn` values can be. `None` when they can hold a function value of any type (a type with
/// type parameters, a `dyn` value that carries functions, an iterator).
fn types_in(program: &Program, ty: &Ty) -> Option<Vec<Ty>> {
    let mut out = vec![ty.clone()];
    let mut next = 0;
    while let Some(ty) = out.get(next).cloned() {
        next += 1;
        if ty.holds_iter(&program.types) {
            return None;
        }
        let traits = RefCell::new(BTreeSet::new());
        ty.holds_in(&program.types, |t| {
            dyn_traits(t, &mut traits.borrow_mut());
            false
        });
        for (name, kind) in program.dyn_impls.keys() {
            if !traits.borrow().contains(&name[..]) {
                continue;
            }
            let ty = match find_type(&program.types, kind) {
                Some(d) if !d.params.is_empty() => return None,
                Some(d) => match d.kind {
                    TypeKind::Struct { .. } => Ty::Struct(kind[..].into(), Shared::default()),
                    TypeKind::Enum { .. } => Ty::Enum(kind[..].into(), Shared::default()),
                },
                None if matches!(&kind[..], "list" | "map" | "Option" | "Result")
                    || kind == DYN_TABLE_TYPE =>
                {
                    return None;
                }
                None => continue,
            };
            if !out.contains(&ty) {
                out.push(ty);
            }
        }
    }
    Some(out)
}

/// The traits of the `dyn` types written in a type.
fn dyn_traits(ty: &Ty, out: &mut BTreeSet<String>) {
    if let Ty::Dyn(t) = ty {
        out.insert(t.to_string());
    }
    ty.inner().for_each(|t| dyn_traits(t, out));
}

/// Whether a function type written in `ty` is the type of the `fn` `f`.
fn holds_type_of(program: &Program, f: u32, ty: &Ty) -> bool {
    match ty {
        Ty::Fn(ps, ret) if program.fn_has_type(f, ps, ret) => true,
        _ => ty.inner().any(|t| holds_type_of(program, f, t)),
    }
}

/// Which `impl`s of the built-in traits an instruction may run on the values it is given.
struct Hidden {
    eq: bool,
    ord: bool,
    display: bool,
}

/// The `eq`, `cmp` and `fmt` that an instruction runs without a call written for them. An instruction that is not listed
/// is taken to run any of them, so that a new one misses nothing until it is added here.
fn hidden_calls(op: &RegOp) -> Hidden {
    use RegOp::*;
    let runs = |eq, ord, display| Hidden { eq, ord, display };
    match op {
        Eq { .. } | Ne { .. } | ListContains { .. } | ListDedup { .. } => runs(true, false, false),
        ListSortBy { .. } | ListExtreme { .. } | KeyBetter { .. } | Ord { .. } => {
            runs(false, true, false)
        }
        ListOp { op, .. } => runs(
            false,
            matches!(op, crate::base::ops::ListOp::BinarySearch),
            false,
        ),
        // The ends that order keys; the others only run the function values made elsewhere
        Iter { op, .. } => runs(
            false,
            matches!(op, IterOp::MinBy | IterOp::MaxBy | IterOp::SortByKey),
            false,
        ),
        ToStr { .. } => runs(false, false, true),
        Int { .. }
        | Move { .. }
        | Dup { .. }
        | Take { .. }
        | Set { .. }
        | SetMove { .. }
        | LoadHost { .. }
        | LoadRef { .. }
        | StoreRef { .. }
        | PushRef { .. }
        | Mutate { .. }
        | Taken { .. }
        | LoadField { .. }
        | GetField { .. }
        | IdField { .. }
        | LoadIndexField { .. }
        | IndexField { .. }
        | MapField { .. }
        | ArithFieldsI { .. }
        | ArithIndexFieldsI { .. }
        | CheckedArithIndexFieldsI { .. }
        | CheckIndex { .. }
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
        | Bits { .. }
        | BitNot { .. }
        | Not { .. }
        | Num { .. }
        | Str { .. }
        | ToInt { .. }
        | ToFloat { .. }
        | ToFixed { .. }
        | Concat { .. }
        | Range { .. }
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
        | JumpTable { .. }
        | MakeTuple { .. }
        | MakeList { .. }
        | MakeSome { .. }
        | MakeResult { .. }
        | MakeStruct { .. }
        | MakeStructAt { .. }
        | UpdateStruct { .. }
        | MakeEnum { .. }
        | MakeMap { .. }
        | MapGet { .. }
        | MapHas { .. }
        | MapKeys { .. }
        | MapValues { .. }
        | MapCompact { .. }
        | CheckDepth { .. }
        | Index { .. }
        | Len { .. }
        | IsEmpty { .. }
        | ListReverse { .. }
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
        | ForNextBack { .. }
        | ForIter { .. }
        | ForMapNext { .. }
        | ForRange { .. }
        | ForRangeBack { .. }
        | CallValue { .. }
        | InlineCall { .. }
        | InlineReturn { .. }
        | ArgsBegin
        | Return { .. }
        | Random { .. }
        | RandomFloat { .. }
        | ListChoose { .. }
        | ReturnFn { .. }
        | End => runs(false, false, false),
        _ => runs(true, true, true),
    }
}
