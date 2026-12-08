//! Instructions whose work grows with the size of their values: building values, `list`s, `map`s and strings.
//!
//! They are kept out of the execution loop (`#[inline(never)]`): the call costs little next to their work, and a smaller
//! loop keeps the frequent instructions fast.

use super::*;

/// The cost of looking up a `map` key: the bytes of a string key ÷ 64 (section 1.9).
fn key_cost(key: &Value) -> u64 {
    match key {
        Value::Str(s) => s.len() as u64 / 64,
        _ => 0,
    }
}

/// The cost of sorting `n` elements: n × ⌈log₂ n⌉ ÷ 16 (section 1.9).
fn sort_cost(n: usize) -> u64 {
    if n < 2 {
        return 0;
    }
    let log = u64::from(usize::BITS - (n - 1).leading_zeros());
    (n as u64).saturating_mul(log) / 16
}

/// The total of a list of numbers. Overflow is a runtime error, the same as for `+`.
fn sum_values(items: &ListData, kind: u8) -> Result<Value, VmErrorKind> {
    let mut total = match kind {
        1 => Value::Float(0.0),
        2 => Value::Fixed(crate::value::Fixed::ZERO),
        _ => Value::Int(0),
    };
    for v in items.iter() {
        total = arith(ArithOp::Add, total, v.clone())?;
    }
    Ok(total)
}

/// The `list` in an operand.
fn list_of(v: &Value) -> &ListData {
    match v {
        Value::List(items) => items,
        other => unreachable!("list のはず: {other:?}"),
    }
}

