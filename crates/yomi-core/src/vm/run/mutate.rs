//! VM: rewriting places of variables, and accounting for the sizes of values.

use crate::value::OptionValue;
use crate::vm::*;

impl<'a> Vm<'a> {
    /// Notes that the host variable `id` is written: persistent data may change if it is a `Kind::Persistent` variable.
    #[inline]
    pub(in crate::vm) fn touch_host_var(&mut self, id: usize) {
        if self.registry.vars()[id].kind == crate::host::registry::Kind::Persistent {
            self.persistent_rev += 1;
        }
    }

    /// The total size of a sequence of local variables.
    pub(in crate::vm) fn locals_bytes(locals: &[Value]) -> usize {
        locals.iter().map(Value::approx_bytes).sum()
    }

    /// The total size of the local variables of a `fn`, leaving out the parameters in `fixed`
    /// ([`crate::program::FnCode::fixed`]).
    pub(in crate::vm) fn fn_locals_bytes(locals: &[Value], fixed: u64) -> usize {
        // Usually the parameters not counted come first
        let k = fixed.trailing_ones() as usize;
        if k >= locals.len() {
            return 0;
        }
        if k == 64 || fixed >> k == 0 {
            return Self::locals_bytes(locals.get(k..).unwrap_or(&[]));
        }
        locals
            .iter()
            .enumerate()
            .filter(|(i, _)| !crate::program::FnCode::is_fixed(fixed, *i))
            .map(|(_, v)| v.approx_bytes())
            .sum()
    }

    /// Counts from scratch the total size of values held in variables (including `fn` frames). Of each frame's array, only the
    /// local variables (the declared count) are counted (temporaries of the register backend are not).
    pub(in crate::vm) fn recount_total(&self) -> usize {
        let p = &self.program;
        let label_n = |l: usize| p.labels.get(l).map(|c| c.locals.len());
        // The number of local variables of the code of a frame, and its parameters that are not counted
        let code_n = |f: Option<usize>| match f {
            Some(f) => p
                .fns
                .get(f)
                .map_or((None, 0), |c| (Some(c.locals.len()), c.fixed)),
            None => (label_n(self.label), 0),
        };
        let frame_bytes = |locals: &[Value], f: Option<usize>| {
            let (n, fixed) = code_n(f);
            Self::fn_locals_bytes(vars(locals, n), fixed)
        };
        let code = match self.cur_fn {
            Some(f) => p.fns.get(f).map(|c| &c.reg),
            None => p.labels.get(self.label).map(|c| &c.reg),
        };
        // The local variables of an expanded `fn` body being run
        let inlined = code.and_then(|c| c.inline_at(self.pc)).map_or(0, |s| {
            let base = s.base as usize;
            let fc = &p.fns[s.f as usize];
            let n = fc.locals.len();
            Self::fn_locals_bytes(self.locals.get(base..base + n).unwrap_or(&[]), fc.fixed)
        });
        inlined
            + Self::locals_bytes(&self.globals)
            + Self::locals_bytes(&self.host_vars)
            + frame_bytes(&self.locals, self.cur_fn)
            + self
                .frames
                .iter()
                .map(|f| Self::locals_bytes(vars(&f.locals, label_n(f.label))))
                .sum::<usize>()
            + self
                .fn_frames
                .iter()
                .map(|f| frame_bytes(&f.locals, f.caller))
                .sum::<usize>()
            + self
                .fibers
                .parked
                .iter()
                .map(|fl| {
                    let wait_bytes = match &fl.wait {
                        crate::vm::fiber::Wait::Sending { value, .. } => value.approx_bytes(),
                        crate::vm::fiber::Wait::Selecting(items) => items
                            .iter()
                            .map(|w| match w {
                                crate::vm::fiber::SelectWait::Send { value, .. } => {
                                    value.approx_bytes()
                                }
                                _ => 0,
                            })
                            .sum::<usize>(),
                        _ => 0,
                    };
                    wait_bytes
                        + Self::locals_bytes(vars(&fl.locals, label_n(fl.label)))
                        + fl.frames
                            .iter()
                            .map(|f| Self::locals_bytes(vars(&f.locals, label_n(f.label))))
                            .sum::<usize>()
                })
                .sum::<usize>()
            + self
                .fibers
                .channels
                .values()
                .map(crate::vm::fiber::Channel::bytes)
                .sum::<usize>()
    }

