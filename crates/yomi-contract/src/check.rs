//! Checking the names of a contract and the rules that need no run (`uses`, `modifies`).

use std::collections::{BTreeSet, VecDeque};

use yomi_core::tools::repl::{EvalCache, EvalError, Evaluated, LabelScope};
use yomi_core::{Program, Registry, Ty, UnitKind, Vm, VmConfig};

use crate::{Contract, ContractError, ErrorKind, InputValues, Name};

/// A place in the scripts that breaks a `uses` or `modifies` rule.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub struct Breach {
    /// The line of the rule in the contract file (the first `uses` or `modifies` line of the list).
    pub rule_line: u32,
    /// The label of a `label` block, or `None` for a rule on the whole module.
    pub label: Option<String>,
    /// What breaks the rule.
    pub kind: BreachKind,
    /// The module of the place.
    pub module: String,
    /// The label or `fn` of the place.
    pub unit: String,
    /// Whether `unit` is a label or a `fn`.
    pub unit_kind: UnitKind,
    /// The line of the place (from 1).
    pub line: u32,
    /// The column of the place (from 1; 0 when unknown).
    pub col: u32,
}

/// What breaks a rule.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum BreachKind {
    /// A call of a command not in `uses` (its full name).
    Uses(String),
    /// A write of a module variable not in `modifies` (`module::name`).
    Modifies(String),
}

