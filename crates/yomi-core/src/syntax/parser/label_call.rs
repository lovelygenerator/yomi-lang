//! Values after a head word, exits (`return`, `end`) and calls of labels.

use super::*;

/// The initial value of `let` or the right-hand side of `=`. An expression, a label call with `call`, or a command call
/// with `@` (receives the return value; can have a stable ID).
pub(crate) fn parse_value(ep: &mut ExprParser<'_>) -> PResult<Expr> {
    ep.skip_ws()?;
    if ep.peek() == Some('@') {
        let mut call = ep.parse_command_call(true)?;
        call.question = read_question(ep);
        call.id = read_stable_id(ep)?;
        return Ok(Expr::Command(Box::new(call)));
    }
    let word = first_word(ep.rest());
    if word == "call" || word == "spawn" {
        let pos = ep.here();
        ep.pos += word.len();
        let spawn = word == "spawn";
        let mut call = parse_label_call_kind(ep, pos, spawn)?;
        call.spawn = spawn;
        return question_after_call(ep, call);
    }
    ep.parse_expr()
}

/// The label call just read, with the `?` after it, if any (a `spawn` or a call with a block takes none).
pub(in crate::syntax) fn question_after_call(
    ep: &mut ExprParser<'_>,
    mut call: LabelCall,
) -> PResult<Expr> {
    let at = ep.here();
    // The ID is written after the `?`, so a call that already has one takes no `?`
    let question = !call.spawn && call.block.is_none() && call.id.is_none() && read_question(ep);
    if question {
        call.id_at = ep.here();
        call.id = read_stable_id(ep)?;
    }
    let e = Expr::LabelCall(Box::new(call));
    Ok(if question {
        Expr::Try(Box::new(e), at)
    } else {
        e
    })
}

/// The value of `return`: as [`parse_value`], but a `call` takes no block and `spawn` cannot be written.
pub(crate) fn parse_return_value(ep: &mut ExprParser<'_>) -> PResult<Expr> {
    ep.skip_ws()?;
    match first_word(ep.rest()) {
        "call" => {
            let call = blockless_call(ep)?;
            question_after_call(ep, call)
        }
        "spawn" => ep.parse_expr(),
        _ => parse_value(ep),
    }
}

/// Whether a statement that starts with the word leaves: control never goes on to what follows it.
pub(crate) fn is_exit_word(word: &str) -> bool {
    matches!(word, "return" | "break" | "continue" | "jump" | "end")
}

/// Reads a statement that leaves ([`is_exit_word`]), up to the end of what belongs to it. `None` (nothing read) when
/// another word follows.
#[inline(never)]
pub(crate) fn parse_exit(ep: &mut ExprParser<'_>) -> PResult<Option<Stmt>> {
    ep.skip_ws()?;
    let pos = ep.here();
    let word = first_word(ep.rest());
    if !is_exit_word(word) {
        return Ok(None);
    }
    ep.pos += word.len();
    let ends = |ep: &mut ExprParser<'_>| -> PResult<bool> {
        Ok(ep.at_end()? || matches!(ep.peek(), Some(',' | ';' | '}')))
    };
    Ok(Some(match word {
        "return" => Stmt::Return {
            value: if ends(ep)? {
                None
            } else {
                Some(parse_return_value(ep)?)
            },
            pos,
        },
        "jump" => Stmt::Jump {
            target: parse_label_ref(ep)?,
            pos,
        },
        "end" => Stmt::End(pos),
        _ => {
            let after = ep.pos;
            ep.skip_ws()?;
            let label = if ep.pos > after
                && ep.peek() == Some('\'')
                && char_literal_end(ep.rest(), 0).is_none()
            {
                let (l, end) = block::loop_label_at(ep.line, ep.pos)?;
                ep.pos = end;
                Some(Box::new(l))
            } else {
                None
            };
            if word == "continue" {
                Stmt::Continue(pos, label)
            } else {
                let value = if ends(ep)? {
                    None
                } else {
                    Some(Box::new(ep.parse_expr()?))
                };
                Stmt::Break(pos, label, value)
            }
        }
    }))
}

/// A whole subject of a `match`, `if let` or `while let` statement that starts with `@` or `call`. `None` (nothing read)
/// for other expressions.
#[inline(never)]
pub(crate) fn parse_head_call(ep: &mut ExprParser<'_>) -> PResult<Option<Expr>> {
    ep.skip_ws()?;
    if ep.peek() == Some('@') {
        return Ok(Some(Expr::Command(Box::new(ep.parse_command_call(true)?))));
    }
    if first_word(ep.rest()) == "call" {
        return Ok(Some(Expr::LabelCall(Box::new(blockless_call(ep)?))));
    }
    Ok(None)
}

/// `call name(expr, …)` where `{` after it does not open a block of the call.
pub(super) fn blockless_call(ep: &mut ExprParser<'_>) -> PResult<LabelCall> {
    let pos = ep.here();
    ep.pos += "call".len();
    let mut call = label_call_args(ep, pos)?;
    call.id = read_stable_id(ep)?;
    Ok(call)
}