impl Vm<'_> {
    #[inline(never)]
    pub(super) fn op_make_list(&mut self, dst: Reg, start: Reg, n: u16) -> OpResult {
        let items = self.take_regs(start, n);
        Ok(self.put_checked(dst, Value::List(items.into()))?)
    }

    #[inline(never)]
    pub(super) fn op_make_tuple(&mut self, dst: Reg, start: Reg, n: u16) -> OpResult {
        let items = self.take_regs(start, n);
        let shape = crate::value::StructShape::tuple(items.len());
        let v = Value::Tuple(Arc::new(crate::value::StructValue::new_typed(shape, items)));
        Ok(self.put_checked(dst, v)?)
    }

    #[inline(never)]
    pub(super) fn op_make_some(&mut self, at: Here<'_>, dst: Reg, a: Reg) -> OpResult {
        let inner = self.operand(at, a);
        Ok(self.put_checked(dst, Value::Option(Some(Box::new(inner))))?)
    }

    #[inline(never)]
    pub(super) fn op_make_result(&mut self, at: Here<'_>, dst: Reg, a: Reg, ok: bool) -> OpResult {
        let inner = self.operand(at, a);
        let r = if ok { Ok(inner) } else { Err(inner) };
        Ok(self.put_checked(dst, Value::Result(Box::new(r)))?)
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
        let given = &mut self.locals[first..first + order.len()];
        let v = crate::vm::run::build::make_struct(at.program, ty, order, given);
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
        );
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
        let given = self.take_regs(start, order.len() as u16);
        let Value::Struct(mut st) = self.operand(at, base) else {
            unreachable!("struct のはず（コンパイラの不具合）")
        };
        let fields = Arc::make_mut(&mut st);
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
        let args = self.take_regs(start, n);
        let v = crate::vm::run::build::make_enum(at.program, ty, variant, args);
        Ok(self.put_checked(dst, v)?)
    }

    #[inline(never)]
    pub(super) fn op_make_map(&mut self, dst: Reg, start: Reg, n: u16) -> OpResult {
        let flat = self.take_regs(start, n * 2);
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
        let items = list_of(arg(&self.locals, &o, list));
        let path = &at.code.paths[path];
        let out: Vec<Value> = items.iter().map(|v| walk(v, path).clone()).collect();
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
            unreachable!("map のはず")
        };
        let key = arg(regs, &ok, key);
        let found = entries.get(key).map(|v| Box::new(v.clone()));
        let cost = key_cost(key);
        put(&mut regs[dst as usize], Value::Option(found));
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
            unreachable!("map のはず")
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
            unreachable!("map のはず")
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
        let items = list_of(arg(regs, &ol, list));
        m.charge(items.len() as u64 / 16)?;
        let has = if at.program.eq_impls.is_empty() {
            items.contains(arg(regs, &oi, item))
        } else {
            let (xs, x) = (items.clone(), arg(regs, &oi, item).clone());
            let mut found = false;
            for v in xs.iter() {
                if self.values_eq(at.program, v, &x)? {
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
        let items = list_of(arg(regs, &ol, list));
        let ks = if same {
            items
        } else {
            list_of(arg(regs, &ok, keys))
        };
        m.charge(sort_cost(items.len()))?;
        let order = if program.ord_impls.is_empty() {
            let mut order: Vec<usize> = (0..items.len()).collect();
            order.sort_by(|&a, &b| compare_keys(&ks[a], &ks[b]));
            order
        } else {
            let ks: Vec<Value> = ks.iter().cloned().collect();
            self.sorted_order(program, &ks)?
        };
        let items = list_of(arg(&self.locals, &ol, list));
        let sorted: ListData = order.into_iter().map(|i| items[i].clone()).collect();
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
        let items = list_of(arg(regs, &ol, list));
        let cost = items.len() as u64 / 16;
        let reversed: ListData = items.iter().rev().cloned().collect();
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
        let regs = &mut self.locals;
        let oa = own(regs, a, at.vars);
        let ob = if op.has_arg() && a != b {
            own(regs, b, at.vars)
        } else {
            None
        };
        let (va, vb) = (arg(regs, &oa, a), arg(regs, &ob, b));
        let (v, cost) = crate::vm::run::listops::apply(op, va, vb)?;
        m.charge(cost)?;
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
        let items = list_of(arg(&self.locals, &ol, list)).clone();
        m.charge(items.len() as u64 / 16)?;
        let mut out: Vec<Value> = Vec::with_capacity(items.len());
        for x in items.iter() {
            let same = match out.last() {
                Some(prev) => {
                    let prev = prev.clone();
                    self.values_eq(at.program, &prev, x)?
                }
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
        let items = list_of(arg(regs, &ol, list));
        let picked = (!items.is_empty()).then(|| {
            let i = self.rng.main.range_inclusive(0, items.len() as i64 - 1);
            Box::new(items[i as usize].clone())
        });
        put(&mut regs[dst as usize], Value::Option(picked));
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
        let items = list_of(arg(&self.locals, &ol, list));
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
        let items = list_of(arg(regs, &ol, list)).clone();
        let ks = list_of(arg(regs, ks_reg, keys)).clone();
        m.charge(ks.len() as u64 / 16)?;
        // The first element wins ties
        let mut best: Option<usize> = None;
        for i in 0..ks.len() {
            let better = match best {
                None => true,
                Some(b) => {
                    let o = if at.program.ord_impls.is_empty() {
                        compare_keys(&ks[i], &ks[b])
                    } else {
                        self.values_cmp(at.program, &ks[i], &ks[b])?
                    };
                    if max { o.is_gt() } else { o.is_lt() }
                }
            };
            if better {
                best = Some(i);
            }
        }
        let found = best.map(|i| Box::new(items[i].clone()));
        put(&mut self.locals[dst as usize], Value::Option(found));
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_concat(&mut self, m: &mut Meter, dst: Reg, start: Reg, n: u16) -> OpResult {
        let max = self.cfg.max_value_bytes;
        let mut out = String::new();
        let first = start as usize;
        for p in &mut self.locals[first..first + n as usize] {
            out.push_str(&take_value(p).to_text());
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
        let s = arg(&self.locals, &o, a).to_text();
        m.charge(s.len() as u64 / 64)?;
        put(&mut self.locals[dst as usize], Value::Str(s.into()));
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_range(&mut self, dst: Reg, a: Reg, b: Reg) -> OpResult {
        let (lo, hi) = (int(&self.locals, a), int(&self.locals, b));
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
        let vals: Vec<Value> = args[..n]
            .iter()
            .map(|r| self.locals[*r as usize].clone())
            .collect();
        let v = crate::value::numeric::apply(op, &vals).map_err(VmErrorKind::from)?;
        put(&mut self.locals[dst as usize], v);
        Ok(())
    }

    #[inline(never)]
    pub(super) fn op_id_field(&mut self, at: Here<'_>, dst: Reg, src: Reg, name: bool) -> OpResult {
        let regs = &mut self.locals;
        let o = own(regs, src, at.vars);
        let Value::Identity(i) = arg(regs, &o, src) else {
            unreachable!("Identity のはず")
        };
        let s = if name { i.name.clone() } else { i.id.clone() };
        put(&mut regs[dst as usize], Value::Str(s.into()));
        Ok(())
    }
}
