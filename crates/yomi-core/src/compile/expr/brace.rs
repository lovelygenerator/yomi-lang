//! Compilation: `Name { … }`, a struct literal or a call with only a block argument (`( )` omitted), decided by what the
//! name refers to.

use super::*;
use crate::syntax::ast::{BlockArg, FieldInit, Src, TypeRef};

/// How a `Name { … }` is read instead of the way it was parsed.
pub(in crate::compile) enum BraceReading {
    /// As this expression.
    As(Expr),
    /// The contents do not fit (a diagnostic was emitted).
    Mismatch,
}

impl Compiler<'_> {
    /// A struct literal whose name is not a type but something callable is a call with only a block argument, and a call
    /// written without `( )` whose name is a type is a struct literal. `None` if `e` is read as parsed.
    pub(in crate::compile) fn brace_reading(&mut self, e: &Expr) -> Option<BraceReading> {
        match e {
            Expr::StructLit(tr, fields, base, p) => {
                self.struct_lit_as_call(tr, fields, base.as_deref(), *p)
            }
            Expr::Call(name, args, p, _) => {
                let b = bare_block(args)?;
                let head = Expr::Name(name.clone(), *p);
                self.type_index_of(&head)?;
                let tr = TypeRef {
                    module: None,
                    name: name.clone(),
                    pos: *p,
                };
                Some(self.block_as_struct_lit(tr, b, name, *p))
            }
            Expr::QueryCall(m, name, args, p, _) => {
                let b = bare_block(args)?;
                let head = Expr::Qualified(m.clone(), name.clone(), *p);
                self.type_index_of(&head)?;
                let tr = TypeRef {
                    module: Some((m.clone(), *p)),
                    name: name.clone(),
                    pos: *p,
                };
                Some(self.block_as_struct_lit(tr, b, &format!("{m}::{name}"), *p))
            }
            _ => None,
        }
    }

    fn struct_lit_as_call(
        &mut self,
        tr: &TypeRef,
        fields: &[FieldInit],
        base: Option<&Expr>,
        p: Pos,
    ) -> Option<BraceReading> {
        let written = tr.written();
        if written == crate::compile::decl::traits::BUILTIN_RANGE_REF {
            return None;
        }
        let head = match &tr.module {
            Some((m, mp)) => Expr::Qualified(m.clone(), tr.name.clone(), *mp),
            None => Expr::Name(tr.name.clone(), tr.pos),
        };
        if self.type_index_of(&head).is_some() {
            return None;
        }
        let fits = fields.iter().all(|f| f.short) && !matches!(base, Some(Expr::Default(..)));
        if !fits {
            // Only an unqualified name that can be called is reported as a block; others keep `unknown_type`
            if tr.module.is_none() && self.callable_name(&tr.name) {
                self.error(
                    p,
                    DiagCode::BraceKindMismatch,
                    vec![
                        ("name", DiagArg::Str(written)),
                        ("expected", DiagArg::Str("block".into())),
                    ],
                );
                return Some(BraceReading::Mismatch);
            }
            return None;
        }
        let callable = match &tr.module {
            Some((m, _)) => self.callable_path(m, &tr.name),
            None => self.callable_name(&tr.name),
        };
        if !callable {
            return None;
        }
        let mut body: Vec<Stmt> = fields
            .iter()
            .map(|f| Stmt::Collect(Expr::Name(f.name.clone(), f.pos), false))
            .collect();
        if let Some(b) = base {
            body.push(Stmt::Collect(b.clone(), true));
        }
        let block = Expr::Block(Box::new(BlockArg {
            params: Vec::new(),
            body,
            callee: written,
            pos: p,
            src: Src::default(),
            value: false,
            bare: true,
        }));
        let spans = Box::new(CallSpans {
            args: Vec::new(),
            end: p,
            at: true,
        });
        Some(BraceReading::As(match &tr.module {
            Some((m, mp)) => Expr::QueryCall(m.clone(), tr.name.clone(), vec![block], *mp, spans),
            None => Expr::Call(tr.name.clone(), vec![block], tr.pos, spans),
        }))
    }

    fn block_as_struct_lit(
        &mut self,
        tr: TypeRef,
        b: &BlockArg,
        written: &str,
        p: Pos,
    ) -> BraceReading {
        let mut fields = Vec::new();
        let mut base = None;
        let mut fits = b.params.is_empty();
        let last = b.body.len();
        for (i, st) in b.body.iter().enumerate() {
            match st {
                Stmt::Collect(Expr::Name(n, np), false) if base.is_none() => {
                    fields.push(FieldInit {
                        name: n.clone(),
                        pos: *np,
                        value: Expr::Name(n.clone(), *np),
                        short: true,
                    })
                }
                Stmt::Collect(e, true) if i + 1 == last => base = Some(Box::new(e.clone())),
                _ => fits = false,
            }
        }
        if !fits {
            self.error(
                p,
                DiagCode::BraceKindMismatch,
                vec![
                    ("name", DiagArg::Str(written.to_string())),
                    ("expected", DiagArg::Str("struct".into())),
                ],
            );
            return BraceReading::Mismatch;
        }
        BraceReading::As(Expr::StructLit(tr, fields, base, p))
    }

    /// Whether an unqualified name can be called: a `fn` of this module, a variable of a function type, a built-in
    /// function, a command, or a function of the element type's module inside a collecting block.
    fn callable_name(&self, name: &str) -> bool {
        self.md().fn_map.contains_key(name)
            || self.var_exists(name)
            || Builtin::from_name(name).is_some()
            || self.registry.command_kind(name).is_some()
            || self.omitted_fn(name).is_some()
    }

    /// Whether `module::name` can be called: a `fn` of a module (or of a package's source) or a command of a package.
    fn callable_path(&self, module: &str, name: &str) -> bool {
        if self.var_exists(module) {
            return false;
        }
        let in_module = self
            .peek_module(module)
            .or_else(|| self.pkg_source(module))
            .is_some_and(|midx| self.modules[midx].fn_map.contains_key(name));
        in_module
            || self
                .registry
                .command_kind(&format!("{module}::{name}"))
                .is_some()
    }
}

/// The block argument of a call written without `( )`.
fn bare_block(args: &[Expr]) -> Option<&BlockArg> {
    match args {
        [Expr::Block(b)] if b.bare => Some(b),
        _ => None,
    }
}
