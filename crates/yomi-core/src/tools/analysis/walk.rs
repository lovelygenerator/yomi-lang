//! Walks statements and expressions and collects references to names.

use super::*;

pub(super) struct Walker<'a, 'b> {
    pub(super) out: &'a mut Analysis,
    pub(super) module: &'a str,
    pub(super) lines: &'a [&'a str],
    pub(super) tops: &'a Tops,
    pub(super) all: &'a HashMap<&'b str, &'b Tops>,
    pub(super) imports: HashMap<&'a str, &'a str>,
    /// Local names (from outer to inner). Values are symbol indices.
    pub(super) scopes: Vec<HashMap<String, usize>>,
    /// The name of the current label or function.
    pub(super) current: String,
    /// For each block argument being walked, the module (its path) whose `fn` and `const` names can be written without
    /// `module.` inside it (a collecting block of a type of another module), outermost first.
    pub(super) omit: Vec<Option<String>>,
}

impl Walker<'_, '_> {
    pub(super) fn module(&mut self, ast: &Module) {
        for v in &ast.vars {
            self.ty(&v.ty);
            self.expr(&v.init);
        }
        for c in &ast.consts {
            if let Some(t) = &c.ty {
                self.ty(t);
            }
            self.expr(&c.value);
        }
        for t in &ast.types {
            match &t.kind {
                TypeDeclKind::Struct(fields) => {
                    for (_, _, ty) in fields {
                        self.ty(ty);
                    }
                }
                TypeDeclKind::Enum(variants) => {
                    for v in variants {
                        for a in &v.args {
                            self.ty(a);
                        }
                    }
                }
            }
        }
        for t in &ast.types {
            self.type_params(&t.type_params);
        }
        for d in &ast.impls {
            self.type_params(&d.type_params);
            let tr = self.trait_ref(&d.trait_name, d.trait_pos);
            self.ty(&d.target);
            for m in &d.methods {
                self.method_ref(tr.as_ref(), &m.name, m.pos);
            }
        }
        for l in &ast.labels {
            self.label_like(l);
        }
        for f in &ast.fns {
            self.label_like(f);
        }
    }

    /// The traits in the constraints of type parameters.
    pub(super) fn type_params(&mut self, tps: &[crate::syntax::ast::TypeParamAst]) {
        for tp in tps {
            for (c, pos) in &tp.constraints {
                if let crate::value::Constraint::Trait(name) = c {
                    self.trait_ref(name, *pos);
                }
            }
        }
    }

    /// A trait written as `Trait` or `module.Trait` at `pos`. Returns the tops of its module and its name.
    pub(super) fn trait_ref(
        &mut self,
        written: &str,
        pos: Pos,
    ) -> Option<(Option<String>, String)> {
        let (m, name) = match written.split_once("::") {
            Some((m, n)) => (Some(m), n),
            None => (None, written),
        };
        let id = match m {
            Some(m) => self.tops_of(m)?.traits.get(name).copied()?,
            None => self.tops.traits.get(name).copied()?,
        };
        let at = match m {
            Some(m) => Pos {
                line: pos.line,
                col: pos.col + chars(m) + 2,
            },
            None => pos,
        };
        self.reference(span_of(at, name), id);
        Some((m.map(str::to_string), name.to_string()))
    }

    /// The method `name` of the trait found by [`Walker::trait_ref`], written at `pos`.
    pub(super) fn method_ref(
        &mut self,
        tr: Option<&(Option<String>, String)>,
        name: &str,
        pos: Pos,
    ) {
        let Some((m, t)) = tr else {
            return;
        };
        let key = (t.clone(), name.to_string());
        let id = match m {
            Some(m) => self.tops_of(m).and_then(|x| x.methods.get(&key).copied()),
            None => self.tops.methods.get(&key).copied(),
        };
        if let Some(id) = id {
            self.reference(span_of(pos, name), id);
        }
    }

