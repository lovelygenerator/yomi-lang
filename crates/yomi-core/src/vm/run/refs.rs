//! VM: the places that `&mut` parameters refer to.

use crate::base::ops::PathStep;
use crate::vm::*;

/// The place a `&mut` parameter refers to: a variable, then fields, indices and keys.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RefTarget {
    pub(in crate::vm) root: RefRoot,
    pub(in crate::vm) steps: Vec<PathStep>,
    /// The indices and keys of `steps`, in order.
    pub(in crate::vm) idxs: Vec<Value>,
}

/// The variable a [`RefTarget`] starts from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RefRoot {
    /// A local variable of a caller: the frame (an index into `fn_frames`, where the caller's variables are kept during the
    /// call) and the register.
    Frame(usize, u32),
    Global(u32),
    /// A host variable (an index into `host_vars`).
    Host(usize),
}

/// The value of the place `t`. `cur` are the variables of the running code (the frame above the last of `fn_frames`).
pub(in crate::vm) fn value_of<'v>(
    (fn_frames, cur): (&'v [FnFrame], &'v [Value]),
    globals: &'v [Value],
    host_vars: &'v [Value],
    t: &RefTarget,
) -> &'v Value {
    let root = value_of_root((fn_frames, cur), globals, host_vars, t.root);
    follow(root, &t.steps, &t.idxs).expect("呼ぶ前に確かめた場所は、たどれる")
}

/// The value of the variable a place starts from.
fn value_of_root<'v>(
    (fn_frames, cur): (&'v [FnFrame], &'v [Value]),
    globals: &'v [Value],
    host_vars: &'v [Value],
    root: RefRoot,
) -> &'v Value {
    match root {
        RefRoot::Frame(d, r) if d == fn_frames.len() => &cur[r as usize],
        RefRoot::Frame(d, r) => &fn_frames[d].locals[r as usize],
        RefRoot::Global(g) => &globals[g as usize],
        RefRoot::Host(h) => &host_vars[h],
    }
}

/// Follows a path from `cur` without changing anything (an index out of range or a missing key is an error).
pub(in crate::vm) fn follow<'v>(
    mut cur: &'v Value,
    steps: &[PathStep],
    idxs: &[Value],
) -> Result<&'v Value, VmErrorKind> {
    let mut it = idxs.iter();
    for step in steps {
        cur = match (step, cur) {
            (PathStep::Field(i), Value::Struct(st) | Value::Tuple(st)) => &st.values()[*i as usize],
            (PathStep::Index, Value::List(items)) => {
                let Some(Value::Int(k)) = it.next() else {
                    unreachable!("添字は整数のはず")
                };
                let all = items.as_slice();
                match usize::try_from(*k).ok().and_then(|k| all.get(k)) {
                    Some(v) => v,
                    None => {
                        return Err(VmErrorKind::IndexOutOfRange {
                            index: *k,
                            len: all.len() as i64,
                        });
                    }
                }
            }
            (PathStep::Key, Value::Map(entries)) => {
                let key = it.next().expect("キーの数は、歩みの数と同じ");
                match entries.get(key) {
                    Some(v) => v,
                    None => return Err(VmErrorKind::KeyNotFound { key: key.to_text() }),
                }
            }
            (_, other) => unreachable!("たどれる値のはず: {other:?}"),
        };
    }
    Ok(cur)
}

impl Vm<'_> {
    /// Records the place of a `PushRef`: `place`, then `steps` with the indices and keys taken from `idxs`. Checks that the
    /// path can be followed.
    pub(in crate::vm) fn push_ref(
        &mut self,
        place: PlaceRef,
        steps: &[PathStep],
        idxs: &mut [Value],
    ) -> Result<(), VmErrorKind> {
        let mut t = self.spare_refs.pop().unwrap_or_else(|| RefTarget {
            root: RefRoot::Global(0),
            steps: Vec::new(),
            idxs: Vec::new(),
        });
        t.steps.clear();
        t.idxs.clear();
        t.root = match place {
            PlaceRef::Local(x) => RefRoot::Frame(self.fn_frames.len(), x),
            PlaceRef::Global(g) => RefRoot::Global(g),
            PlaceRef::Host(h) => RefRoot::Host(self.host_var_ids[h as usize]),
            PlaceRef::Ref(k) => {
                let base = &self.refs[k as usize];
                t.steps.extend_from_slice(&base.steps);
                t.idxs.extend(base.idxs.iter().cloned());
                base.root
            }
        };
        t.steps.extend_from_slice(steps);
        t.idxs
            .extend(idxs.iter_mut().map(|v| std::mem::replace(v, Value::Unit)));
        let checked = follow(
            value_of_root(
                (&self.fn_frames, &self.locals),
                &self.globals,
                &self.host_vars,
                t.root,
            ),
            &t.steps,
            &t.idxs,
        )
        .map(|_| ());
        match checked {
            Ok(()) => self.pending_refs.push(t),
            Err(_) => self.spare_refs.push(t),
        }
        checked
    }

    /// Keeps the places of a returned call for reuse.
    pub(in crate::vm) fn recycle_refs(&mut self, mut done: Vec<RefTarget>) {
        self.spare_refs.append(&mut done);
        if self.pending_refs.capacity() == 0 {
            self.pending_refs = done;
        }
    }

    /// The variable the `k`-th `&mut` parameter's place starts from.
    pub(in crate::vm) fn ref_root_mut(&mut self, k: u32) -> &mut Value {
        match self.refs[k as usize].root {
            RefRoot::Frame(d, r) if d == self.fn_frames.len() => &mut self.locals[r as usize],
            RefRoot::Frame(d, r) => &mut self.fn_frames[d].locals[r as usize],
            RefRoot::Global(g) => &mut self.globals[g as usize],
            RefRoot::Host(h) => &mut self.host_vars[h],
        }
    }

    /// Calls a command whose parameters `muts` rewrite places: puts the values of the recorded places in `args`, and after
    /// the call writes back the values the command returned with its result.
    pub(in crate::vm) fn call_native_with_refs(
        &mut self,
        native: usize,
        mut args: Vec<Value>,
        muts: &[bool],
        cost: &crate::host::package::CostMeter,
    ) -> Result<Option<Value>, VmErrorKind> {
        let targets = std::mem::take(&mut self.pending_refs);
        let mut it = targets.iter();
        for (slot, _) in args.iter_mut().zip(muts).filter(|(_, m)| **m) {
            let t = it.next().expect("&mut の引数ごとに場所がある");
            *slot = value_of(
                (&self.fn_frames, &self.locals),
                &self.globals,
                &self.host_vars,
                t,
            )
            .clone();
        }
        let Some(Value::List(all)) = self.call_native(native, &args, cost)? else {
            unreachable!("書き換える引数を持つコマンドは、戻り値と書き戻す値の list を返す")
        };
        let mut all = all.into_vec().into_iter();
        let ret = all.next().expect("戻り値がある");
        for (t, v) in targets.into_iter().zip(all) {
            self.refs.push(t);
            let k = (self.refs.len() - 1) as u32;
            let result = self.mutate_with(
                PlaceRef::Ref(k),
                (&[], crate::base::ops::Action::Set),
                &[],
                None,
                Some(v),
            );
            self.refs.pop();
            let (shrink, grow) = result?;
            self.account(shrink, grow)?;
        }
        Ok((ret != Value::Unit).then_some(ret))
    }
}
