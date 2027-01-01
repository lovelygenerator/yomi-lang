//! Instructions kept out of the execution loop: how they are called, and what they get from it.

use super::*;

/// The result of an instruction kept out of the execution loop.
pub(super) type OpResult = Result<(), OpError>;

/// An error from an instruction kept out of the execution loop.
pub(super) enum OpError {
    /// Not yet given the position (the loop adds it, as for the other instructions).
    Kind(VmErrorKind),
    /// Already complete (from a `fn` run to its end inside the instruction).
    Full(VmError),
}

impl From<VmErrorKind> for OpError {
    fn from(k: VmErrorKind) -> Self {
        Self::Kind(k)
    }
}

impl From<Corrupt> for OpError {
    #[cold]
    fn from(_: Corrupt) -> Self {
        Self::Kind(VmErrorKind::CorruptProgram)
    }
}

impl From<VmError> for OpError {
    fn from(e: VmError) -> Self {
        Self::Full(e)
    }
}

/// Where an instruction kept out of the execution loop runs.
#[derive(Clone, Copy)]
pub(super) struct Here<'p> {
    pub(super) program: &'p Program,
    pub(super) code: &'p RegCode,
    /// See [`Vm::vars_of`].
    pub(super) vars: usize,
}

/// The step count of one run, lent by value (so the loop keeps its own count in a register) to the instructions that
/// add a cost growing with the size of their values (section 1.9).
pub(super) struct Meter {
    pub(super) steps: u64,
    pub(super) limit_at: u64,
}

impl Meter {
    pub(super) fn charge(&mut self, n: u64) -> Result<(), VmErrorKind> {
        if n > 0 {
            self.steps = self.steps.saturating_add(n);
            if self.steps >= self.limit_at {
                return Err(VmErrorKind::CostLimitExceeded);
            }
        }
        Ok(())
    }

    /// The steps left before the limit.
    pub(super) fn left(&self) -> u64 {
        self.limit_at.saturating_sub(1).saturating_sub(self.steps)
    }
}

