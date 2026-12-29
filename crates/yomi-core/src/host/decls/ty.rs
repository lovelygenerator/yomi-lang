//! Parsing type strings (such as `list<int>`) in declaration files.

use super::*;

/// The maximum nesting depth (`list<list<…>>`) when reading a type name string.
pub(super) const MAX_TY_TEXT_DEPTH: usize = (MAX_TYPE_DEPTH as usize) + 2;

/// Turns a type name string (`int`, `list<str>`, `map<str, int>`, `Option<Identity>`, a registered type name) into a
/// type. `kinds` maps the names of types to register → whether it is a `struct` (false for `enum`).
pub(super) fn parse_ty(text: &str, kinds: &HashMap<String, bool>, path: &str) -> JResult<Ty> {
    let bad = || err(DeclErrorKind::InvalidType(text.to_string()), path);
    let tokens = lex_ty(text).ok_or_else(bad)?;
    let mut pos = 0;
    let ty = ty_rec(&tokens, &mut pos, kinds, 0, path, text)?;
    if pos != tokens.len() {
        return Err(bad());
    }
    Ok(ty)
}

/// The notation of a type split into tokens.
#[derive(Debug, PartialEq)]
pub(super) enum Tok<'a> {
    Word(&'a str),
    Lt,
    Gt,
    Comma,
    Open,
    Close,
}

/// Splits the notation of a type (such as `list<int>`) into tokens. `None` if there are characters that cannot be used.
pub(super) fn lex_ty(text: &str) -> Option<Vec<Tok<'_>>> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        let special = matches!(c, '<' | '>' | ',' | '(' | ')') || c.is_whitespace();
        if special {
            if let Some(st) = start.take() {
                out.push(Tok::Word(&text[st..i]));
            }
            match c {
                '<' => out.push(Tok::Lt),
                '>' => out.push(Tok::Gt),
                ',' => out.push(Tok::Comma),
                '(' => out.push(Tok::Open),
                ')' => out.push(Tok::Close),
                _ => {}
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(st) = start {
        out.push(Tok::Word(&text[st..]));
    }
    Some(out)
}

/// Reads a type recursively from the tokens. `depth` bounds the nesting depth.
pub(super) fn ty_rec(
    tokens: &[Tok<'_>],
    pos: &mut usize,
    kinds: &HashMap<String, bool>,
    depth: usize,
    path: &str,
    text: &str,
) -> JResult<Ty> {
    let bad = || err(DeclErrorKind::InvalidType(text.to_string()), path);
    if depth > MAX_TY_TEXT_DEPTH {
        return Err(err(DeclErrorKind::TooDeep, path));
    }
    if tokens.get(*pos) == Some(&Tok::Open) {
        *pos += 1;
        if tokens.get(*pos) == Some(&Tok::Close) {
            *pos += 1;
            return Ok(Ty::Unit);
        }
        let mut elems = Vec::new();
        let mut comma = false;
        loop {
            elems.push(ty_rec(tokens, pos, kinds, depth + 1, path, text)?);
            match tokens.get(*pos) {
                Some(Tok::Comma) => {
                    *pos += 1;
                    comma = true;
                    if tokens.get(*pos) == Some(&Tok::Close) {
                        *pos += 1;
                        break;
                    }
                }
                Some(Tok::Close) => {
                    *pos += 1;
                    break;
                }
                _ => return Err(bad()),
            }
        }
        // `(T)` is not a tuple; types are written as `Ty::name` writes them
        if elems.len() == 1 && !comma {
            return Err(bad());
        }
        if elems.len() > crate::value::MAX_TUPLE {
            return Err(bad());
        }
        return Ok(Ty::Tuple(elems.into()));
    }
    let Some(Tok::Word(w)) = tokens.get(*pos) else {
        return Err(bad());
    };
    *pos += 1;
    let args = |pos: &mut usize, n: usize| -> JResult<Vec<Ty>> {
        if tokens.get(*pos) != Some(&Tok::Lt) {
            return Err(bad());
        }
        *pos += 1;
        let mut out = Vec::new();
        for i in 0..n {
            if i > 0 {
                if tokens.get(*pos) != Some(&Tok::Comma) {
                    return Err(bad());
                }
                *pos += 1;
            }
            out.push(ty_rec(tokens, pos, kinds, depth + 1, path, text)?);
        }
        if tokens.get(*pos) != Some(&Tok::Gt) {
            return Err(bad());
        }
        *pos += 1;
        Ok(out)
    };
    Ok(match *w {
        "int" => Ty::Int,
        "float" => Ty::Float,
        "fixed" => Ty::Fixed,
        "bool" => Ty::Bool,
        "char" => Ty::Char,
        "str" => Ty::Str,
        "Identity" => Ty::Identity,
        "list" => Ty::list(args(pos, 1)?.remove(0)),
        "Option" => Ty::option(args(pos, 1)?.remove(0)),
        "Result" => {
            let mut a = args(pos, 2)?;
            let e = a.remove(1);
            Ty::result(a.remove(0), e)
        }
        "map" => {
            let mut a = args(pos, 2)?;
            let v = a.remove(1);
            let k = a.remove(0);
            Ty::map(k, v)
        }
        name => {
            let is_struct = *kinds.get(name).ok_or_else(bad)?;
            // Types declared by a package's source can take type arguments
            let mut targs = Vec::new();
            if tokens.get(*pos) == Some(&Tok::Lt) {
                *pos += 1;
                loop {
                    targs.push(ty_rec(tokens, pos, kinds, depth + 1, path, text)?);
                    match tokens.get(*pos) {
                        Some(Tok::Comma) => *pos += 1,
                        Some(Tok::Gt) => {
                            *pos += 1;
                            break;
                        }
                        _ => return Err(bad()),
                    }
                }
            }
            if is_struct {
                Ty::Struct(name.into(), targs.into())
            } else {
                Ty::Enum(name.into(), targs.into())
            }
        }
    })
}
