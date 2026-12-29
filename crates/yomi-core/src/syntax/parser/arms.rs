//! Heads of `match` and `select` arms.

use super::*;

/// Reads `pattern [if cond] =>` of an arm. Returns the pattern, the condition and the starting byte position of the body.
/// Not on the recursive path.
#[inline(never)]
pub(crate) fn parse_arm_head(
    line: &Line<'_>,
    off: usize,
) -> PResult<(crate::syntax::ast::Pattern, Option<Expr>, usize)> {
    let mut ep = ExprParser::new(line, off);
    let pattern = ep.parse_pattern()?;
    ep.skip_ws()?;
    let guard = if first_word(ep.rest()) == "if" {
        ep.pos += 2;
        Some(ep.parse_expr()?)
    } else {
        None
    };
    ep.skip_ws()?;
    if ep.rest().starts_with("=>") {
        ep.pos += 2;
    } else if ep.rest().is_empty() {
        return unexpected_eol(ep.here());
    } else {
        return unexpected(&ep.found_here(), ep.here());
    }
    ep.skip_ws()?;
    Ok((pattern, guard, ep.pos))
}

/// The parsed header of a waiting arm inside `select { ... }`.
pub(crate) struct SelectWaitHead {
    pub pattern: Option<crate::syntax::ast::Pattern>,
    pub target: Expr,
    pub kind: crate::syntax::ast::SelectArmKind,
    /// Written `join target` or `recv target`.
    #[cfg_attr(not(feature = "fmt"), expect(dead_code))]
    pub prefix: bool,
    pub guard: Option<Expr>,
    pub body_at: usize,
}

/// The parsed header of one arm inside `select { ... }`.
pub(crate) enum SelectArmHead {
    Wait(Box<SelectWaitHead>),
    Else { body_at: usize },
}

/// Reads `[let pattern =] expr.recv()|join()|send(v)|@command(args) [#id] [if cond] =>` or `else =>`.
#[inline(never)]
pub(crate) fn parse_select_arm_head(line: &Line<'_>, off: usize) -> PResult<SelectArmHead> {
    let mut ep = ExprParser::new(line, off);
    ep.skip_ws()?;
    if first_word(ep.rest()) == "else" {
        ep.pos += "else".len();
        ep.skip_ws()?;
        if ep.rest().starts_with("=>") {
            ep.pos += 2;
        } else if ep.rest().is_empty() {
            return unexpected_eol(ep.here());
        } else {
            return unexpected(&ep.found_here(), ep.here());
        }
        ep.skip_ws()?;
        return Ok(SelectArmHead::Else { body_at: ep.pos });
    }
    let pattern = if first_word(ep.rest()) == "let" {
        ep.pos += "let".len();
        let pat = match ep.parse_pattern()? {
            // As in a plain `let`, a name alone is a variable, also where the value is an `enum`
            crate::syntax::ast::Pattern::Name(name, pos) => {
                crate::syntax::ast::Pattern::Bind(name, pos)
            }
            pat => pat,
        };
        ep.skip_ws()?;
        ep.expect_char('=')?;
        Some(pat)
    } else {
        None
    };
    let expr_pos = {
        ep.skip_ws()?;
        ep.here()
    };
    let expr = if ep.peek() == Some('@') {
        let mut call = ep.parse_command_call(true)?;
        call.id = read_stable_id(&mut ep)?;
        Expr::Command(Box::new(call))
    } else {
        ep.parse_expr()?
    };
    let prefix = matches!(
        expr,
        Expr::Method(_, _, _, _, crate::syntax::ast::Sep::Prefix)
    );
    let (target, kind) = match expr {
        Expr::Method(recv_expr, name, args, _, sep)
            if sep != crate::syntax::ast::Sep::Path && name == "recv" && args.is_empty() =>
        {
            (*recv_expr, crate::syntax::ast::SelectArmKind::Recv)
        }
        Expr::Method(recv_expr, name, args, _, sep)
            if sep != crate::syntax::ast::Sep::Path && name == "join" && args.is_empty() =>
        {
            (*recv_expr, crate::syntax::ast::SelectArmKind::Join)
        }
        Expr::Method(recv_expr, name, args, _, crate::syntax::ast::Sep::Dot)
            if name == "join_next" && args.is_empty() =>
        {
            (*recv_expr, crate::syntax::ast::SelectArmKind::JoinNext)
        }
        Expr::Method(recv_expr, name, mut args, _, crate::syntax::ast::Sep::Dot)
            if name == "send" && args.len() == 1 && !matches!(args[0], Expr::Named(..)) =>
        {
            (
                *recv_expr,
                crate::syntax::ast::SelectArmKind::Send(args.remove(0)),
            )
        }
        call @ Expr::Command(_) => (call, crate::syntax::ast::SelectArmKind::Command),
        _ => return unexpected("select arm wait", expr_pos),
    };
    ep.skip_ws()?;
    let guard = if first_word(ep.rest()) == "if" {
        ep.pos += "if".len();
        ep.skip_ws()?;
        let g = ep.parse_expr()?;
        ep.skip_ws()?;
        Some(g)
    } else {
        None
    };
    if ep.rest().starts_with("=>") {
        ep.pos += 2;
    } else if ep.rest().is_empty() {
        return unexpected_eol(ep.here());
    } else {
        return unexpected(&ep.found_here(), ep.here());
    }
    ep.skip_ws()?;
    Ok(SelectArmHead::Wait(Box::new(SelectWaitHead {
        pattern,
        target,
        kind,
        prefix,
        guard,
        body_at: ep.pos,
    })))
}
