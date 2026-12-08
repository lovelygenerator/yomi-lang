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
            RegOp::Concat { dst, start, n } => self.op_concat(m, *dst, *start, *n),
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
            RegOp::MakeMap { dst, start, n } => self.op_make_map(*dst, *start, *n),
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
            RegOp::Seen { dst, a } => {
                self.op_seen(*dst, *a, false);
                Ok(())
            }
            RegOp::Visited { dst, a } => {
                self.op_seen(*dst, *a, true);
                Ok(())
            }
            RegOp::OnceAvailable { dst, key } => {
                self.op_once_available(at, *dst, *key);
                Ok(())
            }
            RegOp::MarkSeen { key, stop } => {
                self.op_mark_seen(at, *key, *stop);
                Ok(())
            }
            RegOp::MarkRead { stop } => {
                self.op_mark_read(at, *stop);
                Ok(())
            }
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
