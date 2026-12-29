//! Type parameters, bounds, `where` clauses and the arguments of traits.

use super::*;

/// The operator traits, which take `<Rhs, Output = T>` in a constraint.
pub(super) const OP_TRAITS: [&str; 13] = [
    "Add", "Sub", "Mul", "Div", "Rem", "BitAnd", "BitOr", "BitXor", "Shl", "Shr", "Neg", "Not",
    "Pos",
];

/// Reads the type arguments `<A, B>` of a trait (at `<`).
pub(crate) fn parse_trait_args(ep: &mut ExprParser<'_>) -> PResult<Vec<TyName>> {
    ep.expect_char('<')?;
    let mut out = Vec::new();
    loop {
        ep.skip_ws()?;
        let t = parse_type(ep)?;
        ep.skip_ws()?;
        // `Item = int`: an associated type of the trait (kept as a name `=Item` with the type as its argument)
        if t.args.is_empty()
            && !t.name.contains("::")
            && ep.peek() == Some('=')
            && !ep.rest().starts_with("==")
        {
            ep.bump();
            ep.skip_ws()?;
            let ty = parse_type(ep)?;
            out.push(TyName {
                name: format!("={}", t.name),
                args: vec![ty],
                pos: t.pos,
            });
            ep.skip_ws()?;
        } else {
            out.push(t);
        }
        match ep.bump() {
            Some(',') => {}
            Some('>') => return Ok(out),
            c => return unexpected_char(c, ep.here()),
        }
    }
}

/// Reads `<Rhs, Output = T>` after an operator trait (at `<`): the right-hand side and the result type, each if written.
pub(super) fn parse_op_args(ep: &mut ExprParser<'_>) -> PResult<(Option<TyName>, Option<TyName>)> {
    ep.expect_char('<')?;
    let (mut rhs, mut output) = (None, None);
    loop {
        ep.skip_ws()?;
        let t = parse_type(ep)?;
        ep.skip_ws()?;
        if t.name == "Output" && t.args.is_empty() && ep.peek() == Some('=') && output.is_none() {
            ep.bump();
            ep.skip_ws()?;
            output = Some(parse_type(ep)?);
            ep.skip_ws()?;
        } else if rhs.is_none() && output.is_none() {
            rhs = Some(t);
        } else {
            return unexpected(&t.name, t.pos);
        }
        match ep.bump() {
            Some(',') => {}
            Some('>') => return Ok((rhs, output)),
            c => return unexpected_char(c, ep.here()),
        }
    }
}

/// Rejects the default types of type parameters (`<T = float>`), which only a `fn` has.
pub(crate) fn no_type_defaults(tps: Vec<TypeParamAst>) -> PResult<Vec<TypeParamAst>> {
    match tps.iter().find_map(|t| t.default.as_ref()) {
        Some(d) => unexpected("=", d.pos),
        None => Ok(tps),
    }
}

/// Reads `<T, U: Ord + Key = float>` (at `<`) and the spaces after it.
pub(crate) fn parse_type_params(ep: &mut ExprParser<'_>) -> PResult<Vec<TypeParamAst>> {
    ep.expect_char('<')?;
    let mut out = Vec::new();
    loop {
        ep.skip_ws()?;
        ep.reject_lifetime()?;
        let (name, pos) = ep.expect_name()?;
        let mut constraints = Vec::new();
        let mut op_args = Vec::new();
        let mut trait_args = Vec::new();
        ep.skip_ws()?;
        if ep.peek() == Some(':') {
            ep.bump();
            parse_bounds(ep, &mut constraints, (&mut op_args, &mut trait_args))?;
        }
        ep.skip_ws()?;
        let default = if ep.peek() == Some('=') {
            ep.bump();
            ep.skip_ws()?;
            Some(parse_type(ep)?)
        } else {
            None
        };
        out.push(TypeParamAst {
            name,
            pos,
            constraints,
            op_args,
            trait_args,
            default,
        });
        ep.skip_ws()?;
        match ep.bump() {
            Some(',') => {}
            Some('>') => break,
            c => return unexpected_char(c, ep.here()),
        }
    }
    ep.skip_ws()?;
    Ok(out)
}