/// Checks that the names of `contract` exist in `program` and `registry` (with the targets of `reach`), that the values of
/// its `input` lines can be read, and that its expressions (`invariant`, `ensures`, `requires`, `where`) are `bool`
/// expressions. Empty when all is right. The columns of errors found here are those of
/// the start of the line.
pub fn validate(program: &Program, registry: &Registry, contract: &Contract) -> Vec<ContractError> {
    let mut out = Vec::new();
    let err = |line: u32, kind: ErrorKind| ContractError { line, col: 1, kind };
    if !program.module_names().any(|m| m == contract.module) {
        out.push(err(
            contract.line,
            ErrorKind::UnknownModule(contract.module.clone()),
        ));
        return out;
    }
    let labels = program.labels_of(&contract.module);
    let vm = Vm::new(program, registry, VmConfig::default().start(""));
    let vars: BTreeSet<String> = match &vm {
        Ok(vm) => vm
            .variables()
            .into_iter()
            .filter(|v| !v.local)
            .filter_map(|v| v.module.map(|m| format!("{m}::{}", v.name)))
            .collect(),
        Err(_) => BTreeSet::new(),
    };
    let commands: Vec<String> = registry.commands().into_iter().map(|c| c.name).collect();
    let mut check_lists = |uses: &Option<Vec<Name>>, modifies: &Option<Vec<Name>>| {
        for n in uses.iter().flatten() {
            let known = match n.text.strip_suffix("::*") {
                Some(pkg) => commands.iter().any(|c| c.starts_with(&format!("{pkg}::"))),
                None => commands.contains(&n.text),
            };
            if !known {
                out.push(err(n.line, ErrorKind::UnknownCommand(n.text.clone())));
            }
        }
        for n in modifies.iter().flatten() {
            let full = full_var(&contract.module, &n.text);
            if !vars.contains(&full) {
                out.push(err(n.line, ErrorKind::UnknownVariable(full)));
            }
        }
    };
    check_lists(&contract.uses, &contract.modifies);
    for l in &contract.labels {
        check_lists(&l.uses, &l.modifies);
    }
    for l in &contract.labels {
        if !labels.contains(&l.label.as_str()) {
            out.push(err(l.line, ErrorKind::UnknownLabel(l.label.clone())));
        }
    }
    for p in &contract.protocols {
        for command in p.kind.commands() {
            if registry.command_id(command).is_none() {
                let kind = match registry.command_kind(command) {
                    Some(_) => ErrorKind::NotStopCommand(command.to_string()),
                    None => ErrorKind::UnknownCommand(command.to_string()),
                };
                out.push(err(p.line, kind));
            }
        }
        if let Some((command, json)) = p.kind.returns()
            && let Some(id) = registry.command_id(command)
            && let Err(e) = program.value_from_json(&registry.command(id).ret, json)
        {
            out.push(err(
                p.line,
                ErrorKind::BadValue {
                    command: command.to_string(),
                    error: e,
                },
            ));
        }
    }
    for input in &contract.inputs {
        let Some(id) = registry.command_id(&input.command) else {
            let kind = match registry.command_kind(&input.command) {
                Some(_) => ErrorKind::NotStopCommand(input.command.clone()),
                None => ErrorKind::UnknownCommand(input.command.clone()),
            };
            out.push(err(input.line, kind));
            continue;
        };
        let ret = &registry.command(id).ret;
        match &input.values {
            InputValues::Json(json) => {
                let read = program
                    .value_from_json(ret, json)
                    .and_then(|v| registry.check_ranges(Some(&input.command), &v));
                if let Err(e) = read {
                    out.push(err(
                        input.line,
                        ErrorKind::BadValue {
                            command: input.command.clone(),
                            error: e,
                        },
                    ));
                }
            }
            InputValues::IntRange(a, b) => {
                if *ret != Ty::Int {
                    out.push(err(
                        input.line,
                        ErrorKind::NotIntCommand(input.command.clone()),
                    ));
                } else if let Some(r) = registry.command(id).returns_range
                    && !(r.contains(*a) && r.contains(*b))
                {
                    out.push(err(
                        input.line,
                        ErrorKind::InputOutOfRange {
                            command: input.command.clone(),
                            range: r.to_string(),
                        },
                    ));
                }
            }
        }
    }
    let stops = yomi_core::tools::explore::stop_names(program);
    let mut targets = Vec::new();
    for r in &contract.reaches {
        let (label, id) = match r.target.split_once('#') {
            Some((l, id)) => (l, Some(id)),
            None => (r.target.as_str(), None),
        };
        let (module, name) = match label.rsplit_once("::") {
            Some((m, n)) => (m.to_string(), n),
            None => (contract.module.clone(), label),
        };
        let known = program.labels_of(&module).contains(&name)
            && id.is_none_or(|id| stops.contains(&format!("{module}::{name}#{id}")));
        if known {
            let scope = match id {
                Some(_) => LabelScope::Locals,
                None => LabelScope::Params,
            };
            targets.push((r, module, name.to_string(), scope));
        } else {
            out.push(err(r.line, ErrorKind::UnknownTarget(r.target.clone())));
        }
    }
    if let Ok(vm) = &vm {
        let mut cache = EvalCache::new();
        let mut check = |line: u32, r: Result<Evaluated, EvalError>| match r {
            Ok(v) if v.ty != Ty::Bool => {
                out.push(err(line, ErrorKind::NotBool(v.ty.name())));
            }
            Err(EvalError::Invalid(diags)) => {
                out.push(err(line, ErrorKind::InvalidExpression(diags)));
            }
            Err(EvalError::NotExpression | EvalError::Stops) => {
                out.push(err(line, ErrorKind::Expected("an expression")));
            }
            // A runtime error with the initial values is found again while exploring
            _ => {}
        };
        let module = &contract.module;
        for e in contract.invariants.iter().map(|i| (i.line, &i.expr)) {
            check(e.0, vm.evaluate_module(&mut cache, module, e.1));
        }
        for e in &contract.ensures {
            check(e.line, vm.evaluate_module(&mut cache, module, &e.expr));
        }
        for l in &contract.labels {
            if !labels.contains(&l.label.as_str()) {
                continue;
            }
            for r in &l.requires {
                let res =
                    vm.evaluate_in_label(&mut cache, module, &l.label, LabelScope::Params, &r.expr);
                check(r.line, res);
            }
        }
        for (r, m, name, scope) in &targets {
            if let Some(expr) = &r.condition {
                check(
                    r.line,
                    vm.evaluate_in_label(&mut cache, m, name, *scope, expr),
                );
            }
        }
    }
    out.sort_by_key(|e| e.line);
    out
}

/// `module::name` of a variable written in a contract on `module`.
pub(crate) fn full_var(module: &str, text: &str) -> String {
    if text.contains("::") {
        text.to_string()
    } else {
        format!("{module}::{text}")
    }
}

fn allows(list: &[Name], command: &str) -> bool {
    list.iter().any(|n| match n.text.strip_suffix("::*") {
        Some(pkg) => command
            .strip_prefix(pkg)
            .is_some_and(|rest| rest.starts_with("::")),
        None => n.text == command,
    })
}

