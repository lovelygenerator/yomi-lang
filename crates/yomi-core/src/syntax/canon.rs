//! The standard form of expressions (section 15.13 of `spec/language/15-format.md`): one string decided by the syntax
//! tree alone. It is the input of the position hash, so a change of its rules also changes the format version.

use crate::prelude::*;

use super::ast::{
    BinOp, BlockArg, CondTerm, Expr, IfCond, IfExpr, Pattern, Sep, Stmt, StrPart, Turbofish,
    TyName, TypeArgs, TypeParamAst, UnOp, ValueBlock,
};

/// Binding strength. A larger value binds tighter.
const LAMBDA: u8 = 0;
/// Ranges (`a..b`) bind more loosely than every binary operator and do not chain.
const RANGE: u8 = 0;
const INFIX: u8 = 5;
const UNARY: u8 = 12;
const POSTFIX: u8 = 13;
const ATOM: u8 = 14;

fn binary_level(op: BinOp) -> u8 {
    match op {
        BinOp::Or => 1,
        BinOp::And => 2,
        BinOp::Eq | BinOp::Ne => 3,
        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 4,
        BinOp::BitOr => 6,
        BinOp::BitXor => 7,
        BinOp::BitAnd => 8,
        BinOp::Shl | BinOp::Shr => 9,
        BinOp::Add | BinOp::Sub => 10,
        BinOp::Mul | BinOp::Div | BinOp::Rem => 11,
    }
}

/// `==` `!=` and the order comparisons do not chain.
fn non_associative(op: BinOp) -> bool {
    matches!(
        op,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
    )
}

fn binary_text(op: BinOp) -> &'static str {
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

fn level(e: &Expr) -> u8 {
    match e {
        Expr::Binary(op, ..) => binary_level(*op),
        Expr::Range(..) | Expr::OpenRange(..) => RANGE,
        Expr::Infix(..) => INFIX,
        Expr::Unary(..) => UNARY,
        Expr::Lambda(_)
        | Expr::Method(_, _, _, _, Sep::Prefix)
        | Expr::Field(_, _, _, Sep::Prefix) => LAMBDA,
        Expr::Index(..)
        | Expr::Try(..)
        | Expr::Field(..)
        | Expr::Method(..)
        | Expr::Call(..)
        | Expr::CallValue(..)
        | Expr::QueryCall(..) => POSTFIX,
        Expr::Turbofish(t) => level(&t.expr),
        _ => ATOM,
    }
}

/// The standard form of an expression.
pub(crate) fn expr(e: &Expr) -> String {
    let mut out = String::new();
    write_expr(e, &mut out);
    out
}

/// The standard form of an expression in the head of `if`, `while`, `match` and `for` (where `{` opens the block): a struct
/// literal that is not inside brackets is enclosed in `( )`. Used by the formatter only (not by the position hash).
#[cfg(feature = "fmt")]
pub(crate) fn header(e: &Expr) -> String {
    let mut out = String::new();
    write_header(e, true, &mut out);
    out
}

/// `tail`: the expression ends the head, so a one-line block argument at its end is followed by the `{` of the body
/// and needs no `( )`.
fn write_header(e: &Expr, tail: bool, out: &mut String) {
    let child = |x: &Expr, needs: bool, tail: bool, out: &mut String| {
        if needs {
            write_child(x, true, out);
        } else {
            write_header(x, tail, out);
        }
    };
    match e {
        Expr::StructLit(..) => write_child(e, true, out),
        _ if has_block_arg(e) && tail && one_line_block_call(e) => write_expr(e, out),
        _ if has_block_arg(e) => write_child(e, true, out),
        Expr::Range(l, r, inclusive, _) => {
            child(l, level(l) == RANGE, false, out);
            out.push_str(if *inclusive { "..=" } else { ".." });
            child(r, level(r) == RANGE, tail, out);
        }
        Expr::Binary(op, l, r, _) => {
            let me = binary_level(*op);
            child(
                l,
                level(l) < me || (non_associative(*op) && level(l) == me),
                false,
                out,
            );
            out.push(' ');
            out.push_str(binary_text(*op));
            out.push(' ');
            child(r, level(r) <= me, tail, out);
        }
        Expr::Infix(name, l, r, _) => {
            child(l, level(l) < INFIX, false, out);
            out.push(' ');
            out.push_str(name);
            out.push(' ');
            child(r, level(r) <= INFIX, tail, out);
        }
        Expr::Unary(op, x, _) => {
            out.push(match op {
                UnOp::Neg => '-',
                UnOp::Not | UnOp::BitNot => '!',
                UnOp::Pos => '+',
            });
            child(x, level(x) < UNARY, tail, out);
        }
        Expr::Method(_, _, _, _, Sep::Prefix) | Expr::Field(_, _, _, Sep::Prefix) => {
            write_expr(e, out)
        }
        Expr::Index(t, _, _)
        | Expr::Try(t, _)
        | Expr::Field(t, _, _, _)
        | Expr::Method(t, _, _, _, _)
            if matches!(**t, Expr::StructLit(..)) || level(t) >= POSTFIX =>
        {
            // Write the base in head form, then the rest as usual
            let mut base = String::new();
            write_expr(t, &mut base);
            let mut whole = String::new();
            write_expr(e, &mut whole);
            let rest = whole[base.len()..].to_string();
            write_header(t, false, out);
            out.push_str(&rest);
        }
        _ => write_expr(e, out),
    }
}