impl Vm<'_> {
    /// The value of an operand to keep: taken if a temporary, copied if a local variable.
    #[inline(always)]
    pub(super) fn operand(&mut self, at: Here<'_>, r: Reg) -> Value {
        own_or_clone(&mut self.locals, r, at.vars)
    }

    /// Runs an instruction kept out of the execution loop (one call site, so the loop keeps its state in registers).
    #[inline(never)]
    pub(super) fn cold(&mut self, m: &mut Meter, at: Here<'_>, op: &RegOp) -> OpResult {
        match op {
            RegOp::MapField { dst, list, path } => self.op_map_field(m, at, *dst, *list, *path),
            RegOp::IdField { dst, src, name } => self.op_id_field(at, *dst, *src, *name),
            RegOp::ToStr { dst, a } => self.op_to_str(m, at, *dst, *a),
            RegOp::Concat { dst, start, n } => self.op_concat(m, at, *dst, *start, *n),
            RegOp::Range { dst, a, b } => self.op_range(*dst, *a, *b),
            RegOp::Random { dst, a, b } => self.op_random(*dst, *a, *b),
            RegOp::RandomFloat { dst } => {
                self.op_random_float(*dst);
                Ok(())
            }
            RegOp::MakeList { dst, start, n } => self.op_make_list(*dst, *start, *n),
            RegOp::MakeTuple { dst, start, n } => self.op_make_tuple(*dst, *start, *n),
            RegOp::MakeSome { dst, a } => self.op_make_some(at, *dst, *a),
            RegOp::MakeResult { dst, a, ok } => self.op_make_result(at, *dst, *a, *ok),
            RegOp::MakeStruct {
                dst,
                start,
                ty,
                order,
            } => self.op_make_struct(at, *dst, *start, *ty, *order),
            RegOp::MakeStructAt {
                dst,
                ty,
                order,
                regs,
            } => self.op_make_struct_at(at, *dst, *ty, *order, *regs),
            RegOp::UpdateStruct {
                dst,
                base,
                start,
                order,
            } => self.op_update_struct(at, *dst, *base, *start, *order),
            RegOp::MakeEnum {
                dst,
                start,
                n,
                ty,
                variant,
            } => self.op_make_enum(at, *dst, *start, *n, *ty, *variant),
            RegOp::MakeMap { dst, start, n } => self.op_make_map(m, *dst, *start, *n),
            RegOp::MapGet { dst, map, key } => self.op_map_get(m, at, *dst, *map, *key),
            RegOp::MapHas { dst, map, key } => self.op_map_has(m, at, *dst, *map, *key),
            RegOp::MapKeys { dst, map } | RegOp::MapValues { dst, map } => {
                let keys = matches!(op, RegOp::MapKeys { .. });
                self.op_map_entries(m, at, *dst, *map, keys)
            }
            RegOp::ListContains { dst, list, item } => {
                self.op_list_contains(m, at, *dst, *list, *item)
            }
            RegOp::Num { op, dst, args } => self.op_num(*op, *dst, args),
            RegOp::Str { op, dst, args } => self.op_str(m, *op, *dst, args),
            RegOp::Ord { op, dst, args } => self.op_ord(m, at, *op, *dst, *args),
            RegOp::Iter { op, dst, args } => self.op_iter(m, at, *op, *dst, *args),
            RegOp::ForIter {
                it,
                idx,
                var,
                key,
                end,
            } => {
                if !self.for_iter(m, at, *it, *idx, *var, *key)? {
                    self.pc = *end as usize;
                }
                Ok(())
            }
            RegOp::ListSortBy { dst, list, keys } => {
                self.op_list_sort_by(m, at, *dst, *list, *keys)
            }
            RegOp::ListReverse { dst, list } => self.op_list_reverse(m, at, *dst, *list),
            RegOp::ListOp { op, dst, a, b } => self.op_list_op(m, at, *op, *dst, *a, *b),
            RegOp::ListDedup { dst, list } => self.op_list_dedup(m, at, *dst, *list),
            RegOp::ListChoose { dst, list } => self.op_list_choose(at, *dst, *list),
            RegOp::ListSum { dst, list, kind } => self.op_list_sum(m, at, *dst, *list, *kind),
            RegOp::ListExtreme {
                dst,
                list,
                keys,
                max,
            } => self.op_list_extreme(m, at, *dst, *list, *keys, *max),
            RegOp::Capture { src } => {
                self.op_capture(*src);
                Ok(())
            }
            RegOp::CallEffect {
                dst,
                start,
                n,
                native,
            }
            | RegOp::CallQuery {
                dst,
                start,
                n,
                native,
            } => self.op_call_native(m, *dst, *start, *n, *native),
            RegOp::CallOp { dst, start, n, op } => {
                match self.op_entry_at(at.program, *op, *start, *n) {
                    Some(crate::program::OpEntry::Native(native)) => {
                        self.op_call_native(m, *dst, *start, *n, native)
                    }
                    // `+` is the only operator of `str`
                    _ if *n == 2 && matches!(self.locals[*start as usize], Value::Str(_)) => {
                        self.op_concat(m, at, *dst, *start, *n)
                    }
                    _ => {
                        let args = self.take_regs(*start, *n)?;
                        let v = builtin_op(*op, &args)?;
                        put(&mut self.locals[*dst as usize], v);
                        Ok(())
                    }
                }
            }
            RegOp::Seen { dst, a } => self.op_seen(*dst, *a, false),
            RegOp::Visited { dst, a } => self.op_seen(*dst, *a, true),
            RegOp::OnceAvailable { dst, key } => {
                self.op_once_available(at, *dst, *key);
                Ok(())
            }
            RegOp::MarkSeen { key, stop } => self.op_mark_seen(at, *key, *stop),
            RegOp::MarkRead { stop } => self.mark_read(*stop),
            RegOp::MarkOnce { key } => {
                self.op_mark_once(at, *key);
                Ok(())
            }
            RegOp::ChoiceItem { text, id, orig } => {
                self.op_choice_item(at, *text, *id, *orig);
                Ok(())
            }
            other => unreachable!("ループの外の命令ではない: {other:?}"),
        }
    }
}

impl Vm<'_> {
    /// The implementation of a script or host type for the operator of a [`RegOp::CallOp`] on these registers.
    pub(super) fn op_entry_at(
        &self,
        program: &Program,
        op: u8,
        start: Reg,
        n: u16,
    ) -> Option<crate::program::OpEntry> {
        let at = start as usize;
        let rhs = (n > 1).then(|| self.locals.get(at + 1)).flatten();
        program.op_entry(op, self.locals.get(at)?, rhs)
    }
}