fn rule_line(list: &[Name], fallback: u32) -> u32 {
    list.first().map_or(fallback, |n| n.line)
}

/// The declared label of a unit name (inline `spawn { ... }` and blocks compile to labels named `label$…`).
fn declared(unit: &str) -> &str {
    unit.split('$').next().unwrap_or(unit)
}

/// Checks the `uses` and `modifies` rules of `contract` against `program`, without running it. Names that do not exist are
/// not checked here ([`validate`]).
///
/// - `uses` on the module covers every command call written in its labels and `fn`s; in a `label` block, the calls in the
///   label and in the `fn`s it calls (and the `fn`s they call, in any module). Calls made from sugar (lines of the script
///   DSL) and calls of query commands in the method form are not seen.
/// - `modifies` on the module covers every write of a module variable in its labels; in a `label` block, the writes in the
///   label. A `&mut` argument counts as a write.
pub fn check_static(program: &Program, contract: &Contract) -> Vec<Breach> {
    let mut out = Vec::new();
    let calls = program.command_calls();
    let writes = program.variable_writes();
    let module = contract.module.as_str();
    if let Some(list) = &contract.uses {
        for c in calls.iter().filter(|c| c.module == module) {
            if !allows(list, &c.name) {
                out.push(Breach {
                    rule_line: rule_line(list, contract.line),
                    label: None,
                    kind: BreachKind::Uses(c.name.clone()),
                    module: c.module.clone(),
                    unit: declared(&c.unit).to_string(),
                    unit_kind: c.unit_kind,
                    line: c.range.start.line,
                    col: c.range.start.col,
                });
            }
        }
    }
    if let Some(list) = &contract.modifies {
        for w in writes.iter().filter(|w| w.module == module) {
            let full = format!("{}::{}", w.var_module, w.var);
            if !list.iter().any(|n| full_var(module, &n.text) == full) {
                out.push(Breach {
                    rule_line: rule_line(list, contract.line),
                    label: None,
                    kind: BreachKind::Modifies(full),
                    module: w.module.clone(),
                    unit: w.label.clone(),
                    unit_kind: UnitKind::Label,
                    line: w.line,
                    col: 0,
                });
            }
        }
    }
    let unit_calls = program.unit_calls();
    for rules in &contract.labels {
        if let Some(list) = &rules.uses {
            // The label and the `fn`s it reaches
            let mut units: BTreeSet<(String, String, bool)> = BTreeSet::new();
            let mut queue = VecDeque::from([(module.to_string(), rules.label.clone(), false)]);
            while let Some(u) = queue.pop_front() {
                if !units.insert(u.clone()) {
                    continue;
                }
                for c in &unit_calls {
                    if c.module == u.0
                        && declared(&c.unit) == u.1
                        && (c.unit_kind == UnitKind::Fn) == u.2
                        && c.callee_kind == UnitKind::Fn
                    {
                        queue.push_back((c.callee_module.clone(), c.callee.clone(), true));
                    }
                }
            }
            for c in &calls {
                let key = (
                    c.module.clone(),
                    declared(&c.unit).to_string(),
                    c.unit_kind == UnitKind::Fn,
                );
                if units.contains(&key) && !allows(list, &c.name) {
                    out.push(Breach {
                        rule_line: rule_line(list, rules.line),
                        label: Some(rules.label.clone()),
                        kind: BreachKind::Uses(c.name.clone()),
                        module: c.module.clone(),
                        unit: key.1,
                        unit_kind: c.unit_kind,
                        line: c.range.start.line,
                        col: c.range.start.col,
                    });
                }
            }
        }
        if let Some(list) = &rules.modifies {
            for w in writes
                .iter()
                .filter(|w| w.module == module && w.label == rules.label)
            {
                let full = format!("{}::{}", w.var_module, w.var);
                if !list.iter().any(|n| full_var(module, &n.text) == full) {
                    out.push(Breach {
                        rule_line: rule_line(list, rules.line),
                        label: Some(rules.label.clone()),
                        kind: BreachKind::Modifies(full),
                        module: w.module.clone(),
                        unit: w.label.clone(),
                        unit_kind: UnitKind::Label,
                        line: w.line,
                        col: 0,
                    });
                }
            }
        }
    }
    out
}