/// `call label(args)`, with the head of its block (` {` or ` { a, b =>`) when it has one. The stable ID is not part of
/// the standard form ([`label_call_written`] writes it).
pub(crate) fn label_call(c: &crate::syntax::ast::LabelCall) -> String {
    label_call_written(c, "")
}

/// [`label_call`] with `after` (a `?` and the stable ID, as written) right after the `)`.
pub(crate) fn label_call_written(c: &crate::syntax::ast::LabelCall, after: &str) -> String {
    if c.is_inline_spawn() {
        return "spawn {".to_string();
    }
    let kw = if c.spawn { "spawn" } else { "call" };
    let mut out = format!("{kw} {}({}){after}", c.target.written(), args(&c.args));
    if let Some(b) = &c.block {
        out.push_str(" {");
        if !b.params.is_empty() {
            let names: Vec<&str> = b.params.iter().map(|(n, _)| n.as_str()).collect();
            out.push_str(&format!(" {} =>", names.join(", ")));
        }
    }
    out
}

/// The standard forms of arguments, joined with `, `.
pub(crate) fn args(args: &[Expr]) -> String {
    let mut out = String::new();
    write_list(args, &mut out);
    out
}

/// The standard form of the body of a text line or option: the characters as written, with the expressions inside `${ }`
/// in the standard form.
pub(crate) fn body(parts: &[StrPart]) -> String {
    let mut out = String::new();
    write_parts(parts, &mut out);
    out
}

/// The standard form of the arguments of a call: `(a, b)`, then a block argument after a space.
#[cfg(feature = "fmt")]
pub(crate) fn call_args(args: &[Expr]) -> String {
    let mut out = String::new();
    write_call_args(args, &mut out);
    out
}

/// The arguments of a call: `(a, b)`, then a block argument after a space. A call written without `( )` (`f { … }`) keeps
/// that form.
fn write_call_args(items: &[Expr], out: &mut String) {
    let (block, rest) = match items.split_last() {
        Some((Expr::Block(b), rest)) => (Some(b), rest),
        _ => (None, items),
    };
    if !(rest.is_empty() && block.is_some_and(|b| b.bare)) {
        out.push('(');
        write_list(rest, out);
        out.push(')');
    }
    if let Some(b) = block {
        out.push(' ');
        write_block_arg(b, out);
    }
}

/// A block argument on one line: `{ x, y => item; item }`. Statements other than `let` are written as `…`.
fn write_block_arg(b: &BlockArg, out: &mut String) {
    if b.params.is_empty() && b.body.is_empty() {
        out.push_str("{}");
        return;
    }
    out.push_str("{ ");
    if !b.params.is_empty() {
        let names: Vec<&str> = b.params.iter().map(|(n, _)| n.as_str()).collect();
        out.push_str(&names.join(", "));
        out.push_str(" => ");
    }
    for (i, st) in b.body.iter().enumerate() {
        if i > 0 {
            out.push_str("; ");
        }
        match st {
            Stmt::Collect(e, spread) => {
                if *spread {
                    out.push_str("..");
                }
                write_expr(e, out)
            }
            Stmt::Let {
                name: n,
                mutable,
                ty,
                init,
                ..
            } => {
                out.push_str("let ");
                out.push_str(&let_name(n, *mutable));
                if let Some(t) = ty {
                    out.push_str(": ");
                    write_ty(t, out);
                }
                out.push_str(" = ");
                write_expr(init, out);
            }
            _ => out.push('…'),
        }
    }
    out.push_str(" }");
}

