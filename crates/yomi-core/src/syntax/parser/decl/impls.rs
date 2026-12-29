//! Line parsing: `trait` and `impl` declarations and their methods.

use super::*;

impl<'a> Parser<'a> {
    /// Reads `trait Name {` and its methods up to the matching `}`.
    pub(in crate::syntax::parser) fn parse_trait(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<()> {
        let mut ep = ExprParser::new(line, off + "trait".len());
        let head = (|| {
            let n = ep.expect_name()?;
            ep.skip_ws()?;
            let mut bounds = if ep.peek() == Some('<') {
                no_type_defaults(parse_type_params(&mut ep)?)?
            } else {
                Vec::new()
            };
            let supers = parse_supertraits(&mut ep)?;
            parse_where(&mut ep, &mut bounds)?;
            ep.skip_ws()?;
            ep.expect_char('{')?;
            let body = items_body(&mut ep, line)?;
            Ok((n, bounds, supers, body))
        })();
        let ((name, pos), bounds, supers, body) = match head {
            Ok(n) => n,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        let self_ty = TyName {
            name: "Self".to_string(),
            args: Vec::new(),
            pos,
        };
        let params: Vec<(String, Pos)> = bounds.iter().map(|b| (b.name.clone(), b.pos)).collect();
        let own: Vec<TyName> = params
            .iter()
            .map(|(n, p)| TyName {
                name: n.clone(),
                args: Vec::new(),
                pos: *p,
            })
            .collect();
        let mut type_params = vec![TypeParamAst {
            op_args: Vec::new(),
            trait_args: if own.is_empty() {
                Vec::new()
            } else {
                vec![(0, own)]
            },
            name: "Self".to_string(),
            pos,
            constraints: vec![(Constraint::Trait(name.clone()), pos)],
            default: None,
        }];
        type_params.extend(bounds.iter().cloned());
        let mut assoc_types = Vec::new();
        let methods = self.parse_methods(
            (pos, line, body),
            &self_ty,
            &type_params,
            &name,
            None,
            Some(&mut assoc_types),
        );
        self.out.traits.push(TraitDecl {
            name,
            pos,
            type_params: params,
            bounds,
            methods,
            supers,
            assoc_types,
        });
        Ok(())
    }

    /// Reads `impl<T: C> Trait for Type<T> {`, with `by self.field` after the type for delegation and its methods up to the matching `}`.
    pub(in crate::syntax::parser) fn parse_impl(
        &mut self,
        line: &Line<'_>,
        off: usize,
    ) -> PResult<()> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off + "impl".len());
        let inherent = !line.text[off + "impl".len()..]
            .split(|c: char| !crate::base::ident::is_ident_continue(c))
            .any(|w| w == "for");
        if inherent {
            return self.parse_inherent_impl(line, off);
        }
        let head = (|| {
            ep.skip_ws()?;
            let type_params = if ep.peek() == Some('<') {
                no_type_defaults(parse_type_params(&mut ep)?)?
            } else {
                Vec::new()
            };
            let (mut trait_name, trait_pos) = ep.expect_path_head()?;
            ep.path_tail(&mut trait_name)?;
            ep.reject_dot_path(&trait_name, trait_pos)?;
            ep.skip_ws()?;
            let trait_args = if ep.peek() == Some('<') {
                parse_trait_args(&mut ep)?
            } else {
                Vec::new()
            };
            match ep.ident()? {
                Some((w, _)) if w == "for" => {}
                Some((w, p)) => return unexpected(&w, p),
                None => return unexpected_eol(ep.here()),
            }
            let target = parse_type(&mut ep)?;
            let by = parse_by(&mut ep)?;
            let mut type_params = type_params;
            parse_where(&mut ep, &mut type_params)?;
            ep.expect_char('{')?;
            let body = items_body(&mut ep, line)?;
            Ok((
                type_params,
                trait_name,
                trait_pos,
                trait_args,
                (target, by),
                body,
            ))
        })();
        let (type_params, trait_name, trait_pos, trait_args, (target, by), body) = match head {
            Ok(h) => h,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        let prefix = format!(
            "{}.{}",
            target.name,
            trait_name.strip_prefix("self::").unwrap_or(&trait_name)
        );
        let mut outputs = Vec::new();
        let methods = self.parse_methods(
            (pos, line, body),
            &target,
            &type_params,
            &prefix,
            Some(&mut outputs),
            None,
        );
        self.out.impls.push(ImplDecl {
            pos,
            type_params,
            trait_name,
            trait_pos,
            trait_arg: trait_args.first().cloned(),
            trait_args,
            target,
            methods,
            outputs,
            by,
            blocked: Vec::new(),
        });
        Ok(())
    }

    /// Reads `impl<T> Type<T> {` and its `fn`s up to the matching `}`.
    fn parse_inherent_impl(&mut self, line: &Line<'_>, off: usize) -> PResult<()> {
        let pos = line.pos(off);
        let mut ep = ExprParser::new(line, off + "impl".len());
        let head = (|| {
            ep.skip_ws()?;
            let type_params = if ep.peek() == Some('<') {
                no_type_defaults(parse_type_params(&mut ep)?)?
            } else {
                Vec::new()
            };
            let target = parse_type(&mut ep)?;
            let mut type_params = type_params;
            parse_where(&mut ep, &mut type_params)?;
            ep.expect_char('{')?;
            let body = items_body(&mut ep, line)?;
            Ok((type_params, target, body))
        })();
        let (type_params, target, body) = match head {
            Ok(h) => h,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        let mut fns = Vec::new();
        let mut consts = Vec::new();
        let ctx = (&target, &type_params[..]);
        let lines = match body {
            ItemsBody::Empty => false,
            ItemsBody::Inline(after, close) => {
                for (a, b) in split_items(&line.text[after..close]) {
                    let item = line.truncated(after + b);
                    self.inherent_item(&item, after + a, ctx, (&mut fns, &mut consts));
                }
                false
            }
            ItemsBody::Lines => true,
        };
        #[expect(clippy::while_immutable_condition)]
        while lines {
            if self.i >= self.lines.len() {
                self.drop_attrs();
                self.push(PErr {
                    code: DiagCode::UnterminatedBlock,
                    args: vec![],
                    pos,
                });
                break;
            }
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let at = indent_len(raw);
            let t = &raw[at..];
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            if self.attr_line(raw, no, at) {
                continue;
            }
            if t.starts_with('}') {
                self.drop_attrs();
                self.check_tail(Close {
                    raw,
                    no,
                    off: at + 1,
                });
                break;
            }
            let taken = match crate::syntax::parser::attrs::member_decl(t) {
                Some((w, n)) => self.take_attrs(
                    w,
                    true,
                    Some(crate::syntax::ast::AttrTarget::Member(
                        target.name.clone(),
                        n,
                    )),
                ),
                None => {
                    self.drop_attrs();
                    None
                }
            };
            let joined = match self.join_header(raw, no, at) {
                Ok(j) => j,
                Err(e) => {
                    self.push(e);
                    continue;
                }
            };
            let full = match &joined {
                Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
                None => Line::new(raw, no),
            };
            let cut;
            let line = match item_semi(full.text) {
                Some(end) => {
                    cut = full.truncated(end);
                    &cut
                }
                None => &full,
            };
            self.inherent_item(line, at, ctx, (&mut fns, &mut consts));
            self.record_attrs(taken);
        }
        self.out.inherent_impls.push(InherentImplDecl {
            pos,
            type_params,
            target,
            fns,
            consts,
        });
        Ok(())
    }

    /// Reads one item of an inherent `impl` body (`line` without the `;` that ends it) into `fns` or `consts`.
    #[expect(clippy::type_complexity)]
    fn inherent_item(
        &mut self,
        line: &Line<'_>,
        at: usize,
        (target, type_params): (&TyName, &[TypeParamAst]),
        (fns, consts): (
            &mut Vec<InherentFnAst>,
            &mut Vec<(ConstDecl, Option<Pos>, Option<VisScope>)>,
        ),
    ) {
        let t = &line.text[at..];
        let at = match private_prefix(t) {
            Some(n) => {
                self.push(PErr {
                    code: DiagCode::PrivateRemoved,
                    args: vec![],
                    pos: line.pos(at),
                });
                at + n
            }
            None => at,
        };
        let pub_at = line.pos(at);
        let (private, scope, at) = match pub_vis(&line.text[at..]) {
            Some((n, Ok(scope))) => (scope.is_some(), scope, at + n),
            Some((n, Err(()))) => {
                self.push(PErr {
                    code: DiagCode::InvalidVisibility,
                    args: vec![],
                    pos: pub_at,
                });
                (false, None, at + n)
            }
            None => (true, None, at),
        };
        if is_const_decl(&line.text[at..]) {
            match self.read_const(line, at) {
                Ok(d) => consts.push((d, private.then_some(pub_at), scope)),
                Err(e) => self.push(e),
            }
            return;
        }
        let (const_fn, at) = match const_fn_prefix(&line.text[at..]) {
            Some(n) => (Some(line.pos(at)), at + n),
            None => (None, at),
        };
        if first_word(&line.text[at..]) != "fn" {
            if starts_block(first_word(&line.text[at..])) && opens_block(line.text) {
                self.skip_block();
            }
            let e: PResult<()> = unexpected(first_word(&line.text[at..]), line.pos(at));
            if let Err(e) = e {
                self.push(e);
            }
            return;
        }
        match self.parse_inherent_fn(
            line,
            at,
            target,
            type_params,
            (private.then_some(pub_at), scope, const_fn),
        ) {
            Ok(f) => fns.push(f),
            Err(e) => self.push(e),
        }
    }

    /// Reads one `fn` of an inherent `impl` (`self` / `&mut self` as the first parameter is optional).
    fn parse_inherent_fn(
        &mut self,
        line: &Line<'_>,
        off: usize,
        self_ty: &TyName,
        type_params: &[TypeParamAst],
        (private, scope, const_fn): (Option<Pos>, Option<VisScope>, Option<Pos>),
    ) -> PResult<InherentFnAst> {
        let mut ep = ExprParser::new(line, off + "fn".len());
        let header = (|| {
            let (name, pos) = ep.expect_name()?;
            ep.skip_ws()?;
            let own = if ep.peek() == Some('<') {
                parse_type_params(&mut ep)?
            } else {
                Vec::new()
            };
            ep.expect_char('(')?;
            ep.skip_ws()?;
            let before = ep.pos;
            let self_amp = ep.amp_prefix()?;
            let self_mut = ep.mut_ref_prefix()?;
            let self_plain_mut = match self_mut {
                None => ep.eat_mut()?,
                Some(_) => None,
            };
            ep.skip_ws()?;
            let self_pos = ep.here();
            let has_self = matches!(ep.ident()?, Some((w, _)) if w == "self");
            let mut params = Vec::new();
            let mut self_param = None;
            if has_self {
                self_param = Some(Param {
                    name: "self".to_string(),
                    pos: self_pos,
                    mut_ref: self_mut,
                    mutable: self_plain_mut,
                    amp: self_amp,
                    ty: TyName {
                        pos: self_pos,
                        ..self_ty.clone()
                    },
                    default: None,
                });
                ep.skip_ws()?;
                if ep.peek() == Some(',') {
                    ep.bump();
                    params = parse_params(&mut ep)?;
                } else {
                    ep.expect_char(')')?;
                }
            } else {
                ep.pos = before;
                params = parse_params(&mut ep)?;
            }
            ep.skip_ws()?;
            let mut ret = None;
            if ep.rest().starts_with("->") {
                ep.pos += 2;
                ret = Some(parse_type(&mut ep)?).filter(|t| !t.is_unit());
            }
            let mut own = own;
            parse_where(&mut ep, &mut own)?;
            ep.expect_char('{')?;
            Ok((name, pos, own, self_param, params, ret))
        })();
        let after = ep.pos;
        let (name, pos, own, self_param, mut params, mut ret) = match header {
            Ok(h) => h,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        for p in &mut params {
            put_self(&mut p.ty, self_ty);
        }
        if let Some(r) = &mut ret {
            put_self(r, self_ty);
        }
        let outer = core::mem::replace(&mut self.outer_name, format!("{}::{name}", self_ty.name));
        let stmts = self.parse_fn_body(line, after, pos);
        self.outer_name = outer;
        let has_self = self_param.is_some();
        let mut all: Vec<Param> = self_param.into_iter().collect();
        all.extend(params);
        let mut tps = type_params.to_vec();
        tps.extend(own);
        impl_params(&mut all, &mut tps);
        self.out.fns.push(LabelDecl {
            name: format!("{}.{name}", self_ty.name),
            type_params: tps,
            params: all,
            ret,
            yields: None,
            body: stmts,
            pos,
            infix: None,
            const_fn,
        });
        Ok(InherentFnAst {
            name,
            pos,
            private,
            scope,
            has_self,
            body: self.out.fns.len() - 1,
        })
    }

    /// Reads the methods of a `trait` or `impl` up to the closing `}`. A method with a body becomes a `fn` of the module named
    /// `prefix.method` (not an identifier, so scripts cannot name it), whose first parameter is `self: self_ty`; `Self` in
    /// the other types is replaced by `self_ty`.
    fn parse_methods(
        &mut self,
        (open, head, body): (Pos, &Line<'_>, ItemsBody),
        self_ty: &TyName,
        type_params: &[TypeParamAst],
        prefix: &str,
        mut outputs: Option<&mut Vec<(String, TyName, Pos)>>,
        mut assoc: Option<&mut Vec<AssocTypeAst>>,
    ) -> Vec<MethodAst> {
        let in_trait = outputs.is_none();
        let mut methods = Vec::new();
        let ctx = (self_ty, type_params, prefix, in_trait);
        match body {
            ItemsBody::Empty => return methods,
            ItemsBody::Inline(after, close) => {
                for (a, b) in split_items(&head.text[after..close]) {
                    let item = head.truncated(after + b);
                    self.method_item(
                        &item,
                        after + a,
                        ctx,
                        (&mut outputs, &mut assoc),
                        &mut methods,
                    );
                }
                return methods;
            }
            ItemsBody::Lines => {}
        }
        while self.i < self.lines.len() {
            let raw = self.lines[self.i];
            let no = self.i as u32 + 1;
            self.i += 1;
            let off = indent_len(raw);
            let t = &raw[off..];
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            if self.attr_line(raw, no, off) {
                continue;
            }
            if t.starts_with('}') {
                self.drop_attrs();
                self.check_tail(Close {
                    raw,
                    no,
                    off: off + 1,
                });
                return methods;
            }
            let joined = match self.join_header(raw, no, off) {
                Ok(j) => j,
                Err(e) => {
                    self.push(e);
                    self.drop_attrs();
                    continue;
                }
            };
            let full = match &joined {
                Some(j) => Line::joined(&j.text, no, j.segs.clone()).with_blocks(&j.blocks),
                None => Line::new(raw, no),
            };
            let cut;
            let line = match item_semi(full.text) {
                Some(end) => {
                    cut = full.truncated(end);
                    &cut
                }
                None => &full,
            };
            // Attributes go on the items of a `trait`, not on those of an `impl` of one (they follow the trait's)
            let taken = match crate::syntax::parser::attrs::member_decl(t) {
                Some((w, n)) if in_trait => self.take_attrs(
                    w,
                    true,
                    Some(crate::syntax::ast::AttrTarget::Member(
                        prefix.to_string(),
                        n,
                    )),
                ),
                _ => {
                    self.drop_attrs();
                    None
                }
            };
            self.method_item(line, off, ctx, (&mut outputs, &mut assoc), &mut methods);
            self.record_attrs(taken);
        }
        self.drop_attrs();
        self.push(PErr {
            code: DiagCode::UnterminatedBlock,
            args: vec![],
            pos: open,
        });
        methods
    }

    /// Reads one item of a `trait` or `impl` body (`line` without the `;` that ends it) into `methods`, the outputs or the
    /// associated types.
    #[expect(clippy::type_complexity)]
    fn method_item(
        &mut self,
        line: &Line<'_>,
        mut off: usize,
        (self_ty, type_params, prefix, in_trait): (&TyName, &[TypeParamAst], &str, bool),
        (outputs, assoc): (
            &mut Option<&mut Vec<(String, TyName, Pos)>>,
            &mut Option<&mut Vec<AssocTypeAst>>,
        ),
        methods: &mut Vec<MethodAst>,
    ) {
        let raw = line.text;
        let mut t = &raw[off..];
        // The methods of a trait and of its `impl` are public with the trait: `pub` is not written (as in Rust)
        if let Some(n) = pub_prefix(t) {
            self.push(PErr {
                code: DiagCode::PubNotAllowed,
                args: vec![(
                    "what",
                    DiagArg::Str(
                        if in_trait {
                            "trait_method"
                        } else {
                            "trait_impl_method"
                        }
                        .to_string(),
                    ),
                )],
                pos: line.pos(off),
            });
            off += n;
            t = &raw[off..];
        }
        if first_word(t) == "type"
            && let Some(out) = outputs.as_deref_mut()
        {
            match parse_output(line, off) {
                Ok(o) => out.push(o),
                Err(e) => self.push(e),
            }
            return;
        }
        if first_word(t) == "type"
            && let Some(out) = assoc.as_deref_mut()
        {
            match parse_assoc_type(line, off) {
                Ok(a) => out.push(a),
                Err(e) => self.push(e),
            }
            return;
        }
        if is_const_decl(t) {
            match self.parse_assoc_const(line, off, self_ty, type_params, prefix, in_trait) {
                Ok(m) => methods.push(m),
                Err(e) => self.push(e),
            }
            return;
        }
        // A `const fn` of an `impl` of a trait can be called in constant expressions through its operator
        // (`impl Add for V { const fn add(…) }`); a trait itself declares no `const fn`
        if !in_trait
            && let Some(n) = const_fn_prefix(t)
            && first_word(t[n..].trim_start()) == "fn"
        {
            self.const_fn_at = Some(line.pos(off));
            off += n;
            t = &raw[off..];
        }
        if let Some(n) = const_fn_prefix(t) {
            self.push(PErr {
                code: DiagCode::InvalidConstFn,
                args: vec![
                    (
                        "name",
                        DiagArg::Str(first_word(t[n + "fn".len()..].trim_start()).to_string()),
                    ),
                    ("reason", DiagArg::Str("trait".to_string())),
                ],
                pos: line.pos(off),
            });
            if opens_block(raw) {
                self.skip_block();
            }
            return;
        }
        if first_word(t) != "fn" {
            if starts_block(first_word(t)) && opens_block(raw) {
                self.skip_block();
            }
            let e: PResult<()> = unexpected(first_word(t), line.pos(off));
            if let Err(e) = e {
                self.push(e);
            }
            return;
        }
        match self.parse_method(line, off, self_ty, type_params, prefix, in_trait) {
            Ok(m) => methods.push(m),
            Err(e) => self.push(e),
        }
        self.const_fn_at = None;
    }

    /// `const NAME: type = value` in a trait or its `impl` (a trait may leave out `= value`): a `fn` without parameters
    /// returning the value.
    fn parse_assoc_const(
        &mut self,
        line: &Line<'_>,
        off: usize,
        self_ty: &TyName,
        type_params: &[TypeParamAst],
        prefix: &str,
        in_trait: bool,
    ) -> PResult<MethodAst> {
        let mut ep = ExprParser::new(line, off + "const".len());
        let (name, pos) = ep.expect_name()?;
        ep.skip_ws()?;
        ep.expect_char(':')?;
        let mut ty = parse_type(&mut ep)?;
        ep.skip_ws()?;
        let value = if ep.peek() == Some('=') || !in_trait {
            ep.expect_char('=')?;
            Some(ep.parse_expr()?)
        } else {
            None
        };
        ep.skip_ws()?;
        if ep.peek() == Some(';') {
            ep.bump();
        }
        ep.expect_end()?;
        if self_ty.name != "Self" {
            put_self(&mut ty, self_ty);
        }
        let body = value.map(|v| {
            self.out.fns.push(LabelDecl {
                name: format!("{prefix}.{name}"),
                type_params: type_params.to_vec(),
                params: Vec::new(),
                ret: Some(ty.clone()),
                yields: None,
                body: vec![Stmt::Return {
                    value: Some(v),
                    pos,
                }],
                pos,
                infix: None,
                const_fn: None,
            });
            self.out.fns.len() - 1
        });
        Ok(MethodAst {
            name,
            pos,
            has_self: false,
            type_params: Vec::new(),
            self_mut: None,
            self_mutable: None,
            params: Vec::new(),
            ret: Some(ty),
            body,
            is_const: true,
        })
    }

    fn parse_method(
        &mut self,
        line: &Line<'_>,
        off: usize,
        self_ty: &TyName,
        type_params: &[TypeParamAst],
        prefix: &str,
        in_trait: bool,
    ) -> PResult<MethodAst> {
        let mut ep = ExprParser::new(line, off + "fn".len());
        let header = (|| {
            let (name, pos) = ep.expect_name()?;
            ep.skip_ws()?;
            let mut own = if ep.peek() == Some('<') {
                no_type_defaults(parse_type_params(&mut ep)?)?
            } else {
                Vec::new()
            };
            ep.expect_char('(')?;
            ep.skip_ws()?;
            let before = ep.pos;
            let self_amp = ep.amp_prefix()?;
            let self_mut = ep.mut_ref_prefix()?;
            let self_plain_mut = match self_mut {
                None => ep.eat_mut()?,
                Some(_) => None,
            };
            ep.skip_ws()?;
            let self_pos = ep.here();
            let has_self = match ep.ident()? {
                Some((w, _)) if w == "self" => true,
                Some((w, p)) if self_mut.is_some() || self_amp.is_some() => {
                    return unexpected(&w, p);
                }
                None if self_mut.is_some() || self_amp.is_some() => {
                    return unexpected_char(ep.peek(), ep.here());
                }
                _ => false,
            };
            ep.skip_ws()?;
            let params = if !has_self {
                ep.pos = before;
                parse_params(&mut ep)?
            } else if ep.peek() == Some(',') {
                ep.bump();
                parse_params(&mut ep)?
            } else {
                ep.expect_char(')')?;
                Vec::new()
            };
            ep.skip_ws()?;
            let mut ret = None;
            if ep.rest().starts_with("->") {
                ep.pos += 2;
                ret = Some(parse_type(&mut ep)?).filter(|t| !t.is_unit());
            }
            parse_where(&mut ep, &mut own)?;
            ep.skip_ws()?;
            let has_body = ep.peek() == Some('{');
            if has_body {
                ep.bump();
            }
            Ok((
                (name, own),
                pos,
                (self_pos, self_mut, has_self, self_plain_mut, self_amp),
                params,
                ret,
                has_body,
            ))
        })();
        let (
            (name, own),
            pos,
            (self_pos, self_mut, has_self, self_plain_mut, self_amp),
            mut params,
            mut ret,
            has_body,
        ) = match header {
            Ok(h) => h,
            Err(e) => {
                if opens_block(line.text) {
                    self.skip_block();
                }
                return Err(e);
            }
        };
        if !has_body && !in_trait {
            ep.expect_char('{')?;
        }
        let after = ep.pos;
        if !has_body {
            ep.expect_end()?;
        }
        if self_ty.name != "Self" {
            for p in &mut params {
                put_self(&mut p.ty, self_ty);
            }
            if let Some(r) = &mut ret {
                put_self(r, self_ty);
            }
        }
        let body = if has_body {
            let outer = core::mem::replace(
                &mut self.outer_name,
                format!("{}::{name}", prefix.replace('.', "::")),
            );
            let stmts = self.parse_fn_body(line, after, pos);
            self.outer_name = outer;
            let mut all: Vec<Param> = has_self
                .then(|| Param {
                    name: "self".to_string(),
                    pos: self_pos,
                    mut_ref: self_mut,
                    mutable: self_plain_mut,
                    amp: self_amp,
                    ty: TyName {
                        pos: self_pos,
                        ..self_ty.clone()
                    },
                    default: None,
                })
                .into_iter()
                .collect();
            all.extend(params.iter().cloned());
            self.out.fns.push(LabelDecl {
                name: format!("{prefix}.{name}"),
                type_params: type_params.iter().chain(&own).cloned().collect(),
                params: all,
                ret: ret.clone(),
                yields: None,
                body: stmts,
                pos,
                infix: None,
                const_fn: self.const_fn_at.take(),
            });
            Some(self.out.fns.len() - 1)
        } else {
            None
        };
        Ok(MethodAst {
            name,
            pos,
            has_self,
            type_params: own,
            self_mut,
            self_mutable: self_plain_mut,
            params,
            ret,
            body,
            is_const: false,
        })
    }
}