    /// Records that the total size of variables decreased by `shrink` and increased by `grow`. `MemoryLimitExceeded` if the
    /// limit is exceeded.
    pub(in crate::vm) fn account(&mut self, shrink: usize, grow: usize) -> Result<(), VmErrorKind> {
        self.total = (self.total + grow).saturating_sub(shrink);
        match self.cfg.max_total_bytes {
            Some(max) if self.total > max => Err(VmErrorKind::MemoryLimitExceeded),
            _ => Ok(()),
        }
    }

    /// `LambdaNotSaveable` when `v`, about to go into the module variable `g`, holds a lambda.
    #[cold]
    pub(in crate::vm) fn check_no_lambda(&self, g: u32, v: &Value) -> Result<(), VmErrorKind> {
        if !self.program.holds_lambda(v) {
            return Ok(());
        }
        let g = &self.program.globals[g as usize];
        Err(VmErrorKind::LambdaNotSaveable {
            name: crate::base::ident::join(&self.program.modules[g.module as usize], &g.name),
        })
    }

    /// Returns the value of a place (a variable) in a mutable form.
    pub(in crate::vm) fn place_mut(&mut self, place: PlaceRef) -> Result<&mut Value, Corrupt> {
        Ok(match place {
            PlaceRef::Local(i) => &mut self.locals[i as usize],
            PlaceRef::Global(i) => {
                if self.program.globals[i as usize].persistent {
                    self.persistent_rev += 1;
                }
                &mut self.globals[i as usize]
            }
            PlaceRef::Host(i) => {
                let id = self.host_var_ids[i as usize];
                self.touch_host_var(id);
                &mut self.host_vars[id]
            }
            PlaceRef::Ref(k) => self.ref_root_mut(k)?,
        })
    }

    /// Updates a place (a variable, and the way to follow fields, indices and keys) in place (the `Mutate` instruction).
    /// `idxs` are the indices and keys of the path (in step order), `insert_at` is the index of `insert`, and `operand` is the
    /// value (none for `Clear` and `Shuffle`). Returns the change in the total size of variables `(decrease, increase)` (the
    /// caller records it).
    ///
    /// `list`s and `map`s that are not shared are updated in place (`push` and the like are amortized O(1)). If shared (when a
    /// `for`'s iteration target, a snapshot or the like has the same contents), only those `list`s and `map`s are copied while
    /// following the path (copy on write; other owners are not affected). After the update, the total sizes held by nested
    /// `list`s and `map`s are corrected by adding or subtracting only the change, along the `list`s and `map`s of the path
    /// followed.
    pub(in crate::vm) fn mutate_with(
        &mut self,
        place: PlaceRef,
        (path, action): (&[PathStep], Action),
        idxs: &[Value],
        insert_at: Option<i64>,
        operand: Option<Value>,
    ) -> Result<(usize, usize), VmErrorKind> {
        if let Some(
            v @ (Value::Fn(_)
            | Value::List(_)
            | Value::Map(_)
            | Value::Option(_)
            | Value::Result(_)
            | Value::Struct(_)
            | Value::Tuple(_)
            | Value::Enum(_)),
        ) = &operand
        {
            let root = match place {
                PlaceRef::Global(g) => Some(g),
                PlaceRef::Ref(k) => match self.refs.get(k as usize).map(|t| t.root) {
                    Some(crate::vm::run::refs::RefRoot::Global(g)) => Some(g),
                    _ => None,
                },
                PlaceRef::Local(_) | PlaceRef::Host(_) => None,
            };
            if let Some(g) = root
                && self.program.global_holds[g as usize].fns
            {
                crate::value::note_copy(v.approx_bytes() / 8);
                self.check_no_lambda(g, v)?;
            }
        }
        // Through a `&mut` parameter, the path starts at the variable its place starts from (built in reused arrays)
        if let PlaceRef::Ref(k) = place
            && !self.refs.get(k as usize).ok_or(Corrupt)?.steps.is_empty()
        {
            let (mut full_path, mut full_idxs) = (
                core::mem::take(&mut self.ref_path),
                core::mem::take(&mut self.ref_idxs),
            );
            let t = &self.refs[k as usize];
            crate::vm::run::regexec::note_keys(&t.idxs);
            full_path.extend_from_slice(&t.steps);
            full_path.extend_from_slice(path);
            full_idxs.extend(t.idxs.iter().cloned());
            full_idxs.extend(idxs.iter().cloned());
            let result =
                self.mutate_path(place, (&full_path, action), &full_idxs, insert_at, operand);
            full_path.clear();
            full_idxs.clear();
            (self.ref_path, self.ref_idxs) = (full_path, full_idxs);
            return result;
        }
        self.mutate_path(place, (path, action), idxs, insert_at, operand)
    }

