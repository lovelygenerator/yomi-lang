//! Compilation: the free variables of a lambda body (what a lambda captures).

use super::*;
use crate::syntax::visit::{Child, each_child};

pub(super) fn add_free(n: &str, bound: &[String], out: &mut Vec<String>) {
    if !bound.iter().any(|b| b == n) && !out.iter().any(|o| o == n) {
        out.push(n.to_string());
    }
}

/// The names a pattern can bind (a bare name may turn out to be a variant; it is counted as bound).
pub(super) fn pattern_names(p: &Pattern, out: &mut Vec<String>) {
    match p {
        Pattern::Name(n, _) | Pattern::Bind(n, _) => out.push(n.clone()),
        Pattern::Type { name, .. } => out.extend(name.clone()),
        Pattern::Some(x, _) | Pattern::Mut(x, _) => pattern_names(x, out),
        Pattern::Variant { args, .. } => args.iter().for_each(|a| pattern_names(a, out)),
        Pattern::Struct { fields, .. } => {
            fields.iter().for_each(|f| pattern_names(&f.pattern, out))
        }
        Pattern::At(n, x, _) => {
            out.push(n.clone());
            pattern_names(x, out);
        }
        Pattern::Or(alts, _) | Pattern::Tuple(alts, _) | Pattern::List(alts, _) => {
            alts.iter().for_each(|a| pattern_names(a, out))
        }
        Pattern::Wild(_)
        | Pattern::Int(..)
        | Pattern::IntRange(..)
        | Pattern::Str(..)
        | Pattern::Bool(..)
        | Pattern::Char(..)
        | Pattern::None(_)
        | Pattern::Path { .. }
        | Pattern::Error(_)
        | Pattern::Rest(_) => {}
    }
}

/// [`free_names`] of statements followed by an expression, in a scope of their own.
pub(in crate::compile::expr) fn free_block(
    stmts: &[Stmt],
    value: Option<&Expr>,
    bound: &mut Vec<String>,
    out: &mut Vec<String>,
) {
    let n = bound.len();
    for st in stmts {
        free_stmt(st, bound, out);
    }
    if let Some(v) = value {
        free_names(v, bound, out);
    }
    bound.truncate(n);
}

pub(super) fn free_path(path: &[PathElem], bound: &mut Vec<String>, out: &mut Vec<String>) {
    for p in path {
        if let PathElem::Index(e, _) = p {
            free_names(e, bound, out);
        }
    }
}

pub(super) fn free_terms(terms: &[CondTerm], bound: &mut Vec<String>, out: &mut Vec<String>) {
    for t in terms {
        match t {
            CondTerm::Bool(e) => free_names(e, bound, out),
            CondTerm::Let(p, e) => {
                free_names(e, bound, out);
                pattern_names(p, bound);
            }
        }
    }
}

pub(super) fn free_stmt(st: &Stmt, bound: &mut Vec<String>, out: &mut Vec<String>) {
    match st {
        Stmt::Let { name, init, .. } => {
            free_names(init, bound, out);
            bound.push(name.clone());
        }
        Stmt::Assign {
            module,
            name,
            path,
            value,
            ..
        } => {
            add_free(module.as_ref().map_or(name, |(m, _)| m), bound, out);
            free_path(path, bound, out);
            free_names(value, bound, out);
        }
        Stmt::ListMethod {
            module,
            name,
            path,
            args,
            ..
        } => {
            add_free(module.as_ref().map_or(name, |(m, _)| m), bound, out);
            free_path(path, bound, out);
            args.iter().for_each(|a| free_names(a, bound, out));
        }
        Stmt::If {
            arms, else_body, ..
        } => {
            for (c, b) in arms {
                free_names(c, bound, out);
                free_block(b, None, bound, out);
            }
            free_block(else_body, None, bound, out);
        }
        Stmt::While { cond, body, .. } => {
            free_names(cond, bound, out);
            free_block(body, None, bound, out);
        }
        Stmt::IfChain {
            terms,
            body,
            else_body,
            ..
        } => {
            let n = bound.len();
            free_terms(terms, bound, out);
            free_block(body, None, bound, out);
            bound.truncate(n);
            free_block(else_body, None, bound, out);
        }
        Stmt::WhileLet { terms, body, .. } => {
            let n = bound.len();
            free_terms(terms, bound, out);
            free_block(body, None, bound, out);
            bound.truncate(n);
        }
        Stmt::For {
            key,
            var,
            pat,
            iter,
            body,
            ..
        } => {
            free_names(iter, bound, out);
            let n = bound.len();
            match pat {
                Some(p) => pattern_names(p, bound),
                None => bound.push(var.clone()),
            }
            if let Some((k, _)) = key {
                bound.push(k.clone());
            }
            free_block(body, None, bound, out);
            bound.truncate(n);
        }
        Stmt::LetStruct { binds, init, .. } => {
            free_names(init, bound, out);
            bound.extend(binds.iter().map(|b| b.name.clone()));
        }
        Stmt::LetElse {
            pattern,
            init,
            else_body,
            ..
        } => {
            free_names(init, bound, out);
            free_block(else_body, None, bound, out);
            pattern_names(pattern, bound);
        }
        Stmt::LetTuple { pattern, init, .. } => {
            free_names(init, bound, out);
            pattern_names(pattern, bound);
        }
        Stmt::Match {
            scrutinee, arms, ..
        } => {
            free_names(scrutinee, bound, out);
            for arm in arms {
                let n = bound.len();
                pattern_names(&arm.pattern, bound);
                if let Some(g) = &arm.guard {
                    free_names(g, bound, out);
                }
                free_block(&arm.body, None, bound, out);
                bound.truncate(n);
            }
        }
        Stmt::Select {
            arms, else_body, ..
        } => {
            for arm in arms {
                if let Some(g) = &arm.guard {
                    free_names(g, bound, out);
                }
                free_names(&arm.target, bound, out);
                if let crate::syntax::ast::SelectArmKind::Send(v) = &arm.kind {
                    free_names(v, bound, out);
                }
                let n = bound.len();
                if let Some(p) = &arm.pattern {
                    pattern_names(p, bound);
                }
                free_block(&arm.body, None, bound, out);
                bound.truncate(n);
            }
            if let Some(eb) = else_body {
                free_block(eb, None, bound, out);
            }
        }
        Stmt::Defer { body, .. } => free_block(body, None, bound, out),
        Stmt::Scope { body, .. } => free_block(body, None, bound, out),
        Stmt::Return { value, .. } => {
            if let Some(v) = value {
                free_names(v, bound, out);
            }
        }
        Stmt::Command(c) => c.args.iter().for_each(|a| free_names(a, bound, out)),
        Stmt::MethodCall(e, _) => free_names(e, bound, out),
        Stmt::Collect(e, _) => free_names(e, bound, out),
        Stmt::Tail(t) => free_names(&t.expr, bound, out),
        Stmt::Call(c) => {
            free_target(c, bound, out);
            if let Some(b) = &c.block {
                free_block(&b.body, None, bound, out);
            }
        }
        // Not allowed in a lambda (a diagnostic is emitted)
        Stmt::Yield { args, .. } => {
            for a in args {
                free_names(a, bound, out);
            }
        }
        Stmt::Break(_, _, Some(v)) => free_names(v, bound, out),
        Stmt::Break(..)
        | Stmt::Continue(..)
        | Stmt::Jump { .. }
        | Stmt::End(_)
        | Stmt::Sugar(_)
        | Stmt::Use { .. }
        | Stmt::LocalFn { .. }
        | Stmt::Choice { .. } => {}
    }
}