/// An operator on built-in values (numbers, `bool`) reached through a type parameter (the compiler checked the types).
fn builtin_op(op: u8, args: &[Value]) -> Result<Value, VmErrorKind> {
    use crate::program::DynOp;
    let (a, b) = match args {
        [a] => (a.clone(), &Value::Unit),
        [a, b] => (a.clone(), b),
        _ => return Err(VmErrorKind::CorruptProgram),
    };
    match DynOp::from_index(op) {
        DynOp::Arith(o) => crate::vm::arith(o, a, b.clone()),
        DynOp::Bits(o) => bits(o, &a, b),
        DynOp::Pos => Ok(a),
        DynOp::Neg => match a {
            Value::Float(x) => Ok(Value::Float(if x == 0.0 { 0.0 } else { -x })),
            Value::Int(_) => crate::vm::arith(crate::base::ops::ArithOp::Sub, Value::Int(0), a),
            Value::Fixed(_) => crate::vm::arith(
                crate::base::ops::ArithOp::Sub,
                Value::Fixed(crate::value::Fixed::ZERO),
                a,
            ),
            _ => Err(VmErrorKind::CorruptProgram),
        },
        DynOp::Not => match a {
            Value::Bool(b) => Ok(Value::Bool(!b)),
            Value::Int(i) => Ok(Value::Int(!i)),
            _ => Err(VmErrorKind::CorruptProgram),
        },
    }
}

impl Vm<'_> {
    /// The runtime error of a broken contract, showing the elements of the tuple in `src` under `info.names`.
    #[cold]
    #[inline(never)]
    pub(super) fn assert_error(&self, site: &crate::program::AssertSite) -> VmErrorKind {
        let values = match site.values.map(|v| &self.locals[v as usize]) {
            Some(Value::Tuple(t)) => match t.values() {
                [l, r] => Some((l.to_repl_text(), r.to_repl_text())),
                _ => None,
            },
            _ => None,
        };
        VmErrorKind::AssertionFailed(Box::new(crate::vm::AssertionFailure {
            condition: site.condition.to_string(),
            values,
            message: site.message.map(|m| self.locals[m as usize].to_text()),
        }))
    }

    /// Keeps the random generators before the conditions of a contract, or puts them back after (`back`).
    #[cold]
    #[inline(never)]
    pub(super) fn contract_rng(&mut self, back: bool) {
        // A condition has no stop point, so the conditions being checked are one inside another, deeper each time. What
        // is as deep or deeper was left by a condition that ended early (an error, or `?`)
        let depth = self.frames.len() + self.fn_frames.len();
        while self
            .contract_rngs
            .last()
            .is_some_and(|(d, _)| *d > depth || (!back && *d == depth))
        {
            self.contract_rngs.pop();
        }
        if !back {
            self.contract_rngs.push((depth, self.rng.clone()));
        } else if self.contract_rngs.last().is_some_and(|(d, _)| *d == depth)
            && let Some((_, rng)) = self.contract_rngs.pop()
        {
            self.rng = rng;
        }
    }

    pub(super) fn contract_error(
        &self,
        kind: crate::program::ContractKind,
        info: &crate::program::ContractInfo,
        src: Option<Reg>,
    ) -> VmErrorKind {
        let shown: Vec<String> = match src.map(|s| &self.locals[s as usize]) {
            Some(Value::Tuple(t)) => t.values().iter().map(Value::to_text).collect(),
            Some(v) => vec![v.to_text()],
            None => Vec::new(),
        };
        let breach = Box::new(crate::vm::ContractBreach {
            name: info.name.clone(),
            condition: info.condition.clone(),
            line: info.line,
            col: info.col,
            values: info.names.iter().cloned().zip(shown).collect(),
        });
        match kind {
            crate::program::ContractKind::Requires => VmErrorKind::RequiresFailed(breach),
            crate::program::ContractKind::Ensures => VmErrorKind::EnsuresFailed(breach),
            crate::program::ContractKind::Invariant => VmErrorKind::InvariantFailed(breach),
        }
    }
}
