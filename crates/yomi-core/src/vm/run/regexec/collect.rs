//! Instructions whose work grows with the size of their values: building values, `list`s, `map`s and strings.
//!
//! They are kept out of the execution loop (`#[inline(never)]`): the call costs little next to their work, and a smaller
//! loop keeps the frequent instructions fast.

use crate::value::OptionValue;

use super::*;

/// The cost of sorting `n` elements: n × ⌈log₂ n⌉ ÷ 16 (section 1.9).
pub(super) fn sort_cost(n: usize) -> u64 {
    sort_cost_sized(n, 0)
}

/// The cost of sorting by the keys `ks`: [`sort_cost`], counting the size of the keys ÷ 8 where it is more than their number.
pub(super) fn sort_cost_of(ks: &[Value]) -> u64 {
    let bytes: usize = ks.iter().map(Value::approx_bytes).sum();
    sort_cost_sized(ks.len(), bytes)
}

fn sort_cost_sized(n: usize, bytes: usize) -> u64 {
    if n < 2 {
        return 0;
    }
    let log = u64::from(usize::BITS - (n - 1).leading_zeros());
    (n.max(bytes / 8) as u64).saturating_mul(log) / 16
}

/// The total of a list of numbers. Overflow is a runtime error, the same as for `+`.
fn sum_values(items: &ListData, kind: u8) -> Result<Value, VmErrorKind> {
    let mut total = match kind {
        1 => Value::Float(0.0),
        2 => Value::Fixed(crate::value::Fixed::ZERO),
        _ => Value::Int(0),
    };
    for v in items.as_slice() {
        total = arith(ArithOp::Add, total, v.clone())?;
    }
    Ok(total)
}

/// The `list` in an operand.
fn list_of(v: &Value) -> Result<&ListData, Corrupt> {
    match v {
        Value::List(items) => Ok(items),
        _ => Err(Corrupt),
    }
}

