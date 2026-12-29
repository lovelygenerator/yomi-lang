//! Names of stop points, options and paths, and the literals of a program.

use super::*;

/// The literal values written in a program ([`literals`]).
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Literals {
    /// The integers, sorted, without repeats.
    pub ints: Vec<i64>,
    /// The floating point numbers, sorted, without repeats.
    pub floats: Vec<f64>,
    /// The strings, shortest first (then in byte order), without repeats.
    pub strs: Vec<String>,
}

/// The literal integers, floating point numbers and strings of the code of `program` (labels and `fn`s, those of packages
/// included), to make answers from.
pub fn literals(program: &Program) -> Literals {
    let mut ints: BTreeSet<i64> = BTreeSet::new();
    let mut floats: Vec<f64> = Vec::new();
    let mut strs: BTreeSet<(usize, String)> = BTreeSet::new();
    let codes = program
        .labels
        .iter()
        .map(|c| &c.reg)
        .chain(program.fns.iter().map(|f| &f.reg));
    for reg in codes {
        for (_, v) in reg.consts.iter_enumerated() {
            match v {
                Value::Int(n) => {
                    ints.insert(*n);
                }
                Value::Float(x) => floats.push(*x),
                Value::Str(t) => {
                    strs.insert((t.len(), t.to_string()));
                }
                _ => {}
            }
        }
        for op in &reg.ops {
            let k = match op {
                RegOp::Int { n, .. } => *n,
                RegOp::AddIK { k, .. }
                | RegOp::SubIK { k, .. }
                | RegOp::MulIK { k, .. }
                | RegOp::DivIK { k, .. }
                | RegOp::RemIK { k, .. }
                | RegOp::EqIK { k, .. }
                | RegOp::NeIK { k, .. }
                | RegOp::LtIK { k, .. }
                | RegOp::LeIK { k, .. }
                | RegOp::GtIK { k, .. }
                | RegOp::GeIK { k, .. }
                | RegOp::JumpUnlessEqIK { k, .. }
                | RegOp::JumpUnlessNeIK { k, .. }
                | RegOp::JumpUnlessLtIK { k, .. }
                | RegOp::JumpUnlessLeIK { k, .. }
                | RegOp::JumpUnlessGtIK { k, .. }
                | RegOp::JumpUnlessGeIK { k, .. } => *k,
                _ => continue,
            };
            ints.insert(k);
        }
    }
    floats.sort_by(f64::total_cmp);
    floats.dedup();
    Literals {
        ints: ints.into_iter().collect(),
        floats,
        strs: strs.into_iter().map(|(_, t)| t).collect(),
    }
}

/// The name of the stop point `vm` is stopped at, as the reports name them ([`stop_names`]). `None` when it is not stopped
/// at a stop point.
pub fn stop_name_at(vm: &Vm<'_>) -> Option<String> {
    let (label, ordinal) = vm.stop_at()?;
    let program = vm.program();
    let stop = program.labels.get(label)?.stops.get(ordinal as usize)?;
    Some(stop_name(program, label, stop))
}

/// The names of all stop points of `program`, as the reports name them (`module::label#id`, or `module::label:line`
/// without an ID), in the order of the scripts.
pub fn stop_names(program: &Program) -> Vec<String> {
    let mut out = Vec::new();
    for (l, label) in program.labels.iter().enumerate() {
        for stop in &label.stops {
            out.push(stop_name(program, l, stop));
        }
    }
    out
}

/// `module::label`.
pub(super) fn label_name(program: &Program, label: usize) -> String {
    let code = &program.labels[label];
    crate::base::ident::join(&program.modules[code.module as usize], &code.name)
}

/// The name of a stop point: `module.label#id`, or `module.label:line` without an ID. The one that stands for the body of
/// a label is named as the label.
pub(super) fn stop_name(program: &Program, label: usize, stop: &StopInfo) -> String {
    if program.labels[label].is_skipped() {
        return label_name(program, label);
    }
    option_name(program, label, stop.id.as_deref(), stop.line)
}

pub(super) fn option_name(program: &Program, label: usize, id: Option<&str>, line: u32) -> String {
    let code = &program.labels[label];
    let name = crate::program::written_label(&code.name);
    let base = crate::base::ident::join(&program.modules[code.module as usize], name);
    match id {
        Some(id) => format!("{base}#{id}"),
        None => format!("{base}:{line}"),
    }
}

/// Keeps only the characters a file name can have (`a-z`, `0-9`, `_`, `-`).
pub(super) fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub(super) fn fnv1a64(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The name of a path (`spec/host/08-test.md`, 8.3), before dealing with names that overlap.
pub(super) fn path_name(parts: &[&str], seed: u64, multi: bool) -> String {
    let mut name = if parts.is_empty() {
        "main".to_string()
    } else {
        parts.join("-")
    };
    if multi {
        name = format!("s{seed}-{name}");
    }
    if name.chars().count() > 200 {
        let head: String = name.chars().take(180).collect();
        name = format!("{head}~{:016x}", fnv1a64(&name));
    }
    name
}

/// The candidates for the answer of a host's stop command that returns `ty`: both values of `bool`, and every variant of an `enum`
/// whose variants carry no data. `None` for other types (the stop point cannot be answered).
pub fn answers_by_type(reg: &Registry, ty: &Ty) -> Option<Vec<Value>> {
    if *ty == Ty::Unit {
        return None;
    }
    crate::value::values_of(ty, |name| crate::value::find_type(reg.types(), name))
}
