//! The standard form of expressions (section 3.9 of `spec/language/03-statements/`): one string decided by the syntax
//! tree alone. It is the input of the position hash, so a change of its rules also changes the format version.

use super::ast::{
    BinOp, BlockArg, CondTerm, Expr, IfCond, IfExpr, Pattern, Stmt, StrPart, TyName, TypeParamAst,
    UnOp, ValueBlock,
};

/// Binding strength. A larger value binds tighter.
const LAMBDA: u8 = 0;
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
        Expr::Infix(..) => INFIX,
        Expr::Unary(..) => UNARY,
        Expr::Lambda(_) => LAMBDA,
        Expr::Index(..)
        | Expr::Try(..)
        | Expr::Field(..)
        | Expr::Method(..)
        | Expr::Call(..)
        | Expr::CallValue(..)
        | Expr::QueryCall(..) => POSTFIX,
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

/// `call label(args)`, with the head of its block (` {` or ` { a, b =>`) when it has one.
pub(crate) fn label_call(c: &crate::syntax::ast::LabelCall) -> String {
    let mut out = format!("call {}({})", c.target.written(), args(&c.args));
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
pub(crate) fn call_args(args: &[Expr]) -> String {
    let mut out = String::new();
    write_call_args(args, &mut out);
    out
}

/// The arguments of a call: `(a, b)`, then a block argument after a space.
fn write_call_args(items: &[Expr], out: &mut String) {
    let (block, rest) = match items.split_last() {
        Some((Expr::Block(b), rest)) => (Some(b), rest),
        _ => (None, items),
    };
    out.push('(');
    write_list(rest, out);
    out.push(')');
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
            Stmt::Let { name, ty, init, .. } => {
                out.push_str("let ");
                out.push_str(name);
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
        Expr::Call(_, a, _)
        | Expr::Method(_, _, a, _, _)
        | Expr::CallValue(_, a, _)
        | Expr::QueryCall(_, _, a, ..) => a,
        _ => return false,
    };
    matches!(args.last(), Some(Expr::Block(_)))
}

/// Whether the block argument that ends the call `e` keeps its one-line form (8.5c): with parameters, `let`s and a value;
/// without them, at most one expression.
fn one_line_block_call(e: &Expr) -> bool {
    let (Expr::Call(_, a, _)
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
pub(crate) fn type_params(tps: &[TypeParamAst]) -> String {
    if tps.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = tps
        .iter()
        .map(|p| {
            let cs: Vec<&str> = p.constraints.iter().map(|(c, _)| c.name()).collect();
            if cs.is_empty() {
                p.name.clone()
            } else {
                format!("{}: {}", p.name, cs.join(" + "))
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
    if t.name == "fn" {
        out.push_str("fn(");
        let (ret, params) = t.args.split_last().expect("関数の型は戻り値の型を持つ");
        for (i, p) in params.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            write_ty(p, out);
        }
        out.push_str(") -> ");
        write_ty(ret, out);
        return;
    }
    if t.name == "dyn"
        && let [inner] = t.args.as_slice()
    {
        out.push_str("dyn ");
        out.push_str(&inner.name);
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

fn write_expr(e: &Expr, out: &mut String) {
    match e {
        Expr::Int(n, _, t) => out.push_str(t.0.as_deref().unwrap_or(&n.to_string())),
        Expr::Float(x, ..) => out.push_str(&crate::value::float_text(*x)),
        Expr::Bool(b, _) => out.push_str(if *b { "true" } else { "false" }),
        Expr::Str(parts, _) => {
            out.push('"');
            write_parts(parts, out);
            out.push('"');
        }
        Expr::Name(n, _) => out.push_str(n),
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
        Expr::Call(name, a, _) => {
            out.push_str(name);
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
            out.push_str(&c.name);
            write_call_args(&c.args, out);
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
        Expr::Default(..) | Expr::Compiled(..) => {}
        Expr::Lambda(l) => {
            out.push('|');
            for (i, p) in l.params.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                match &p.pat {
                    Some(pat) => write_pattern(pat, out),
                    None => out.push_str(&p.name),
                }
                if let Some(t) = &p.ty {
                    out.push_str(": ");
                    write_ty(t, out);
                }
            }
            out.push_str("| ");
            write_expr(l.written_body(), out);
        }
        Expr::If(i) => write_if(i, out),
        Expr::Block(b) => write_block_arg(b, out),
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
                if a.body.stmts.is_empty() {
                    write_expr(&a.body.value, out);
                } else {
                    write_block(&a.body, out);
                }
            }
            out.push_str(" }");
        }
    }
}

fn write_if(i: &IfExpr, out: &mut String) {
    out.push_str("if ");
    write_cond(&i.cond, out);
    out.push(' ');
    write_block(&i.then, out);
    out.push_str(" else ");
    match (&i.otherwise.stmts[..], &i.otherwise.value) {
        ([], Expr::If(inner)) => write_if(inner, out),
        _ => write_block(&i.otherwise, out),
    }
}

/// The standard form of a value block on one line.
pub(crate) fn block(b: &ValueBlock) -> String {
    let mut out = String::new();
    write_block(b, &mut out);
    out
}

/// The standard form of the condition of an `if` expression (`cond` or `let pattern = expr`).
pub(crate) fn if_cond(c: &IfCond) -> String {
    let mut out = String::new();
    write_cond(c, &mut out);
    out
}

fn write_cond(c: &IfCond, out: &mut String) {
    match c {
        IfCond::Expr(e) => write_header(e, true, out),
        IfCond::Let(p, e) => write_let_term(p, e, out),
        IfCond::Chain(terms) => write_terms(terms, out),
    }
}

fn write_terms(terms: &[CondTerm], out: &mut String) {
    for (i, t) in terms.iter().enumerate() {
        if i > 0 {
            out.push_str(" && ");
        }
        match t {
            CondTerm::Bool(e) => write_term_expr(e, out),
            CondTerm::Let(p, e) => write_let_term(p, e, out),
        }
    }
}

fn write_let_term(p: &Pattern, e: &Expr, out: &mut String) {
    out.push_str("let ");
    write_pattern(p, out);
    out.push_str(" = ");
    write_term_expr(e, out);
}

/// A term of a condition: `&&` and `||` at its top are put in parentheses (they would end the term).
fn write_term_expr(e: &Expr, out: &mut String) {
    if matches!(e, Expr::Binary(BinOp::And | BinOp::Or, ..)) {
        out.push('(');
        write_header(e, true, out);
        out.push(')');
    } else {
        write_header(e, true, out);
    }
}

/// A value block on one line (only `let` statements can be written there).
fn write_block(b: &ValueBlock, out: &mut String) {
    out.push_str("{ ");
    for st in &b.stmts {
        if let Stmt::Let { name, ty, init, .. } = st {
            out.push_str("let ");
            out.push_str(name);
            if let Some(t) = ty {
                out.push_str(": ");
                write_ty(t, out);
            }
            out.push_str(" = ");
            write_expr(init, out);
            out.push_str("; ");
        } else {
            out.push_str("…; ");
        }
    }
    write_expr(&b.value, out);
    out.push_str(" }");
}

/// The standard form of a pattern (section 8.4 of `spec/language/08-format.md`).
pub(crate) fn pattern(p: &Pattern) -> String {
    let mut out = String::new();
    write_pattern(p, &mut out);
    out
}

fn write_pattern(p: &Pattern, out: &mut String) {
    match p {
        Pattern::Wild(_) => out.push('_'),
        Pattern::Int(n, _, t) => match &t.0 {
            Some(text) if *n < 0 => {
                out.push('-');
                out.push_str(text);
            }
            Some(text) => out.push_str(text),
            None => out.push_str(&n.to_string()),
        },
        Pattern::Str(t, _) => {
            out.push('"');
            for c in t.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '$' => out.push_str("\\$"),
                    '\n' => out.push_str("\\n"),
                    '\t' => out.push_str("\\t"),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        Pattern::Bool(b, _) => out.push_str(if *b { "true" } else { "false" }),
        Pattern::None(_) => out.push_str("None"),
        Pattern::Some(inner, _) => {
            out.push_str("Some(");
            write_pattern(inner, out);
            out.push(')');
        }
        Pattern::Name(n, _) | Pattern::Bind(n, _) => out.push_str(n),
        Pattern::Type { name, ty: t, .. } => {
            out.push_str(name.as_deref().unwrap_or("_"));
            out.push_str(": ");
            write_ty(t, out);
        }
        Pattern::Variant { name, args, .. } => {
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
                out.push_str(&f.field);
                match &f.pattern {
                    Pattern::Bind(n, _) if *n == f.field => {}
                    Pattern::Bind(n, _) => {
                        out.push_str(" as ");
                        out.push_str(n);
                    }
                    other => {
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
