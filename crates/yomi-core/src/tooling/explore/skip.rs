//! Labels the search does not go into (`#[explore(skip)]`): each stands for a stop point whose answers are the values the
//! label can return.

use super::*;

/// The stop point that stands for the body of a label ([`skipped`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Skipped {
    /// The label (`module::label`).
    pub label: String,
    /// The values it can return, in the order the search tries them.
    pub values: Vec<Value>,
}

/// `program` with a stop point in place of the body of every `#[explore(skip)]` label but `start` (the label it is run
/// from), to run a path of [`explore`] again. Answer those stop points ([`skipped`]) with [`resume_skipped`].
pub fn skip_labels(program: &Program, start: &str) -> Program {
    let start = crate::vm::find_label(program, start);
    (program.skipping(|l| Some(l) != start)).unwrap_or_else(|| program.clone())
}

/// The label whose body the current stop point of `vm` stands for ([`skip_labels`]). `None` at any other stop point.
pub fn skipped(vm: &Vm<'_>) -> Option<Skipped> {
    if !vm.at_skipped() {
        return None;
    }
    let (label, _) = vm.stop_at()?;
    Some(Skipped {
        label: label_name(vm.program(), label),
        values: returns(vm.program(), vm.registry(), label),
    })
}

/// Goes on from the stop point of [`skipped`] as if the label had returned `value`.
pub fn resume_skipped(vm: &mut Vm<'_>, value: Value) -> Result<(), VmError> {
    vm.return_skipped(value)
}

/// The values the label can return.
pub(super) fn returns(program: &Program, registry: &Registry, label: usize) -> Vec<Value> {
    let ty = program.labels[label].ret.as_ref().unwrap_or(&Ty::Unit);
    crate::value::values_of(ty, |name| {
        crate::value::find_type(&program.types, name)
            .or_else(|| crate::value::find_type(registry.types(), name))
    })
    .unwrap_or_default()
}

/// The program to search: the labels of `#[explore(skip)]` are replaced, but for the start label and those the save to
/// start from is in. `None` when there is none.
pub(super) fn searched(
    program: &Program,
    registry: &Registry,
    config: &ExploreConfig,
) -> Result<Option<Program>, VmError> {
    if !program.labels.iter().any(|l| l.explore_skip) {
        return Ok(None);
    }
    let inside = match &config.start_save {
        Some(bytes) => Vm::load(program, registry, config.vm.clone(), bytes)
            .map_err(|_| vm_error(VmErrorKind::SnapshotMismatch))?
            .0
            .entered_labels(),
        None => crate::vm::find_label(program, &config.vm.start)
            .into_iter()
            .collect(),
    };
    Ok(program.skipping(|l| !inside.contains(&l)))
}

/// The labels that the bodies replaced in `program` lead to in `written`, directly or through other labels (the bodies of
/// their `select` arms too).
pub(super) fn under_skipped(program: &Program, written: &Program) -> BTreeSet<usize> {
    let mut open: Vec<usize> = (0..program.labels.len())
        .filter(|&l| program.labels[l].is_skipped())
        .collect();
    let mut found = BTreeSet::new();
    while let Some(l) = open.pop() {
        for op in &written.labels[l].reg.ops {
            let (RegOp::Call { label, .. }
            | RegOp::Spawn { label, .. }
            | RegOp::JumpLabel { label }) = op
            else {
                continue;
            };
            if found.insert(*label as usize) {
                open.push(*label as usize);
            }
        }
    }
    found
}
