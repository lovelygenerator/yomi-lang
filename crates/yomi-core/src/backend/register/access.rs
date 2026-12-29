//! Fields, method calls, built-in functions and the paths of places.

use super::*;

impl RegGen<'_> {
    pub(super) fn field(&mut self, base: ExprId, field: u32, want: Option<u32>, line: u32) -> u32 {
        if let Some((place, mut path)) = self.var_path(base) {
            path.push(field);
            let d = self.dst(want);
            let path = self.out.code.paths.push(path.into_boxed_slice());
            if let PlaceRef::Local(b) = place
                && let Some(&(list, index)) = self.aliases.get(&b)
            {
                self.emit(
                    RegOp::LoadIndexField {
                        dst: r(d),
                        list: r(list),
                        index: r(index),
                        path,
                    },
                    line,
                );
                return d;
            }
            self.emit(
                RegOp::LoadField {
                    dst: r(d),
                    place,
                    path,
                },
                line,
            );
            return d;
        }
        if let Some((list, index, mut path)) = self.index_path(base) {
            path.push(field);
            let d = self.dst(want);
            let mark = self.next;
            let index = r(self.expr(index, None));
            self.next = mark;
            let path = self.out.code.paths.push(path.into_boxed_slice());
            self.emit(
                RegOp::IndexField {
                    dst: r(d),
                    list: r(list),
                    index,
                    path,
                },
                line,
            );
            return d;
        }
        let d = self.dst(want);
        let src = self.expr(base, None);
        self.emit(
            RegOp::GetField {
                dst: r(d),
                src: r(src),
                field,
            },
            line,
        );
        d
    }

    pub(super) fn method(
        &mut self,
        method: Method,
        base: ExprId,
        args: &[ExprId],
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        let d = self.dst(want);
        let b = r(self.expr(base, None));
        let a: Vec<Reg> = args.iter().map(|&x| r(self.expr(x, None))).collect();
        let arg = |i: usize| a.get(i).copied().unwrap_or(0);
        let dst = r(d);
        let op = match method {
            Method::Len => RegOp::Len { dst, a: b },
            Method::IsEmpty => RegOp::IsEmpty { dst, a: b },
            Method::ListContains => RegOp::ListContains {
                dst,
                list: b,
                item: arg(0),
            },
            Method::ListSort => RegOp::ListSortBy {
                dst,
                list: b,
                keys: b,
            },
            Method::ListSortBy => RegOp::ListSortBy {
                dst,
                list: b,
                keys: arg(0),
            },
            Method::ListReverse => RegOp::ListReverse { dst, list: b },
            Method::ListChoose => RegOp::ListChoose { dst, list: b },
            Method::ListSum | Method::ListSumFloat | Method::ListSumFixed => RegOp::ListSum {
                dst,
                list: b,
                kind: match method {
                    Method::ListSumFloat => 1,
                    Method::ListSumFixed => 2,
                    _ => 0,
                },
            },
            Method::ListMinBy | Method::ListMaxBy => RegOp::ListExtreme {
                dst,
                list: b,
                keys: arg(0),
                max: method == Method::ListMaxBy,
            },
            Method::KeyLess | Method::KeyGreater => RegOp::KeyBetter {
                dst,
                key: b,
                best: arg(0),
                greater: method == Method::KeyGreater,
            },
            Method::MapHas => RegOp::MapHas {
                dst,
                map: b,
                key: arg(0),
            },
            Method::MapGet => RegOp::MapGet {
                dst,
                map: b,
                key: arg(0),
            },
            Method::MapKeys => RegOp::MapKeys { dst, map: b },
            Method::MapValues => RegOp::MapValues { dst, map: b },
            Method::List(op) => RegOp::ListOp {
                op,
                dst,
                a: b,
                b: if op.has_arg() { arg(0) } else { b },
            },
            Method::ListMin | Method::ListMax => RegOp::ListExtreme {
                dst,
                list: b,
                keys: b,
                max: method == Method::ListMax,
            },
            Method::ListDedup => RegOp::ListDedup { dst, list: b },
            Method::Iter(op) => RegOp::Iter {
                op,
                dst,
                args: [b, arg(0), arg(1)],
            },
            Method::Num(op) => RegOp::Num {
                op,
                dst,
                args: [b, arg(0), arg(1), arg(2), arg(3)],
            },
            Method::Str(op) => RegOp::Str {
                op,
                dst,
                args: [b, arg(0), arg(1)],
            },
            Method::Ord(op) => RegOp::Ord {
                op,
                dst,
                args: [b, if op.has_arg() { arg(0) } else { b }],
            },
        };
        self.emit(op, line);
        d
    }

    pub(super) fn builtin(
        &mut self,
        builtin: Builtin,
        args: &[ExprId],
        want: Option<u32>,
        line: u32,
    ) -> u32 {
        let d = self.dst(want);
        let a: Vec<Reg> = args.iter().map(|&x| r(self.expr(x, None))).collect();
        let arg = |i: usize| a.get(i).copied().unwrap_or(0);
        let dst = r(d);
        let op = match builtin {
            Builtin::ToInt => RegOp::ToInt { dst, a: arg(0) },
            Builtin::ToFloat => RegOp::ToFloat { dst, a: arg(0) },
            Builtin::ToFixed => RegOp::ToFixed { dst, a: arg(0) },
            Builtin::Seen => RegOp::Seen { dst, a: arg(0) },
            Builtin::Visited => RegOp::Visited { dst, a: arg(0) },
            Builtin::Random => RegOp::Random {
                dst,
                a: arg(0),
                b: arg(1),
            },
            Builtin::RandomFloat => RegOp::RandomFloat { dst },
            Builtin::Range => RegOp::Range {
                dst,
                a: arg(0),
                b: arg(1),
            },
        };
        self.emit(op, line);
        d
    }

    /// If the expression follows fields from a variable, the variable and the sequence of fields followed.
    pub(super) fn var_path(&self, id: ExprId) -> Option<(PlaceRef, Vec<u32>)> {
        match &self.ir.exprs[id].kind {
            ExprKind::Var(place) => Some((*place, Vec::new())),
            ExprKind::Field { base, field } => {
                let (place, mut path) = self.var_path(*base)?;
                path.push(*field);
                Some((place, path))
            }
            _ => None,
        }
    }

    /// An element of a `list` variable reached through fields (`xs[i]`, `xs[i].a`): the variable, the index expression and
    /// the path.
    pub(super) fn index_path(&self, id: ExprId) -> Option<(u32, ExprId, Vec<u32>)> {
        match self.ir.exprs[id].kind {
            ExprKind::Index { base, index } => match self.ir.exprs[base].kind {
                // The index is read before the list, so it must not change the list
                ExprKind::Var(PlaceRef::Local(list))
                    if self.kinds.get(list as usize) == Some(&crate::ir::LocalKind::List)
                        && self.pure(index) =>
                {
                    Some((list, index, Vec::new()))
                }
                _ => None,
            },
            ExprKind::Field { base, field } => {
                let (list, index, mut path) = self.index_path(base)?;
                path.push(field);
                Some((list, index, path))
            }
            _ => None,
        }
    }
}
