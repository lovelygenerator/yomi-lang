//! Iterators (`Iter<T>`): making their elements one at a time, and the methods that make and use them.

use crate::value::OptionValue;

use super::*;
use crate::base::ops::IterOp;
use crate::value::{FnValue, IterNode, IterValue, MapData};
use alloc::sync::Arc;

/// The next element and the iterator of the rest, or `None` at the end.
type Next = Option<(Value, IterNode)>;

/// The steps of a value that a method takes as an iterator (an iterator, or a `list` whose elements it goes through).
fn node_of(v: Value) -> Result<IterNode, Corrupt> {
    match v {
        Value::Iter(it) => Ok(it.0.0.clone()),
        Value::List(items) => Ok(IterNode::list(items)),
        _ => Err(Corrupt),
    }
}

fn fn_of(v: Value) -> Result<Shared<FnValue>, Corrupt> {
    match v {
        Value::Fn(f) => Ok(f),
        _ => Err(Corrupt),
    }
}

fn iter_value(node: IterNode) -> Value {
    Value::Iter(Shared::new(IterValue(node)))
}

/// A count argument of `take`, `skip` (`0` or more) or `step_by` (`1` or more).
fn count(method: &'static str, v: &Value, least: i64) -> Result<usize, VmErrorKind> {
    let n = match v {
        Value::Int(n) => *n,
        _ => return Err(VmErrorKind::CorruptProgram),
    };
    if n < least {
        return Err(VmErrorKind::InvalidCount { method, value: n });
    }
    usize::try_from(n).map_err(|_| VmErrorKind::InvalidCount { method, value: n })
}