    fn mutate_path(
        &mut self,
        place: PlaceRef,
        (path, action): (&[PathStep], Action),
        idxs: &[Value],
        insert_at: Option<i64>,
        operand: Option<Value>,
    ) -> Result<(usize, usize), VmErrorKind> {
        let max = self.cfg.max_value_bytes;
        let mut operand = operand;
        if let ([step], Some(key)) = (path, idxs.first())
            && let Some(delta) = self.mutate_one(place, *step, action, key, &mut operand)
        {
            return delta;
        }
        // `shuffle` uses the random generator while the place is borrowed, so use a copy and put it back afterwards
        let mut rng = self.rng.main.clone();
        let mut taken = Value::Unit;
        let (delta, adjust_nodes) = {
            let mut it = idxs.iter();
            let mut cur: &mut Value = self.place_mut(place)?;
            for (n, step) in path.iter().enumerate() {
                // Only an assignment at the last step adds a missing key (check the size before adding)
                if n + 1 == path.len() && action == Action::Set && *step == PathStep::Key {
                    let Value::Map(entries) = &mut *cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let key = it.next().ok_or(Corrupt)?;
                    match entries.slot(key) {
                        Some(i) => cur = entries.value_mut(i),
                        None => {
                            let v = operand.ok_or(Corrupt)?;
                            let add = key.approx_bytes() + v.approx_bytes();
                            if 24 + entries.content_bytes() + add > max || v.approx_bytes() > max {
                                return Err(VmErrorKind::ValueTooLarge);
                            }
                            entries.push_new(key.clone(), v);
                            // The total size of the `map` itself was corrected when adding. Report it outward
                            return self.finish_mutate(place, path, idxs, path.len() - 1, (0, add));
                        }
                    }
                } else {
                    cur = step_into(cur, step, &mut it)?;
                }
            }
            let delta = match action {
                Action::Set => {
                    let v = operand.ok_or(Corrupt)?;
                    let grow = v.approx_bytes();
                    if grow > max {
                        return Err(VmErrorKind::ValueTooLarge);
                    }
                    let shrink = cur.approx_bytes();
                    *cur = v;
                    (shrink, grow)
                }
                Action::Arith(op) => {
                    let rhs = operand.ok_or(Corrupt)?;
                    // Every number has the same size (8)
                    *cur = arith(op, cur.clone(), rhs)?;
                    (0, 0)
                }
                Action::Push => {
                    let Value::List(items) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let item = operand.ok_or(Corrupt)?;
                    let grow = item.approx_bytes();
                    if 24 + items.content_bytes() + grow > max {
                        return Err(VmErrorKind::ValueTooLarge);
                    }
                    items.push(item);
                    (0, grow)
                }
                Action::Insert => {
                    let Value::List(items) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let k = insert_at.ok_or(Corrupt)?;
                    let item = operand.ok_or(Corrupt)?;
                    let len = items.len();
                    // Inserting at the end (`len`) is also allowed
                    let Some(at) = usize::try_from(k).ok().filter(|&k| k <= len) else {
                        return Err(VmErrorKind::IndexOutOfRange {
                            index: k,
                            len: len as i64,
                        });
                    };
                    let grow = item.approx_bytes();
                    if 24 + items.content_bytes() + grow > max {
                        return Err(VmErrorKind::ValueTooLarge);
                    }
                    note_moved(len - at);
                    items.insert(at, item);
                    (0, grow)
                }
                Action::Remove => match cur {
                    Value::List(items) => {
                        let Value::Int(k) = operand.ok_or(Corrupt)? else {
                            return Err(VmErrorKind::CorruptProgram);
                        };
                        let len = items.len();
                        match usize::try_from(k).ok().filter(|&k| k < len) {
                            Some(k) => {
                                note_moved(len - k);
                                let v = items.remove(k);
                                let shrink = v.approx_bytes();
                                taken = v;
                                (shrink, 0)
                            }
                            None => {
                                return Err(VmErrorKind::IndexOutOfRange {
                                    index: k,
                                    len: len as i64,
                                });
                            }
                        }
                    }
                    Value::Map(entries) => {
                        // A missing key does nothing
                        let key = operand.ok_or(Corrupt)?;
                        crate::vm::run::regexec::note_keys(core::slice::from_ref(&key));
                        match entries.slot(&key) {
                            Some(i) => {
                                let (k, v) = entries.remove_at(i);
                                let shrink = k.approx_bytes() + v.approx_bytes();
                                taken = Value::some(v);
                                (shrink, 0)
                            }
                            None => {
                                taken = Value::Option(OptionValue(None));
                                (0, 0)
                            }
                        }
                    }
                    _ => return Err(VmErrorKind::CorruptProgram),
                },
                Action::Clear => {
                    let shrink = cur.approx_bytes();
                    match cur {
                        Value::List(items) => items.clear(),
                        Value::Map(entries) => entries.clear(),
                        _ => return Err(VmErrorKind::CorruptProgram),
                    }
                    // An empty `list` or `map` is 24
                    (shrink, 24)
                }
                Action::Shuffle => {
                    let Value::List(items) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    crate::value::note_copy(items.len());
                    // Fisher–Yates (from the back, swap with a position in 0..=i). The size does not change
                    for i in (1..items.len()).rev() {
                        let j = rng.range_inclusive(0, i as i64) as usize;
                        items.swap(i, j);
                    }
                    (0, 0)
                }
                Action::Pop => {
                    let Value::List(items) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let v = items.pop();
                    let shrink = v.as_ref().map_or(0, Value::approx_bytes);
                    taken = Value::option(v);
                    (shrink, 0)
                }
                Action::Extend => {
                    let Value::List(items) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let Some(Value::List(more)) = operand else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let grow = more.content_bytes();
                    if 24 + items.content_bytes() + grow > max {
                        return Err(VmErrorKind::ValueTooLarge);
                    }
                    crate::value::note_copy(more.len());
                    for x in more.as_slice() {
                        items.push(x.clone());
                    }
                    (0, grow)
                }
                Action::Truncate => {
                    let Value::List(items) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let n = crate::vm::run::listops::non_negative(
                        "truncate",
                        &operand.ok_or(Corrupt)?,
                    )?;
                    (items.truncate(n), 0)
                }
                Action::Swap => {
                    let Value::List(items) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let len = items.len();
                    let at = |k: i64| {
                        usize::try_from(k).ok().filter(|&k| k < len).ok_or_else(|| {
                            VmErrorKind::IndexOutOfRange {
                                index: k,
                                len: len as i64,
                            }
                        })
                    };
                    let Some(Value::Int(j)) = operand else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let (a, b) = (at(insert_at.ok_or(Corrupt)?)?, at(j)?);
                    items.swap(a, b);
                    (0, 0)
                }
                Action::SwapRemove | Action::Drain => {
                    let Value::List(items) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    let (v, shrink) = take_out(items, action, insert_at, operand)?;
                    taken = v;
                    (shrink, 0)
                }
                Action::PushStr => {
                    let Value::Str(s) = cur else {
                        return Err(VmErrorKind::CorruptProgram);
                    };
                    // `s.push(c)` gives a `char`
                    let more = match operand {
                        Some(Value::Str(more)) => more,
                        Some(Value::Char(c)) => c.to_string().into(),
                        _ => return Err(VmErrorKind::CorruptProgram),
                    };
                    if 24 + s.len() + more.len() > max {
                        return Err(VmErrorKind::ValueTooLarge);
                    }
                    let copied = s.push_str(&more);
                    // Charged at the rate of building strings (bytes / 64; `take_copied` is divided by 16)
                    crate::value::note_copy((copied + more.len()) / 4);
                    (0, more.len())
                }
            };
            (delta, path.len())
        };
        if action == Action::Shuffle {
            self.rng.main = rng;
        }
        if matches!(
            action,
            Action::Pop | Action::Remove | Action::SwapRemove | Action::Drain
        ) {
            self.taken = taken;
        }
        self.finish_mutate(place, path, idxs, adjust_nodes, delta)
    }