    pub(super) fn label_like(&mut self, d: &LabelDecl) {
        self.current = d.name.clone();
        self.scopes.push(HashMap::new());
        // A method has the constraint of `Self` on its trait (written nowhere in the source)
        if !d.name.contains('.') {
            self.type_params(&d.type_params);
        }
        for p in &d.params {
            self.ty(&p.ty);
            if let Some(default) = &p.default {
                self.expr(default);
            }
            self.declare_local(SymbolKind::Param, &p.name, p.pos, &p.ty, &d.name);
        }
        if let Some(r) = &d.ret {
            self.ty(r);
        }
        self.block(&d.body);
        self.scopes.pop();
    }

    pub(super) fn declare_local(
        &mut self,
        kind: SymbolKind,
        name: &str,
        pos: Pos,
        ty: &TyName,
        container: &str,
    ) {
        self.declare_local_text(kind, name, pos, &ty_text(ty), container);
    }

    pub(super) fn declare_local_text(
        &mut self,
        kind: SymbolKind,
        name: &str,
        pos: Pos,
        ty: &str,
        container: &str,
    ) {
        let detail = if ty.is_empty() {
            name.to_string()
        } else {
            format!("{name}: {ty}")
        };
        self.out.symbols.push(Symbol {
            kind,
            name: name.to_string(),
            module: self.module.to_string(),
            span: span_of(pos, name),
            detail,
            container: Some(container.to_string()),
        });
        let id = self.out.symbols.len() - 1;
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name.to_string(), id);
        }
    }

    pub(super) fn container(&self) -> String {
        self.current.clone()
    }

    pub(super) fn reference(&mut self, span: Span, target: usize) {
        self.out.references.push(Reference {
            module: self.module.to_string(),
            span,
            target,
        });
    }

    /// The first position at or after `col` on line `from` where the token `name` appears (not adjacent to name characters).
    pub(super) fn find_word(&self, line: u32, col: u32, word: &str) -> Option<Pos> {
        let text = self.lines.get(line.checked_sub(1)? as usize)?;
        let cs: Vec<char> = text.chars().collect();
        let w: Vec<char> = word.chars().collect();
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        let start = col.saturating_sub(1) as usize;
        if w.is_empty() || cs.len() < w.len() {
            return None;
        }
        (start..=cs.len() - w.len()).find_map(|i| {
            let ok = cs[i..i + w.len()] == w[..]
                && (i == 0 || !is_name(cs[i - 1]))
                && cs.get(i + w.len()).is_none_or(|c| !is_name(*c));
            ok.then_some(Pos {
                line,
                col: i as u32 + 1,
            })
        })
    }

    pub(super) fn lookup_local(&self, name: &str) -> Option<usize> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    /// A name of the module whose names can be written without `module.` in the innermost collecting block.
    fn omitted(&self, find: impl Fn(&Tops) -> Option<usize>) -> Option<usize> {
        let m = self.omit.last()?.as_deref()?;
        find(self.all.get(m)?)
    }

    /// The module (its path) of the element type of the collecting block passed to `callee` (as written), when it is
    /// another module's type; otherwise the outer block's one, unless the parameter is a `list` (decided from the
    /// declaration text of the `fn`, as analysis does not look at types).
    fn omitted_module(&self, callee: &str) -> Option<String> {
        let outer = self.omit.last().cloned().flatten();
        let (home, id) = match callee.rsplit_once("::") {
            Some((q, n)) => {
                let path = self.imports.get(q)?;
                (path.to_string(), self.all.get(path)?.fns.get(n).copied())
            }
            None => match self.tops.fns.get(callee) {
                Some(&id) => (self.module.to_string(), Some(id)),
                None => {
                    let m = outer.clone()?;
                    let id = self.all.get(m.as_str())?.fns.get(callee).copied();
                    (m, id)
                }
            },
        };
        let Some(id) = id else {
            return outer;
        };
        let Some(ty) = self.out.symbols[id].last_param_type() else {
            return outer;
        };
        let Some(elem) = ty.strip_prefix("list<").and_then(|t| t.strip_suffix('>')) else {
            return outer;
        };
        let module = match elem.rsplit_once("::") {
            Some((q, _)) => self.imports.get(q).map(|p| p.to_string()),
            None if elem.chars().next().is_some_and(char::is_uppercase) => Some(home),
            None => None,
        };
        module.filter(|m| m != self.module)
    }

    pub(super) fn tops_of(&self, module_local: &str) -> Option<&Tops> {
        let path = self.imports.get(module_local)?;
        self.all.get(path).copied()
    }

    pub(super) fn ty(&mut self, t: &TyName) {
        if t.name == "dyn"
            && let [inner] = t.args.as_slice()
        {
            self.trait_ref(&inner.name, inner.pos);
            return;
        }
        for a in &t.args {
            self.ty(a);
        }
        let target = match t.name.split_once("::") {
            Some((m, n)) => self.tops_of(m).and_then(|tops| tops.types.get(n).copied()),
            None => self.tops.types.get(&t.name).copied(),
        };
        if let Some(id) = target {
            let (name_pos, len_name) = match t.name.split_once("::") {
                Some((m, n)) => (
                    Pos {
                        line: t.pos.line,
                        col: t.pos.col + chars(m) + 2,
                    },
                    n,
                ),
                None => (t.pos, t.name.as_str()),
            };
            self.reference(span_of(name_pos, len_name), id);
        }
    }

    pub(super) fn block(&mut self, body: &[Stmt]) {
        self.scopes.push(HashMap::new());
        for s in body {
            self.stmt(s);
        }
        self.scopes.pop();
    }

    /// A label call, and its block (in a scope of its own, with the names before `=>`).
    fn label_call(&mut self, c: &crate::syntax::ast::LabelCall) {
        self.label_ref(&c.target, c.pos);
        for a in &c.args {
            self.expr(a);
        }
        if let Some(b) = &c.block {
            self.scopes.push(HashMap::new());
            let container = self.container();
            for (name, pos) in &b.params {
                if name != "_" {
                    self.declare_local_text(SymbolKind::Local, name, *pos, "", &container);
                }
            }
            self.block(&b.body);
            self.scopes.pop();
        }
    }

    pub(super) fn label_ref(&mut self, target: &LabelRef, kw_pos: Pos) {
        let (found, pos) = match &target.module {
            Some((m, mp)) => (
                self.tops_of(m)
                    .and_then(|t| t.labels.get(&target.name).copied()),
                Some(Pos {
                    line: mp.line,
                    col: mp.col + chars(m) + 2,
                }),
            ),
            None => (
                self.tops.labels.get(&target.name).copied(),
                self.find_word(kw_pos.line, kw_pos.col, &target.name),
            ),
        };
        if let (Some(id), Some(pos)) = (found, pos) {
            self.reference(span_of(pos, &target.name), id);
        }
    }

    pub(super) fn ident_ref(&mut self, r: &IdentRef) {
        let (found, pos) = match &r.module {
            Some((m, mp)) => (
                self.tops_of(m)
                    .and_then(|t| t.identities.get(&r.name).copied()),
                Pos {
                    line: mp.line,
                    col: mp.col + chars(m) + 2,
                },
            ),
            None => (self.tops.identities.get(&r.name).copied(), r.pos),
        };
        if let Some(id) = found {
            self.reference(span_of(pos, &r.name), id);
        }
    }

    /// If the `name` of `name.member` is a variable (local or module variable) or an identity, adds that reference and
    /// returns true. Like the compiler, checks this before module aliases (it becomes `variable.field` or
    /// `variable.method()`).
    pub(super) fn value_base(&mut self, name: &str, pos: Pos) -> bool {
        let id = self
            .lookup_local(name)
            .or_else(|| self.tops.vars.get(name).copied())
            .or_else(|| self.tops.identities.get(name).copied());
        if let Some(id) = id {
            self.reference(span_of(pos, name), id);
        }
        id.is_some()
    }

    /// The name as a variable (local → module variable).
    pub(super) fn var_name(&mut self, module: &Option<(String, Pos)>, name: &str, pos: Pos) {
        match module {
            Some((m, mp)) if self.value_base(m, *mp) => {}
            Some((m, mp)) => {
                let id = self.tops_of(m).and_then(|t| t.vars.get(name).copied());
                if let Some(id) = id {
                    let p = Pos {
                        line: mp.line,
                        col: mp.col + chars(m) + 2,
                    };
                    self.reference(span_of(p, name), id);
                }
            }
            None => {
                let id = self
                    .lookup_local(name)
                    .or_else(|| self.tops.vars.get(name).copied());
                if let Some(id) = id {
                    self.reference(span_of(pos, name), id);
                }
            }
        }
    }

    /// Adds the reference of `TypeName.Variant` (when the expression is a type name and a variant of that type). True if
    /// added.
    pub(super) fn variant_of(&mut self, base: &Expr, name: &str, pos: Pos) -> bool {
        let (tops, ty, ty_pos) = match base {
            Expr::Name(ty, ty_pos) => {
                if self.lookup_local(ty).is_some() || self.tops.vars.contains_key(ty) {
                    return false;
                }
                (self.tops, ty, *ty_pos)
            }
            // `module.TypeName.Variant`
            Expr::Qualified(m, ty, m_pos) => {
                if self.lookup_local(m).is_some() || self.tops.vars.contains_key(m) {
                    return false;
                }
                let Some(tops) = self.tops_of(m) else {
                    return false;
                };
                let ty_pos = Pos {
                    line: m_pos.line,
                    col: m_pos.col + chars(m) + 2,
                };
                (tops, ty, ty_pos)
            }
            _ => return false,
        };
        let (Some(&ty_id), Some(&variant_id)) = (tops.types.get(ty), tops.variants.get(name))
        else {
            return false;
        };
        self.reference(span_of(ty_pos, ty), ty_id);
        self.reference(span_of(pos, name), variant_id);
        true
    }

    pub(super) fn parts(&mut self, parts: &[StrPart]) {
        for p in parts {
            if let StrPart::Interp(e, ..) = p {
                self.expr(e);
            }
        }
    }

    pub(super) fn path(&mut self, path: &[PathElem]) {
        for p in path {
            if let PathElem::Index(e, _) = p {
                self.expr(e);
            }
        }
    }

    /// The terms of a condition joined with `&&`, in order (the names a `let` binds are seen by the terms after it).
    fn cond_terms(&mut self, terms: &[crate::syntax::ast::CondTerm]) {
        for t in terms {
            match t {
                crate::syntax::ast::CondTerm::Bool(e) => self.expr(e),
                crate::syntax::ast::CondTerm::Let(p, e) => {
                    self.expr(e);
                    self.pattern(p);
                }
            }
        }
    }

    pub(super) fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Let {
                name,
                name_pos,
                ty,
                init,
                ..
            } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(init);
                let text = ty.as_ref().map(ty_text).unwrap_or_default();
                let container = self.container();
                self.declare_local_text(SymbolKind::Local, name, *name_pos, &text, &container);
            }
            Stmt::Assign {
                module,
                name,
                path,
                value,
                pos,
                op,
            } => {
                let _: &AssignOp = op;
                self.var_name(module, name, *pos);
                self.path(path);
                self.expr(value);
            }
            Stmt::If {
                arms, else_body, ..
            } => {
                for (cond, body) in arms {
                    self.expr(cond);
                    self.block(body);
                }
                self.block(else_body);
            }
            Stmt::While { cond, body, .. } => {
                self.expr(cond);
                self.block(body);
            }
            Stmt::IfChain {
                terms,
                body,
                else_body,
                ..
            } => {
                self.scopes.push(HashMap::new());
                self.cond_terms(terms);
                self.block(body);
                self.scopes.pop();
                self.block(else_body);
            }
            Stmt::WhileLet { terms, body, .. } => {
                self.scopes.push(HashMap::new());
                self.cond_terms(terms);
                self.block(body);
                self.scopes.pop();
            }
            Stmt::For {
                key,
                var,
                var_pos,
                pat,
                iter,
                body,
                ..
            } => {
                self.expr(iter);
                self.scopes.push(HashMap::new());
                let container = self.container();
                let var = pat.is_none().then_some((var, *var_pos));
                // `_` is a name that discards and is not made a symbol
                for (name, pos) in key.iter().map(|(n, p)| (n, *p)).chain(var) {
                    if name != "_" {
                        self.declare_local_text(SymbolKind::Local, name, pos, "", &container);
                    }
                }
                if let Some(p) = pat {
                    self.pattern(p);
                }
                self.block(body);
                self.scopes.pop();
            }
            Stmt::ListMethod {
                module,
                name,
                path,
                args,
                pos,
                ..
            } => {
                self.var_name(module, name, *pos);
                self.path(path);
                for a in args {
                    self.expr(a);
                }
            }
            Stmt::Match {
                scrutinee, arms, ..
            } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.scopes.push(HashMap::new());
                    self.pattern(&arm.pattern);
                    if let Some(g) = &arm.guard {
                        self.expr(g);
                    }
                    self.block(&arm.body);
                    self.scopes.pop();
                }
            }
            Stmt::LetStruct {
                ty, binds, init, ..
            } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(init);
                let container = self.container();
                for b in binds {
                    self.declare_local_text(SymbolKind::Local, &b.name, b.name_pos, "", &container);
                }
            }
            Stmt::LetElse {
                pattern,
                init,
                else_body,
                ..
            } => {
                self.expr(init);
                self.scopes.push(HashMap::new());
                self.block(else_body);
                self.scopes.pop();
                self.pattern(pattern);
            }
            Stmt::LetTuple {
                pattern, ty, init, ..
            } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(init);
                self.pattern(pattern);
            }
            Stmt::Jump { target, pos } => self.label_ref(target, *pos),
            Stmt::Call(c) => self.label_call(c),
            Stmt::Yield { args, .. } => {
                for a in args {
                    self.expr(a);
                }
            }
            Stmt::Return { value, .. } => {
                if let Some(v) = value {
                    self.expr(v);
                }
            }
            Stmt::Command(c) => {
                for a in &c.args {
                    self.expr(a);
                }
            }
            Stmt::MethodCall(e, _) => self.expr(e),
            Stmt::Collect(e, _) => self.expr(e),
            Stmt::Sugar(line) => {
                if let crate::syntax::ast::SugarLineKind::Quote { identity: Some(i) } = &line.kind {
                    self.ident_ref(i);
                }
                self.parts(&line.parts);
            }
            Stmt::Choice { options, .. } => {
                for o in options {
                    self.option(o);
                }
            }
            Stmt::Break(_) | Stmt::Continue(_) | Stmt::End(_) => {}
        }
    }

    pub(super) fn option(&mut self, o: &ChoiceOpt) {
        self.parts(&o.parts);
        if let Some(c) = &o.cond {
            self.expr(c);
        }
        self.block(&o.body);
    }

    pub(super) fn pattern(&mut self, p: &Pattern) {
        let container = self.container();
        match p {
            Pattern::Some(inner, _) => self.pattern(inner),
            Pattern::Name(name, pos) => match self.tops.variants.get(name).copied() {
                Some(id) => self.reference(span_of(*pos, name), id),
                None => self.declare_local_text(SymbolKind::Local, name, *pos, "", &container),
            },
            Pattern::Bind(name, pos) => {
                self.declare_local_text(SymbolKind::Local, name, *pos, "", &container);
            }
            Pattern::Type {
                name: Some(name),
                pos,
                ..
            } => {
                self.declare_local_text(SymbolKind::Local, name, *pos, "", &container);
            }
            Pattern::Type { name: None, .. } => {}
            Pattern::Variant { name, args, pos } => {
                if let Some(id) = self.tops.variants.get(name).copied() {
                    self.reference(span_of(*pos, name), id);
                }
                for a in args {
                    self.pattern(a);
                }
            }
            Pattern::Struct { fields, .. } => {
                for f in fields {
                    self.pattern(&f.pattern);
                }
            }
            // The alternatives bind the same names: the first one declares them
            Pattern::Or(alts, _) => {
                if let Some(a) = alts.first() {
                    self.pattern(a);
                }
            }
            Pattern::Tuple(elems, _) => {
                for e in elems {
                    self.pattern(e);
                }
            }
            Pattern::Wild(_)
            | Pattern::Int(..)
            | Pattern::Str(..)
            | Pattern::Bool(..)
            | Pattern::None(_) => {}
        }
    }

    pub(super) fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Name(name, pos) => {
                let id = self
                    .lookup_local(name)
                    .or_else(|| self.tops.vars.get(name).copied())
                    .or_else(|| self.tops.identities.get(name).copied())
                    .or_else(|| self.tops.variants.get(name).copied())
                    .or_else(|| self.tops.fns.get(name).copied())
                    .or_else(|| self.omitted(|t| t.vars.get(name).copied()));
                if let Some(id) = id {
                    self.reference(span_of(*pos, name), id);
                }
            }
            Expr::Qualified(m, _, pos) if self.value_base(m, *pos) => {}
            Expr::Qualified(m, name, pos) => {
                let p = Pos {
                    line: pos.line,
                    col: pos.col + chars(m) + 2,
                };
                if let (Some(&ty_id), Some(&variant_id)) =
                    (self.tops.types.get(m), self.tops.variants.get(name))
                {
                    self.reference(span_of(*pos, m), ty_id);
                    self.reference(span_of(p, name), variant_id);
                    return;
                }
                let id = self.tops_of(m).and_then(|t| {
                    t.vars
                        .get(name)
                        .or_else(|| t.identities.get(name))
                        .or_else(|| t.variants.get(name))
                        .or_else(|| t.fns.get(name))
                        .copied()
                });
                if let Some(id) = id {
                    self.reference(span_of(p, name), id);
                }
            }
            Expr::Call(name, args, pos) => {
                let id = self
                    .tops
                    .fns
                    .get(name)
                    .copied()
                    .or_else(|| self.lookup_local(name))
                    .or_else(|| self.tops.variants.get(name).copied())
                    .or_else(|| self.omitted(|t| t.fns.get(name).copied()));
                if let Some(id) = id {
                    self.reference(span_of(*pos, name), id);
                }
                for a in args {
                    self.expr(a);
                }
            }
            Expr::QueryCall(m, member, args, pos, ..) => {
                if !self.value_base(m, *pos)
                    && self.lookup_local(m).is_none()
                    && let Some(tr) = self.trait_ref(m, *pos)
                {
                    let at = Pos {
                        line: pos.line,
                        col: pos.col + chars(m) + 2,
                    };
                    self.method_ref(Some(&tr), member, at);
                }
                for a in args {
                    self.expr(a);
                }
            }
            Expr::List(xs, _) | Expr::Tuple(xs, _) => {
                for x in xs {
                    self.expr(x);
                }
            }
            Expr::Map(kvs, _) => {
                for (k, v) in kvs {
                    self.expr(k);
                    self.expr(v);
                }
            }
            Expr::Str(parts, _) => self.parts(parts),
            Expr::Field(x, name, pos, _) => {
                if !self.variant_of(x, name, *pos) {
                    self.expr(x);
                }
            }
            Expr::Some(x, _)
            | Expr::Unary(_, x, _)
            | Expr::Named(_, x, _)
            | Expr::MutRef(x, _)
            | Expr::Try(x, _) => self.expr(x),
            Expr::Index(a, b, _) | Expr::Binary(_, a, b, _) => {
                self.expr(a);
                self.expr(b);
            }
            Expr::Infix(name, a, b, pos) => {
                let id = self
                    .tops
                    .fns
                    .get(name)
                    .copied()
                    .or_else(|| self.omitted(|t| t.fns.get(name).copied()));
                if let Some(id) = id {
                    self.reference(span_of(*pos, name), id);
                }
                self.expr(a);
                self.expr(b);
            }
            Expr::Method(x, name, args, pos, _) => {
                let qualified_trait = match &**x {
                    Expr::Qualified(m, t, mp) if self.lookup_local(m).is_none() => {
                        let written = format!("{m}::{t}");
                        self.trait_ref(&written, *mp)
                    }
                    _ => None,
                };
                if let Some(tr) = qualified_trait {
                    self.method_ref(Some(&tr), name, *pos);
                } else if !self.variant_of(x, name, *pos) {
                    self.expr(x);
                }
                for a in args {
                    self.expr(a);
                }
            }
            Expr::StructLit(t, inits, base, _) => {
                if let Some(b) = base {
                    self.expr(b);
                }
                let ty_id = match &t.module {
                    Some((m, mp)) => {
                        let id = self.tops_of(m).and_then(|x| x.types.get(&t.name).copied());
                        if let Some(id) = id {
                            let p = Pos {
                                line: mp.line,
                                col: mp.col + chars(m) + 2,
                            };
                            self.reference(span_of(p, &t.name), id);
                        }
                        id
                    }
                    None => {
                        let id = self.tops.types.get(&t.name).copied();
                        if let Some(id) = id {
                            self.reference(span_of(t.pos, &t.name), id);
                        }
                        id
                    }
                };
                for init in inits {
                    if let Some(ty_id) = ty_id {
                        let tname = self.out.symbols[ty_id].name.clone();
                        let owner = self.out.symbols[ty_id].module.clone();
                        let field = self
                            .all
                            .get(owner.as_str())
                            .and_then(|tops| tops.fields.get(&(tname, init.name.clone())))
                            .copied();
                        if let Some(f) = field {
                            self.reference(span_of(init.pos, &init.name), f);
                        }
                    }
                    self.expr(&init.value);
                }
            }
            Expr::LabelCall(c) => self.label_call(c),
            Expr::Command(c) | Expr::MisplacedCommand(c) => {
                for a in &c.args {
                    self.expr(a);
                }
            }
            Expr::CallValue(f, args, _) => {
                self.expr(f);
                for a in args {
                    self.expr(a);
                }
            }
            Expr::Lambda(l) => {
                self.scopes.push(HashMap::new());
                let container = self.container();
                for p in l.params.iter().filter(|p| p.pat.is_none()) {
                    self.declare_local_text(SymbolKind::Local, &p.name, p.pos, "", &container);
                }
                self.expr(&l.body);
                self.scopes.pop();
            }
            Expr::Block(b) => {
                self.out.blocks.push(BlockRegion {
                    module: self.module.to_string(),
                    callee: b.callee.clone(),
                    line: b.pos.line,
                    col: b.pos.col,
                    end_line: b.src.0.map_or(b.pos.line, |s| s.close as u32 + 1),
                });
                let omit = self.omitted_module(&b.callee);
                self.omit.push(omit);
                self.scopes.push(HashMap::new());
                let container = self.container();
                for (name, pos) in &b.params {
                    self.declare_local_text(SymbolKind::Local, name, *pos, "", &container);
                }
                self.block(&b.body);
                self.scopes.pop();
                self.omit.pop();
            }
            Expr::If(i) => {
                self.scopes.push(HashMap::new());
                match &i.cond {
                    crate::syntax::ast::IfCond::Expr(c) => self.expr(c),
                    crate::syntax::ast::IfCond::Let(p, e) => {
                        self.expr(e);
                        self.pattern(p);
                    }
                    crate::syntax::ast::IfCond::Chain(terms) => self.cond_terms(terms),
                }
                self.value_block(&i.then);
                self.scopes.pop();
                self.value_block(&i.otherwise);
            }
            Expr::Match(m) => {
                self.expr(&m.scrutinee);
                for arm in &m.arms {
                    self.scopes.push(HashMap::new());
                    self.pattern(&arm.pattern);
                    if let Some(g) = &arm.guard {
                        self.expr(g);
                    }
                    self.value_block(&arm.body);
                    self.scopes.pop();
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

    fn value_block(&mut self, b: &crate::syntax::ast::ValueBlock) {
        self.scopes.push(HashMap::new());
        for s in &b.stmts {
            self.stmt(s);
        }
        self.expr(&b.value);
        self.scopes.pop();
    }
}