/// Whether the expression is a call whose last argument is a block argument (enclosed in `( )` in the head of `if` and
/// the like).
pub(crate) fn has_block_arg(e: &Expr) -> bool {
    let args = match e {
        Expr::Call(_, a, ..)
        | Expr::Method(_, _, a, _, _)
        | Expr::CallValue(_, a, _)
        | Expr::QueryCall(_, _, a, ..) => a,
        _ => return false,
    };
    matches!(args.last(), Some(Expr::Block(_)))
}

/// Whether the block argument that ends the call `e` keeps its one-line form (15.8): with parameters, `let`s and a value;
/// without them, at most one expression.
fn one_line_block_call(e: &Expr) -> bool {
    let (Expr::Call(_, a, ..)
    | Expr::Method(_, _, a, _, _)
    | Expr::CallValue(_, a, _)
    | Expr::QueryCall(_, _, a, ..)) = e
    else {
        return false;
    };
    let Some(Expr::Block(b)) = a.last() else {
        return false;
    };
    let simple = b
        .body
        .iter()
        .all(|st| matches!(st, Stmt::Let { .. } | Stmt::Collect(..)));
    if b.params.is_empty() {
        b.body.len() <= 1 && simple
    } else {
        simple && matches!(b.body.last(), Some(Stmt::Collect(_, false)))
    }
}

fn write_list(items: &[Expr], out: &mut String) {
    for (i, a) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        write_expr(a, out);
    }
}

/// Whether the written form of a string is a raw string (the written form of a `"…"` literal has no bare `"`).
pub(crate) fn is_raw_written(written: &str) -> bool {
    written
        .strip_prefix('r')
        .is_some_and(|r| r.trim_start_matches('#').starts_with('"'))
}

fn write_parts(parts: &[StrPart], out: &mut String) {
    for p in parts {
        match p {
            StrPart::Text(_, written, ..) => out.push_str(written),
            StrPart::Interp(e, ..) => {
                out.push_str("${");
                write_expr(e, out);
                out.push('}');
            }
        }
    }
}

/// Writes `e`, enclosed in `( )` when `needs` says so.
fn write_child(e: &Expr, needs: bool, out: &mut String) {
    if needs {
        out.push('(');
        write_expr(e, out);
        out.push(')');
    } else {
        write_expr(e, out);
    }
}

/// The standard form of a type name.
/// Type parameters in the standard form (`<T: Ord + Key, U>`; empty if there are none).
/// The `i`-th constraint of a type parameter as written, with its `<…>`.
fn constraint_text(p: &TypeParamAst, i: usize, name: &str) -> String {
    let mut args: Vec<String> = Vec::new();
    if let Some(o) = p.op_args.iter().find(|o| o.index == i) {
        args.extend(o.rhs.iter().map(ty));
        args.extend(o.output.iter().map(|t| format!("Output = {}", ty(t))));
    }
    if let Some((_, ts)) = p.trait_args.iter().find(|(j, _)| *j == i) {
        args.extend(ts.iter().map(ty));
    }
    if args.is_empty() {
        name.to_string()
    } else {
        format!("{name}<{}>", args.join(", "))
    }
}

/// The constraints of a type parameter in the standard form (`Ord + Key`; empty if there are none).
pub(crate) fn bounds(p: &TypeParamAst) -> String {
    let cs: Vec<String> = p
        .constraints
        .iter()
        .enumerate()
        .map(|(i, (c, _))| constraint_text(p, i, c.name()))
        .collect();
    cs.join(" + ")
}

pub(crate) fn type_params(tps: &[TypeParamAst]) -> String {
    if tps.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = tps
        .iter()
        .map(|p| {
            let head = if p.constraints.is_empty() {
                p.name.clone()
            } else {
                format!("{}: {}", p.name, bounds(p))
            };
            match &p.default {
                Some(d) => format!("{head} = {}", ty(d)),
                None => head,
            }
        })
        .collect();
    format!("<{}>", parts.join(", "))
}

pub(crate) fn ty(t: &TyName) -> String {
    let mut out = String::new();
    write_ty(t, &mut out);
    out
}

