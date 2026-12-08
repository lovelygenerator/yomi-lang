//! Compilation: the free variables of a lambda body (what a lambda captures).

use super::*;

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
        Pattern::Some(x, _) => pattern_names(x, out),
        Pattern::Variant { args, .. } => args.iter().for_each(|a| pattern_names(a, out)),
        Pattern::Struct { fields, .. } => {
            fields.iter().for_each(|f| pattern_names(&f.pattern, out))
        }
        Pattern::Or(alts, _) | Pattern::Tuple(alts, _) => {
            alts.iter().for_each(|a| pattern_names(a, out))
        }
        Pattern::Wild(_)
        | Pattern::Int(..)
        | Pattern::Str(..)
        | Pattern::Bool(..)
        | Pattern::None(_) => {}
    }
}

/// [`free_names`] of statements followed by an expression, in a scope of their own.
pub(super) fn free_block(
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
        Stmt::Return { value, .. } => {
            if let Some(v) = value {
                free_names(v, bound, out);
            }
        }
        Stmt::Command(c) => c.args.iter().for_each(|a| free_names(a, bound, out)),
        Stmt::MethodCall(e, _) => free_names(e, bound, out),
        Stmt::Collect(e, _) => free_names(e, bound, out),
        Stmt::Call(c) => c.args.iter().for_each(|a| free_names(a, bound, out)),
        // Not allowed in a lambda (a diagnostic is emitted)
        Stmt::Yield { args, .. } => {
            for a in args {
                free_names(a, bound, out);
            }
        }
        Stmt::Break(_)
        | Stmt::Continue(_)
        | Stmt::Jump { .. }
        | Stmt::End(_)
        | Stmt::Sugar(_)
        | Stmt::Choice { .. } => {}
    }
}

/// Collects the outer names that appear in the body of a lambda (names not bound by parameters; in the order written, no
/// duplicates).
pub(super) fn free_names(e: &Expr, bound: &mut Vec<String>, out: &mut Vec<String>) {
    let add = |n: &str, bound: &Vec<String>, out: &mut Vec<String>| add_free(n, bound, out);
    match e {
        Expr::Name(n, _) | Expr::Qualified(n, _, _) => add(n, bound, out),
        Expr::Call(n, args, _) | Expr::QueryCall(n, _, args, ..) => {
            add(n, bound, out);
            args.iter().for_each(|a| free_names(a, bound, out));
        }
        Expr::List(xs, _) | Expr::Tuple(xs, _) => xs.iter().for_each(|x| free_names(x, bound, out)),
        Expr::Map(kvs, _) => kvs.iter().for_each(|(k, v)| {
            free_names(k, bound, out);
            free_names(v, bound, out);
        }),
        Expr::Str(parts, _) => parts.iter().for_each(|p| {
            if let StrPart::Interp(x, ..) = p {
                free_names(x, bound, out);
            }
        }),
        Expr::Some(x, _)
        | Expr::Unary(_, x, _)
        | Expr::Named(_, x, _)
        | Expr::MutRef(x, _)
        | Expr::Try(x, _)
        | Expr::Field(x, ..) => free_names(x, bound, out),
        Expr::Infix(n, a, b, _) => {
            add(n, bound, out);
            free_names(a, bound, out);
            free_names(b, bound, out);
        }
        Expr::Index(a, b, _) | Expr::Binary(_, a, b, _) => {
            free_names(a, bound, out);
            free_names(b, bound, out);
        }
        Expr::Method(x, _, args, ..) | Expr::CallValue(x, args, _) => {
            free_names(x, bound, out);
            args.iter().for_each(|a| free_names(a, bound, out));
        }
        Expr::StructLit(_, inits, base, _) => {
            inits.iter().for_each(|i| free_names(&i.value, bound, out));
            base.iter().for_each(|b| free_names(b, bound, out));
        }
        Expr::LabelCall(c) => c.args.iter().for_each(|a| free_names(a, bound, out)),
        Expr::Command(c) | Expr::MisplacedCommand(c) => {
            c.args.iter().for_each(|a| free_names(a, bound, out))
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
            free_block(&i.then.stmts, Some(&i.then.value), bound, out);
            bound.truncate(n);
            free_block(&i.otherwise.stmts, Some(&i.otherwise.value), bound, out);
        }
        Expr::Match(m) => {
            free_names(&m.scrutinee, bound, out);
            for arm in &m.arms {
                let n = bound.len();
                pattern_names(&arm.pattern, bound);
                if let Some(g) = &arm.guard {
                    free_names(g, bound, out);
                }
                free_block(&arm.body.stmts, Some(&arm.body.value), bound, out);
                bound.truncate(n);
            }
        }
        Expr::Int(..)
        | Expr::Float(..)
        | Expr::Bool(..)
        | Expr::None(_)
        | Expr::Default(..)
        | Expr::Compiled(..) => {}
    }
}