impl Vm<'_> {
    fn call_value(
        &mut self,
        m: &mut Meter,
        program: &Program,
        f: &FnValue,
        args: impl IntoIterator<Item = Value>,
    ) -> Result<Value, OpError> {
        Ok(self.call_sync_with(m, program, f.f, args, &f.captures)?)
    }

    /// Calls the `next` (`&mut self`) of a script's iterator `f` on `state`: the element (`None` at the end) and the
    /// state after it. The state is kept past the registers of the code being run while `next` rewrites it.
    fn user_next(
        &mut self,
        m: &mut Meter,
        program: &Program,
        state: Value,
        f: &FnValue,
    ) -> Result<(Option<Value>, Value), OpError> {
        let at = self.locals.len();
        self.locals.push(state);
        self.pending_refs.push(crate::vm::run::refs::RefTarget {
            root: crate::vm::run::refs::RefRoot::Frame(self.fn_frames.len(), at as u32),
            steps: Vec::new(),
            idxs: Vec::new(),
        });
        // After an error, `locals` are those of the `fn` that failed
        let x = self.call_sync_with(m, program, f.f, [Value::Unit], &f.captures)?;
        let state = self.locals.drain(at..).next().unwrap_or(Value::Unit);
        let x = match x {
            Value::Option(x) => x.into_option(),
            _ => return Err(Corrupt.into()),
        };
        Ok((x, state))
    }

    fn test(
        &mut self,
        m: &mut Meter,
        program: &Program,
        f: &FnValue,
        x: &Value,
    ) -> Result<bool, OpError> {
        Ok(matches!(
            self.call_value(m, program, f, [x.clone()])?,
            Value::Bool(true)
        ))
    }

    /// The first element of `node` and the iterator of the rest. Each step of `node` takes the elements of the one before
    /// it on the host's stack, and `flat_map` may go on into an iterator that a function has just made, so the nesting is
    /// counted here too.
    fn iter_next(
        &mut self,
        m: &mut Meter,
        program: &Program,
        node: &IterNode,
    ) -> Result<Next, OpError> {
        if self.iter_depth >= MAX_HOST_DEPTH {
            return Err(VmErrorKind::CallDepthExceeded.into());
        }
        // One instruction can take any number of elements
        if self.interrupt.is_interrupted() {
            return Err(VmErrorKind::Interrupted.into());
        }
        self.iter_depth += 1;
        let r = self.iter_step(m, program, node);
        self.iter_depth -= 1;
        r
    }

    /// The body of [`Vm::iter_next`]. Each element made at a source costs one step.
    fn iter_step(
        &mut self,
        m: &mut Meter,
        program: &Program,
        node: &IterNode,
    ) -> Result<Next, OpError> {
        Ok(match node {
            IterNode::List(items, at, bytes) => {
                let Some(x) = items.at(*at) else {
                    return Ok(None);
                };
                m.charge(1)?;
                let rest = bytes.saturating_sub(x.approx_bytes());
                Some((x.clone(), IterNode::List(items.clone(), at + 1, rest)))
            }
            &IterNode::Range { start, end, rev } => {
                if start >= end {
                    return Ok(None);
                }
                m.charge(1)?;
                if rev {
                    let rest = IterNode::Range {
                        start,
                        end: end - 1,
                        rev,
                    };
                    Some((Value::Int(end - 1), rest))
                } else {
                    let rest = IterNode::Range {
                        start: start + 1,
                        end,
                        rev,
                    };
                    Some((Value::Int(start), rest))
                }
            }
            IterNode::User(state, f) => {
                m.charge(1)?;
                let (x, state) = self.user_next(m, program, state.clone(), f)?;
                x.map(|x| (x, IterNode::User(state, f.clone())))
            }
            IterNode::Map(n, f) => match self.iter_next(m, program, n)? {
                None => None,
                Some((x, rest)) => {
                    let y = self.call_value(m, program, f, [x])?;
                    Some((y, IterNode::Map(Arc::new(rest), f.clone())))
                }
            },
            IterNode::Filter(n, f) => {
                let mut cur = n.clone();
                loop {
                    let Some((x, rest)) = self.iter_next(m, program, &cur)? else {
                        break None;
                    };
                    cur = Arc::new(rest);
                    if self.test(m, program, f, &x)? {
                        break Some((x, IterNode::Filter(cur, f.clone())));
                    }
                }
            }
            IterNode::FilterMap(n, f) => {
                let mut cur = n.clone();
                loop {
                    let Some((x, rest)) = self.iter_next(m, program, &cur)? else {
                        break None;
                    };
                    cur = Arc::new(rest);
                    if let Value::Option(OptionValue(Some(y))) =
                        self.call_value(m, program, f, [x])?
                    {
                        break Some((
                            Shared::unwrap_or_clone(y),
                            IterNode::FilterMap(cur, f.clone()),
                        ));
                    }
                }
            }
            IterNode::FlatMap(n, f, inner) => {
                let (mut outer, mut inner) = (n.clone(), inner.clone());
                loop {
                    if let Some(c) = &inner
                        && let Some((y, rest)) = self.iter_next(m, program, c)?
                    {
                        let next = IterNode::FlatMap(outer, f.clone(), Some(Arc::new(rest)));
                        break Some((y, next));
                    }
                    let Some((x, rest)) = self.iter_next(m, program, &outer)? else {
                        break None;
                    };
                    outer = Arc::new(rest);
                    inner = Some(Arc::new(node_of(self.call_value(m, program, f, [x])?)?));
                }
            }
            IterNode::Take(n, k) => {
                if *k == 0 {
                    return Ok(None);
                }
                self.iter_next(m, program, n)?
                    .map(|(x, rest)| (x, IterNode::Take(Arc::new(rest), k - 1)))
            }
            IterNode::Skip(n, k) => {
                let mut cur = (**n).clone();
                for _ in 0..*k {
                    match self.iter_next(m, program, &cur)? {
                        None => return Ok(None),
                        Some((_, rest)) => cur = rest,
                    }
                }
                self.iter_next(m, program, &cur)?
            }
            IterNode::TakeWhile(n, f) => match self.iter_next(m, program, n)? {
                Some((x, rest)) if self.test(m, program, f, &x)? => {
                    Some((x, IterNode::TakeWhile(Arc::new(rest), f.clone())))
                }
                _ => None,
            },
            IterNode::SkipWhile(n, f) => {
                let mut cur = (**n).clone();
                loop {
                    let Some((x, rest)) = self.iter_next(m, program, &cur)? else {
                        break None;
                    };
                    if !self.test(m, program, f, &x)? {
                        break Some((x, rest));
                    }
                    cur = rest;
                }
            }
            IterNode::Enumerate(n, i) => self.iter_next(m, program, n)?.map(|(x, rest)| {
                let pair = Value::tuple(vec![Value::Int(*i), x]);
                (pair, IterNode::Enumerate(Arc::new(rest), i + 1))
            }),
            IterNode::Zip(a, b) => {
                let Some((x, ra)) = self.iter_next(m, program, a)? else {
                    return Ok(None);
                };
                let Some((y, rb)) = self.iter_next(m, program, b)? else {
                    return Ok(None);
                };
                let pair = Value::tuple(vec![x, y]);
                Some((pair, IterNode::Zip(Arc::new(ra), Arc::new(rb))))
            }
            IterNode::Chain(a, b) => match self.iter_next(m, program, a)? {
                Some((x, ra)) => Some((x, IterNode::Chain(Arc::new(ra), b.clone()))),
                None => self.iter_next(m, program, b)?,
            },
            IterNode::Scan(n, f, acc) => match self.iter_next(m, program, n)? {
                None => None,
                Some((x, rest)) => {
                    let y = self.call_value(m, program, f, [acc.clone(), x])?;
                    Some((y.clone(), IterNode::Scan(Arc::new(rest), f.clone(), y)))
                }
            },
            IterNode::StepBy(n, k, first) => {
                let mut cur = (**n).clone();
                if !first {
                    for _ in 1..*k {
                        match self.iter_next(m, program, &cur)? {
                            None => return Ok(None),
                            Some((_, rest)) => cur = rest,
                        }
                    }
                }
                self.iter_next(m, program, &cur)?
                    .map(|(x, rest)| (x, IterNode::StepBy(Arc::new(rest), *k, false)))
            }
        })
    }

    /// A method that makes or uses an iterator (`args`: the receiver, then the arguments).
    #[inline(never)]
    pub(super) fn op_iter(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        op: IterOp,
        dst: Reg,
        args: [Reg; 3],
    ) -> OpResult {
        let program = at.program;
        let recv = self.operand(at, args[0]);
        let arg = |this: &mut Self, i: usize| this.operand(at, args[i]);
        let lazy = |this: &mut Self,
                    make: &dyn Fn(Arc<IterNode>, Value) -> Result<IterNode, Corrupt>|
         -> Result<Value, Corrupt> {
            let a = arg(this, 1);
            Ok(iter_value(make(Arc::new(node_of(recv.clone())?), a)?))
        };
        let v = match op {
            IterOp::FromList => iter_value(node_of(recv)?),
            IterOp::FromUser => {
                let (recv, next) = match (arg(self, 1), &recv) {
                    // `next` with what its `impl` needs to know of its type parameters
                    (Value::Fn(next), _) => (recv, next),
                    // The place of `next` in the table of a `dyn` value
                    (Value::Tuple(at), Value::Struct(st)) if recv.has_table() => {
                        match (at.values(), st.values()) {
                            ([Value::Int(at)], [v, Value::List(fns)]) => {
                                match usize::try_from(*at).ok().and_then(|at| fns.at(at)) {
                                    Some(Value::Fn(next)) => (v.clone(), next.clone()),
                                    _ => return Err(Corrupt.into()),
                                }
                            }
                            _ => return Err(Corrupt.into()),
                        }
                    }
                    (Value::Int(slot), _) => {
                        let slot = usize::try_from(slot).map_err(|_| Corrupt)?;
                        let f = crate::program::dispatch_key(&recv)
                            .and_then(|k| program.trait_dispatch.get(slot)?.get(k))
                            .ok_or(Corrupt)?;
                        let next = FnValue {
                            f: *f,
                            captures: Box::new([]),
                        };
                        (recv, Shared::new(next))
                    }
                    _ => return Err(Corrupt.into()),
                };
                iter_value(IterNode::User(recv, next))
            }
            IterOp::FromMap => {
                let Value::Map(map) = recv else {
                    return Err(Corrupt.into());
                };
                m.charge(crate::vm::run::listops::made_cost(map.len()))?;
                let pairs: crate::value::ListData = map
                    .entries()
                    .map(|(k, v)| Value::tuple(vec![k.clone(), v.clone()]))
                    .collect();
                iter_value(IterNode::list(pairs))
            }
            IterOp::FromRange | IterOp::FromRangeRev => {
                let (start, end) = crate::vm::run::listops::range_bounds(&recv).ok_or(Corrupt)?;
                iter_value(IterNode::Range {
                    start,
                    end,
                    rev: op == IterOp::FromRangeRev,
                })
            }
            IterOp::Map => lazy(self, &|n, f| Ok(IterNode::Map(n, fn_of(f)?)))?,
            IterOp::Filter => lazy(self, &|n, f| Ok(IterNode::Filter(n, fn_of(f)?)))?,
            IterOp::FilterMap => lazy(self, &|n, f| Ok(IterNode::FilterMap(n, fn_of(f)?)))?,
            IterOp::FlatMap => lazy(self, &|n, f| Ok(IterNode::FlatMap(n, fn_of(f)?, None)))?,
            IterOp::TakeWhile => lazy(self, &|n, f| Ok(IterNode::TakeWhile(n, fn_of(f)?)))?,
            IterOp::SkipWhile => lazy(self, &|n, f| Ok(IterNode::SkipWhile(n, fn_of(f)?)))?,
            IterOp::Zip => lazy(self, &|n, o| Ok(IterNode::Zip(n, Arc::new(node_of(o)?))))?,
            IterOp::Chain => lazy(self, &|n, o| Ok(IterNode::Chain(n, Arc::new(node_of(o)?))))?,
            IterOp::Enumerate => iter_value(IterNode::Enumerate(Arc::new(node_of(recv)?), 0)),
            IterOp::Take | IterOp::Skip | IterOp::StepBy => {
                let a = arg(self, 1);
                let n = Arc::new(node_of(recv)?);
                match op {
                    IterOp::Take => iter_value(IterNode::Take(n, count("take", &a, 0)?)),
                    IterOp::Skip => iter_value(IterNode::Skip(n, count("skip", &a, 0)?)),
                    _ => iter_value(IterNode::StepBy(n, count("step_by", &a, 1)?, true)),
                }
            }
            // The element after skipping `n`
            IterOp::Nth => {
                let n = count("nth", &arg(self, 1), 0)?;
                let mut rest = IterNode::Skip(Arc::new(node_of(recv)?), n);
                self.iter_end(m, program, IterOp::First, &mut rest, None, None)?
            }
            IterOp::StepNext
            | IterOp::StepNth
            | IterOp::StepFind
            | IterOp::StepPosition
            | IterOp::StepAny
            | IterOp::StepAll => {
                let mut cur = node_of(recv)?;
                let (end, a) = match op {
                    IterOp::StepNext => (IterOp::First, None),
                    IterOp::StepNth => {
                        let n = count("nth", &arg(self, 1), 0)?;
                        cur = IterNode::Skip(Arc::new(cur), n);
                        (IterOp::First, None)
                    }
                    IterOp::StepFind => (IterOp::Find, Some(arg(self, 1))),
                    IterOp::StepPosition => (IterOp::Position, Some(arg(self, 1))),
                    IterOp::StepAny => (IterOp::Any, Some(arg(self, 1))),
                    _ => (IterOp::All, Some(arg(self, 1))),
                };
                let found = self.iter_end(m, program, end, &mut cur, a, None)?;
                Value::tuple(vec![found, iter_value(cur)])
            }
            IterOp::Scan => {
                let (init, f) = (arg(self, 1), arg(self, 2));
                iter_value(IterNode::Scan(Arc::new(node_of(recv)?), fn_of(f)?, init))
            }
            _ => {
                let a =
                    (op != IterOp::CollectList && op != IterOp::CollectMap).then(|| arg(self, 1));
                let b = (op == IterOp::Fold).then(|| arg(self, 2));
                self.iter_end(m, program, op, &mut node_of(recv)?, a, b)?
            }
        };
        self.put_checked(dst, v)?;
        // After the size, which bounds how much there is to walk
        if let Value::Iter(it) = &self.locals[dst as usize]
            && !it.0.0.steps_within(crate::value::MAX_VALUE_DEPTH)
        {
            return Err(VmErrorKind::too_deep().into());
        }
        Ok(())
    }

    /// The methods that go through the elements (`a` and `b` are the arguments of those that take them). `cur` is left at
    /// what follows the last element used (empty when all were used).
    fn iter_end(
        &mut self,
        m: &mut Meter,
        program: &Program,
        op: IterOp,
        cur: &mut IterNode,
        a: Option<Value>,
        b: Option<Value>,
    ) -> Result<Value, OpError> {
        let f = match (op, &a, &b) {
            (IterOp::Fold, _, Some(f)) => Some(fn_of(f.clone())?),
            (IterOp::Fold | IterOp::First | IterOp::Last | IterOp::Count, ..) => None,
            (_, Some(f), _) => Some(fn_of(f.clone())?),
            _ => None,
        };
        let mut items: Vec<Value> = Vec::new();
        let mut acc = if op == IterOp::Fold { a } else { None };
        let mut n: i64 = 0;
        // The best element so far and its key (`min_by` and `max_by`; the first wins ties for the least, the last for the
        // greatest, as in Rust)
        let mut best: Option<(Value, Value)> = None;
        let mut keys: Vec<Value> = Vec::new();
        while let Some((x, rest)) = self.iter_next(m, program, cur)? {
            *cur = rest;
            match op {
                IterOp::SortByKey => {
                    keys.push(self.call_value(
                        m,
                        program,
                        f.as_ref().ok_or(Corrupt)?,
                        [x.clone()],
                    )?);
                    items.push(x);
                }
                IterOp::CollectList | IterOp::CollectMap | IterOp::SortByCmp => {
                    items.push(x);
                    if items.len().is_multiple_of(64) {
                        m.charge(4)?;
                    }
                }
                IterOp::Count => n += 1,
                IterOp::Fold => {
                    let f = f.as_ref().ok_or(Corrupt)?;
                    let prev = acc.take().ok_or(Corrupt)?;
                    acc = Some(self.call_value(m, program, f, [prev, x])?);
                }
                IterOp::Any if self.test(m, program, f.as_ref().ok_or(Corrupt)?, &x)? => {
                    return Ok(Value::Bool(true));
                }
                IterOp::All if !self.test(m, program, f.as_ref().ok_or(Corrupt)?, &x)? => {
                    return Ok(Value::Bool(false));
                }
                IterOp::Find if self.test(m, program, f.as_ref().ok_or(Corrupt)?, &x)? => {
                    return Ok(Value::some(x));
                }
                IterOp::Position => {
                    if self.test(m, program, f.as_ref().ok_or(Corrupt)?, &x)? {
                        return Ok(Value::some(Value::Int(n)));
                    }
                    n += 1;
                }
                IterOp::First => return Ok(Value::some(x)),
                IterOp::Last => items = vec![x],
                IterOp::MinBy | IterOp::MaxBy => {
                    let key =
                        self.call_value(m, program, f.as_ref().ok_or(Corrupt)?, [x.clone()])?;
                    let better = match &best {
                        None => true,
                        Some((_, b)) => {
                            m.charge(cmp_cost(&key, b))?;
                            let o = if program.ord_impls.is_empty() {
                                compare_keys(&key, b)?
                            } else {
                                self.values_cmp(m, program, &key, b)?
                            };
                            if op == IterOp::MaxBy {
                                o.is_ge()
                            } else {
                                o.is_lt()
                            }
                        }
                    };
                    if better {
                        best = Some((x, key));
                    }
                }
                IterOp::MinByCmp | IterOp::MaxByCmp => {
                    let better = match &best {
                        None => true,
                        Some((b, _)) => {
                            let o =
                                self.compare_with(m, program, f.as_ref().ok_or(Corrupt)?, &x, b)?;
                            if op == IterOp::MaxByCmp {
                                o.is_ge()
                            } else {
                                o.is_lt()
                            }
                        }
                    };
                    if better {
                        best = Some((x, Value::Unit));
                    }
                }
                IterOp::Reduce => {
                    acc = Some(match acc.take() {
                        None => x,
                        Some(prev) => {
                            self.call_value(m, program, f.as_ref().ok_or(Corrupt)?, [prev, x])?
                        }
                    });
                }
                _ => {}
            }
        }
        // Used up: later steps need not go through the exhausted stages again
        *cur = IterNode::list(ListData::new());
        Ok(match op {
            IterOp::CollectList => Value::List(items.into_iter().collect()),
            IterOp::CollectMap => {
                let pairs = items
                    .into_iter()
                    .map(|p| match p {
                        Value::Tuple(st) if st.values().len() == 2 => {
                            m.charge(key_cost(&st.values()[0]))?;
                            Ok((st.values()[0].clone(), st.values()[1].clone()))
                        }
                        _ => Err(OpError::from(Corrupt)),
                    })
                    .collect::<Result<_, _>>()?;
                Value::Map(MapData::from_pairs(pairs))
            }
            IterOp::Count => Value::Int(n),
            IterOp::Fold => acc.ok_or(Corrupt)?,
            IterOp::Any => Value::Bool(false),
            IterOp::All => Value::Bool(true),
            IterOp::Last => Value::option(items.pop()),
            IterOp::MinBy | IterOp::MaxBy | IterOp::MinByCmp | IterOp::MaxByCmp => {
                Value::Option(OptionValue(best.map(|(x, _)| Shared::new(x))))
            }
            IterOp::Reduce => Value::option(acc),
            IterOp::SortByKey => {
                m.charge(super::collect::sort_cost_of(&keys))?;
                let order = self.sorted_order(m, program, &keys)?;
                Value::List(order.into_iter().map(|i| items[i].clone()).collect())
            }
            IterOp::SortByCmp => {
                m.charge(super::collect::sort_cost(items.len()))?;
                let f = f.ok_or(Corrupt)?;
                // The comparison runs many times in a row: its frame is made once
                let kept = self.begin_kept(program, &f, 2)?;
                let order = self.sorted_order_by(items.len(), &mut |this, a, b| {
                    let v = this.kept_call(m, program, &f, [items[a].clone(), items[b].clone()])?;
                    Ok(super::calls::ordering_of(&v))
                })?;
                self.end_kept(kept);
                Value::List(order.into_iter().map(|i| items[i].clone()).collect())
            }
            _ => Value::Option(OptionValue(None)),
        })
    }

    /// One step of `for x in it` (and `for i, x in it`). If there is an element, puts it into `var` (and the index into
    /// `key`, unless it is `var`) and returns `true`.
    #[inline(never)]
    pub(super) fn for_iter(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        it: Reg,
        idx: Reg,
        var: Reg,
        key: Reg,
    ) -> Result<bool, OpError> {
        let node = match &self.locals[it as usize] {
            Value::Iter(v) => v.0.0.clone(),
            _ => return Err(Corrupt.into()),
        };
        let Some((x, rest)) = self.iter_next(m, at.program, &node)? else {
            return Ok(false);
        };
        let i = int(&self.locals, idx)?;
        let rest = iter_value(rest);
        let grow = x.approx_bytes() + rest.approx_bytes();
        let shrink =
            self.locals[var as usize].approx_bytes() + self.locals[it as usize].approx_bytes();
        self.locals[it as usize] = rest;
        self.locals[var as usize] = x;
        if key != var {
            put_int(&mut self.locals[key as usize], i);
        }
        put_int(
            &mut self.locals[idx as usize],
            i.checked_add(1).ok_or(Corrupt)?,
        );
        self.account(shrink, grow)?;
        Ok(true)
    }
}
