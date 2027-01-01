//! Resolving positions on load (stable ID, content hash, ordinal, start of the label), and restoring local variables and
//! the call stack.

use super::prints::{StopPrint, match_stops};
use super::*;
use crate::base::ops::SiteLocals;
use crate::value::saved::{Code, SavedNode};
use crate::value::{DYN_TABLE_TYPE, Ty};

/// A name in the form `module::label::variable`.
pub(super) fn local_path(program: &Program, code: &LabelCode, name: &str) -> String {
    format!(
        "{}::{}::{name}",
        program.modules[code.module as usize], code.name
    )
}

/// Why the local variables of a flow could not be put back.
#[derive(Default)]
pub(super) struct LostLocals {
    /// The variables read after the position whose values the save does not have (`module::label::variable`).
    pub names: Vec<String>,
    /// Those of them whose type changed.
    pub type_changed: Vec<String>,
}

impl LostLocals {
    /// Hidden variables (starting with `$`) are not script names, so they are not reported.
    fn add(&mut self, program: &Program, code: &LabelCode, name: &str, type_changed: bool) {
        if name.starts_with('$') {
            return;
        }
        let path = local_path(program, code, name);
        if type_changed && !self.type_changed.contains(&path) {
            self.type_changed.push(path.clone());
        }
        if !self.names.contains(&path) {
            self.names.push(path);
        }
    }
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

/// `v` with the methods of the supertraits put in the tables of its `dyn` values: a save made when the tables had only the
/// trait's own methods. The added functions are those named for the same type. `None` when no table needs them.
pub(super) fn with_super_methods(program: &Program, v: &SavedValue) -> Option<SavedValue> {
    let is_table =
        |n: &SavedNode| matches!(n, SavedNode::Struct { ty, .. } if **ty == *DYN_TABLE_TYPE);
    if !v.0.iter().any(is_table) {
        return None;
    }
    let tables: Vec<&[String]> = program
        .dyn_impls
        .iter()
        .filter(|((_, kind), _)| kind == DYN_TABLE_TYPE)
        .filter_map(|(_, entry)| Some(&entry.first()?.1[..]))
        .filter(|names| !names.is_empty())
        .collect();
    let mut out: Vec<SavedNode> = Vec::with_capacity(v.0.len());
    let mut changed = false;
    for node in &v.0 {
        if is_table(node)
            && let Some(SavedNode::List(n)) = out.last()
            && let Some(at) = out.len().checked_sub(1 + *n as usize)
            && let Some(more) = tables
                .iter()
                .find_map(|names| missing_methods(program, &out[at..out.len() - 1], names))
        {
            out.pop();
            out.extend(more);
            out.push(SavedNode::List((out.len() - at) as u32));
            changed = true;
        }
        out.push(node.clone());
    }
    changed.then_some(SavedValue(out))
}

/// The functions missing at the end of the saved table `have` for the methods `names`, when `have` has the first ones.
fn missing_methods(
    program: &Program,
    have: &[SavedNode],
    names: &[String],
) -> Option<Vec<SavedNode>> {
    let mut of = None;
    for (node, name) in have.iter().zip(names) {
        let SavedNode::FnRef { key, n: 0 } = node else {
            return None;
        };
        // What is before the method's name: the type the table is for
        let head = key.strip_suffix(name.as_str())?;
        if head.ends_with("::") || of.is_some_and(|h| h != head) {
            return None;
        }
        of = Some(head);
    }
    let of = of?;
    if have.len() >= names.len() {
        return None;
    }
    names[have.len()..]
        .iter()
        .map(|name| {
            let key = format!("{of}{name}");
            find_fn(program, Code::Fn(&key), &[])?;
            Some(SavedNode::FnRef { key, n: 0 })
        })
        .collect()
}

/// The id of a type of a local variable or a channel in the type table of the program's saves (0 when it is not there).
pub(super) fn type_id(program: &Program, ty: &crate::value::Ty) -> u32 {
    let schema = program.schemas.save.as_ref();
    schema
        .and_then(|s| s.local_ids.get(ty))
        .copied()
        .unwrap_or(0)
}

/// [`SavedLocal::held`].
const HELD: u8 = 1;
const NOT_HELD: u8 = 2;

/// Turns local variables into the form to save (slot number, name, value). Function values are written by the names of
/// their `fn`s; values holding iterators (or function values without a name) are not stored (a save where they are still
/// used keeps the inputs for replaying instead). `site`: where the flow waits in the label.
pub(super) fn save_locals(
    program: &Program,
    code: &LabelCode,
    locals: &[Value],
    site: Option<&SiteLocals>,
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
                held: site.map_or(0, |s| if s.holds(i as u32) { HELD } else { NOT_HELD }),
            }
        })
        .collect()
}

