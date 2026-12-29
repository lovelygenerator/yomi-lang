//! Reading the text of a value written to a variable (`setVariable` of the DAP server, `set` of `yomi debug`).

use yomi_core::tools::repl::EvalError;
use yomi_core::{Value, Vm, VmError};

/// Why a text was not accepted.
pub(crate) enum ValueError {
    /// The text is not an expression that gives a value.
    Bad,
    /// A runtime error while the expression ran.
    Runtime(VmError),
}

/// Reads `text` as the new value of a variable that has the value `current`.
///
/// The text is an expression, evaluated in the environment of frame `frame`. Text for a str variable that does not begin with
/// `"` is taken as it is. An int result for a float variable becomes a float, and a number for a fixed variable a fixed. The type is checked when the value is written.
pub(crate) fn evaluate_value(
    vm: &Vm<'_>,
    frame: usize,
    current: &Value,
    text: &str,
) -> Result<Value, ValueError> {
    let t = text.trim();
    if matches!(current, Value::Str(_)) && !t.starts_with('"') {
        return Ok(Value::Str(text.into()));
    }
    match vm.evaluate(frame, t) {
        Ok(e) => Ok(match (current, e.value) {
            (Value::Float(_), Value::Int(i)) => Value::Float(i as f64),
            (Value::Fixed(_), Value::Int(i)) => {
                yomi_core::Fixed::from_int(i).map_or(Value::Int(i), Value::Fixed)
            }
            (Value::Fixed(_), Value::Float(x)) => {
                yomi_core::Fixed::from_f64(x).map_or(Value::Float(x), Value::Fixed)
            }
            (_, v) => v,
        }),
        Err(EvalError::Runtime(e)) => Err(ValueError::Runtime(e)),
        Err(_) => Err(ValueError::Bad),
    }
}
