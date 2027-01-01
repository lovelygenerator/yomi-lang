//! Deciding the shape of statements (whether they can complete, whether they contain `break`), and names of operators.

use crate::compile::*;
use crate::syntax::visit::{Holder, bodies_of_stmt, bodies_of_stmt_mut};

/// Whether a sequence of statements may reach the end (false if it always ends with `return`, `jump` or `end`).
///
/// A `while true` loop without `break` is treated as never exiting. Other loops may exit when the condition becomes
/// false. `diverges` tells whether a call written as a statement (by the name written: `todo`, `f`, `m::f`) does not
/// return (the built-in `todo` and the labels and `fn`s returning `!`).
pub(in crate::compile) fn completes(body: &[Stmt], diverges: &dyn Fn(&str) -> bool) -> bool {
    body.iter().all(|st| stmt_completes(st, diverges))
}

/// Whether a statement can complete and proceed to the next statement. `return`, `jump`, `end`, `break` and `continue`, a
/// call that does not return, an `if` whose arms all do so, and an infinite `while` without a way out, do not complete.
pub(in crate::compile) fn stmt_completes(st: &Stmt, diverges: &dyn Fn(&str) -> bool) -> bool {
    let completes = |b: &[Stmt]| completes(b, diverges);
    match st {
        Stmt::Return { .. }
        | Stmt::Jump { .. }
        | Stmt::End(_)
        | Stmt::Break(..)
        | Stmt::Continue(..) => false,
        Stmt::Call(c) => c.spawn || !diverges(&c.target.written()),
        // A call written as a statement (in a label, before the last line of a `fn`, or with `@`)
        Stmt::Command(c) => c.question || !diverges(&c.name),
        Stmt::Tail(t) => {
            !matches!(&t.expr, Expr::Call(name, ..) if diverges(name))
                && t.stmt.as_ref().is_none_or(|s| stmt_completes(s, diverges))
        }
        Stmt::If {
            arms, else_body, ..
        } => {
            // Without `else`, it can proceed without entering any arm
            else_body.is_empty()
                || arms.iter().any(|(_, body)| completes(body))
                || completes(else_body)
        }
        Stmt::While {
            cond, body, label, ..
        } => {
            !(matches!(cond, Expr::Bool(true, _))
                && !contains_break(body, label.as_deref().map(|(n, _)| n.as_str())))
        }
        // The condition can fail, so the `else` side (or nothing) is a way past it
        Stmt::IfChain {
            body, else_body, ..
        } => else_body.is_empty() || completes(body) || completes(else_body),
        // If every body ends with `jump` / `return` / `end`, it does not proceed past the `choice`
        Stmt::Choice { options, .. } => options.iter().any(|o| completes(&o.body)),
        // If exhaustive, it goes through one of the arms
        Stmt::Match { arms, .. } => arms.is_empty() || arms.iter().any(|a| completes(&a.body)),
        Stmt::Select {
            arms, else_body, ..
        } => {
            arms.iter().any(|a| completes(&a.body))
                || else_body.as_ref().is_some_and(|eb| completes(eb))
        }
        Stmt::Scope { body, .. } => completes(body),
        _ => true,
    }
}

/// Whether there is a `break` that exits that loop: an unlabeled `break` not inside a nested loop, or `break 'label` with
/// the loop's label anywhere inside.
pub(in crate::compile) fn contains_break(body: &[Stmt], label: Option<&str>) -> bool {
    breaks_out(body, label, true)
}

fn breaks_out(body: &[Stmt], label: Option<&str>, direct: bool) -> bool {
    body.iter().any(|st| {
        let mut found = stmt_breaks_out(st, label, direct);
        if !found {
            bodies_of_stmt(st, &mut |b, holder| {
                found = found
                    || match holder {
                        Holder::Loop => label.is_some() && breaks_out(b, label, false),
                        Holder::Branch | Holder::Block => breaks_out(b, label, direct),
                    };
            });
        }
        found
    })
}