/// Restores the saved local variables of a label for a flow that goes on from `site`. `None` if a variable read from there
/// on cannot be put back (added to `lost`).
///
/// A variable is matched by its name with those that held a value when saved; the same names (shadowing, and the hidden
/// variables of nested `for`s) in the order of their declarations. The other variables are written before they are read:
/// their values are only for looking at, so they are put back where they fit. A `Sender` is the exception: dropping it can
/// close its channel, so a variable with one must find its place (or it is added to `lost`).
pub(super) fn restore_locals(
    program: &Program,
    code: &LabelCode,
    site: &SiteLocals,
    saved: &[SavedLocal],
    compat: &Compat<'_>,
    lost: &mut LostLocals,
) -> Option<Vec<Value>> {
    if saved.iter().any(|l| l.held == 0) {
        return restore_all_locals(program, code, saved, compat, lost);
    }
    let name = |slot: u32| code.locals[slot as usize].name.as_str();
    let mut locals = default_locals(program, code);
    let mut ok = true;
    let mut placed = vec![false; saved.len()];
    for (slot, _) in site.iter().filter(|(_, needed)| *needed) {
        let l = &code.locals[slot as usize];
        let same = |n: &str| same_name(n, &l.name);
        let old: Vec<usize> = (0..saved.len())
            .filter(|&i| saved[i].held == HELD && same(&saved[i].name))
            .collect();
        let new = || site.iter().map(|(x, _)| x).filter(|&x| same(name(x)));
        let at = new().take_while(|&x| x < slot).count();
        let found = old.get(at).filter(|_| old.len() == new().count());
        match found.map(|&i| (i, fitting(program, &l.ty, &saved[i].value, compat))) {
            Some((i, Some(v))) => {
                locals[slot as usize] = v;
                placed[i] = true;
            }
            fit => {
                ok = false;
                lost.add(
                    program,
                    code,
                    &l.name,
                    fit.is_some() && !program.holds_fn(&l.ty),
                );
            }
        }
    }
    for (i, l) in code.locals.iter().enumerate() {
        if site.needs(i as u32) {
            continue;
        }
        let old = || (0..saved.len()).filter(|&i| saved[i].name == l.name);
        let new = |to: usize| {
            code.locals[..to]
                .iter()
                .filter(|x| x.name == l.name)
                .count()
        };
        if old().count() == new(code.locals.len())
            && let Some(at) = old().nth(new(i))
            && let Some(v) = fitting(program, &l.ty, &saved[at].value, compat)
        {
            locals[i] = v;
            placed[at] = true;
        }
    }
    for (s, _) in saved.iter().zip(placed).filter(|(_, placed)| !placed) {
        if s.value.holds_sender() {
            ok = false;
            lost.add(program, code, &s.name, false);
        }
    }
    ok.then_some(locals)
}

/// Whether two local variables have the same name. The numbers in the names of hidden variables (`$for2.list`) only count
/// those written before them in the label.
fn same_name(a: &str, b: &str) -> bool {
    let hidden = |n: &str| n.starts_with('$') && !crate::program::for_contract(n);
    if !hidden(a) || !hidden(b) {
        return a == b;
    }
    let letters = |n: &'_ str| -> String { n.chars().filter(|c| !c.is_ascii_digit()).collect() };
    letters(a) == letters(b)
}

/// The saved value as a value of type `ty`. `None` if it does not fit, or a function value in it names no `fn` of the scripts.
fn fitting(program: &Program, ty: &Ty, saved: &SavedValue, compat: &Compat<'_>) -> Option<Value> {
    if !program.holds_fn(ty) {
        let v = saved.clone().into_value();
        return compat.ok(&v, ty).then_some(v);
    }
    match typed_value(program, saved, ty)? {
        // Values holding iterators are saved as `()`: rebuilt by replaying, or no longer used. (Older versions also saved
        // `()` for a `dyn` value with a table in a field: that value is lost)
        Value::Unit if *ty != Ty::Unit => {
            (!program.has_dyn_table(ty)).then(|| program.default_value(ty))
        }
        v => compat.handles.fits(&v, ty).then_some(v),
    }
}

