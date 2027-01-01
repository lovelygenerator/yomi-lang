//! Fields of structs and variants of enums.

use super::*;

/// A field of a `struct` declaration: name, position and type.
pub(crate) type FieldAst = (String, Pos, TyName);

/// The fields of a `struct` declaration with what is written beside them.
pub(crate) struct ParsedFields {
    pub fields: Vec<FieldAst>,
    /// The private fields (those written without `pub`, or with `pub(…)`), with where `pub` would go.
    pub privates: Vec<(String, Pos)>,
    /// The fields written with `pub(…)`, with the scope and where it is.
    pub scopes: Vec<(String, VisScope, Pos)>,
    /// The default values written as `name: type = expression`.
    pub defaults: Vec<(String, Expr)>,
}

/// Reads the fields `name: type [= default], ...` of a `struct` up to the closing `}` (the `{` has been read), with the
/// private fields and the default values.
pub(crate) fn parse_fields_private(ep: &mut ExprParser<'_>) -> PResult<ParsedFields> {
    let mut fields = Vec::new();
    let mut privates = Vec::new();
    let mut scopes = Vec::new();
    let mut defaults = Vec::new();
    ep.skip_ws()?;
    if ep.peek() == Some('}') {
        ep.bump();
        return Ok(ParsedFields {
            fields,
            privates,
            scopes,
            defaults,
        });
    }
    loop {
        ep.skip_ws()?;
        no_attribute(ep)?;
        let at = ep.here();
        if decl::word_then_space(ep.rest(), "private") {
            return Err(PErr {
                code: DiagCode::PrivateRemoved,
                args: vec![],
                pos: at,
            });
        }
        let vis = decl::read_vis(ep.rest());
        if let Some((n, scope)) = &vis {
            if scope.is_err() {
                return Err(PErr {
                    code: DiagCode::InvalidVisibility,
                    args: vec![],
                    pos: at,
                });
            }
            ep.pos += n;
        }
        let (name, pos) = ep.expect_field_name()?;
        match vis {
            Some((_, Ok(Some(scope)))) => {
                privates.push((name.clone(), at));
                scopes.push((name.clone(), scope, at));
            }
            Some(_) => {}
            None => privates.push((name.clone(), at)),
        }
        ep.expect_char(':')?;
        let ty = ep.parse_declared_type()?;
        ep.skip_ws()?;
        if ep.peek() == Some('=') && !ep.rest().starts_with("==") {
            ep.bump();
            defaults.push((name.clone(), ep.parse_expr()?));
        }
        fields.push((name, pos, ty));
        ep.skip_ws()?;
        if ep.peek() == Some(',') {
            ep.bump();
            ep.skip_ws()?;
            if ep.peek() == Some('}') {
                break;
            }
        } else {
            break;
        }
    }
    ep.expect_char('}')?;
    Ok(ParsedFields {
        fields,
        privates,
        scopes,
        defaults,
    })
}

/// An attribute on a field or a variant: `misplaced_attribute`.
fn no_attribute(ep: &ExprParser<'_>) -> PResult<()> {
    match super::attrs::attr_name(ep.rest()) {
        Some(name) => Err(PErr {
            code: DiagCode::MisplacedAttribute,
            args: vec![("name", DiagArg::Str(name.to_string()))],
            pos: ep.here(),
        }),
        None => Ok(()),
    }
}

/// What cannot be written before a variant or a variant's field: `pub` (`pub_not_allowed`) and attributes.
pub(super) fn pub_in_enum(ep: &ExprParser<'_>, what: &str) -> PResult<()> {
    no_attribute(ep)?;
    if decl::read_vis(ep.rest()).is_some() {
        return Err(PErr {
            code: DiagCode::PubNotAllowed,
            args: vec![("what", DiagArg::Str(what.to_string()))],
            pos: ep.here(),
        });
    }
    Ok(())
}

/// The fields of a variant `{ name: type [= default], … }` (the `{` has been read). They are public with the `enum`, so
/// `pub` is not written (as in Rust).
pub(super) fn parse_variant_fields(ep: &mut ExprParser<'_>) -> PResult<ParsedFields> {
    let mut fields = Vec::new();
    let mut defaults = Vec::new();
    ep.skip_ws()?;
    while ep.peek() != Some('}') {
        pub_in_enum(ep, "variant_field")?;
        let (name, pos) = ep.expect_field_name()?;
        ep.expect_char(':')?;
        let ty = ep.parse_declared_type()?;
        ep.skip_ws()?;
        if ep.peek() == Some('=') && !ep.rest().starts_with("==") {
            ep.bump();
            defaults.push((name.clone(), ep.parse_expr()?));
        }
        fields.push((name, pos, ty));
        ep.skip_ws()?;
        if ep.peek() == Some(',') {
            ep.bump();
            ep.skip_ws()?;
        } else {
            break;
        }
    }
    ep.expect_char('}')?;
    Ok(ParsedFields {
        fields,
        privates: Vec::new(),
        scopes: Vec::new(),
        defaults,
    })
}

/// Reads the variants `name`, `name(type, ...)`, `name { field: type, ... }` of an `enum` up to the closing `}` (the `{` has been read).
pub(crate) fn parse_variants(ep: &mut ExprParser<'_>) -> PResult<Vec<VariantAst>> {
    let mut variants = Vec::new();
    loop {
        ep.skip_ws()?;
        pub_in_enum(ep, "variant")?;
        let (name, pos) = ep.expect_name()?;
        let mut args = Vec::new();
        let mut fields = None;
        let mut defaults = Vec::new();
        ep.skip_ws()?;
        if ep.peek() == Some('{') {
            ep.bump();
            let parsed = parse_variant_fields(ep)?;
            args = parsed.fields.iter().map(|(_, _, t)| t.clone()).collect();
            fields = Some(parsed.fields.into_iter().map(|(n, p, _)| (n, p)).collect());
            defaults = parsed.defaults;
        } else if ep.peek() == Some('(') {
            ep.bump();
            loop {
                ep.skip_ws()?;
                pub_in_enum(ep, "variant_field")?;
                args.push(ep.parse_declared_type()?);
                ep.skip_ws()?;
                if ep.peek() == Some(',') {
                    ep.bump();
                } else {
                    break;
                }
            }
            ep.expect_char(')')?;
        }
        ep.skip_ws()?;
        let disc = if ep.peek() == Some('=') && !ep.rest().starts_with("=>") {
            if fields.is_some() || !args.is_empty() {
                return unexpected("=", ep.here());
            }
            ep.bump();
            Some(ep.parse_expr()?)
        } else {
            None
        };
        variants.push(VariantAst {
            name,
            pos,
            args,
            fields,
            defaults,
            disc,
        });
        ep.skip_ws()?;
        if ep.peek() == Some(',') {
            ep.bump();
            ep.skip_ws()?;
            if ep.peek() == Some('}') {
                break;
            }
        } else {
            break;
        }
    }
    ep.expect_char('}')?;
    // Discriminants are only for an `enum` whose variants have no fields
    if let Some(d) = variants.iter().find_map(|v| v.disc.as_ref())
        && variants
            .iter()
            .any(|v| v.fields.is_some() || !v.args.is_empty())
    {
        return unexpected("=", d.pos());
    }
    Ok(variants)
}