    /// The fast path for assignment and compound assignment to a one-step path (`m[k]`, `xs[i]`) (does not follow the path
    /// again). Handles only the common cases; for others (including those that become errors, such as compound assignment to
    /// a missing key or an out-of-range index), returns `None` without taking `operand`, leaving it to the general path.
    #[inline(never)]
    pub(in crate::vm) fn mutate_one(
        &mut self,
        place: PlaceRef,
        step: PathStep,
        action: Action,
        key: &Value,
        operand: &mut Option<Value>,
    ) -> Option<Result<(usize, usize), VmErrorKind>> {
        let max = self.cfg.max_value_bytes;
        match (step, action, self.place_mut(place).ok()?) {
            (PathStep::Key, Action::Set, Value::Map(entries)) => {
                let v = operand.take()?;
                Some(match entries.slot_or_hash(key) {
                    Ok(i) => set_in(entries.value_mut(i), v, max).inspect(|&(shrink, grow)| {
                        if shrink != grow {
                            entries.adjust_bytes(shrink, grow);
                        }
                    }),
                    Err(hash) => {
                        let add = key.approx_bytes() + v.approx_bytes();
                        if 24 + entries.content_bytes() + add > max || v.approx_bytes() > max {
                            return Some(Err(VmErrorKind::ValueTooLarge));
                        }
                        entries.push_hashed(hash, key.clone(), v);
                        Ok((0, add))
                    }
                })
            }
            (PathStep::Key, Action::Arith(op), Value::Map(entries)) => {
                let i = entries.slot(key)?;
                let rhs = operand.take()?;
                Some(arith_in(entries.value_mut(i), op, rhs))
            }
            (PathStep::Index, Action::Set | Action::Arith(_), Value::List(items)) => {
                let Value::Int(k) = key else { return None };
                let item = usize::try_from(*k).ok().and_then(|k| items.item_mut(k))?;
                let v = operand.take()?;
                Some(match action {
                    Action::Arith(op) => arith_in(item, op, v),
                    _ => set_in(item, v, max).inspect(|&(shrink, grow)| {
                        if shrink != grow {
                            items.adjust_bytes(shrink, grow);
                        }
                    }),
                })
            }
            _ => None,
        }
    }

