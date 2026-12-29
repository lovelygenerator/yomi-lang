//! Resolving positions on load (stable ID, content hash, ordinal, start of the label), and restoring local variables and
//! the call stack.

use super::prints::{StopPrint, match_stops};
use super::*;
use crate::value::Ty;
use crate::value::saved::Code;

/// A name in the form `module::label::variable`.
pub(super) fn local_path(program: &Program, code: &LabelCode, name: &str) -> String {
    format!(
        "{}::{}::{name}",
        program.modules[code.module as usize], code.name
    )
}

/// Saved local variables with the same name whose type changed.
pub(super) fn local_type_changes(
    program: &Program,
    code: &LabelCode,
    saved: &[SavedLocal],
    compat: &Compat<'_>,
) -> Vec<String> {
    saved
        .iter()
        .filter(|SavedLocal { name, value: v, .. }| {
            // Hidden local variables of `for` (starting with `$`) are not script names, so they are not reported
            !name.starts_with('$')
                && code.locals.iter().any(|l| {
                    l.name == *name
                        && !program.holds_fn(&l.ty)
                        && !compat.local_ok(&v.clone().into_value(), &l.ty)
                })
        })
        .map(|l| local_path(program, code, &l.name))
        .collect()
}

/// A name in the form `module::variable`.
pub(super) fn global_name(program: &Program, module: u32, name: &str) -> String {
    crate::base::ident::join(&program.modules[module as usize], name)
}

/// The name a save gives function values of a `fn` (`FnCode::site`) and label values.
pub(in crate::vm) fn fn_name(program: &Program, code: Code<u32>) -> Option<String> {
    match code {
        Code::Fn(f) => program.fns.get(f as usize)?.site.clone(),
        Code::Label(l) => {
            let l = program.labels.get(l as usize)?;
            Some(global_name(program, l.module, &l.name))
        }
    }
}

/// The `fn` a saved function value names (the only `fn` with that name, taking that many captured values of fitting types),
/// or the label a saved label value names.
pub(in crate::vm) fn find_fn(
    program: &Program,
    key: Code<&str>,
    captures: &[Value],
) -> Option<u32> {
    let key = match key {
        Code::Fn(key) => key,
        Code::Label(key) => {
            let (module, name) = crate::base::ident::split_last(key)?;
            return find_label(program, module, name).map(|l| l as u32);
        }
    };
    let mut found = program
        .fns
        .iter()
        .enumerate()
        .filter(|(_, c)| c.site.as_deref() == Some(key));
    let (f, code) = found.next()?;
    if found.next().is_some() || code.captures as usize != captures.len() {
        return None;
    }
    let at = code.params as usize;
    let fits = captures
        .iter()
        .zip(&code.locals[at..at + captures.len()])
        .all(|(v, l)| v.matches_in(&l.ty, &program.types));
    fits.then_some(f as u32)
}

/// The id of a type of a local variable or a channel in the type table of the program's saves (0 when it is not there).
pub(super) fn type_id(program: &Program, ty: &crate::value::Ty) -> u32 {
    let schema = program.schemas.save.as_ref();
    schema
        .and_then(|s| s.local_ids.get(ty))
        .copied()
        .unwrap_or(0)
}

/// Turns local variables into the form to save (slot number, name, value). Function values are written by the names of
/// their `fn`s; values holding iterators (or function values without a name) are not stored (a save where they are still
/// used keeps the inputs for replaying instead).
pub(super) fn save_locals(
    program: &Program,
    code: &LabelCode,
    locals: &[Value],
) -> Vec<SavedLocal> {
    let name = |f: Code<u32>| fn_name(program, f);
    code.locals
        .iter()
        .zip(locals)
        .enumerate()
        .map(|(i, (l, v))| {
            let v = if !program.holds_fn(&l.ty) {
                SavedValue::from_value(v)
            } else if !program.holds_iter(&l.ty) && crate::value::saved::nameable(v, &name) {
                SavedValue::from_value_named(v, &name)
            } else {
                SavedValue::from_value(&Value::Unit)
            };
            SavedLocal {
                slot: i as u32,
                name: l.name.clone(),
                ty: type_id(program, &l.ty),
                value: v,
            }
        })
        .collect()
}