fn write_ty(t: &TyName, out: &mut String) {
    // A type copied from another module, as written there
    if t.name.starts_with('\u{1}')
        && let [a] = t.args.as_slice()
    {
        write_ty(a, out);
        return;
    }
    // `Item = int` among the arguments of a trait
    if let Some(name) = t.name.strip_prefix('=')
        && let [a] = t.args.as_slice()
    {
        out.push_str(name);
        out.push_str(" = ");
        write_ty(a, out);
        return;
    }
    // `Self::Item` in an `impl` (the type it is for, and the trait)
    if let Some(name) = t.name.strip_prefix("::") {
        match t.args.as_slice() {
            // `<T as Trait>::Item`
            [target, tr] => {
                out.push('<');
                write_ty(target, out);
                out.push_str(" as ");
                write_ty(tr, out);
                out.push_str(">::");
            }
            // `<T as Trait>::Item::X`
            [inner] if inner.name.starts_with("::") && inner.args.len() == 2 => {
                write_ty(inner, out);
                out.push_str("::");
            }
            _ => out.push_str("Self::"),
        }
        out.push_str(name);
        return;
    }
    if t.name.is_empty() {
        out.push('(');
        for (i, a) in t.args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_ty(a, out);
        }
        if t.args.len() == 1 {
            out.push(',');
        }
        out.push(')');
        return;
    }
    if t.name == crate::syntax::expr::MUT_REF_TYPE
        && let [inner] = t.args.as_slice()
    {
        out.push_str("&mut ");
        write_ty(inner, out);
        return;
    }
    if t.name == "fn" || t.name == "label" {
        out.push_str(&t.name);
        out.push('(');
        let (ret, params) = t.args.split_last().expect("関数の型は戻り値の型を持つ");
        for (i, p) in params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_ty(p, out);
        }
        out.push(')');
        if !ret.is_unit() {
            out.push_str(" -> ");
            write_ty(ret, out);
        }
        return;
    }
    if t.name == "dyn"
        && let [inner] = t.args.as_slice()
    {
        out.push_str("dyn ");
        write_ty(inner, out);
        return;
    }
    if (t.name == "impl" || t.name.starts_with("impl ")) && !t.args.is_empty() {
        out.push_str("impl ");
        for (i, a) in t.args.iter().enumerate() {
            if i > 0 {
                out.push_str(" + ");
            }
            write_ty(a, out);
        }
        return;
    }
    out.push_str(&t.name);
    if !t.args.is_empty() {
        out.push('<');
        for (i, a) in t.args.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_ty(a, out);
        }
        out.push('>');
    }
}

/// `::<A, B>` (`_` for a type argument not written).
fn type_args_text(a: &TypeArgs) -> String {
    let parts: Vec<String> = a
        .args
        .iter()
        .map(|t| t.as_ref().map_or_else(|| "_".to_string(), ty))
        .collect();
    format!("::<{}>", parts.join(", "))
}

/// A call or path with `::<…>`: the expression without them, with each put after its word.
fn write_turbofish(t: &Turbofish, out: &mut String) {
    let mut s = String::new();
    write_expr(&t.expr, &mut s);
    if let Some(a) = &t.fn_args {
        let end = match &t.expr {
            Expr::Call(n, ..) => name(n).len(),
            Expr::QueryCall(package, n, ..) => package.len() + 2 + n.len(),
            Expr::Method(target, n, _, _, sep) => {
                let mut base = String::new();
                write_child(target, level(target) < POSTFIX, &mut base);
                base.len() + sep.as_str().len() + n.len()
            }
            _ => s.len(),
        };
        s.insert_str(end, &type_args_text(a));
    }
    if let Some((word, a)) = &t.ty_args {
        let word_end = |s: &str, from: usize| {
            s[from..]
                .find(|c: char| !(c == '_' || c == '#' || c.is_alphanumeric()))
                .map_or(s.len(), |n| from + n)
        };
        let mut end = word_end(&s, 0);
        for _ in 0..*word {
            if !s[end..].starts_with("::") {
                break;
            }
            end = word_end(&s, end + 2);
        }
        s.insert_str(end, &type_args_text(a));
    }
    out.push_str(&s);
}