    /// Finishes `mutate`. Of the first `adjust_nodes` nodes of the path (from the variable's value to where the steps
    /// led), corrects the total size held by the nodes that are `list`s or `map`s by `delta` (decrease, increase).
    /// Returns `delta` as the change in the total size of variables.
    pub(in crate::vm) fn finish_mutate(
        &mut self,
        place: PlaceRef,
        path: &[PathStep],
        idxs: &[Value],
        adjust_nodes: usize,
        delta: (usize, usize),
    ) -> Result<(usize, usize), VmErrorKind> {
        if delta != (0, 0) && adjust_nodes > 0 {
            let mut it = idxs.iter();
            adjust_along(
                self.place_mut(place)?,
                &path[..adjust_nodes],
                &mut it,
                delta,
            );
        }
        Ok(delta)
    }
}

/// Corrects the sizes held by the nodes along `steps` (from `cur`), the innermost first, so that each node already sees the
/// corrected sizes of what it holds.
fn adjust_along(
    cur: &mut Value,
    steps: &[PathStep],
    it: &mut core::slice::Iter<'_, Value>,
    delta: (usize, usize),
) {
    let Some((step, rest)) = steps.split_first() else {
        return;
    };
    // The same path was followed before the update (it cannot fail)
    let Ok(next) = step_into(cur, step, it) else {
        return;
    };
    adjust_along(next, rest, it, delta);
    match cur {
        Value::List(items) => items.adjust_bytes(delta.0, delta.1),
        Value::Map(entries) => entries.adjust_bytes(delta.0, delta.1),
        Value::Struct(st) | Value::Tuple(st) => Shared::make_mut(st).adjust_bytes(delta.0, delta.1),
        Value::Enum(e) => Shared::make_mut(e).adjust_bytes(delta.0, delta.1),
        _ => {}
    }
}

