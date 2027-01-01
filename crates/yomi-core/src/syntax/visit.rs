//! Visiting the syntax tree: what is written directly in an expression, and the statements held by expressions (the
//! branches of `if` and `match`, the bodies of `loop` and block arguments). [`each_child`] is the one place that says
//! which children each expression has; a walk handles the expressions it cares about and passes the rest to it.

use crate::syntax::ast::{CondTerm, Expr, IfCond, PathElem, SelectArmKind, Stmt, StrPart};

/// What holds the statements.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
    /// A branch of an `if` or `match` expression.
    Branch,
    /// The body of a `loop` expression or a labeled block.
    Loop,
    /// The body of a block argument.
    Block,
}

/// Something written directly in an expression.
pub(crate) enum Child<'a> {
    Expr(&'a Expr),
    /// Statements, with what holds them.
    Held(&'a [Stmt], Holder),
}

/// [`Child`], to rewrite.
pub(crate) enum ChildMut<'a> {
    Expr(&'a mut Expr),
    Held(&'a mut [Stmt], Holder),
}

macro_rules! visitors {
    ($child:ident, $children:ident, $in_stmt:ident, $of_stmt:ident, $of_expr:ident, $iter:ident, $deref:ident, $exprs:ident, $($mut:tt)?) => {
        /// Calls `f` with the expressions written directly in `st` (not those of the statements in its own bodies).
        fn $in_stmt(st: &$($mut)? Stmt, f: &mut dyn FnMut(&$($mut)? Expr)) {
            match st {
                Stmt::Let { init, .. }
                | Stmt::LetStruct { init, .. }
                | Stmt::LetElse { init, .. }
                | Stmt::LetTuple { init, .. } => f(init),
                Stmt::Assign { path, value, .. } => {
                    path.$iter().for_each(|p| {
                        if let PathElem::Index(e, _) = p {
                            f(e);
                        }
                    });
                    f(value);
                }
                Stmt::ListMethod { path, args, .. } => {
                    path.$iter().for_each(|p| {
                        if let PathElem::Index(e, _) = p {
                            f(e);
                        }
                    });
                    args.$iter().for_each(|e| f(e));
                }
                Stmt::If { arms, .. } => arms.$iter().for_each(|(c, _)| f(c)),
                Stmt::IfChain { terms, .. } | Stmt::WhileLet { terms, .. } => {
                    terms.$iter().for_each(|t| match t {
                        CondTerm::Bool(e) | CondTerm::Let(_, e) => f(e),
                    });
                }
                Stmt::While { cond, .. } => f(cond),
                Stmt::For { iter, .. } => f(iter),
                Stmt::Match { scrutinee, arms, .. } => {
                    f(scrutinee);
                    arms.$iter()
                        .filter_map(|a| a.guard.$deref())
                        .for_each(|g| f(g));
                }
                Stmt::Select { arms, .. } => arms.$iter().for_each(|a| {
                    f(&$($mut)? a.target);
                    if let SelectArmKind::Send(e) = &$($mut)? a.kind {
                        f(e);
                    }
                    if let Some(g) = &$($mut)? a.guard {
                        f(g);
                    }
                }),
                Stmt::Break(_, _, Some(e)) => f(e),
                Stmt::Return { value: Some(e), .. } => f(e),
                Stmt::Yield { args, .. } => args.$iter().for_each(|e| f(e)),
                Stmt::Call(c) => c.$exprs().for_each(|e| f(e)),
                Stmt::Command(c) => c.args.$iter().for_each(|e| f(e)),
                Stmt::MethodCall(e, _) | Stmt::Collect(e, _) => f(e),
                // The line is read both ways, and only one of them is compiled
                Stmt::Tail(t) => {
                    f(&$($mut)? t.expr);
                    if let Some(s) = &$($mut)? t.stmt {
                        $in_stmt(s, f);
                    }
                }
                Stmt::Sugar(l) => l.parts.$iter().for_each(|p| {
                    if let StrPart::Interp(e, _) = p {
                        f(e);
                    }
                }),
                Stmt::Choice { options, .. } => options.$iter().for_each(|o| {
                    o.parts.$iter().for_each(|p| {
                        if let StrPart::Interp(e, _) = p {
                            f(e);
                        }
                    });
                    if let Some(c) = &$($mut)? o.cond {
                        f(c);
                    }
                }),
                Stmt::Break(_, _, None)
                | Stmt::Return { value: None, .. }
                | Stmt::Scope { .. }
                | Stmt::Continue(..)
                | Stmt::Jump { .. }
                | Stmt::End(_)
                | Stmt::Use { .. }
                | Stmt::LocalFn { .. }
                | Stmt::Defer { .. } => {}
            }
        }

        /// Calls `f` with the statement lists held by the expressions written directly in `st` (not those of the
        /// statements in its own bodies, and not those inside a lambda).
        pub(crate) fn $of_stmt(
            st: &$($mut)? Stmt,
            f: &mut dyn FnMut(&$($mut)? [Stmt], Holder),
        ) {
            $in_stmt(st, &mut |e| $of_expr(e, f));
        }

        /// Calls `f` with what is written directly in `e`, in the order written: its expressions, and the statement lists
        /// it holds. The body of a lambda is not given.
        pub(crate) fn $children<'a>(e: &'a $($mut)? Expr, f: &mut dyn FnMut($child<'a>)) {
            match e {
                Expr::List(xs, _) | Expr::Tuple(xs, _) => {
                    xs.$iter().for_each(|x| f($child::Expr(x)));
                }
                Expr::Map(kvs, _) => kvs.$iter().for_each(|(k, v)| {
                    f($child::Expr(k));
                    f($child::Expr(v));
                }),
                Expr::Str(parts, _) => parts.$iter().for_each(|p| {
                    if let StrPart::Interp(x, _) = p {
                        f($child::Expr(x));
                    }
                }),
                Expr::Some(x, _)
                | Expr::Unary(_, x, _)
                | Expr::Named(_, x, _)
                | Expr::MutRef(x, _)
                | Expr::Ref(x, _)
                | Expr::Try(x, _)
                | Expr::Field(x, ..)
                | Expr::DefaultLiteral(x, _) => f($child::Expr(x)),
                Expr::Index(a, b, _)
                | Expr::Binary(_, a, b, _)
                | Expr::Range(a, b, ..)
                | Expr::Infix(_, a, b, _) => {
                    f($child::Expr(a));
                    f($child::Expr(b));
                }
                Expr::OpenRange(a, b, ..) => {
                    a.$iter().chain(b.$iter()).for_each(|x| f($child::Expr(x)));
                }
                Expr::Call(_, args, ..) | Expr::QueryCall(_, _, args, ..) => {
                    args.$iter().for_each(|x| f($child::Expr(x)));
                }
                Expr::Method(x, _, args, ..) | Expr::CallValue(x, args, _) => {
                    f($child::Expr(x));
                    args.$iter().for_each(|x| f($child::Expr(x)));
                }
                Expr::StructLit(_, inits, base, _) => {
                    inits.$iter().for_each(|i| f($child::Expr(&$($mut)? i.value)));
                    base.$iter().for_each(|x| f($child::Expr(x)));
                }
                Expr::LabelCall(c) => c.$exprs().for_each(|x| f($child::Expr(x))),
                Expr::Command(c) | Expr::MisplacedCommand(c) => {
                    c.args.$iter().for_each(|x| f($child::Expr(x)));
                }
                Expr::Turbofish(t) => f($child::Expr(&$($mut)? t.expr)),
                Expr::Block(b) => f($child::Held(&$($mut)? b.body, Holder::Block)),
                Expr::Loop(l) => f($child::Held(&$($mut)? l.body, Holder::Loop)),
                Expr::If(i) => {
                    match &$($mut)? i.cond {
                        IfCond::Expr(c) | IfCond::Let(_, c) => f($child::Expr(c)),
                        IfCond::Chain(terms) => terms.$iter().for_each(|t| match t {
                            CondTerm::Bool(e) | CondTerm::Let(_, e) => f($child::Expr(e)),
                        }),
                    }
                    for b in [&$($mut)? i.then, &$($mut)? i.otherwise] {
                        f($child::Held(&$($mut)? b.stmts, Holder::Branch));
                        if let Some(v) = &$($mut)? b.value {
                            f($child::Expr(v));
                        }
                    }
                }
                Expr::Match(m) => {
                    f($child::Expr(&$($mut)? m.scrutinee));
                    m.arms.$iter().for_each(|a| {
                        if let Some(g) = &$($mut)? a.guard {
                            f($child::Expr(g));
                        }
                        f($child::Held(&$($mut)? a.body.stmts, Holder::Branch));
                        if let Some(v) = &$($mut)? a.body.value {
                            f($child::Expr(v));
                        }
                    });
                }
                Expr::Int(..)
                | Expr::Float(..)
                | Expr::Fixed(..)
                | Expr::Bool(..)
                | Expr::Char(..)
                | Expr::Name(..)
                | Expr::None(_)
                | Expr::Qualified(..)
                | Expr::Default(..)
                | Expr::Compiled(..)
                | Expr::Lambda(_) => {}
            }
        }

        /// Calls `f` with the statement lists held by `e` (not those inside a lambda, and not those held by the
        /// expressions of these statements).
        pub(crate) fn $of_expr(
            e: &$($mut)? Expr,
            f: &mut dyn FnMut(&$($mut)? [Stmt], Holder),
        ) {
            $children(e, &mut |c| match c {
                $child::Expr(x) => $of_expr(x, f),
                $child::Held(body, holder) => f(body, holder),
            });
        }
    };
}

visitors!(
    Child,
    each_child,
    exprs_in_stmt,
    bodies_of_stmt,
    bodies_of_expr,
    iter,
    as_ref,
    exprs,
);
visitors!(
    ChildMut,
    each_child_mut,
    exprs_in_stmt_mut,
    bodies_of_stmt_mut,
    bodies_of_expr_mut,
    iter_mut,
    as_mut,
    exprs_mut,
    mut
);

/// Whether `e` has a `return` or a `?` that leaves the `fn`, label or lambda that `e` is written in.
pub(crate) fn leaves_early(e: &Expr) -> bool {
    let mut found = matches!(e, Expr::Try(..));
    if !found {
        each_child(e, &mut |c| {
            found = found
                || match c {
                    Child::Expr(x) => leaves_early(x),
                    Child::Held(body, _) => body_leaves(body),
                };
        });
    }
    found
}

fn body_leaves(body: &[Stmt]) -> bool {
    body.iter().any(|st| {
        let mut found = match st {
            Stmt::Return { .. } => true,
            Stmt::If {
                arms, else_body, ..
            } => arms.iter().any(|(_, b)| body_leaves(b)) || body_leaves(else_body),
            Stmt::IfChain {
                body, else_body, ..
            } => body_leaves(body) || body_leaves(else_body),
            Stmt::While { body, .. }
            | Stmt::WhileLet { body, .. }
            | Stmt::For { body, .. }
            | Stmt::Scope { body, .. }
            | Stmt::Defer { body, .. } => body_leaves(body),
            Stmt::LetElse { else_body, .. } => body_leaves(else_body),
            Stmt::Match { arms, .. } => arms.iter().any(|a| body_leaves(&a.body)),
            Stmt::Select {
                arms, else_body, ..
            } => {
                arms.iter().any(|a| body_leaves(&a.body))
                    || else_body.as_ref().is_some_and(|b| body_leaves(b))
            }
            Stmt::Choice { options, .. } => options.iter().any(|o| body_leaves(&o.body)),
            _ => false,
        };
        if !found {
            exprs_in_stmt(st, &mut |e| found = found || leaves_early(e));
        }
        found
    })
}