fn stmt_breaks_out(st: &Stmt, label: Option<&str>, direct: bool) -> bool {
    let rec = |b: &[Stmt]| breaks_out(b, label, direct);
    match st {
        Stmt::Break(_, None, _) => direct,
        Stmt::Break(_, Some(l), _) => Some(l.0.as_str()) == label,
        Stmt::If {
            arms, else_body, ..
        } => arms.iter().any(|(_, b)| rec(b)) || rec(else_body),
        Stmt::IfChain {
            body, else_body, ..
        } => rec(body) || rec(else_body),
        Stmt::Choice { options, .. } => options.iter().any(|o| rec(&o.body)),
        Stmt::Match { arms, .. } => arms.iter().any(|a| rec(&a.body)),
        Stmt::Select {
            arms, else_body, ..
        } => arms.iter().any(|a| rec(&a.body)) || else_body.as_ref().is_some_and(|eb| rec(eb)),
        Stmt::Scope { body, .. } => rec(body),
        Stmt::LetElse { else_body, .. } => rec(else_body),
        Stmt::While { body, .. } | Stmt::WhileLet { body, .. } | Stmt::For { body, .. } => {
            label.is_some() && breaks_out(body, label, false)
        }
        _ => false,
    }
}

/// The notation of assignment operators (used for diagnostic arguments).
pub(in crate::compile) fn assign_op_name(op: AssignOp) -> &'static str {
    match op {
        AssignOp::Set => "=",
        AssignOp::Add => "+=",
        AssignOp::Sub => "-=",
        AssignOp::Mul => "*=",
        AssignOp::Div => "/=",
        AssignOp::Rem => "%=",
        AssignOp::BitAnd => "&=",
        AssignOp::BitOr => "|=",
        AssignOp::BitXor => "^=",
        AssignOp::Shl => "<<=",
        AssignOp::Shr => ">>=",
    }
}

/// The notation of binary operators (used for diagnostic arguments).
pub(in crate::compile) fn bin_op_name(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Rem => "%",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::And => "&&",
        BinOp::Or => "||",
        BinOp::BitAnd => "&",
        BinOp::BitOr => "|",
        BinOp::BitXor => "^",
        BinOp::Shl => "<<",
        BinOp::Shr => ">>",
    }
}

/// The body of a `fn` that returns a value, with its tail lines ([`Stmt::Tail`]) made `return`s: the last line, and the
/// tails of an `if` or `match` that is the last statement. `None` when there is no tail line to turn.
pub(in crate::compile) fn tail_returns(body: &[Stmt]) -> Option<Vec<Stmt>> {
    turn_tails(body, &|e| Stmt::Return {
        pos: e.pos(),
        value: Some(e),
    })
}

/// [`tail_returns`] with the tail lines made into the statement `make` gives.
pub(in crate::compile) fn turn_tails(
    body: &[Stmt],
    make: &dyn Fn(Expr) -> Stmt,
) -> Option<Vec<Stmt>> {
    let (last, rest) = body.split_last()?;
    let last = tail_turned(last, make)?;
    let mut out = rest.to_vec();
    out.push(last);
    Some(out)
}

fn tail_turned(st: &Stmt, make: &dyn Fn(Expr) -> Stmt) -> Option<Stmt> {
    match st {
        Stmt::Tail(t) if !t.semi => Some(make(t.expr.clone())),
        Stmt::If {
            arms,
            else_body,
            pos,
        } if !else_body.is_empty() => {
            let mut changed = false;
            let mut turn = |b: &[Stmt]| match turn_tails(b, make) {
                Some(b) => {
                    changed = true;
                    b
                }
                None => b.to_vec(),
            };
            let arms = arms.iter().map(|(c, b)| (c.clone(), turn(b))).collect();
            let else_body = turn(else_body);
            changed.then(|| Stmt::If {
                arms,
                else_body,
                pos: *pos,
            })
        }
        Stmt::IfChain {
            terms,
            body,
            else_body,
            pos,
        } if !else_body.is_empty() => {
            let (b, e) = (turn_tails(body, make), turn_tails(else_body, make));
            (b.is_some() || e.is_some()).then(|| Stmt::IfChain {
                terms: terms.clone(),
                body: b.unwrap_or_else(|| body.clone()),
                else_body: e.unwrap_or_else(|| else_body.clone()),
                pos: *pos,
            })
        }
        Stmt::Match {
            scrutinee,
            arms,
            pos,
        } => {
            let mut changed = false;
            let arms = arms
                .iter()
                .map(|a| {
                    let mut a = a.clone();
                    if let Some(b) = turn_tails(&a.body, make) {
                        a.body = b;
                        changed = true;
                    }
                    a
                })
                .collect();
            changed.then(|| Stmt::Match {
                scrutinee: scrutinee.clone(),
                arms,
                pos: *pos,
            })
        }
        _ => None,
    }
}