impl Vm<'_> {
    #[inline(never)]
    pub(super) fn op_make_list(&mut self, dst: Reg, start: Reg, n: u16) -> OpResult {
        let items = self.take_regs(start, n)?;
        Ok(self.put_checked(dst, Value::List(items.into()))?)
    }

    #[inline(never)]
    pub(super) fn op_make_tuple(&mut self, dst: Reg, start: Reg, n: u16) -> OpResult {
        let items = self.take_regs(start, n)?;
        let shape = crate::value::StructShape::tuple(items.len());
        let v = Value::Tuple(Shared::new(crate::value::StructValue::new_typed(
            shape, items,
        )));
        Ok(self.put_checked(dst, v)?)
    }

    #[inline(never)]
    pub(super) fn op_make_some(&mut self, at: Here<'_>, dst: Reg, a: Reg) -> OpResult {
        let inner = self.operand(at, a);
        Ok(self.put_checked(dst, Value::some(inner))?)
    }

    #[inline(never)]
    pub(super) fn op_make_result(&mut self, at: Here<'_>, dst: Reg, a: Reg, ok: bool) -> OpResult {
        let inner = self.operand(at, a);
        let r = if ok { Ok(inner) } else { Err(inner) };
        Ok(self.put_checked(dst, Value::result(r))?)
    }

    #[inline(never)]
    pub(super) fn op_make_struct(
        &mut self,
        at: Here<'_>,
        dst: Reg,
        start: Reg,
        ty: u32,
        order: Idx<Vec<u32>>,
    ) -> OpResult {
        let order = &at.code.orders[order];
        let first = start as usize;
        let given = self
            .locals
            .get_mut(first..first + order.len())
            .ok_or(Corrupt)?;
        let v = crate::vm::run::build::make_struct(at.program, ty, order, given)?;
        Ok(self.put_checked(dst, v)?)
    }

    #[inline(never)]
    pub(super) fn op_make_struct_at(
        &mut self,
        at: Here<'_>,
        dst: Reg,
        ty: u32,
        order: Idx<Vec<u32>>,
        regs: Idx<Box<[u32]>>,
    ) -> OpResult {
        let locals = &mut self.locals;
        let v = crate::vm::run::build::make_struct_from(
            at.program,
            ty,
            &at.code.orders[order],
            at.code.paths[regs]
                .iter()
                .map(|&x| match own(locals, x as Reg, at.vars) {
                    Some(v) => v,
                    None => locals[x as usize].clone(),
                }),
        )?;
        Ok(self.put_checked(dst, v)?)
    }

    #[inline(never)]
    pub(super) fn op_update_struct(
        &mut self,
        at: Here<'_>,
        dst: Reg,
        base: Reg,
        start: Reg,
        order: Idx<Vec<u32>>,
    ) -> OpResult {
        let order = &at.code.orders[order];
        let given = self.take_regs(start, u16::try_from(order.len()).map_err(|_| Corrupt)?)?;
        let Value::Struct(mut st) = self.operand(at, base) else {
            return Err(Corrupt.into());
        };
        if order.iter().any(|&di| di as usize >= st.values().len()) {
            return Err(Corrupt.into());
        }
        let fields = Shared::make_mut(&mut st);
        for (v, &di) in given.into_iter().zip(order) {
            fields.set_typed(di as usize, v);
        }
        Ok(self.put_checked(dst, Value::Struct(st))?)
    }

    #[inline(never)]
    pub(super) fn op_make_enum(
        &mut self,
        at: Here<'_>,
        dst: Reg,
        start: Reg,
        n: u16,
        ty: u32,
        variant: u32,
    ) -> OpResult {
        let args = self.take_regs(start, n)?;
        let v = crate::vm::run::build::make_enum(at.program, ty, variant, args)?;
        Ok(self.put_checked(dst, v)?)
    }

    #[inline(never)]
    pub(super) fn op_make_map(&mut self, m: &mut Meter, dst: Reg, start: Reg, n: u16) -> OpResult {
        let flat = self.take_regs(start, n.checked_mul(2).ok_or(Corrupt)?)?;
        m.charge(flat.iter().step_by(2).map(key_cost).sum())?;
        Ok(self.put_checked(dst, crate::vm::run::build::make_map(flat))?)
    }

    #[inline(never)]
    pub(super) fn op_map_field(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        list: Reg,
        path: Idx<Box<[u32]>>,
    ) -> OpResult {
        let o = own(&mut self.locals, list, at.vars);
        let items = list_of(arg(&self.locals, &o, list))?;
        let path = &at.code.paths[path];
        let mut out = Vec::with_capacity(items.len());
        for v in items.as_slice() {
            out.push(walk(v, path)?.clone());
        }
        m.charge(out.len() as u64 / 16)?;
        Ok(self.put_checked(dst, Value::List(out.into()))?)
    }

    #[inline(never)]
    pub(super) fn op_map_get(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        map: Reg,
        key: Reg,
    ) -> OpResult {
        let regs = &mut self.locals;
        let (om, ok) = (own(regs, map, at.vars), own(regs, key, at.vars));
        let Value::Map(entries) = arg(regs, &om, map) else {
            return Err(Corrupt.into());
        };
        let key = arg(regs, &ok, key);
        let found = entries.get(key).map(|v| Shared::new(v.clone()));
        let cost = key_cost(key);
        put(&mut regs[dst as usize], Value::Option(OptionValue(found)));
        Ok(m.charge(cost)?)
    }

    #[inline(never)]
    pub(super) fn op_map_has(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        map: Reg,
        key: Reg,
    ) -> OpResult {
        let regs = &mut self.locals;
        let (om, ok) = (own(regs, map, at.vars), own(regs, key, at.vars));
        let Value::Map(entries) = arg(regs, &om, map) else {
            return Err(Corrupt.into());
        };
        let key = arg(regs, &ok, key);
        let has = entries.contains_key(key);
        let cost = key_cost(key);
        put_bool(&mut regs[dst as usize], has);
        Ok(m.charge(cost)?)
    }

    #[inline(never)]
    pub(super) fn op_map_entries(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        map: Reg,
        keys: bool,
    ) -> OpResult {
        let regs = &mut self.locals;
        let om = own(regs, map, at.vars);
        let Value::Map(entries) = arg(regs, &om, map) else {
            return Err(Corrupt.into());
        };
        let cost = entries.len() as u64 / 16;
        let items = entries
            .iter()
            .map(|(k, v)| if keys { k.clone() } else { v.clone() })
            .collect();
        put(&mut regs[dst as usize], Value::List(items));
        Ok(m.charge(cost)?)
    }

    #[inline(never)]
    pub(super) fn op_list_contains(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        list: Reg,
        item: Reg,
    ) -> OpResult {
        let regs = &mut self.locals;
        let (ol, oi) = (own(regs, list, at.vars), own(regs, item, at.vars));
        let items = list_of(arg(regs, &ol, list))?;
        let x = arg(regs, &oi, item);
        let bytes = items.len().saturating_mul(x.approx_bytes());
        m.charge(bytes.min(items.content_bytes()).max(items.len() * 8) as u64 / 128)?;
        let has = if at.program.eq_impls.is_empty() {
            items.as_slice().contains(arg(regs, &oi, item))
        } else {
            let (xs, x) = (items.clone(), arg(regs, &oi, item).clone());
            let mut found = false;
            for v in xs.as_slice() {
                if self.values_eq(m, at.program, v, &x)? {
                    found = true;
                    break;
                }
            }
            found
        };
        put_bool(&mut self.locals[dst as usize], has);
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_list_sort_by(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        list: Reg,
        keys: Reg,
    ) -> OpResult {
        let program = at.program;
        // A plain `sort` has the list itself as the keys (taking a temporary register twice would find it empty)
        let same = list == keys;
        let regs = &mut self.locals;
        let ol = own(regs, list, at.vars);
        let ok = if same { None } else { own(regs, keys, at.vars) };
        let items = list_of(arg(regs, &ol, list))?;
        let ks = if same {
            items
        } else {
            list_of(arg(regs, &ok, keys))?
        };
        m.charge(sort_cost_sized(items.len(), ks.content_bytes()))?;
        let order = if program.ord_impls.is_empty() {
            if ks.len() != items.len() {
                return Err(Corrupt.into());
            }
            int_key_order(ks).map_or_else(
                || {
                    let mut order: Vec<usize> = (0..items.len()).collect();
                    let mut bad = false;
                    order.sort_by(|&a, &b| {
                        key_order(&ks.as_slice()[a], &ks.as_slice()[b], &mut bad)
                    });
                    if bad {
                        return Err(Corrupt);
                    }
                    Ok(order)
                },
                Ok,
            )?
        } else {
            let ks: Vec<Value> = ks.as_slice().to_vec();
            self.sorted_order(m, program, &ks)?
        };
        let items = list_of(arg(&self.locals, &ol, list))?;
        let sorted: ListData = order
            .into_iter()
            .map(|i| items.as_slice()[i].clone())
            .collect();
        put(&mut self.locals[dst as usize], Value::List(sorted));
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_list_reverse(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        list: Reg,
    ) -> OpResult {
        let regs = &mut self.locals;
        let ol = own(regs, list, at.vars);
        let items = list_of(arg(regs, &ol, list))?;
        let cost = items.len() as u64 / 16;
        let reversed: ListData = items.as_slice().iter().rev().cloned().collect();
        put(&mut regs[dst as usize], Value::List(reversed));
        Ok(m.charge(cost)?)
    }

    #[inline(never)]
    pub(super) fn op_list_op(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        op: crate::base::ops::ListOp,
        dst: Reg,
        a: Reg,
        b: Reg,
    ) -> OpResult {
        if op == crate::base::ops::ListOp::BinarySearch {
            return self.op_binary_search(m, at, dst, a, b);
        }
        let regs = &mut self.locals;
        let oa = own(regs, a, at.vars);
        let ob = if op.has_arg() && a != b {
            own(regs, b, at.vars)
        } else {
            None
        };
        let (va, vb) = (arg(regs, &oa, a), arg(regs, &ob, b));
        let (v, cost) = crate::vm::run::listops::apply(op, va, vb, self.cfg.max_value_bytes)?;
        m.charge(cost)?;
        Ok(self.put_checked(dst, v)?)
    }

    /// `xs.binary_search(x)`: `Ok(i)` of an element equal to `x`, or `Err(i)` where `x` would go to stay sorted.
    #[inline(never)]
    fn op_binary_search(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        a: Reg,
        b: Reg,
    ) -> OpResult {
        let program = at.program;
        let xs = list_of(&self.locals[a as usize])?.clone();
        let x = self.locals[b as usize].clone();
        let (mut lo, mut hi) = (0, xs.len());
        while lo < hi {
            m.charge(1)?;
            let mid = lo + (hi - lo) / 2;
            m.charge(cmp_cost(&xs.as_slice()[mid], &x))?;
            match self.values_cmp(m, program, &xs.as_slice()[mid], &x)? {
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
                core::cmp::Ordering::Equal => {
                    let v = Value::ok(Value::Int(mid as i64));
                    return Ok(self.put_checked(dst, v)?);
                }
            }
        }
        let v = Value::err(Value::Int(lo as i64));
        Ok(self.put_checked(dst, v)?)
    }

    #[inline(never)]
    pub(super) fn op_list_dedup(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        list: Reg,
    ) -> OpResult {
        let ol = own(&mut self.locals, list, at.vars);
        let items = list_of(arg(&self.locals, &ol, list))?.clone();
        m.charge(list_cost(&items))?;
        let mut out: Vec<Value> = Vec::with_capacity(items.len());
        for x in items.as_slice() {
            let same = match out.last() {
                Some(prev) => self.values_eq(m, at.program, prev, x)?,
                None => false,
            };
            if !same {
                out.push(x.clone());
            }
        }
        put(&mut self.locals[dst as usize], Value::List(out.into()));
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_list_choose(&mut self, at: Here<'_>, dst: Reg, list: Reg) -> OpResult {
        let regs = &mut self.locals;
        let ol = own(regs, list, at.vars);
        let items = list_of(arg(regs, &ol, list))?;
        let picked = (!items.is_empty()).then(|| {
            let i = self.rng.main.range_inclusive(0, items.len() as i64 - 1);
            Shared::new(items.as_slice()[i as usize].clone())
        });
        put(&mut regs[dst as usize], Value::Option(OptionValue(picked)));
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_list_sum(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        list: Reg,
        kind: u8,
    ) -> OpResult {
        let ol = own(&mut self.locals, list, at.vars);
        let items = list_of(arg(&self.locals, &ol, list))?;
        let cost = items.len() as u64 / 16;
        let v = sum_values(items, kind)?;
        put(&mut self.locals[dst as usize], v);
        Ok(m.charge(cost)?)
    }

    #[inline(never)]
    pub(super) fn op_list_extreme(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        list: Reg,
        keys: Reg,
        max: bool,
    ) -> OpResult {
        // `min` and `max` have the list itself as the keys (taking a temporary register twice would find it empty)
        let regs = &mut self.locals;
        let ol = own(regs, list, at.vars);
        let ok = if list == keys {
            None
        } else {
            own(regs, keys, at.vars)
        };
        let ks_reg = if list == keys { &ol } else { &ok };
        let items = list_of(arg(regs, &ol, list))?.clone();
        let ks = list_of(arg(regs, ks_reg, keys))?.clone();
        m.charge(list_cost(&ks))?;
        // The first element wins ties for the least, the last for the greatest (as in Rust)
        let mut best: Option<usize> = None;
        for i in 0..ks.len() {
            let better = match best {
                None => true,
                Some(b) => {
                    let o = if at.program.ord_impls.is_empty() {
                        compare_keys(&ks.as_slice()[i], &ks.as_slice()[b])?
                    } else {
                        self.values_cmp(m, at.program, &ks.as_slice()[i], &ks.as_slice()[b])?
                    };
                    if max { o.is_ge() } else { o.is_lt() }
                }
            };
            if better {
                best = Some(i);
            }
        }
        let found = match best {
            Some(i) => Some(Shared::new(items.at(i).ok_or(Corrupt)?.clone())),
            None => None,
        };
        put(
            &mut self.locals[dst as usize],
            Value::Option(OptionValue(found)),
        );
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_concat(
        &mut self,
        m: &mut Meter,
        at: Here<'_>,
        dst: Reg,
        start: Reg,
        n: u16,
    ) -> OpResult {
        let max = self.cfg.max_value_bytes;
        let first = start as usize;
        let parts = first..first + n as usize;
        let strs = self.locals[parts.clone()].iter().map(|v| match v {
            Value::Str(s) => s.len(),
            _ => 0,
        });
        let mut out = String::with_capacity(strs.sum::<usize>().min(max));
        for i in parts {
            match take_value(&mut self.locals[i]) {
                Value::Str(s) => out.push_str(&s),
                v => {
                    m.charge(size_cost(&v))?;
                    out.push_str(&self.display_text(m, at.program, &v)?);
                }
            }
            if out.len() > max {
                return Err(VmErrorKind::ValueTooLarge.into());
            }
        }
        m.charge(out.len() as u64 / 64)?;
        put(&mut self.locals[dst as usize], Value::Str(out.into()));
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_to_str(&mut self, m: &mut Meter, at: Here<'_>, dst: Reg, a: Reg) -> OpResult {
        let o = own(&mut self.locals, a, at.vars);
        m.charge(size_cost(arg(&self.locals, &o, a)))?;
        let s = if at.program.display_impls.is_empty() {
            arg(&self.locals, &o, a).to_text_hiding(&at.program.private_fields)
        } else {
            let v = o.unwrap_or_else(|| self.locals[a as usize].clone());
            self.display_text(m, at.program, &v)?
        };
        m.charge(s.len() as u64 / 64)?;
        put(&mut self.locals[dst as usize], Value::Str(s.into()));
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_range(&mut self, dst: Reg, a: Reg, b: Reg) -> OpResult {
        let (lo, hi) = (int(&self.locals, a)?, int(&self.locals, b)?);
        let n = i128::from(hi) - i128::from(lo);
        let v = if n <= 0 {
            Value::List(ListData::new())
        } else {
            // Each element is 8 bytes (`Value::approx_bytes`). Check the size before building
            let bytes = 24u128.saturating_add((n as u128).saturating_mul(8));
            if bytes > self.cfg.max_value_bytes as u128 {
                return Err(VmErrorKind::ValueTooLarge.into());
            }
            Value::List(ListData::range(lo, hi))
        };
        put(&mut self.locals[dst as usize], v);
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_num(
        &mut self,
        op: crate::value::numeric::NumMethod,
        dst: Reg,
        args: &[Reg; 5],
    ) -> OpResult {
        let n = crate::value::numeric::arity(op) + 1;
        let vals: [Value; 5] = core::array::from_fn(|i| match args.get(i) {
            Some(r) if i < n => self.locals[*r as usize].clone(),
            _ => Value::Unit,
        });
        let v = crate::value::numeric::apply(op, &vals[..n]).map_err(VmErrorKind::from)?;
        put(&mut self.locals[dst as usize], v);
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_str(
        &mut self,
        m: &mut Meter,
        op: crate::value::strops::StrMethod,
        dst: Reg,
        args: &[Reg; 3],
    ) -> OpResult {
        let n = crate::value::strops::arity(op) + 1;
        let vals: Vec<Value> = args[..n]
            .iter()
            .map(|r| self.locals[*r as usize].clone())
            .collect();
        let v = crate::value::strops::apply(op, &vals, self.cfg.max_value_bytes)
            .map_err(VmErrorKind::from)?;
        use crate::value::strops::StrMethod;
        let len = |v: &Value| match v {
            Value::Str(s) => s.len(),
            _ => 0,
        };
        let bytes = match (op, &v) {
            (StrMethod::Len | StrMethod::IsEmpty | StrMethod::IsCharBoundary, _) => 0,
            // What is read or what is made, whichever is more (`trim` of a long string can leave little)
            _ => vals.iter().map(len).sum::<usize>().max(len(&v)),
        };
        let made = match &v {
            Value::List(_) => size_cost(&v),
            _ => 0,
        };
        m.charge(bytes as u64 / 64 + made)?;
        self.put_checked(dst, v)?;
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_id_field(&mut self, at: Here<'_>, dst: Reg, src: Reg, name: bool) -> OpResult {
        let regs = &mut self.locals;
        let o = own(regs, src, at.vars);
        let Value::Identity(i) = arg(regs, &o, src) else {
            return Err(Corrupt.into());
        };
        let s = if name { i.name.clone() } else { i.id.clone() };
        put(&mut regs[dst as usize], Value::Str(s.into()));
        Ok(())
    }
}

/// The stable order of `int` keys, or `None` if some key is not an `int`. Sorting the pairs (key, position) needs no
/// stability and compares plain integers.
fn int_key_order(ks: &ListData) -> Option<Vec<usize>> {
    let mut pairs: Vec<(i64, usize)> = ks
        .as_slice()
        .iter()
        .enumerate()
        .map(|(i, v)| match v {
            Value::Int(n) => Some((*n, i)),
            _ => None,
        })
        .collect::<Option<_>>()?;
    pairs.sort_unstable();
    Some(pairs.into_iter().map(|(_, i)| i).collect())
}