/// Collects the outer names that appear in the body of a lambda (names not bound by parameters; in the order written, no
/// duplicates).
pub(super) fn free_names(e: &Expr, bound: &mut Vec<String>, out: &mut Vec<String>) {
    let add = |n: &str, bound: &Vec<String>, out: &mut Vec<String>| add_free(n, bound, out);
    match e {
        Expr::Name(n, _) | Expr::Qualified(n, _, _) => add(n, bound, out),
        Expr::Call(n, args, ..) | Expr::QueryCall(n, _, args, ..) => {
            add(n, bound, out);
            args.iter().for_each(|a| free_names(a, bound, out));
        }
        Expr::Infix(n, a, b, _) => {
            add(n, bound, out);
            free_names(a, bound, out);
            free_names(b, bound, out);
        }
        Expr::LabelCall(c) => {
            free_target(c, bound, out);
            if let Some(b) = &c.block {
                free_block(&b.body, None, bound, out);
            }
        }
        Expr::Lambda(l) => {
            let n = bound.len();
            bound.extend(l.params.iter().map(|p| p.name.clone()));
            free_names(&l.body, bound, out);
            bound.truncate(n);
        }
        Expr::Block(b) => {
            let n = bound.len();
            bound.extend(b.params.iter().map(|(p, _)| p.clone()));
            free_block(&b.body, None, bound, out);
            bound.truncate(n);
        }
        Expr::Loop(l) => {
            let n = bound.len();
            free_block(&l.body, None, bound, out);
            bound.truncate(n);
        }
        Expr::If(i) => {
            let n = bound.len();
            match &i.cond {
                IfCond::Expr(c) => free_names(c, bound, out),
                IfCond::Let(p, x) => {
                    free_names(x, bound, out);
                    pattern_names(p, bound);
                }
                IfCond::Chain(terms) => free_terms(terms, bound, out),
            }
            free_block(&i.then.stmts, i.then.value.as_ref(), bound, out);
            bound.truncate(n);
            free_block(&i.otherwise.stmts, i.otherwise.value.as_ref(), bound, out);
        }
        Expr::Match(m) => {
            free_names(&m.scrutinee, bound, out);
            for arm in &m.arms {
                let n = bound.len();
                pattern_names(&arm.pattern, bound);
                if let Some(g) = &arm.guard {
                    free_names(g, bound, out);
                }
                free_block(&arm.body.stmts, arm.body.value.as_ref(), bound, out);
                bound.truncate(n);
            }
        }
        // Binds no name and has no name of its own
        _ => each_child(e, &mut |c| match c {
            Child::Expr(x) => free_names(x, bound, out),
            Child::Held(body, _) => free_block(body, None, bound, out),
        }),
    }
}

/// The names a label call reads: its target (which can be a variable that holds a label value) and its arguments.
fn free_target(c: &crate::syntax::ast::LabelCall, bound: &mut Vec<String>, out: &mut Vec<String>) {
    if c.place.is_none() && c.target.module.is_none() && !c.is_inline_spawn() {
        add_free(&c.target.name, bound, out);
    }
    c.exprs().for_each(|a| free_names(a, bound, out));
}