/// [`restore_locals`] for a save that does not say which variables held a value: `None` if even one name, type or count does
/// not match, or a saved function value names no `fn` of the scripts.
///
/// The hidden variables of the conditions (`#[ensures]`) are not counted: one is restored when the label still has a
/// variable of its name and type, and left out otherwise (`#[ensures]` is then not checked for that frame). Adding or
/// removing them moves the slots of the variables after them, so those are matched in their order.
fn restore_all_locals(
    program: &Program,
    code: &LabelCode,
    saved: &[SavedLocal],
    compat: &Compat<'_>,
    lost: &mut LostLocals,
) -> Option<Vec<Value>> {
    let mut locals = default_locals(program, code);
    let hidden = crate::program::for_contract;
    let written: Vec<usize> = (0..code.locals.len())
        .filter(|&i| !hidden(&code.locals[i].name))
        .collect();
    let mut ok = saved.iter().filter(|l| !hidden(&l.name)).count() == written.len();
    let mut next = 0;
    for SavedLocal { name, value: v, .. } in saved {
        let slot = if hidden(name) {
            code.locals.iter().position(|l| l.name == *name)
        } else {
            next += 1;
            written.get(next - 1).copied()
        };
        let Some((i, l)) = slot
            .map(|i| (i, &code.locals[i]))
            .filter(|(_, l)| l.name == *name)
        else {
            ok &= hidden(name);
            continue;
        };
        if let Some(v) = fitting(program, &l.ty, v, compat) {
            locals[i] = v;
        } else if !hidden(name)
            && (program.holds_fn(&l.ty) || !compat.local_ok(&v.clone().into_value(), &l.ty))
        {
            ok = false;
        }
    }
    if !ok {
        let count = |n: &str| {
            let old = saved.iter().filter(|s| s.name == n).count();
            (old, code.locals.iter().filter(|l| l.name == n).count())
        };
        let new = code.locals.iter().map(|l| l.name.as_str());
        for n in new.chain(saved.iter().map(|s| s.name.as_str())) {
            let (old, new) = count(n);
            if old != new && !hidden(n) {
                lost.add(program, code, n, false);
            }
        }
        for s in saved {
            let changed = |l: &crate::program::LocalInfo| {
                l.name == s.name
                    && !program.holds_fn(&l.ty)
                    && !compat.local_ok(&s.value.clone().into_value(), &l.ty)
            };
            if code.locals.iter().any(changed) {
                lost.add(program, code, &s.name, true);
            }
        }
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
/// `None` if, for any frame, the label does not exist, the call line cannot be found, or a local variable read after the
/// call returns cannot be put back (added to `lost`), or if the way frames are stacked no longer fits the types (when the
/// scripts changed and the value the caller expects differs from the value the callee returns). On success, the frames and
/// the least reliable way of finding. `top` is the label to run now (the top of the stack), with where it waits.
/// `in_block[i]`: whether the entry `i` runs a block of the label call of the frame that owns its variables ([`block_owner`]).
pub(super) fn restore_frames(
    program: &Program,
    saved: &[FrameBody],
    (top, top_site): (usize, Option<&SiteLocals>),
    in_block: &[bool],
    compat: &Compat<'_>,
    lost: &mut LostLocals,
) -> Option<(Vec<Frame>, ResolvedBy)> {
    let mut by = ResolvedBy::Id;
    // The label of each frame, and the call line in it
    let mut lines = Vec::with_capacity(saved.len());
    for fb in saved {
        let p = &fb.position;
        let label = find_label(program, &p.module, &p.label)?;
        let (site, how) = resolve_call(&program.labels[label], p, &fb.calls)?;
        by = weakest(by, how);
        lines.push((label, &program.labels[label].calls[site]));
    }
    let mut frames = Vec::with_capacity(saved.len());
    let mut ok = true;
    for (i, fb) in saved.iter().enumerate() {
        let (label, line) = lines[i];
        // An entry running a block has no locals of its own (they are its owner's)
        let locals = if in_block[i] {
            Some(Vec::new())
        } else {
            let mut site = line.locals.clone();
            for j in i + 1..in_block.len() {
                let same = lines.get(j).map_or(top, |l| l.0) == label;
                if in_block[j] && same && block_owner(|k| in_block[k], j) == i {
                    match lines.get(j) {
                        Some((_, l)) => site.union(&l.locals),
                        None => site.union(top_site?),
                    }
                }
            }
            restore_locals(
                program,
                &program.labels[label],
                &site,
                &fb.locals,
                compat,
                lost,
            )
        };
        ok &= locals.is_some();
        frames.push(Frame {
            label,
            ret_pc: line.pc as usize + 1,
            locals: locals.unwrap_or_default(),
            in_block: in_block[i],
            from: fb.from,
        });
    }
    if !ok {
        return None;
    }
    let label_of = |i: usize| frames.get(i).map_or(top, |f: &Frame| f.label);
    for (i, target) in lines.iter().map(|(_, l)| l.target).enumerate() {
        let above = label_of(i + 1);
        // A `yield` line: above it runs the block of the call in the frame below (the same label)
        if target == crate::program::VALUE_SITE {
            let ty = lines[i].1.value.as_deref();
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

/// Finds a saved call line among the label's `call`s: the stable ID, then the only one with the same hash, then the saved
/// hashes of all the `call`s matched against the current ones (the same hash, or the same rank inside a gap of the same
/// size). `None` if none finds it.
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
    let prints = |hashes: &mut dyn Iterator<Item = u64>| -> Vec<StopPrint> {
        hashes
            .map(|hash| StopPrint {
                hash,
                kind: 0,
                sim: None,
            })
            .collect()
    };
    let same = || (0..code.calls.len()).filter(|&i| code.calls[i].hash == pos.hash);
    let mut by = None;
    if same().count() != 1 && saved.get(pos.ordinal as usize) == Some(&pos.hash) {
        let old = prints(&mut saved.iter().copied());
        let new = prints(&mut code.calls.iter().map(|c| c.hash));
        by = match_stops(&old, &new)[pos.ordinal as usize];
        if let Some((_, ResolvedBy::Hash)) = by {
            return by;
        }
    }
    // The matching leaves out a line when there are fewer of them than before
    let near = same().min_by_key(|&i| (i as i64 - i64::from(pos.ordinal)).unsigned_abs());
    near.map(|i| (i, ResolvedBy::Hash)).or(by)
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
