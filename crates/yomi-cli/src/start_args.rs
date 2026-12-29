//! Arguments of the start label (`--arg`; `args` in MCP and DAP).

use yomi_core::{ArgCount, ArgMismatch, LabelEntry, Program, Value, Vm, VmConfig, VmErrorKind};

/// The start of a VM: the start label itself, or none when the label is started with arguments ([`begin`]).
pub(crate) fn config(cfg: VmConfig, start: &str, args: &[String]) -> VmConfig {
    cfg.start(if args.is_empty() { start } else { "" })
}

/// With arguments, starts `start` on a VM made with [`config`], reading each JSON value with the parameter's type. Without
/// arguments, does nothing (the VM runs from its start label).
pub(crate) fn begin(
    vm: &mut Vm<'_>,
    program: &Program,
    start: &str,
    args: &[String],
) -> Result<(), VmErrorKind> {
    if args.is_empty() {
        return Ok(());
    }
    let (entry, values) = values(program, start, args)?;
    vm.start_label_entry(&entry, values).map_err(|e| e.kind)
}

/// Reads the arguments of `start` with its parameter types.
pub(crate) fn values(
    program: &Program,
    start: &str,
    args: &[String],
) -> Result<(LabelEntry, Vec<Value>), VmErrorKind> {
    let Some(entry) = program.label_entry(start) else {
        return Err(VmErrorKind::EntryNotFound(start.to_string()));
    };
    let params = entry.params();
    if args.len() > params.len() {
        return Err(VmErrorKind::ArgCount(Box::new(ArgCount::new(
            start,
            params.len() as i64,
            args.len() as i64,
        ))));
    }
    let mut values = Vec::with_capacity(args.len());
    for (i, (json, ty)) in args.iter().zip(params).enumerate() {
        match program.value_from_json(ty, json) {
            Ok(v) => values.push(v),
            Err(_) => return Err(mismatch(start, i as i64 + 1, ty.name(), json.clone())),
        }
    }
    Ok((entry, values))
}

fn mismatch(name: &str, position: i64, expected: String, found: String) -> VmErrorKind {
    VmErrorKind::ArgMismatch(Box::new(ArgMismatch::new(name, position, expected, found)))
}

/// Reads a `--arg` value: any JSON value (its type is checked against the parameter when the label starts).
pub(crate) fn parse_json_arg(s: &str) -> Result<String, String> {
    serde_json::from_str::<serde_json::Value>(s)
        .map(|_| s.to_string())
        .map_err(|e| e.to_string())
}

/// Reads a `--frame-arg` value: a JSON array (its items are checked against the parameters before exploring).
pub(crate) fn parse_json_array(s: &str) -> Result<String, String> {
    match serde_json::from_str::<serde_json::Value>(s) {
        Ok(serde_json::Value::Array(_)) => Ok(s.to_string()),
        Ok(_) => Err("expected a JSON array".to_string()),
        Err(e) => Err(e.to_string()),
    }
}