fn write_expr(e: &Expr, out: &mut String) {
    match e {
        Expr::Turbofish(t) => write_turbofish(t, out),
        Expr::Int(n, _, t) => out.push_str(t.0.as_deref().unwrap_or(&n.to_string())),
        Expr::Fixed(_, _, t) => out.push_str(t.0.as_deref().unwrap_or_default()),
        Expr::Float(x, _, _, t) => match &t.0 {
            Some(text) => out.push_str(text),
            None => out.push_str(&crate::value::float_text(*x)),
        },
        Expr::Bool(b, _) => out.push_str(if *b { "true" } else { "false" }),
        Expr::Char(c, _) => out.push_str(&crate::value::quoted_char(*c)),
        // A raw string (`r#"…"#`) keeps its delimiters in its written form
        Expr::Str(parts, _) => match parts.as_slice() {
            [StrPart::Text(_, written, _)] if is_raw_written(written) => out.push_str(written),
            _ => {
                out.push('"');
                write_parts(parts, out);
                out.push('"');
            }
        },
        Expr::Name(n, _) => out.push_str(&name(n)),
        Expr::Qualified(m, n, _) => {
            out.push_str(m);
            out.push_str("::");
            out.push_str(n);
        }
        Expr::List(items, _) => {
            out.push('[');
            write_list(items, out);
            out.push(']');
        }
        Expr::Tuple(items, _) => {
            out.push('(');
            write_list(items, out);
            if items.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        Expr::Map(entries, _) => {
            if entries.is_empty() {
                out.push_str("map {}");
                return;
            }
            out.push_str("map { ");
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_expr(k, out);
                out.push_str(": ");
                write_expr(v, out);
            }
            out.push_str(" }");
        }
        Expr::Some(x, _) => {
            out.push_str("Some(");
            write_expr(x, out);
            out.push(')');
        }
        Expr::None(_) => out.push_str("None"),
        Expr::Index(target, index, _) => {
            write_child(target, level(target) < POSTFIX, out);
            out.push('[');
            write_expr(index, out);
            out.push(']');
        }
        Expr::Try(target, _) => {
            write_child(target, level(target) < POSTFIX, out);
            out.push('?');
        }
        Expr::Method(target, name, _, _, Sep::Prefix)
        | Expr::Field(target, name, _, Sep::Prefix) => {
            out.push_str(name);
            out.push(' ');
            write_expr(target, out);
        }
        Expr::Field(target, name, _, sep) => {
            write_child(target, level(target) < POSTFIX, out);
            out.push_str(sep.as_str());
            out.push_str(name);
        }
        Expr::Method(target, name, a, _, sep) => {
            write_child(target, level(target) < POSTFIX, out);
            out.push_str(sep.as_str());
            out.push_str(name);
            write_call_args(a, out);
        }
        Expr::StructLit(ty, fields, base, _) => {
            out.push_str(&ty.written());
            if fields.is_empty() && base.is_none() {
                out.push_str(" {}");
                return;
            }
            out.push_str(" { ");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                if f.short {
                    out.push_str(&name(&f.name));
                    continue;
                }
                out.push_str(&f.name);
                out.push_str(": ");
                write_expr(&f.value, out);
            }
            if let Some(b) = base {
                if !fields.is_empty() {
                    out.push_str(", ");
                }
                out.push_str("..");
                write_expr(b, out);
            }
            out.push_str(" }");
        }
        Expr::Unary(op, x, _) => {
            out.push(match op {
                UnOp::Neg => '-',
                UnOp::Not | UnOp::BitNot => '!',
                UnOp::Pos => '+',
            });
            write_child(x, level(x) < UNARY, out);
        }
        Expr::Range(l, r, inclusive, _) => {
            write_child(l, level(l) == RANGE, out);
            out.push_str(if *inclusive { "..=" } else { ".." });
            write_child(r, level(r) == RANGE, out);
        }
        Expr::OpenRange(l, r, inclusive, _) => {
            if let Some(l) = l {
                write_child(l, level(l) == RANGE, out);
            }
            out.push_str(if *inclusive { "..=" } else { ".." });
            if let Some(r) = r {
                write_child(r, level(r) == RANGE, out);
            }
        }
        Expr::Binary(op, l, r, _) => {
            let me = binary_level(*op);
            let left_needs = level(l) < me || (non_associative(*op) && level(l) == me);
            write_child(l, left_needs, out);
            out.push(' ');
            out.push_str(binary_text(*op));
            out.push(' ');
            write_child(r, level(r) <= me, out);
        }
        Expr::Infix(name, l, r, _) => {
            write_child(l, level(l) < INFIX, out);
            out.push(' ');
            out.push_str(name);
            out.push(' ');
            write_child(r, level(r) <= INFIX, out);
        }
        Expr::Call(n, a, ..) => {
            out.push_str(&name(n));
            write_call_args(a, out);
        }
        Expr::CallValue(target, a, _) => {
            // `f(…)`, `m.f(…)` and `x.f(…)` would be read as other calls
            let named = matches!(
                **target,
                Expr::Name(..) | Expr::Qualified(..) | Expr::Field(..)
            );
            write_child(target, named || level(target) < POSTFIX, out);
            write_call_args(a, out);
        }
        Expr::QueryCall(package, name, a, ..) => {
            out.push_str(package);
            out.push_str("::");
            out.push_str(name);
            write_call_args(a, out);
        }
        Expr::LabelCall(c) => out.push_str(&label_call(c)),
        Expr::Command(c) | Expr::MisplacedCommand(c) => {
            out.push('@');
            out.push_str(&name(&c.name));
            write_call_args(&c.args, out);
            if c.question {
                out.push('?');
            }
        }
        Expr::Named(name, x, _) => {
            out.push_str(name);
            out.push_str(": ");
            write_expr(x, out);
        }
        Expr::MutRef(x, _) => {
            out.push_str("&mut ");
            write_expr(x, out);
        }
        Expr::Ref(x, _) => {
            out.push('&');
            write_expr(x, out);
        }
        Expr::Default(..) | Expr::DefaultLiteral(..) | Expr::Compiled(..) => {}
        Expr::Lambda(l) => {
            out.push('|');
            for (i, p) in l.params.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                match &p.pat {
                    Some(pat) => write_pattern(pat, out),
                    None => out.push_str(&let_name(&p.name, p.mutable)),
                }
                if let Some(t) = &p.ty {
                    out.push_str(": ");
                    write_ty(t, out);
                }
            }
            out.push_str("| ");
            if let Some(t) = &l.ret {
                out.push_str("-> ");
                write_ty(t, out);
                out.push(' ');
            }
            write_expr(l.written_body(), out);
        }
        Expr::If(i) => write_if(i, out),
        Expr::Block(b) => write_block_arg(b, out),
        Expr::Loop(l) => {
            if let Some(label) = &l.label {
                out.push('\'');
                out.push_str(&label.0);
                out.push_str(": ");
            }
            out.push_str(if l.body.is_empty() {
                "loop {}"
            } else {
                "loop { … }"
            });
        }
        Expr::Match(m) => {
            out.push_str("match ");
            write_header(&m.scrutinee, true, out);
            if m.arms.is_empty() {
                out.push_str(" {}");
                return;
            }
            out.push_str(" { ");
            for (i, a) in m.arms.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_pattern(&a.pattern, out);
                if let Some(g) = &a.guard {
                    out.push_str(" if ");
                    write_expr(g, out);
                }
                out.push_str(" => ");
                match (&a.body.stmts[..], &a.body.value) {
                    ([], Some(v)) => write_expr(v, out),
                    ([st], None) => write_exit(st, out),
                    _ => write_block(&a.body, out),
                }
            }
            out.push_str(" }");
        }
    }
}