/// Reads the `?` right after a command call, if any.
pub(crate) fn read_question(ep: &mut ExprParser<'_>) -> bool {
    if ep.peek() != Some('?') {
        return false;
    }
    ep.bump();
    true
}

/// Reads what a label call calls: the name of a label or of a variable (`label`, `module::label`), or a place inside one
/// that holds a label value (`npc.talk`, `steps[i]`, `module::npc.talk`).
pub(super) fn parse_call_target(ep: &mut ExprParser<'_>) -> PResult<(LabelRef, Option<Box<Expr>>)> {
    let (first, pos) = ep.expect_path_head()?;
    let mut words = vec![first];
    while ep.at_path_sep() {
        ep.pos += 2;
        words.push(ep.expect_name()?.0);
    }
    let name = words.pop().expect("1 つ以上の語");
    let module = (!words.is_empty()).then(|| (words.join("::"), pos));
    let head = match &module {
        Some((m, _)) => Expr::Qualified(m.clone(), name.clone(), pos),
        None => Expr::Name(name.clone(), pos),
    };
    let place = ep.place_after(head)?;
    if matches!(place, Expr::Name(..) | Expr::Qualified(..)) {
        return Ok((LabelRef { module, name }, None));
    }
    let written = LabelRef {
        module: None,
        name: crate::syntax::canon::expr(&place),
    };
    Ok((written, Some(Box::new(place))))
}

/// Reads a label name (`label` or `module::label`).
pub(super) fn parse_label_ref(ep: &mut ExprParser<'_>) -> PResult<LabelRef> {
    let (first, first_pos) = ep.expect_path_head()?;
    ep.reject_dot_path(&first, first_pos)?;
    if ep.at_path_sep() {
        // `module::label` (`story::ch1::start` through modules)
        let mut words = vec![first];
        while ep.at_path_sep() {
            ep.pos += 2;
            let (name, _) = ep.expect_name()?;
            words.push(name);
        }
        let name = words.pop().expect("2 つ以上の語");
        let module = words.join("::");
        ep.reject_dot_path(&format!("{module}::{name}"), first_pos)?;
        return Ok(LabelRef {
            module: Some((module, first_pos)),
            name,
        });
    }
    Ok(LabelRef {
        module: None,
        name: first,
    })
}

/// Reads `label(expr, ...)` after `call` or `spawn`, or `{ ... }` after `spawn` when `allow_inline` is true.
pub(in crate::syntax) fn parse_label_call_kind(
    ep: &mut ExprParser<'_>,
    pos: Pos,
    allow_inline: bool,
) -> PResult<LabelCall> {
    if allow_inline {
        let save = ep.pos;
        ep.skip_ws()?;
        if ep.peek() == Some('{') {
            let bpos = ep.here();
            ep.bump();
            if let Some(close) = block::matching_brace(ep.line.text, ep.pos) {
                ep.pos = close + 1;
            }
            return Ok(LabelCall {
                target: LabelRef {
                    module: None,
                    name: String::new(),
                },
                place: None,
                args: Vec::new(),
                pos,
                block: Some(Box::new(crate::syntax::ast::LabelBlock {
                    params: Vec::new(),
                    body: Vec::new(),
                    pos: bpos,
                    src: crate::syntax::ast::Src::default(),
                })),
                spans: Box::default(),
                spawn: true,
                id: None,
                id_at: pos,
            });
        }
        ep.pos = save;
    }
    let mut call = label_call_args(ep, pos)?;
    if !allow_inline {
        call.id = read_stable_id(ep)?;
    }
    call.block = label_block_head(ep)?;
    Ok(call)
}

/// The target and the arguments of a label call.
pub(super) fn label_call_args(ep: &mut ExprParser<'_>, pos: Pos) -> PResult<LabelCall> {
    let (target, place) = parse_call_target(ep)?;
    ep.expect_char('(')?;
    let (args, spans) = ep.parse_call_args_spanned()?;
    Ok(LabelCall {
        id_at: spans.end,
        target,
        place,
        args,
        pos,
        block: None,
        spans: Box::new(spans),
        spawn: false,
        id: None,
    })
}

/// After the `)` of a label call: `{` (with `name, … =>`) ending the line opens the block of the call, whose lines the
/// parser reads afterwards ([`Parser::read_label_blocks`]).
pub(super) fn label_block_head(
    ep: &mut ExprParser<'_>,
) -> PResult<Option<Box<crate::syntax::ast::LabelBlock>>> {
    let save = ep.pos;
    ep.skip_ws()?;
    if ep.peek() != Some('{') {
        ep.pos = save;
        return Ok(None);
    }
    let pos = ep.here();
    ep.bump();
    let params = ep.block_params()?;
    Ok(Some(Box::new(crate::syntax::ast::LabelBlock {
        params,
        body: Vec::new(),
        pos,
        src: crate::syntax::ast::Src::default(),
    })))
}