/// Restores saved local variables to fit the label's declarations. `None` if even one name, type or count does not match,
/// or a saved function value names no `fn` of the scripts.
///
/// The hidden variables of the conditions (`#[ensures]`) are not counted: one is restored when the label still has a
/// variable of its name and type, and left out otherwise (`#[ensures]` is then not checked for that frame). Adding or
/// removing them moves the slots of the variables after them, so those are matched in their order.
pub(super) fn restore_locals(
    program: &Program,
    code: &LabelCode,
    saved: &[SavedLocal],
    compat: &Compat<'_>,
) -> Option<Vec<Value>> {
    let mut locals = default_locals(program, code);
    let hidden = |n: &str| n.starts_with("$old:") || n.starts_with("$oldv:") || n == "$ret";
    let written: Vec<usize> = (0..code.locals.len())
        .filter(|&i| !hidden(&code.locals[i].name))
        .collect();
    let mut ok = saved.iter().filter(|l| !hidden(&l.name)).count() == written.len();
    let find = |key: Code<&str>, captures: &[Value]| find_fn(program, key, captures);
    let mut next = 0;
    for SavedLocal { name, value: v, .. } in saved {
        let slot = if hidden(name) {
            code.locals.iter().position(|l| l.name == *name)
        } else {
            next += 1;
            written.get(next - 1).copied()
        };
        let fits = match slot.map(|i| (i, &code.locals[i])) {
            Some((i, l)) if l.name == *name && program.holds_fn(&l.ty) => {
                match v.decode_named(&find) {
                    // Values holding iterators are saved as `()`: rebuilt by replaying, or no longer used
                    Some(Value::Unit) if !matches!(l.ty, crate::value::Ty::Unit) => true,
                    Some(v) if compat.handles.fits(&v, &l.ty) => {
                        locals[i] = v;
                        true
                    }
                    _ => false,
                }
            }
            Some((i, l)) if l.name == *name => {
                let v = v.clone().into_value();
                if compat.ok(&v, &l.ty) {
                    locals[i] = v;
                    true
                } else {
                    compat.local_ok(&v, &l.ty)
                }
            }
            _ => false,
        };
        ok &= fits || hidden(name);
    }
    ok.then_some(locals)
}

/// Finds the number of a label in the program from the module name and the label name. `None` if not found.
pub(in crate::vm) fn find_label(program: &Program, module: &str, label: &str) -> Option<usize> {
    let m = program.modules.iter().position(|x| x == module)?;
    program
        .labels
        .iter()
        .position(|l| l.module as usize == m && l.name == label)
}

/// The rank of the strength of a clue for resolving a position (smaller is stronger: ID, hash, similar body, gap rank,
/// ordinal, start of the label).
pub(super) fn rank(by: ResolvedBy) -> u8 {
    match by {
        ResolvedBy::Id => 0,
        ResolvedBy::Hash => 1,
        ResolvedBy::Similar => 2,
        ResolvedBy::Gap => 3,
        ResolvedBy::LabelStart => 4,
    }
}

/// The less reliable of two ways of finding.
pub(super) fn weakest(a: ResolvedBy, b: ResolvedBy) -> ResolvedBy {
    if rank(b) > rank(a) { b } else { a }
}