fn write_if(i: &IfExpr, out: &mut String) {
    out.push_str("if ");
    write_cond(&i.cond, false, out);
    out.push(' ');
    write_block(&i.then, out);
    out.push_str(" else ");
    match (&i.otherwise.stmts[..], &i.otherwise.value) {
        ([], Some(Expr::If(inner))) => write_if(inner, out),
        _ => write_block(&i.otherwise, out),
    }
}

/// The standard form of a value block on one line.
#[cfg(feature = "fmt")]
pub(crate) fn block(b: &ValueBlock) -> String {
    let mut out = String::new();
    write_block(b, &mut out);
    out
}

/// The condition of an `if` (`cond` or `let pattern = expr`) as the formatter writes it: the standard form, with the
/// stable IDs of the `call`s.
#[cfg(feature = "fmt")]
pub(crate) fn if_cond(c: &IfCond) -> String {
    let mut out = String::new();
    write_cond(c, true, &mut out);
    out
}

/// The subject of a `match` as the formatter writes it: [`header`], with the stable ID of a `call`.
#[cfg(feature = "fmt")]
pub(crate) fn subject(e: &Expr) -> String {
    let mut out = String::new();
    write_subject(e, true, &mut out);
    out
}

/// `ids`: write the stable IDs of the `call`s (they are not part of the standard form).
fn write_cond(c: &IfCond, ids: bool, out: &mut String) {
    match c {
        IfCond::Expr(e) => write_subject(e, ids, out),
        IfCond::Let(p, e) => write_let_term(p, e, ids, out),
        IfCond::Chain(terms) => write_terms(terms, ids, out),
    }
}

