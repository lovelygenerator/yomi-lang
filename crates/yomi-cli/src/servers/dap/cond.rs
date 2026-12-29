//! Conditions of breakpoints: one comparison of variables and literals (decided here, fast), or any other expression
//! (evaluated by the VM, which is slower: it takes longer as the script is bigger).

use yomi_core::{Value, is_name_char};

#[derive(Debug, Clone, PartialEq)]
enum Operand {
    Var(String),
    Scalar(Scalar),
}

#[derive(Debug, Clone, PartialEq)]
enum Scalar {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

/// A parsed condition.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// A value, or two values and a comparison.
    Simple {
        lhs: Operand,
        rest: Option<(Op, Operand)>,
    },
    /// An expression of type `bool`, evaluated by the VM.
    Expr(String),
}

/// Why a condition could not be decided.
#[derive(Debug, PartialEq, Eq)]
pub enum CondError {
    /// A variable that is not visible at the stop.
    Unknown(String),
    /// The expression could not be evaluated (the message is already written for the person).
    Failed(String),
    /// Values that cannot be compared (different types, or an operator the type lacks).
    Type,
}

impl Condition {
    /// Parses a condition. One comparison (or one `bool` value) is decided here; any other text is an expression. `None` only
    /// when there is no text.
    pub fn parse(source: &str) -> Option<Condition> {
        let source = source.trim();
        if source.is_empty() {
            return None;
        }
        let kind = Self::parse_simple(source).unwrap_or_else(|| Kind::Expr(source.to_string()));
        Some(Condition { kind })
    }

    fn parse_simple(source: &str) -> Option<Kind> {
        let mut found: Option<(usize, usize, Op)> = None;
        let mut in_str = false;
        let bytes: Vec<(usize, char)> = source.char_indices().collect();
        let mut k = 0;
        while k < bytes.len() {
            let (i, c) = bytes[k];
            if c == '"' {
                in_str = !in_str;
            } else if !in_str {
                let next = bytes.get(k + 1).map(|(_, n)| *n);
                let op = match (c, next) {
                    ('=', Some('=')) => Some((2, Op::Eq)),
                    ('!', Some('=')) => Some((2, Op::Ne)),
                    ('<', Some('=')) => Some((2, Op::Le)),
                    ('>', Some('=')) => Some((2, Op::Ge)),
                    ('<', _) => Some((1, Op::Lt)),
                    ('>', _) => Some((1, Op::Gt)),
                    ('=' | '!', _) => return None,
                    _ => None,
                };
                if let Some((len, op)) = op {
                    if found.is_some() {
                        return None;
                    }
                    found = Some((i, len, op));
                    k += len;
                    continue;
                }
            }
            k += 1;
        }
        if in_str {
            return None;
        }
        match found {
            None => Some(Kind::Simple {
                lhs: operand(source)?,
                rest: None,
            }),
            Some((i, len, op)) => Some(Kind::Simple {
                lhs: operand(&source[..i])?,
                rest: Some((op, operand(&source[i + len..])?)),
            }),
        }
    }

    /// Decides the condition. `lookup` finds the value of a variable by name, and `expr` evaluates an expression.
    pub fn eval(
        &self,
        lookup: &dyn Fn(&str) -> Option<Value>,
        expr: &dyn Fn(&str) -> Result<Value, CondError>,
    ) -> Result<bool, CondError> {
        let (lhs, rest) = match &self.kind {
            Kind::Expr(text) => {
                return match expr(text)? {
                    Value::Bool(b) => Ok(b),
                    _ => Err(CondError::Type),
                };
            }
            Kind::Simple { lhs, rest } => (lhs, rest),
        };
        let lhs = resolve(lhs, lookup)?;
        let Some((op, rhs)) = rest else {
            return match lhs {
                Scalar::Bool(b) => Ok(b),
                _ => Err(CondError::Type),
            };
        };
        let rhs = resolve(rhs, lookup)?;
        let ordering = match (&lhs, &rhs) {
            (Scalar::Int(a), Scalar::Int(b)) => a.partial_cmp(b),
            (Scalar::Float(a), Scalar::Float(b)) => a.partial_cmp(b),
            (Scalar::Bool(a), Scalar::Bool(b)) if matches!(op, Op::Eq | Op::Ne) => a.partial_cmp(b),
            (Scalar::Str(a), Scalar::Str(b)) if matches!(op, Op::Eq | Op::Ne) => a.partial_cmp(b),
            _ => return Err(CondError::Type),
        }
        .ok_or(CondError::Type)?;
        Ok(match op {
            Op::Eq => ordering.is_eq(),
            Op::Ne => ordering.is_ne(),
            Op::Lt => ordering.is_lt(),
            Op::Le => ordering.is_le(),
            Op::Gt => ordering.is_gt(),
            Op::Ge => ordering.is_ge(),
        })
    }
}