/// The body of a labeled block (`'a: { … }`) as the body of a `loop` expression that runs once: `break 'a` gives `()`, the
/// tail lines are `break 'a value`, and reaching the end is `break 'a ()`. Also returns where `break` or `continue` without
/// the label, and `continue 'a`, are written directly in the block (they cannot leave a block).
pub(in crate::compile) fn labeled_block_body(
    body: &[Stmt],
    label: &crate::syntax::ast::LoopLabel,
    end: Pos,
) -> (Vec<Stmt>, Vec<(Pos, &'static str)>) {
    let mut body = body.to_vec();
    let mut bad = Vec::new();
    fill_block_breaks(&mut body, &label.0, true, &mut bad);
    let brk = |e: Expr| Stmt::Break(e.pos(), Some(Box::new(label.clone())), Some(Box::new(e)));
    let mut body = turn_tails(&body, &brk).unwrap_or(body);
    if completes(&body, &|_| false) {
        body.push(brk(Expr::Tuple(Vec::new(), end)));
    }
    (body, bad)
}

fn fill_block_breaks(
    body: &mut [Stmt],
    label: &str,
    direct: bool,
    bad: &mut Vec<(Pos, &'static str)>,
) {
    for st in body {
        bodies_of_stmt_mut(st, &mut |b, holder| {
            let direct = direct && holder != Holder::Loop;
            fill_block_breaks(b, label, direct, bad);
        });
        // A `break` or `continue` that cannot leave the block is reported and then read as `break 'a ()`
        let leave = |pos: Pos| {
            Stmt::Break(
                pos,
                Some(Box::new((label.to_string(), pos))),
                Some(Box::new(Expr::Tuple(Vec::new(), pos))),
            )
        };
        match st {
            Stmt::Break(pos, None, _) if direct => {
                bad.push((*pos, "break"));
                *st = leave(*pos);
            }
            Stmt::Break(pos, Some(l), value) if l.0 == label && value.is_none() => {
                *value = Some(Box::new(Expr::Tuple(Vec::new(), *pos)));
            }
            Stmt::Continue(pos, l)
                if (l.is_none() && direct) || l.as_ref().is_some_and(|l| l.0 == label) =>
            {
                bad.push((*pos, "continue"));
                *st = leave(*pos);
            }
            Stmt::If {
                arms, else_body, ..
            } => {
                for (_, b) in arms {
                    fill_block_breaks(b, label, direct, bad);
                }
                fill_block_breaks(else_body, label, direct, bad);
            }
            Stmt::IfChain {
                body, else_body, ..
            } => {
                fill_block_breaks(body, label, direct, bad);
                fill_block_breaks(else_body, label, direct, bad);
            }
            Stmt::Match { arms, .. } => {
                for a in arms {
                    fill_block_breaks(&mut a.body, label, direct, bad);
                }
            }
            Stmt::LetElse { else_body, .. } => fill_block_breaks(else_body, label, direct, bad),
            Stmt::Defer { body, .. } => fill_block_breaks(body, label, direct, bad),
            Stmt::While { body, .. } | Stmt::WhileLet { body, .. } | Stmt::For { body, .. } => {
                fill_block_breaks(body, label, false, bad);
            }
            _ => {}
        }
    }
}