fn write_terms(terms: &[CondTerm], ids: bool, out: &mut String) {
    for (i, t) in terms.iter().enumerate() {
        if i > 0 {
            out.push_str(" && ");
        }
        match t {
            CondTerm::Bool(e) => write_term_expr(e, ids, out),
            CondTerm::Let(p, e) => write_let_term(p, e, ids, out),
        }
    }
}

fn write_let_term(p: &Pattern, e: &Expr, ids: bool, out: &mut String) {
    out.push_str("let ");
    write_pattern(p, out);
    out.push_str(" = ");
    write_term_expr(e, ids, out);
}

/// A term of a condition: `&&` and `||` at its top are put in parentheses (they would end the term).
fn write_term_expr(e: &Expr, ids: bool, out: &mut String) {
    if matches!(e, Expr::Binary(BinOp::And | BinOp::Or, ..)) {
        out.push('(');
        write_header(e, true, out);
        out.push(')');
    } else {
        write_subject(e, ids, out);
    }
}

/// A whole subject of a head. A `call` is only written as a whole subject, so its stable ID is written here.
fn write_subject(e: &Expr, ids: bool, out: &mut String) {
    match e {
        Expr::LabelCall(c) if ids && c.id.is_some() => {
            let id = c.id.as_ref().map_or("", |i| i.id.as_str());
            out.push_str(&label_call_written(c, &format!(" #{id}")));
        }
        _ => write_header(e, true, out),
    }
}

/// A name bound by `let` or a parameter, with `mut` when it is written.
#[inline(never)]
pub(crate) fn let_name(n: &str, mutable: Option<crate::syntax::ast::Pos>) -> String {
    match mutable {
        Some(_) => format!("mut {}", name(n)),
        None => name(n).into_owned(),
    }
}

/// A statement that leaves (`return x`, `break 'a`, `jump next`).
pub(crate) fn write_exit(st: &Stmt, out: &mut String) {
    let (word, label, value) = exit_parts(st);
    out.push_str(word);
    if let Some(l) = label {
        out.push(' ');
        out.push_str(&l);
    }
    if let Some(v) = value {
        out.push(' ');
        write_expr(v, out);
    }
}

/// The parts of a statement that leaves: its word, the label after it as written, and its value.
pub(crate) fn exit_parts(st: &Stmt) -> (&'static str, Option<String>, Option<&Expr>) {
    let loop_label =
        |l: &Option<Box<crate::syntax::ast::LoopLabel>>| l.as_ref().map(|l| format!("'{}", l.0));
    match st {
        Stmt::Return { value, .. } => ("return", None, value.as_ref()),
        Stmt::Break(_, label, value) => ("break", loop_label(label), value.as_deref()),
        Stmt::Continue(_, label) => ("continue", loop_label(label), None),
        Stmt::Jump { target, .. } => ("jump", Some(target.written()), None),
        _ => ("end", None, None),
    }
}

/// A value block on one line (only `let` statements can be written there, and one that leaves at the end).
fn write_block(b: &ValueBlock, out: &mut String) {
    out.push_str("{ ");
    for st in &b.stmts {
        if let Stmt::Let {
            name: n,
            mutable,
            ty,
            init,
            ..
        } = st
        {
            out.push_str("let ");
            out.push_str(&let_name(n, *mutable));
            if let Some(t) = ty {
                out.push_str(": ");
                write_ty(t, out);
            }
            out.push_str(" = ");
            write_expr(init, out);
            out.push_str("; ");
        } else if b.value.is_some() || !st.leaves() {
            out.push_str("…; ");
        }
    }
    match (&b.value, b.stmts.last()) {
        (Some(v), _) => write_expr(v, out),
        (None, Some(st)) => write_exit(st, out),
        (None, None) => {}
    }
    out.push_str(" }");
}

/// The standard form of a pattern (section 15.4 of `spec/language/15-format.md`).
pub(crate) fn pattern(p: &Pattern) -> String {
    let mut out = String::new();
    write_pattern(p, &mut out);
    out
}