/// Of a frame's array, the local variables (the first `n`; all if `None`).
fn vars(locals: &[Value], n: Option<usize>) -> &[Value] {
    &locals[..n.map_or(locals.len(), |n| n.min(locals.len()))]
}

/// The number of index and key steps in a path.
pub(in crate::vm) fn index_count(path: &[PathStep]) -> usize {
    path.iter()
        .filter(|st| matches!(st, PathStep::Index | PathStep::Key))
        .count()
}

/// Records that `n` elements are moved to another position, a quarter of the work of copying them.
fn note_moved(n: usize) {
    crate::value::note_copy(n / 4);
}

/// Assigns to a place and returns the change in size `(decrease, increase)`.
fn set_in(slot: &mut Value, v: Value, max: usize) -> Result<(usize, usize), VmErrorKind> {
    let grow = v.approx_bytes();
    if grow > max {
        return Err(VmErrorKind::ValueTooLarge);
    }
    let shrink = slot.approx_bytes();
    *slot = v;
    Ok((shrink, grow))
}

/// Does a compound assignment to a place (every number has the same size 8, so there is no change).
fn arith_in(slot: &mut Value, op: ArithOp, rhs: Value) -> Result<(usize, usize), VmErrorKind> {
    *slot = match (&*slot, rhs) {
        (Value::Int(a), Value::Int(b)) => Value::Int(int_arith(op, *a, b)?),
        (_, rhs) => arith(op, slot.clone(), rhs)?,
    };
    Ok((0, 0))
}

/// `xs.swap_remove(i)` and `xs.drain(lo..hi)`: the removed value and its size. Kept out of `mutate_path`, which is on the
/// path of deep recursion.
#[inline(never)]
fn take_out(
    items: &mut ListData,
    action: Action,
    lo: Option<i64>,
    operand: Option<Value>,
) -> Result<(Value, usize), VmErrorKind> {
    let Some(Value::Int(k)) = operand else {
        return Err(VmErrorKind::CorruptProgram);
    };
    let len = items.len();
    let bad = |index: i64| VmErrorKind::IndexOutOfRange {
        index,
        len: len as i64,
    };
    if action == Action::SwapRemove {
        let at = usize::try_from(k)
            .ok()
            .filter(|&at| at < len)
            .ok_or_else(|| bad(k))?;
        let v = items.swap_remove(at);
        let shrink = v.approx_bytes();
        return Ok((v, shrink));
    }
    let hi = if k == i64::MAX { len as i64 } else { k };
    let lo = lo.ok_or(Corrupt)?;
    let hi_at = usize::try_from(hi)
        .ok()
        .filter(|&h| h <= len)
        .ok_or_else(|| bad(hi))?;
    let lo_at = usize::try_from(lo)
        .ok()
        .filter(|&l| l <= hi_at)
        .ok_or_else(|| bad(lo))?;
    crate::value::note_copy(hi_at - lo_at);
    note_moved(len - hi_at);
    let out = items.drain(lo_at, hi_at);
    let shrink = out.content_bytes();
    Ok((Value::List(out), shrink))
}