fn operand(text: &str) -> Option<Operand> {
    let t = text.trim();
    let first = t.chars().next()?;
    if first == '"' {
        let inner = t.strip_prefix('"')?.strip_suffix('"')?;
        return (!inner.contains('"')).then(|| Operand::Scalar(Scalar::Str(inner.to_string())));
    }
    match t {
        "true" => return Some(Operand::Scalar(Scalar::Bool(true))),
        "false" => return Some(Operand::Scalar(Scalar::Bool(false))),
        _ => {}
    }
    let digit_start = first.is_ascii_digit()
        || (first == '-' && t[1..].starts_with(|c: char| c.is_ascii_digit()));
    if digit_start {
        if let Ok(n) = t.parse::<i64>() {
            return Some(Operand::Scalar(Scalar::Int(n)));
        }
        return match t.parse::<f64>() {
            Ok(x) if x.is_finite() && t.contains('.') => Some(Operand::Scalar(Scalar::Float(x))),
            _ => None,
        };
    }
    let name_like =
        t.chars().all(|c| is_name_char(c) || c == ':') && !t.starts_with(':') && !t.ends_with(':');
    name_like.then(|| Operand::Var(t.to_string()))
}

fn resolve(operand: &Operand, lookup: &dyn Fn(&str) -> Option<Value>) -> Result<Scalar, CondError> {
    match operand {
        Operand::Scalar(s) => Ok(s.clone()),
        Operand::Var(name) => match lookup(name) {
            None => Err(CondError::Unknown(name.clone())),
            Some(Value::Int(n)) => Ok(Scalar::Int(n)),
            Some(Value::Float(x)) => Ok(Scalar::Float(x)),
            Some(Value::Bool(b)) => Ok(Scalar::Bool(b)),
            Some(Value::Str(s)) => Ok(Scalar::Str(s.as_str().to_string())),
            Some(_) => Err(CondError::Type),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(source: &str, vars: &[(&str, Value)]) -> Result<bool, CondError> {
        let c = Condition::parse(source).expect("parses");
        c.eval(
            &|name| {
                vars.iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| v.clone())
            },
            &|text| Err(CondError::Failed(text.to_string())),
        )
    }

    // @spec: dap-condition.literals dap-condition.operators
    #[test]
    fn it_compares_values_and_literals() {
        let vars = [("n", Value::Int(3)), ("f", Value::Float(1.5))];
        assert_eq!(eval("n == 3", &vars), Ok(true));
        assert_eq!(eval("n>=4", &vars), Ok(false));
        assert_eq!(eval("-1 < n", &vars), Ok(true));
        assert_eq!(eval("f < 2.0", &vars), Ok(true));
        assert_eq!(eval("true", &[]), Ok(true));
    }

    #[test]
    fn it_keeps_operators_inside_strings() {
        let vars = [("s", Value::Bool(true))];
        assert_eq!(eval("\"a==b\" == \"a==b\"", &[]), Ok(true));
        assert_eq!(eval("s", &vars), Ok(true));
    }

    // @spec: dap-condition.expression
    #[test]
    fn it_treats_what_is_not_one_comparison_as_an_expression() {
        for bad in [
            "",
            "n ==",
            "== 1",
            "n = 1",
            "a < b < c",
            "a && b",
            "n + 1",
            "f(x)",
            "\"x",
            "1.2.3",
        ] {
            if bad.is_empty() {
                assert!(Condition::parse(bad).is_none());
            } else {
                assert!(Condition::parse_simple(bad).is_none(), "{bad}");
                assert_eq!(eval(bad, &[]), Err(CondError::Failed(bad.into())), "{bad}");
            }
        }
    }

    #[test]
    fn it_reports_unknown_variables_and_type_mismatches() {
        let vars = [("n", Value::Int(3))];
        assert_eq!(eval("m == 1", &vars), Err(CondError::Unknown("m".into())));
        assert_eq!(eval("n == 1.0", &vars), Err(CondError::Type));
        assert_eq!(eval("n", &vars), Err(CondError::Type));
        assert_eq!(eval("true < false", &[]), Err(CondError::Type));
    }
}