fn write_pattern(p: &Pattern, out: &mut String) {
    match p {
        Pattern::Wild(_) | Pattern::Error(_) => out.push('_'),
        Pattern::Rest(_) => out.push_str(".."),
        Pattern::Mut(inner, _) => {
            out.push_str("mut ");
            write_pattern(inner, out);
        }
        Pattern::At(n, inner, _) => {
            out.push_str(&name(n));
            out.push_str(" @ ");
            // `x @ (1 | 2)`: without the parentheses, `|` would take `x @ 1` as its first alternative
            let grouped = matches!(**inner, Pattern::Or(..));
            if grouped {
                out.push('(');
            }
            write_pattern(inner, out);
            if grouped {
                out.push(')');
            }
        }
        Pattern::List(elems, _) => {
            out.push('[');
            for (i, e) in elems.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_pattern(e, out);
            }
            out.push(']');
        }
        Pattern::IntRange(a, b, inclusive, _) => {
            if let Some(a) = a {
                write_pattern(a, out);
            }
            out.push_str(if *inclusive { "..=" } else { ".." });
            if let Some(b) = b {
                write_pattern(b, out);
            }
        }
        Pattern::Int(n, _, t) => match &t.0 {
            Some(text) if *n < 0 => {
                out.push('-');
                out.push_str(text);
            }
            Some(text) => out.push_str(text),
            None => out.push_str(&n.to_string()),
        },
        Pattern::Str(_, _, raw) if raw.0.is_some() => {
            out.push_str(raw.0.as_deref().unwrap_or_default())
        }
        Pattern::Str(t, ..) => {
            out.push('"');
            for c in t.chars() {
                crate::value::push_escaped(out, c);
            }
            out.push('"');
        }
        Pattern::Bool(b, _) => out.push_str(if *b { "true" } else { "false" }),
        Pattern::Char(c, _) => out.push_str(&crate::value::quoted_char(*c)),
        Pattern::None(_) => out.push_str("None"),
        Pattern::Some(inner, _) => {
            out.push_str("Some(");
            write_pattern(inner, out);
            out.push(')');
        }
        Pattern::Name(n, _) | Pattern::Bind(n, _) => out.push_str(&name(n)),
        Pattern::Type { name, ty: t, .. } => {
            out.push_str(name.as_deref().unwrap_or("_"));
            out.push_str(": ");
            write_ty(t, out);
        }
        Pattern::Path { head, name, .. } => {
            out.push_str(&head.0);
            out.push_str("::");
            out.push_str(name);
        }
        Pattern::Variant {
            head, name, args, ..
        } => {
            if let Some((h, _)) = head {
                out.push_str(h);
                out.push_str("::");
            }
            out.push_str(name);
            out.push('(');
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_pattern(a, out);
            }
            out.push(')');
        }
        Pattern::Struct { ty, fields, .. } => {
            if let Some(t) = ty {
                out.push_str(&t.written());
                out.push(' ');
            }
            if fields.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{ ");
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                match &f.pattern {
                    Pattern::Bind(n, _) if *n == f.field => out.push_str(&name(n)),
                    Pattern::Mut(inner, _) if matches!(&**inner, Pattern::Bind(n, _) if *n == f.field) =>
                    {
                        out.push_str("mut ");
                        out.push_str(&name(&f.field));
                    }
                    Pattern::Bind(n, _) => {
                        out.push_str(&f.field);
                        out.push_str(" as ");
                        out.push_str(&name(n));
                    }
                    other => {
                        out.push_str(&f.field);
                        out.push_str(": ");
                        write_pattern(other, out);
                    }
                }
            }
            out.push_str(" }");
        }
        Pattern::Tuple(elems, _) => {
            out.push('(');
            for (i, e) in elems.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_pattern(e, out);
            }
            if elems.len() == 1 {
                out.push(',');
            }
            out.push(')');
        }
        Pattern::Or(alts, _) => {
            for (i, a) in alts.iter().enumerate() {
                if i > 0 {
                    out.push_str(" | ");
                }
                write_pattern(a, out);
            }
        }
    }
}

/// A name as written in source: a reserved word is written as a raw identifier (`r#jump`).
pub(crate) fn name(n: &str) -> alloc::borrow::Cow<'_, str> {
    if super::keywords::is_reserved(n) && n != "self" && n != "Self" {
        format!("r#{n}").into()
    } else {
        n.into()
    }
}