/// Reads `where T: C + D, U: E` before the `{` of a declaration, adding the constraints to the named type parameters.
pub(crate) fn parse_where(
    ep: &mut ExprParser<'_>,
    type_params: &mut [TypeParamAst],
) -> PResult<()> {
    ep.skip_ws()?;
    if first_word(ep.rest()) != "where" {
        return Ok(());
    }
    ep.pos += "where".len();
    loop {
        ep.skip_ws()?;
        if ep.peek() == Some('{') {
            return Ok(());
        }
        let (name, pos) = ep.expect_name()?;
        let Some(tp) = type_params.iter_mut().find(|t| t.name == name) else {
            return err(
                DiagCode::UnknownType,
                vec![("name", DiagArg::Str(name))],
                pos,
            );
        };
        ep.skip_ws()?;
        ep.expect_char(':')?;
        parse_bounds(
            ep,
            &mut tp.constraints,
            (&mut tp.op_args, &mut tp.trait_args),
        )?;
        ep.skip_ws()?;
        if ep.peek() != Some(',') {
            return Ok(());
        }
        ep.bump();
    }
}

/// The supertraits after the name (and type parameters) of a `trait` (`: Display + Named`), as the constraints of `Self`.
pub(crate) fn parse_supertraits(ep: &mut ExprParser<'_>) -> PResult<Option<TypeParamAst>> {
    ep.skip_ws()?;
    if ep.peek() != Some(':') {
        return Ok(None);
    }
    let at = ep.here();
    ep.bump();
    let mut tp = TypeParamAst {
        name: "Self".to_string(),
        pos: at,
        constraints: Vec::new(),
        op_args: Vec::new(),
        trait_args: Vec::new(),
        default: None,
    };
    parse_bounds(
        ep,
        &mut tp.constraints,
        (&mut tp.op_args, &mut tp.trait_args),
    )?;
    Ok(Some(tp))
}

/// After the `{` of a `trait` or `impl`: whether it is closed on the same line (`trait Marker {}`). Otherwise the line must
/// end there.
/// What follows the `{` of a `trait` or `impl` header.
pub(crate) enum ItemsBody {
    /// `{}`.
    Empty,
    /// The items are on the following lines.
    Lines,
    /// The items are on this line: the byte positions after `{` and of the matching `}`.
    Inline(usize, usize),
}

/// Reads what follows the `{` of a `trait` or `impl` header on `line`.
pub(crate) fn items_body(ep: &mut ExprParser<'_>, line: &Line<'_>) -> PResult<ItemsBody> {
    ep.skip_ws()?;
    if ep.peek() == Some('}') {
        ep.bump();
        ep.expect_end()?;
        return Ok(ItemsBody::Empty);
    }
    if ep.at_end()? {
        return Ok(ItemsBody::Lines);
    }
    let after = ep.pos;
    let Some(close) = crate::syntax::parser::block::matching_brace(line.text, after) else {
        ep.expect_end()?;
        return Ok(ItemsBody::Lines);
    };
    ExprParser::new(line, close + 1).expect_end()?;
    Ok(ItemsBody::Inline(after, close))
}

/// Reads the constraints `C + D` after the `:` of a type parameter.
pub(super) fn parse_bounds(
    ep: &mut ExprParser<'_>,
    constraints: &mut Vec<(Constraint, Pos)>,
    (op_args, trait_args): (&mut Vec<OpArgsAst>, &mut Vec<(usize, Vec<TyName>)>),
) -> PResult<()> {
    {
        {
            loop {
                let (mut c, cpos) = ep.expect_path_head()?;
                match Constraint::from_name(&c) {
                    Some(c) => constraints.push((c, cpos)),
                    None => {
                        ep.path_tail(&mut c)?;
                        ep.reject_dot_path(&c, cpos)?;
                        ep.skip_ws()?;
                        if OP_TRAITS.contains(&c.as_str()) && ep.peek() == Some('<') {
                            let (rhs, output) = parse_op_args(ep)?;
                            op_args.push(OpArgsAst {
                                index: constraints.len(),
                                rhs,
                                output,
                            });
                        } else if ep.peek() == Some('<') {
                            trait_args.push((constraints.len(), parse_trait_args(ep)?));
                        }
                        constraints.push((Constraint::Trait(c), cpos));
                    }
                }
                ep.skip_ws()?;
                if ep.peek() != Some('+') {
                    break;
                }
                ep.bump();
            }
        }
    }
    Ok(())
}
