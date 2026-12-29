//! Forms of other languages (`await h`, `var x = 1`, `elif`, `a and b`, …). They are reported as `foreign_syntax`, whose
//! text shows the way to write them in Yomi. None of these words is reserved: a form is looked for only where the line
//! cannot be read otherwise. The words are in [`crate::syntax::foreign_words`].

use crate::base::ident::{is_ident_continue, is_ident_start};
use crate::diag::{DiagArg, DiagCode};
use crate::prelude::*;
use crate::syntax::ast::{Expr, Pos};
use crate::syntax::expr::{BLOCK_MARK, PErr};
use crate::syntax::foreign_words::{Use, foreign_word};
use crate::syntax::keywords::is_reserved;

/// A form of another language: its kind (`what`) and what `yomi fix` writes in its place.
pub(crate) type Foreign = (&'static str, Option<String>);

/// A form at the start of the statement line `t` (without its indent).
pub(crate) fn at_line_start(t: &str) -> Option<Foreign> {
    let word = ident_prefix(t);
    match foreign_word(word)? {
        (_, Use::Declare) => declaration(t),
        (_, Use::Await) => await_form(&t[word.len()..]),
        (_, Use::Function) => fn_head(t),
        _ => None,
    }
}

/// A variable declared with another word than `let mut` (`var x = 1`), at the start of `t`.
pub(crate) fn declaration(t: &str) -> Option<Foreign> {
    let word = ident_prefix(t);
    let Some((what, Use::Declare)) = foreign_word(word) else {
        return None;
    };
    let next = spaced(&t[word.len()..])?;
    let name = ident_prefix(next);
    let after = trim(&next[name.len()..]);
    let declares = (after.starts_with(':') && !after.starts_with("::"))
        || (after.starts_with('=') && !after.starts_with("=="));
    (!name.is_empty() && declares).then(|| (what, Some("let mut".to_string())))
}

/// A function written with another word than `fn` (`fun f(…)`, `def f(…)`), at the start of `t`.
pub(crate) fn fn_head(t: &str) -> Option<Foreign> {
    let word = ident_prefix(t);
    let Some((what, Use::Function)) = foreign_word(word) else {
        return None;
    };
    let next = spaced(&t[word.len()..])?;
    let name = ident_prefix(next);
    (!name.is_empty() && trim(&next[name.len()..]).starts_with(['(', '<'])).then_some((what, None))
}

/// `await @cmd()` or `not a` at the start of an operand (`word`, followed by `rest`), when no infix call can be
/// meant (`not` as a variable in `not plus x`).
pub(crate) fn at_operand(word: &str, rest: &str) -> Option<Foreign> {
    match foreign_word(word)? {
        (_, Use::Await) => await_form(rest),
        (what, Use::Not) => {
            let next = spaced(rest)?;
            let name = ident_prefix(next);
            let after = &next[name.len()..];
            let infix = spaced(after).is_some_and(|a| {
                logic(ident_prefix(a)).is_none()
                    && a.starts_with(|c: char| {
                        is_ident_start(c) || c.is_ascii_digit() || matches!(c, '"' | '\'' | '(')
                    })
            });
            (!name.is_empty() && !infix).then_some((what, None))
        }
        _ => None,
    }
}

/// The word (`elif`) written after the `}` of an `if` for `else if`.
pub(crate) fn else_if(word: &str) -> Option<Foreign> {
    match foreign_word(word)? {
        (what, Use::ElseIf(new)) => Some((what, Some(new.to_string()))),
        _ => None,
    }
}

/// `and` or `or` read as an infix call in `e`: its place and the diagnostic.
pub(crate) fn in_operand(e: &Expr) -> Option<PErr> {
    match e {
        Expr::Infix(name, _, _, pos) => logic(name).map(|f| report(f, *pos)),
        _ => None,
    }
}

/// The word `and` or `or`.
pub(crate) fn logic(name: &str) -> Option<Foreign> {
    match foreign_word(name)? {
        (what, Use::Operator(new)) => Some((what, Some(new.to_string()))),
        _ => None,
    }
}

/// A type at the start of a text, written with forms of other languages.
struct ForeignType {
    /// The outermost form, when there is one.
    what: Option<&'static str>,
    /// The type as written in Yomi.
    new: String,
    /// How many bytes were read.
    len: usize,
}

/// The nesting of types that [`foreign_type`] reads.
const MAX_FOREIGN_NEST: u32 = 24;

/// The form of the type at the start of `t` (`Int?`, `dict[str, int]`) and how many bytes it takes. `union`: the type
/// may be followed by `| None`.
pub(crate) fn type_form(t: &str, union: bool) -> Option<(Foreign, usize)> {
    let mut read = foreign_type(t, MAX_FOREIGN_NEST)?;
    if union {
        read = foreign_union(t, read, MAX_FOREIGN_NEST)?;
    }
    Some(((read.what?, Some(read.new)), read.len))
}

/// Reads the type at the start of `t` with the forms of other languages. `None` when the way to write it in Yomi is not
/// known.
fn foreign_type(t: &str, nest: u32) -> Option<ForeignType> {
    let nest = nest.checked_sub(1)?;
    let mut read = match t.chars().next()? {
        '[' => foreign_array(t, nest)?,
        '(' => foreign_tuple(t, nest)?,
        _ => foreign_named(t, nest)?,
    };
    if t[read.len..].starts_with('?') {
        read = ForeignType {
            what: Some("nullable_type"),
            new: format!("Option<{}>", read.new),
            len: read.len + 1,
        };
    }
    Some(read)
}

/// `A | None` or `None | A`, where `first` is the type before the `|`. A `first` with no `|` after it is given back.
fn foreign_union(t: &str, first: ForeignType, nest: u32) -> Option<ForeignType> {
    let Some(rest) = trim(&t[first.len..]).strip_prefix('|') else {
        return Some(first);
    };
    let rest = trim(rest);
    let second = foreign_type(rest, nest)?;
    let len = t.len() - rest.len() + second.len;
    if trim(&t[len..]).starts_with('|') {
        return None;
    }
    let new = match (first.new.as_str(), second.new.as_str()) {
        (_, "()") => first.new,
        ("()", _) => second.new,
        _ => return None,
    };
    Some(ForeignType {
        what: Some("union_type"),
        new: format!("Option<{new}>"),
        len,
    })
}

/// `[T]` and `[T; 3]`.
fn foreign_array(t: &str, nest: u32) -> Option<ForeignType> {
    let inner = trim(&t[1..]);
    let item = foreign_type(inner, nest)?;
    let mut rest = trim(&inner[item.len..]);
    if let Some(size) = rest.strip_prefix(';') {
        rest = &size[size.find(']')?..];
    }
    Some(ForeignType {
        what: Some("array_type"),
        new: format!("list<{}>", item.new),
        len: t.len() - rest.strip_prefix(']')?.len(),
    })
}

/// `(A, B)`, or `(A, B) -> R` (a function type).
fn foreign_tuple(t: &str, nest: u32) -> Option<ForeignType> {
    let (items, len) = foreign_types(t, ')', nest)?;
    if trim(&t[len..]).starts_with("->") {
        return foreign_fn(t, &items, len, nest);
    }
    let new = match items.as_slice() {
        // `(A)` is `A`, and `(A,)` is a tuple
        [item] if !t[..len - 1].trim_end().ends_with(',') => item.clone(),
        [item] => format!("({item},)"),
        _ => format!("({})", items.join(", ")),
    };
    Some(ForeignType {
        what: None,
        new,
        len,
    })
}

/// A function type whose parameters are `items` and that is read up to `len`.
fn foreign_fn(t: &str, items: &[String], len: usize, nest: u32) -> Option<ForeignType> {
    let mut new = format!("fn({})", items.join(", "));
    let mut end = len;
    if let Some(ret) = trim(&t[len..]).strip_prefix("->") {
        let ret = trim(ret);
        let read = foreign_type(ret, nest)?;
        if read.new != "()" {
            new.push_str(" -> ");
            new.push_str(&read.new);
        }
        end = t.len() - ret.len() + read.len;
    }
    Some(ForeignType {
        what: Some("function_type"),
        new,
        len: end,
    })
}

/// A type that starts with a name: `Int`, `List<Int>`, `dict[str, int]`, `Fn(i32) -> i32`, `Callable[[int], str]`.
fn foreign_named(t: &str, nest: u32) -> Option<ForeignType> {
    let head = fn_trait_at(t).unwrap_or(0);
    let mut end = head;
    loop {
        let word = ident_prefix(&t[end..]);
        if word == "fn" && end == 0 && t[2..].starts_with('(') {
            let (items, len) = foreign_types(&t[2..], ')', nest)?;
            return Some(ForeignType {
                what: None,
                ..foreign_fn(t, &items, 2 + len, nest)?
            });
        }
        if word.is_empty() || matches!(word, "fn" | "impl" | "dyn") {
            return None;
        }
        end += word.len();
        if !t[end..].starts_with("::") {
            break;
        }
        end += 2;
    }
    let written = &t[head..end];
    let used = foreign_word(written).map(|(_, used)| used);
    let rest = &t[end..];
    if used == Some(Use::FnType) {
        if rest.starts_with('(') {
            let (items, len) = foreign_types(rest, ')', nest)?;
            return foreign_fn(t, &items, end + len, nest);
        }
        // `Callable[[A, B], R]`
        let params = rest.strip_prefix('[')?;
        let (items, len) = foreign_types(params, ']', nest)?;
        let ret = trim(trim(&params[len..]).strip_prefix(',')?);
        let read = foreign_type(ret, nest)?;
        let after = trim(&ret[read.len..]).strip_prefix(']')?;
        let ret = if read.new == "()" {
            String::new()
        } else {
            format!(" -> {}", read.new)
        };
        return Some(ForeignType {
            what: Some("function_type"),
            new: format!("fn({}){ret}", items.join(", ")),
            len: t.len() - after.len(),
        });
    }
    let name = match used {
        Some(Use::Type(new)) if !may_be_declared(written, new) => new,
        _ => written,
    };
    let close = match rest.chars().next() {
        Some('<') => '>',
        Some('[') => ']',
        _ => {
            return Some(ForeignType {
                what: None,
                new: name.to_string(),
                len: end,
            });
        }
    };
    let (items, len) = foreign_types(rest, close, nest)?;
    let what = (close == ']').then_some("bracket_type");
    let new = match (used, items.as_slice()) {
        // `int[]`
        (_, []) => {
            return (close == ']').then(|| ForeignType {
                what: Some("array_type"),
                new: format!("list<{name}>"),
                len: end + len,
            });
        }
        (Some(Use::Tuple), [item]) if close == ']' => format!("({item},)"),
        (Some(Use::Tuple), _) if close == ']' => format!("({})", items.join(", ")),
        // `Union[int, None]`. Another `Union` is one of several types
        (Some(Use::AnyValue), [item, none]) if close == ']' && none == "()" => {
            return Some(ForeignType {
                what: Some("union_type"),
                new: format!("Option<{item}>"),
                len: end + len,
            });
        }
        (Some(Use::AnyValue), _) if close == ']' => return None,
        _ => format!("{name}<{}>", items.join(", ")),
    };
    Some(ForeignType {
        what,
        new,
        len: end + len,
    })
}

/// Whether the module may have a type of its own named `written` (`Unit`, `Map`), so that only `unknown_type`, which knows
/// the types, gives `new`. Nobody names a type `Int`, and types start with a capital letter.
fn may_be_declared(written: &str, new: &str) -> bool {
    written.starts_with(|c: char| c.is_ascii_uppercase())
        && !matches!(new, "int" | "float" | "str" | "bool" | "char")
        && written != "None"
}

/// Reads `A, B` between the bracket at the start of `t` and `close`: the types and how many bytes were read.
fn foreign_types(t: &str, close: char, nest: u32) -> Option<(Vec<String>, usize)> {
    let mut rest = trim(t.get(1..)?);
    let mut items = Vec::new();
    loop {
        if let Some(after) = rest.strip_prefix(close) {
            return Some((items, t.len() - after.len()));
        }
        let read = foreign_union(rest, foreign_type(rest, nest)?, nest)?;
        rest = trim(&rest[read.len..]);
        items.push(read.new);
        match rest.strip_prefix(',') {
            Some(after) => rest = trim(after),
            None if rest.starts_with(close) => {}
            None => return None,
        }
    }
}

/// Where `Fn` starts in a function type of Rust (`Fn(i32)`, `impl Fn(i32)`, `dyn FnMut(i32)`) at the start of `t`.
pub(crate) fn fn_trait_at(t: &str) -> Option<usize> {
    let mut rest = t;
    let word = ident_prefix(rest);
    if matches!(word, "impl" | "dyn") {
        rest = spaced(&rest[word.len()..])?;
    }
    let name = ident_prefix(rest);
    (matches!(name, "Fn" | "FnMut" | "FnOnce") && rest[name.len()..].starts_with('('))
        .then(|| t.len() - rest.len())
}

/// The diagnostic `foreign_syntax`.
#[cold]
pub(crate) fn report(found: Foreign, pos: Pos) -> PErr {
    PErr {
        code: DiagCode::ForeignSyntax,
        args: args(found),
        pos,
    }
}

/// The arguments of `foreign_syntax`.
pub(crate) fn args((what, new): Foreign) -> Vec<(&'static str, DiagArg)> {
    let mut args = vec![("what", DiagArg::Str(what.to_string()))];
    if let Some(new) = new {
        args.push(("new", DiagArg::Str(new)));
    }
    args
}

/// `await` before what cannot be an operand: `await @cmd()`, `await call l()`, `await spawn l()`.
fn await_form(rest: &str) -> Option<Foreign> {
    let next = spaced(rest)?;
    if next.starts_with('@') {
        return Some(("await", Some("@".to_string())));
    }
    let word = ident_prefix(next);
    if !matches!(word, "call" | "spawn") {
        return None;
    }
    // A block has no name to `call`
    let named = spaced(&next[word.len()..])?.starts_with(is_ident_start);
    Some(("await", named.then(|| "call".to_string())))
}

/// Whether `rest`, after the word `await`, is what is waited for: a place (`h`, `self.hs[0]`) or a call (`work()`,
/// `flow::wait(1.0)`). What to write instead depends on its type, so that the compiler reports it.
pub(crate) fn awaits(rest: &str) -> bool {
    if wait_place(rest).is_some() {
        return true;
    }
    let Some(next) = spaced(rest) else {
        return false;
    };
    let word = ident_prefix(next);
    let after = &next[place_end(next)..];
    !word.is_empty()
        && (!is_reserved(word) || matches!(word, "self" | "Self"))
        && (after.starts_with('(') || after.starts_with("::"))
}

/// The place after `join` or `recv` (`rest` starts right after the word), when the two are a wait: `h` or `self.hs[0]`,
/// not followed by an operand (`join dot k` is an infix call on the variable `join`).
pub(crate) fn wait_place(rest: &str) -> Option<&str> {
    let next = spaced(rest)?;
    let word = ident_prefix(next);
    if word.is_empty() || (is_reserved(word) && word != "self") {
        return None;
    }
    let end = place_end(next);
    let after = trim(&next[end..]);
    let ends = after.is_empty()
        || after.starts_with([',', ')', ']', '}', ';', '{', '?', BLOCK_MARK])
        || ["//", "=>", "==", "!=", "&&"]
            .iter()
            .any(|t| after.starts_with(t))
        || matches!(ident_prefix(after), "if" | "else");
    ends.then(|| &next[..end])
}

/// Whether the statement line `t` is `join place` or `recv place`, or `await` of another language.
pub(crate) fn is_wait_line(t: &str) -> bool {
    let word = ident_prefix(t);
    if word == "await" {
        return awaits(&t[word.len()..]);
    }
    matches!(word, "join" | "recv") && wait_place(&t[word.len()..]).is_some()
}

/// Where the names, `.` and indexes at the start of `t` end.
fn place_end(t: &str) -> usize {
    let mut open = 0u32;
    for (i, c) in t.char_indices() {
        match c {
            '[' => open += 1,
            ']' if open > 0 => open -= 1,
            _ if open > 0 || c == '.' || is_ident_continue(c) => {}
            _ => return i,
        }
    }
    t.len()
}

fn trim(t: &str) -> &str {
    t.trim_start_matches([' ', '\t'])
}

/// `t` after its leading spaces, when it has some.
fn spaced(t: &str) -> Option<&str> {
    let after = trim(t);
    (after.len() < t.len()).then_some(after)
}

fn ident_prefix(t: &str) -> &str {
    if !t.starts_with(is_ident_start) {
        return "";
    }
    let end = t.find(|c: char| !is_ident_continue(c)).unwrap_or(t.len());
    &t[..end]
}