/// Restores a saved call stack to fit the call lines of the scripts.
///
/// `None` if, for any frame, the label does not exist, the call line cannot be found, or the local variables do not
/// match, or if the way frames are stacked no longer fits the types (when the scripts changed and the value the caller
/// expects differs from the value the callee returns). On success, the frames and the least reliable way of finding.
/// `top` is the label to run now (the top of the stack).
pub(super) fn restore_frames(
    program: &Program,
    saved: &[FrameBody],
    top: usize,
    in_block: &[bool],
    compat: &Compat<'_>,
) -> Option<(Vec<Frame>, ResolvedBy)> {
    let mut frames = Vec::with_capacity(saved.len());
    // The label called by the call line of each frame
    let mut targets = Vec::with_capacity(saved.len());
    let mut by = ResolvedBy::Id;
    for (i, fb) in saved.iter().enumerate() {
        let p = &fb.position;
        let label = find_label(program, &p.module, &p.label)?;
        let code = &program.labels[label];
        // An entry running a block has no locals of its own (they are its owner's)
        let locals = if in_block[i] {
            Vec::new()
        } else {
            restore_locals(program, code, &fb.locals, compat)?
        };
        let (site, how) = resolve_call(code, p, &fb.calls)?;
        by = weakest(by, how);
        frames.push(Frame {
            label,
            ret_pc: code.calls[site].pc as usize + 1,
            locals,
            in_block: in_block[i],
            from: fb.from,
        });
        targets.push(code.calls[site].target);
    }
    let label_of = |i: usize| frames.get(i).map_or(top, |f: &Frame| f.label);
    for (i, &target) in targets.iter().enumerate() {
        let above = label_of(i + 1);
        // A `yield` line: above it runs the block of the call in the frame below (the same label)
        if target == crate::program::VALUE_SITE {
            let site = frames[i].ret_pc - 1;
            let ty = program.labels[frames[i].label]
                .calls
                .iter()
                .find(|c| c.pc as usize == site)
                .and_then(|c| c.value.as_deref());
            let above_code = &program.labels[above];
            let consistent = match ty {
                Some(Ty::Label(ps, ret)) if above_code.callable() => {
                    program.label_has_type(above as u32, ps, ret)
                }
                Some(Ty::Label(_, ret)) => **ret == Ty::Unit,
                _ => false,
            };
            if !consistent {
                return None;
            }
            continue;
        }
        if target == crate::program::YIELD_SITE {
            if i == 0 || !in_block[i + 1] || above != label_of(i - 1) {
                return None;
            }
            continue;
        }
        let target = target as usize;
        let above_code = &program.labels[above];
        let consistent = if above_code.callable() {
            // A label that can only be entered with `call` is exactly the label that its call line called
            above == target
        } else {
            // After moving with `jump`. The caller does not receive a value
            program.labels[target].ret.is_none()
        };
        if !consistent {
            return None;
        }
    }
    Some((frames, by))
}

/// Finds a saved call line among the label's `call`s: the stable ID, then the same hash (the nearest to the saved ordinal
/// when several), then the saved hashes of all the `call`s matched against the current ones (the same rank inside a gap of
/// the same size). `None` if none finds it.
pub(super) fn resolve_call(
    code: &LabelCode,
    pos: &Position,
    saved: &[u64],
) -> Option<(usize, ResolvedBy)> {
    if let Some(id) = &pos.id
        && let Some(i) = code.calls.iter().position(|c| c.id.as_ref() == Some(id))
    {
        return Some((i, ResolvedBy::Id));
    }
    let by_hash = code
        .calls
        .iter()
        .enumerate()
        .filter(|(_, c)| c.hash == pos.hash)
        .map(|(i, _)| i)
        .min_by_key(|&i| (i as i64 - i64::from(pos.ordinal)).unsigned_abs());
    if let Some(i) = by_hash {
        return Some((i, ResolvedBy::Hash));
    }
    let prints = |hashes: &mut dyn Iterator<Item = u64>| -> Vec<StopPrint> {
        hashes
            .map(|hash| StopPrint {
                hash,
                kind: 0,
                sim: None,
            })
            .collect()
    };
    let old = prints(&mut saved.iter().copied());
    let new = prints(&mut code.calls.iter().map(|c| c.hash));
    if old.get(pos.ordinal as usize).map(|s| s.hash) == Some(pos.hash)
        && let Some(Some((n, by))) = match_stops(&old, &new).get(pos.ordinal as usize)
    {
        return Some((*n, *by));
    }
    None
}

/// Finds a saved position among the label's stop points: the stable ID, then the saved fingerprints matched against the
/// current ones. `LabelStart` if neither finds it.
pub(super) fn resolve(
    code: &crate::program::LabelCode,
    pos: &Position,
    prints: &[LabelPrint],
) -> (Option<u32>, ResolvedBy) {
    if let Some(id) = &pos.id
        && let Some(i) = code.stops.iter().position(|s| s.id.as_ref() == Some(id))
    {
        return (Some(i as u32), ResolvedBy::Id);
    }
    let old = prints
        .iter()
        .find(|p| p.module == pos.module && p.label == pos.label);
    if let Some(old) = old
        && old.stops.get(pos.ordinal as usize).map(|s| s.hash) == Some(pos.hash)
        && let Some(Some((n, by))) =
            match_stops(&old.stops, &label_stops(code)).get(pos.ordinal as usize)
    {
        return (Some(*n as u32), *by);
    }
    (None, ResolvedBy::LabelStart)
}
