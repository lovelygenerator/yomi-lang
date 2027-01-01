//! Fields, method calls, built-in functions and the paths of places.

use super::*;

/// A read of an element of a constant ([`RegOp::IndexConst`]).
pub(super) struct ConstRead<'a> {
    of: &'a Value,
    indices: Vec<ExprId>,
    path: Vec<u32>,
}

impl<'a> RegGen<'a> {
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
        if let Some(Value::Struct(st) | Value::Tuple(st)) = self.const_of(base)
            && let Some(v) = st.values().get(field as usize)
        {
            return self.const_value(v, want, line);
        }
        if let Some(mut read) = self.const_read(base) {
            read.path.push(field);
            return self.index_const(&read, want, line);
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

    /// Loads a constant.
    pub(super) fn const_value(&mut self, v: &Value, want: Option<u32>, line: u32) -> u32 {
        let d = self.dst(want);
        let op = match v {
            Value::Int(n) => RegOp::Int { dst: r(d), n: *n },
            _ => RegOp::Const {
                dst: r(d),
                k: self.konst(v.clone()),
            },
        };
        self.emit(op, line);
        d
    }

    /// The value of a constant or of a field of one (`CONFIG.speed`).
    fn const_of(&self, id: ExprId) -> Option<&'a Value> {
        let ir = self.ir;
        match &ir.exprs[id].kind {
            ExprKind::Const(v) => Some(v),
            ExprKind::Field { base, field } => match self.const_of(*base)? {
                Value::Struct(st) | Value::Tuple(st) => st.values().get(*field as usize),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn index_const(&mut self, read: &ConstRead, want: Option<u32>, line: u32) -> u32 {
        let d = self.dst(want);
        let mark = self.next;
        let index = match read.indices[..] {
            [x] => self.expr(x, None),
            _ => self.block_of(&read.indices),
        };
        self.next = mark;
        let k = self.konst(read.of.clone());
        let path = self.out.code.paths.push(read.path.clone().into());
        self.emit(
            RegOp::IndexConst {
                dst: r(d),
                k,
                index: r(index),
                path,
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
        // The length of a constant is known (`while i < XS.len()`)
        if let Method::Len | Method::IsEmpty = method {
            let n = match self.const_of(base) {
                Some(Value::List(items)) => Some(items.len()),
                Some(Value::Map(entries)) => Some(entries.len()),
                _ => None,
            };
            if let Some(n) = n {
                let v = match method {
                    Method::Len => Value::Int(n as i64),
                    _ => Value::Bool(n == 0),
                };
                return self.const_value(&v, want, line);
            }
        }
        let d = self.dst(want);
        let b = r(self.operand(base, args));
        let a = self.operands(args);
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
        let a = self.operands(args);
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

    /// An element of a constant and what is reached from it (`XS[i]`, `XS[i].a`, `GRID[y][x]`).
    pub(super) fn const_read(&self, id: ExprId) -> Option<ConstRead<'a>> {
        let ir = self.ir;
        match &ir.exprs[id].kind {
            ExprKind::Index { base, index } => {
                if let Some(of @ (Value::List(_) | Value::Map(_))) = self.const_of(*base) {
                    return Some(ConstRead {
                        of,
                        indices: vec![*index],
                        path: Vec::new(),
                    });
                }
                // The indices are read before any of them is checked, so the later ones must not fail or do anything
                if !matches!(
                    ir.exprs[*index].kind,
                    ExprKind::Var(PlaceRef::Local(_)) | ExprKind::Const(_)
                ) {
                    return None;
                }
                let mut read = self.const_read(*base)?;
                read.indices.push(*index);
                read.path.push(crate::program::NEXT_INDEX);
                Some(read)
            }
            ExprKind::Field { base, field } => {
                let mut read = self.const_read(*base)?;
                read.path.push(*field);
                Some(read)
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
